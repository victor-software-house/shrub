//! Integration tests for `SpawnOptions`: the guard held across each spawn,
//! the observer that sees each external process the shell starts, and the
//! file each child writes `0` to before its program runs, which an embedder
//! points at a cgroup's `cgroup.procs`.
//!
//! The join file here is a plain file, so the tests run without a cgroup and
//! on every Unix: what they check is that the child writes `0` to it after the
//! fork and before the program, and that a child that cannot write it never
//! runs its program. `shrub-core` alone has no builtins, so every command in
//! these scripts is an external program. The open-file limit tests read the
//! child's limit with `ulimit -n`, the process limit tests read the child's
//! `/proc/self/limits` on Linux, and the process count tests use plain files
//! in place of `pids.current`.

#![cfg(unix)]
#![expect(clippy::panic_in_result_fn, reason = "assertions in fallible tests")]
use std::ffi::CString;
use std::fs;
use std::fs::File;
use std::io::ErrorKind;
use std::os::fd::AsRawFd as _;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use ctl_fixture::{Root, suite};
use nix::sys::resource;
use nix::sys::resource::{RLIM_INFINITY, Resource, rlim_t};
#[cfg(target_os = "linux")]
use nix::unistd;
use shrub_core::options::{PidsLimit, SpawnOptions, SpawnedProcess};
use tokio::time;

/// How long the background process of a script may take to start and write
/// its pid.
const BACKGROUND_WAIT: Duration = Duration::from_secs(10);

/// An open-file limit low enough to sit below any test process's own, and
/// high enough for `/bin/sh` to start.
const OPEN_FILE_LIMIT: u64 = 100;

/// macOS's `OPEN_MAX`, from `<sys/syslimits.h>`.
#[cfg(target_os = "macos")]
const MACOS_OPEN_MAX: u64 = 10240;

async fn new_shell(spawn: SpawnOptions) -> Result<shrub_core::Shell> {
    let mut shell = shrub_core::Shell::builder()
        .do_not_inherit_env(true)
        .skip_well_known_vars(true)
        .kill_external_commands_on_drop(true)
        .build()
        .await?;
    shell.options_mut().spawn = spawn;
    Ok(shell)
}

#[expect(
    clippy::expect_used,
    reason = "a test helper that fails the test by panicking"
)]
fn join_file(path: &Path) -> Arc<CString> {
    Arc::new(CString::new(path.as_os_str().as_bytes()).expect("a path without a NUL byte"))
}

async fn run(shell: &mut shrub_core::Shell, script: &str) -> Result<shrub_core::ExecutionResult> {
    let params = shell.default_exec_params();
    Ok(shell
        .run_string(script, &shrub_core::SourceOrigin::default(), &params)
        .await?)
}

fn pids(path: &Path) -> Result<Vec<i32>> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    Ok(text.lines().map(str::parse).collect::<Result<_, _>>()?)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_observer_sees_every_external_process_with_its_pid() -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("pids");
    let file = dir.join("pids");
    let seen: Arc<Mutex<Vec<SpawnedProcess>>> = Arc::default();
    let mut shell = new_shell(SpawnOptions {
        on_spawn: Some(Arc::new({
            let seen = Arc::clone(&seen);
            move |process| seen.lock().expect("the list's lock").push(process)
        })),
        ..SpawnOptions::default()
    })
    .await?;

    // An assignment, which starts no process, then one plain command, a
    // pipeline of two and a background job: four processes, each printing
    // its own pid.
    let script = format!(
        "unused=1; \
         /bin/sh -c 'echo $$' >> {file}; \
         /bin/sh -c 'echo $$' >> {file} | /bin/sh -c 'echo $$ >> {file}'; \
         /bin/sh -c 'echo $$' >> {file} &",
        file = file.display(),
    );
    let result = run(&mut shell, &script).await?;
    assert!(result.is_success());

    let began = Instant::now();
    while pids(&file)?.len() < 4 && began.elapsed() < BACKGROUND_WAIT {
        time::sleep(Duration::from_millis(10)).await;
    }
    let mut printed = pids(&file)?;
    let mut observed: Vec<i32> = seen
        .lock()
        .expect("the list's lock")
        .iter()
        .map(|process| process.pid)
        .collect();
    printed.sort_unstable();
    observed.sort_unstable();
    assert_eq!(printed.len(), 4);
    assert_eq!(observed, printed);

    Ok(())
}

