//! The open-file and process limits each child gets.

use std::fs;

use anyhow::Result;
use ctl_fixture::suite;
use nix::sys::resource;
use nix::sys::resource::{RLIM_INFINITY, Resource, rlim_t};
#[cfg(target_os = "linux")]
use nix::unistd;
use shrub_core::options::SpawnOptions;

use super::{new_shell, run};

/// An open-file limit low enough to sit below any test process's own, and
/// high enough for `/bin/sh` to start.
const OPEN_FILE_LIMIT: u64 = 100;

/// macOS's `OPEN_MAX`, from `<sys/syslimits.h>`.
#[cfg(target_os = "macos")]
const MACOS_OPEN_MAX: u64 = 10240;

/// A resource limit as a `u64`: `rlim_t` is `i64` on FreeBSD.
#[expect(clippy::useless_conversion, reason = "rlim_t is not u64 on every Unix")]
fn limit_u64(limit: rlim_t) -> Result<u64> {
    Ok(u64::try_from(limit)?)
}

/// Runs `/bin/sh -c 'ulimit -n'` in a shell with `open_file_limit` set to
/// `limit`, and returns what it prints.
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