/// What a test's hooks saw, in order.
type Events = Arc<Mutex<Vec<&'static str>>>;

/// Pushes `dropped` to the events when the shell drops it.
struct Guard(Events);

impl Drop for Guard {
    #[expect(
        clippy::expect_used,
        reason = "a test helper that fails the test by panicking"
    )]
    fn drop(&mut self) {
        self.0.lock().expect("the events' lock").push("dropped");
    }
}

/// Spawn options whose hooks record into `events`: `before` and a
/// [`Guard`] from `before_spawn`, `spawned` from `on_spawn`.
#[expect(
    clippy::expect_used,
    reason = "a test helper that fails the test by panicking"
)]
fn recording(events: &Events) -> SpawnOptions {
    SpawnOptions {
        before_spawn: Some(Arc::new({
            let events = Arc::clone(events);
            move || {
                events.lock().expect("the events' lock").push("before");
                Box::new(Guard(Arc::clone(&events)))
            }
        })),
        on_spawn: Some(Arc::new({
            let events = Arc::clone(events);
            move |_| events.lock().expect("the events' lock").push("spawned")
        })),
        ..SpawnOptions::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_spawn_guard_is_held_until_the_observer_returns() -> Result<()> {
    let events = Events::default();
    let mut shell = new_shell(recording(&events)).await?;

    let result = run(&mut shell, "/bin/sh -c true").await?;

    assert!(result.is_success());
    assert_eq!(
        *events.lock().expect("the events' lock"),
        ["before", "spawned", "dropped"]
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn the_spawn_guard_is_dropped_when_the_spawn_fails() -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("spawn");
    let events = Events::default();
    let mut shell = new_shell(recording(&events)).await?;

    // A name with a path separator skips the path search, so the shell
    // spawns it, and the spawn fails because no such program exists.
    let missing = dir.join("missing");
    let result = run(&mut shell, &missing.display().to_string()).await?;

    assert!(!result.is_success());
    assert_eq!(
        *events.lock().expect("the events' lock"),
        ["before", "dropped"]
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn each_child_writes_zero_to_the_join_file_before_its_program_runs() -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("join");
    let procs = dir.file("cgroup.procs", "x");
    let seen = dir.join("seen");
    let mut shell = new_shell(SpawnOptions {
        cgroup_procs: Some(join_file(&procs)),
        ..SpawnOptions::default()
    })
    .await?;

    // The program reads the file, so it sees the child's write only if the
    // write came first.
    let script = format!("/bin/cat {} > {}", procs.display(), seen.display());
    let result = run(&mut shell, &script).await?;

    assert!(result.is_success());
    assert_eq!(fs::read_to_string(&seen)?, "0");

    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_join_file_that_cannot_be_opened_fails_the_command_and_runs_nothing() -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("join");
    let marker = dir.join("marker");
    let mut shell = new_shell(SpawnOptions {
        cgroup_procs: Some(join_file(&dir.join("missing/cgroup.procs"))),
        ..SpawnOptions::default()
    })
    .await?;

    let script = format!("/usr/bin/touch {}", marker.display());
    let result = run(&mut shell, &script).await;

    // A missing join file must not read as a missing program.
    if let Ok(result) = result {
        assert!(
            !result.is_success(),
            "the command succeeded without its join file"
        );
        assert_ne!(
            u8::from(result.exit_code),
            127,
            "reported as command not found"
        );
    }
    assert!(!marker.exists(), "the program ran outside its cgroup");

    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn without_spawn_options_a_command_runs_as_before() -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("touch");
    let marker = dir.join("marker");
    let mut shell = new_shell(SpawnOptions::default()).await?;

    let script = format!("/usr/bin/touch {}", marker.display());
    let result = run(&mut shell, &script).await?;

    assert!(result.is_success());
    assert!(marker.exists());

    Ok(())
}

/// A resource limit as a `u64`: `rlim_t` is `i64` on FreeBSD.
#[expect(clippy::useless_conversion, reason = "rlim_t is not u64 on every Unix")]
fn limit_u64(limit: rlim_t) -> Result<u64> {
    Ok(u64::try_from(limit)?)
}

/// Runs `/bin/sh -c 'ulimit -n'` in a shell with `open_file_limit` set to
/// `limit`, and returns what it prints.
#[expect(
    clippy::missing_assert_message,
    reason = "a test helper that fails the test by panicking"
)]
async fn child_open_file_limit(limit: u64) -> Result<String> {
    let suite = suite!();
    let dir = suite.scenario("limit");
    let out = dir.join("out");
    let mut shell = new_shell(SpawnOptions {
        open_file_limit: Some(limit),
        ..SpawnOptions::default()
    })
    .await?;

    let script = format!("/bin/sh -c 'ulimit -n' > {}", out.display());
    let result = run(&mut shell, &script).await?;

    assert!(result.is_success());
    Ok(fs::read_to_string(&out)?.trim().to_owned())
}

#[tokio::test(flavor = "multi_thread")]
async fn each_child_gets_the_open_file_limit() -> Result<()> {
    let (soft, hard) = resource::getrlimit(Resource::RLIMIT_NOFILE)?;
    // Below this process's own limit, so the child's limit has changed.
    let limit = limit_u64(soft.min(hard))?.min(OPEN_FILE_LIMIT) - 1;

    assert_eq!(child_open_file_limit(limit).await?, limit.to_string());

    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn an_open_file_limit_above_the_hard_limit_sets_the_hard_limit() -> Result<()> {
    let (_, hard) = resource::getrlimit(Resource::RLIMIT_NOFILE)?;
    // An unlimited hard limit has nothing above it.
    if hard == RLIM_INFINITY {
        return Ok(());
    }
    let hard = limit_u64(hard)?;
    let limit: u64 = child_open_file_limit(hard + 1).await?.parse()?;

    // macOS may refuse a soft limit above OPEN_MAX (10240), and the child then
    // falls back to it; whether it refuses depends on the kernel's own cap.
    #[cfg(target_os = "macos")]
    assert!(
        (hard.min(MACOS_OPEN_MAX)..=hard).contains(&limit),
        "{limit} outside {}..={hard}",
        hard.min(MACOS_OPEN_MAX)
    );
    #[cfg(not(target_os = "macos"))]
    assert_eq!(limit, hard);

    Ok(())
}

/// A process limit for a test process whose own limit is unlimited: high
/// enough for any machine's processes, so the child still forks.
#[cfg(target_os = "linux")]
const PROCESS_LIMIT: u64 = 1 << 20;

/// The soft and hard "Max processes" of `/proc/self/limits` as a child with
/// `process_limit` set to `limit` reads them.
#[cfg(target_os = "linux")]
#[expect(
    clippy::expect_used,
    reason = "a test helper that fails the test by panicking"
)]
#[expect(
    clippy::missing_assert_message,
    reason = "a test helper that fails the test by panicking"
)]
async fn child_process_limits(limit: u64) -> Result<(String, String)> {
    let suite = suite!();
    let dir = suite.scenario("limit");
    let out = dir.join("out");
    let mut shell = new_shell(SpawnOptions {
        process_limit: Some(limit),
        ..SpawnOptions::default()
    })
    .await?;

    let script = format!("/bin/cat /proc/self/limits > {}", out.display());
    let result = run(&mut shell, &script).await?;

    assert!(result.is_success());
    let limits = fs::read_to_string(&out)?;
    let line = limits
        .lines()
        .find_map(|line| line.strip_prefix("Max processes"))
        .expect("a Max processes line");
    let mut fields = line.split_whitespace();
    let soft = fields.next().expect("a soft limit").to_owned();
    let hard = fields.next().expect("a hard limit").to_owned();
    Ok((soft, hard))
}

#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread")]
async fn each_child_gets_the_process_limit_as_its_soft_and_hard_limit() -> Result<()> {
    let (soft, hard) = resource::getrlimit(Resource::RLIMIT_NPROC)?;
    // Below this process's own limit, so the child's limits have changed.
    let limit = if soft.min(hard) == RLIM_INFINITY {
        PROCESS_LIMIT
    } else {
        limit_u64(soft.min(hard))? - 1
    };

    let limits = child_process_limits(limit).await?;

    assert_eq!(limits, (limit.to_string(), limit.to_string()));

    Ok(())
}

/// A child whose process limit is 1 cannot fork, since its user id already
/// runs more processes than that. Root is not bound by the limit, so the test
/// checks nothing there.
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread")]
async fn a_child_at_its_process_limit_cannot_fork() -> Result<()> {
    if unistd::geteuid().is_root() {
        return Ok(());
    }
    let suite = suite!();
    let dir = suite.scenario("limit");
    let out = dir.join("out");
    let mut shell = new_shell(SpawnOptions {
        process_limit: Some(1),
        ..SpawnOptions::default()
    })
    .await?;

    let script = format!(
        "/bin/sh -c '/bin/true && echo forked' > {} 2>/dev/null",
        out.display()
    );
    let result = run(&mut shell, &script).await?;

    assert!(!result.is_success(), "the child's shell forked");
    assert_eq!(fs::read_to_string(&out)?, "");

    Ok(())
}

/// A file standing in for a cgroup's `pids.current`, holding `content`.
fn pids_current(dir: &Root<'_>, name: &str, content: &str) -> Result<Arc<File>> {
    let path = dir.file(name, content);
    Ok(Arc::new(File::open(path)?))
}

/// Runs `touch` in a shell with `limits`, and returns its exit status and
/// whether the program ran.
async fn touch_with_pids_limits(dir: &Path, limits: Vec<PidsLimit>) -> Result<(u8, bool)> {
    let marker = dir.join("marker");
    let mut shell = new_shell(SpawnOptions {
        pids_limits: limits.into(),
        ..SpawnOptions::default()
    })
    .await?;

    let script = format!("/usr/bin/touch {}", marker.display());
    let result = run(&mut shell, &script).await?;
    Ok((u8::from(result.exit_code), marker.exists()))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_count_at_its_limit_runs_the_program() -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("count");
    let limits = vec![
        PidsLimit {
            current: pids_current(&dir, "session", "5\n")?,
            max: 5,
        },
        PidsLimit {
            current: pids_current(&dir, "total", "12")?,
            max: 20,
        },
    ];

    assert_eq!(touch_with_pids_limits(dir.path(), limits).await?, (0, true));

    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_count_over_its_limit_or_unreadable_fails_with_126_before_the_program() -> Result<()> {
    let suite = suite!();
    for content in ["6\n", "max\n", "", "-1\n"] {
        let dir = suite.scenario("count");
        let limits = vec![
            PidsLimit {
                current: pids_current(&dir, "session", "1\n")?,
                max: 20,
            },
            PidsLimit {
                current: pids_current(&dir, "total", content)?,
                max: 5,
            },
        ];

        assert_eq!(
            touch_with_pids_limits(dir.path(), limits).await?,
            (126, false),
            "{content:?}"
        );
    }

    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redirection_onto_a_count_descriptor_does_not_change_the_count_read() -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("count");
    let current = pids_current(&dir, "session", "6\n")?;
    let fd = current.as_raw_fd();
    let zero = dir.file("zero", "0\n");

    // The redirection reaches the child at the count descriptor's number.
    let out = dir.join("out");
    let mut plain = new_shell(SpawnOptions::default()).await?;
    let script = format!(
        "/bin/cat /dev/fd/{fd} {fd}<{} > {}",
        zero.display(),
        out.display()
    );
    assert!(run(&mut plain, &script).await?.is_success());
    assert_eq!(fs::read_to_string(&out)?, "0\n");

    // The check still reads the count, not the redirected file.
    let marker = dir.join("marker");
    let mut shell = new_shell(SpawnOptions {
        pids_limits: vec![PidsLimit { current, max: 5 }].into(),
        ..SpawnOptions::default()
    })
    .await?;
    let script = format!(
        "/usr/bin/touch {} {fd}<{}",
        marker.display(),
        zero.display()
    );
    let result = run(&mut shell, &script).await?;

    assert_eq!(u8::from(result.exit_code), 126);
    assert!(!marker.exists(), "the program ran over its limit");

    Ok(())
}
