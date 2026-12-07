//! Containerized end-to-end tests that run real applications' own
//! shell-integration suites against the shell under test.
//!
//! Each adapter lives in `e2e/<app>/`: a Dockerfile whose entrypoint runs the
//! suite and writes `log.txt` plus `JUnit` XML under `/results`. This module
//! builds and runs those images, then decides each adapter's result from the
//! `JUnit` it left behind, weighed against the adapter's `xfail-list.txt`. See
//! `e2e/README.md` for the full contract.
//!
//! # Why this module is unsafe
//!
//! 1. Safe code cannot do it. The container runs as the caller's effective user
//!    and group, so the results it writes stay the caller's. The standard
//!    library has no call that returns them, and `xtask` does not depend on
//!    nix, whose `geteuid` and `getegid` are safe.
//! 2. Speed is not the reason.
//! 3. The unsafe operations are the `geteuid` and `getegid` calls in
//!    `run_e2e_adapter`.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::io::{IsTerminal, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command as ProcessCommand, Stdio};
use std::time::{Duration, Instant};
use std::{env, fs, io, process, thread};

use anyhow::{Context, Result};
use clap::Args;
use clap::builder::styling::AnsiColor;

use self::coloring::{Coloring, e2e_style};
use self::junit::{read_junit_summary, read_select_args, read_test_list};
use self::markdown::render_markdown;
use self::report::{AdapterReport, REPORT_ONLY, format_duration, report_e2e_results};
use self::selection::TestSelection;
use crate::common::{Verbosity, find_workspace_root};
use crate::test::BinaryArgs;

/// Arguments for containerized end-to-end tests.
#[derive(Args, Clone)]
pub(crate) struct E2eArgs {
    /// Applications to test. Runs all adapters except the opt-in ones (blesh,
    /// bash-tests, bash-completion) when omitted.
    #[clap(value_name = "APP")]
    apps: Vec<String>,

    /// Add an opt-in adapter to the default selection. May be repeated.
    #[clap(long = "with", value_name = "APP", conflicts_with = "apps")]
    with: Vec<String>,

    /// Test the applications against Bash instead of shrub.
    #[clap(long, conflicts_with = "shell")]
    baseline: bool,

    /// Test the applications against another shell binary.
    #[clap(long, value_name = "PATH", conflicts_with = "baseline")]
    shell: Option<PathBuf>,

    /// Seconds an adapter's container may run before it is killed. Bounds a
    /// hung shell: only ble.sh bounds itself, and its suite alone takes
    /// about nine minutes.
    #[clap(long, value_name = "SECS", default_value_t = 1800)]
    timeout: u64,

    /// Root directory for retained run directories containing per-application
    /// results.
    #[clap(long, value_name = "DIR", default_value = "target/e2e")]
    results_dir: PathBuf,

    /// Write a Markdown dashboard of the run (one row per adapter) to this
    /// file, for CI to post.
    #[clap(long, value_name = "PATH")]
    summary_output: Option<PathBuf>,

    /// Arguments passed to a single selected adapter, after `--`.
    #[clap(last = true, value_name = "ARG")]
    adapter_args: Vec<OsString>,
}

pub(crate) fn run(binary_args: &BinaryArgs, args: &E2eArgs, verbosity: Verbosity) -> Result<()> {
    let workspace = find_workspace_root()?;
    let e2e_dir = workspace.join("e2e");
    let apps = select_e2e_apps(&e2e_dir, args)?;
    let shell = resolve_shell(binary_args, args)?;
    // Read up front: an unreadable list should fail before any container time
    // is spent, not halfway through a run whose earlier reports would then
    // be lost. `--baseline`/`--shell` runs carry no expectations, since
    // those describe shrub.
    let expectations: Vec<BTreeSet<String>> = if args.baseline || args.shell.is_some() {
        vec![BTreeSet::new(); apps.len()]
    } else {
        apps.iter()
            .map(|app| read_test_list(&e2e_dir.join(app).join("xfail-list.txt")))
            .collect::<Result<_>>()?
    };

    let results_root = if args.results_dir.is_absolute() {
        args.results_dir.clone()
    } else {
        workspace.join(&args.results_dir)
    };
    let docker = env::var_os("DOCKER").unwrap_or_else(|| "docker".into());
    let results_root = create_e2e_results_root(&results_root)?;

    let shell_name = shell.as_deref().map_or_else(
        || "bash".to_owned(),
        |path| {
            path.file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned()
        },
    );
    eprintln!(
        "    Starting {} e2e adapter(s) against {shell_name}",
        apps.len()
    );
    eprintln!(
        "     Results {}/<app>/ (log.txt, junit/*.xml)",
        results_root.display()
    );

    let overall = Instant::now();
    let terminal = io::stderr().is_terminal();
    let color = Coloring::for_stderr();
    // On a terminal, name the adapter while it runs: blesh alone takes about
    // nine minutes, and a silent wait that long reads as a hang. Piped
    // output skips the marker so logs stay clean, as does `--verbose`,
    // whose streamed output would scroll over it anyway.
    let progress = terminal && verbosity == Verbosity::Quiet;
    let run = E2eRun {
        docker: &docker,
        e2e_dir: &e2e_dir,
        results_root: &results_root,
        shell: shell.as_deref(),
        adapter_args: &args.adapter_args,
        timeout: Duration::from_secs(args.timeout),
        verbosity,
    };
    let selection = TestSelection::of(&args.adapter_args);
    let mut reports = Vec::new();
    for (app, expected) in apps.iter().zip(&expectations) {
        if progress {
            let style = e2e_style(color, AnsiColor::Cyan);
            eprint!("        {style}run {style:#} [        ] {app}\r");
            let _ = io::stderr().flush();
        }
        let started = Instant::now();
        let outcome = run_e2e_adapter(&run, app);
        let elapsed = started.elapsed();
        let results = results_root.join(app);
        let mut report = AdapterReport::new(
            app.clone(),
            // Shown to the user, so prefer the short workspace-relative form.
            results
                .strip_prefix(&workspace)
                .unwrap_or(&results)
                .to_path_buf(),
            elapsed,
            outcome,
            read_junit_summary(&results, expected, selection),
        );
        report.select_args = read_select_args(&e2e_dir.join(app))?;
        if e2e_dir.join(app).join(REPORT_ONLY).is_file() {
            report.make_report_only();
        }
        eprintln!("{}", report.line(color));
        reports.push(report);
    }

    // Written before the summary, which fails the process when an adapter did:
    // the dashboard is most needed then.
    if let Some(path) = &args.summary_output {
        fs::write(path, render_markdown(&reports, overall.elapsed()))
            .with_context(|| format!("failed to write summary: {}", path.display()))?;
    }
    report_e2e_results(&reports, overall.elapsed(), color)
}

/// The adapters to run, rejecting a selection this runner cannot honor.
fn select_e2e_apps(e2e_dir: &Path, args: &E2eArgs) -> Result<Vec<String>> {
    let available = discover_e2e_apps(e2e_dir)?;
    for app in args.apps.iter().chain(&args.with) {
        if !available.contains(app) {
            anyhow::bail!(
                "unknown e2e adapter '{app}'; available adapters: {}",
                available.join(", ")
            );
        }
    }
    let apps = if args.apps.is_empty() {
        let mut apps = discover_default_e2e_apps(e2e_dir)?;
        apps.extend(args.with.iter().cloned());
        apps.sort();
        apps.dedup();
        apps
    } else {
        args.apps.clone()
    };

    if !args.adapter_args.is_empty() && apps.len() != 1 {
        anyhow::bail!("adapter arguments require exactly one selected application");
    }
    Ok(apps)
}

/// The shell binary to bind-mount into each container, or `None` for the
/// container's own bash.
fn resolve_shell(binary_args: &BinaryArgs, args: &E2eArgs) -> Result<Option<PathBuf>> {
    if (args.baseline || args.shell.is_some()) && binary_args.shrub_path.is_some() {
        anyhow::bail!("--shrub-path cannot be combined with --baseline or --shell");
    }
    if args.baseline {
        return Ok(None);
    }
    let Some(path) = &args.shell else {
        return Ok(Some(binary_args.find_shrub_binary()?));
    };
    // Resolved, since a symlink or a relative path would not survive the bind
    // mount.
    let path = path
        .canonicalize()
        .with_context(|| format!("shell not found at: {}", path.display()))?;
    anyhow::ensure!(path.is_file(), "shell is not a file: {}", path.display());
    Ok(Some(path))
}

/// Retain a fresh directory for each invocation; never clear caller-provided
/// directories.
fn create_e2e_results_root(root: &Path) -> Result<PathBuf> {
    fs::create_dir_all(root)
        .with_context(|| format!("failed to create results root: {}", root.display()))?;
    Ok(tempfile::Builder::new()
        .prefix("run-")
        .tempdir_in(root)
        .context("failed to create e2e run directory")?
        .keep())
}

/// Adapters that run only when named: ble.sh spends minutes on compatibility
/// failures and timeouts, and bash-tests stays opt-in until it has shown itself
/// reliable. bash-completion's ~2000 tests take several minutes; CI adds it
/// with `--with`.
const OPT_IN_ADAPTERS: &[&str] = &["blesh", "bash-tests", "bash-completion"];

/// Every adapter under `e2e_dir`, the opt-in ones included, sorted.
fn discover_e2e_apps(e2e_dir: &Path) -> Result<Vec<String>> {
    let mut apps = Vec::new();
    for entry in fs::read_dir(e2e_dir).context("failed to read e2e adapter directory")? {
        let entry = entry?;
        if entry.path().join("Dockerfile").is_file() {
            #[expect(
                clippy::map_err_ignore,
                reason = "`OsString` is not an `Error`, so it cannot be a source"
            )]
            apps.push(
                entry
                    .file_name()
                    .into_string()
                    .map_err(|_| anyhow::anyhow!("e2e adapter name is not valid UTF-8"))?,
            );
        }
    }
    apps.sort();
    anyhow::ensure!(!apps.is_empty(), "no e2e adapters found");
    Ok(apps)
}

/// The adapters a run without names selects: every one but the opt-in ones.
fn discover_default_e2e_apps(e2e_dir: &Path) -> Result<Vec<String>> {
    let mut apps = discover_e2e_apps(e2e_dir)?;
    apps.retain(|app| !OPT_IN_ADAPTERS.contains(&app.as_str()));
    anyhow::ensure!(!apps.is_empty(), "no e2e adapters found");
    Ok(apps)
}

/// Everything an adapter run needs that does not vary between adapters.
struct E2eRun<'a> {
    docker: &'a OsStr,
    e2e_dir: &'a Path,
    results_root: &'a Path,
    shell: Option<&'a Path>,
    adapter_args: &'a [OsString],
    timeout: Duration,
    verbosity: Verbosity,
}

fn run_e2e_adapter(run: &E2eRun<'_>, app: &str) -> Result<Option<String>> {
    let E2eRun {
        docker,
        e2e_dir,
        results_root,
        shell,
        adapter_args,
        timeout,
        verbosity,
    } = *run;
    let image = format!("shrub-e2e-{app}");
    let dockerfile = e2e_dir.join(app).join("Dockerfile");
    let results = results_root.join(app);
    fs::create_dir(&results)
        .with_context(|| format!("failed to create results directory: {}", results.display()))?;
    let results = results
        .canonicalize()
        .with_context(|| format!("failed to resolve results directory: {}", results.display()))?;

    let mut build = ProcessCommand::new(docker);
    build.arg("build");
    // A cold build takes minutes; `-q` keeps that noise out of the report, and
    // `--verbose` opts back into the progress output.
    if verbosity == Verbosity::Quiet {
        build.arg("-q");
    }
    build
        .arg("-t")
        .arg(&image)
        .arg("-f")
        .arg(&dockerfile)
        .arg(e2e_dir);
    let build = run_process(&mut build, timeout, verbosity).context("container build failed")?;
    anyhow::ensure!(
        !build.timed_out,
        "container build timed out after {}",
        format_duration(timeout)
    );
    anyhow::ensure!(build.ok, "container build failed{}", tail(&build.output));

    let mut results_mount = results.as_os_str().to_owned();
    results_mount.push(":/results");
    #[expect(unsafe_code, reason = "neither std nor libc has a safe geteuid")]
    // SAFETY: POSIX `geteuid` takes no arguments, cannot fail and touches no memory.
    let uid = unsafe { libc::geteuid() };
    #[expect(unsafe_code, reason = "neither std nor libc has a safe getegid")]
    // SAFETY: POSIX `getegid` takes no arguments, cannot fail and touches no memory.
    let gid = unsafe { libc::getegid() };
    let container = format!("{image}-{}", process::id());
    let mut test = ProcessCommand::new(docker);
    test.args(["run", "--rm", "--name", &container, "--user"])
        .arg(format!("{uid}:{gid}"))
        .args(["-e", "HOME=/tmp", "-v"])
        .arg(results_mount);
    if let Some(path) = shell {
        let filename = path
            .file_name()
            .and_then(|name| name.to_str())
            .context("shell filename is not valid UTF-8")?;
        let target = format!("/shell/{filename}");
        let mut shell_mount = path.as_os_str().to_owned();
        shell_mount.push(format!(":{target}:ro"));
        test.arg("-v")
            .arg(shell_mount)
            .arg("-e")
            .arg(format!("SHELL_UNDER_TEST={target}"));
    }
    test.arg(&image).args(adapter_args);
    let test = run_process(&mut test, timeout, verbosity).context("container test failed")?;
    if test.timed_out {
        // The client is already gone; stop the container it left behind.
        let _ = ProcessCommand::new(docker)
            .args(["kill", &container])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        anyhow::bail!("container timed out after {}", format_duration(timeout));
    }
    // A suite whose only failures are expected still exits non-zero, so this is
    // reported rather than fatal: the caller weighs it against the JUnit,
    // and shows the tail only when no test failure explains it.
    Ok(if test.ok {
        None
    } else {
        Some(format!("container exited non-zero{}", tail(&test.output)))
    })
}

/// The tail of captured output, indented, for the errors that leave no `JUnit`
/// to report from.
fn tail(output: &str) -> String {
    let mut lines: Vec<&str> = output.lines().collect();
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    let shown = lines.len().saturating_sub(12);
    let mut text = String::new();
    for line in &lines[shown..] {
        // ast-grep-ignore: no-escaped-newline -- a separator before each line
        text.push_str("\n            ");
        text.push_str(line);
    }
    text
}

/// Outcome of a docker invocation, with its output when it was captured rather
/// than streamed.
struct ProcessRun {
    ok: bool,
    timed_out: bool,
    output: String,
}

/// Streams the command's output under `--verbose`, and captures it otherwise,
/// giving up on it after `timeout`.
///
/// Quiet is the default because every adapter already tees its full output to
/// `<results>/log.txt`; streaming it as well buries the run report in thousands
/// of lines.
///
/// Output is captured to a temporary file rather than to a pipe: a pipe would
/// have to be drained while waiting, and there is nothing to read it with while
/// this thread watches the clock.
fn run_process(
    command: &mut ProcessCommand,
    timeout: Duration,
    verbosity: Verbosity,
) -> Result<ProcessRun> {
    let program = command.get_program().to_string_lossy().into_owned();
    let start = move || format!("failed to start {program}");
    let captured = if verbosity == Verbosity::Verbose {
        eprintln!("Running: {command:?}");
        None
    } else {
        let file = tempfile::tempfile().context("failed to open capture file")?;
        command
            .stdout(file.try_clone().context("failed to open capture file")?)
            .stderr(file.try_clone().context("failed to open capture file")?);
        Some(file)
    };

    let mut child = command.spawn().with_context(start)?;
    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Some(status) = child.try_wait().context("failed to wait for child")? {
            break Some(status);
        }
        if Instant::now() >= deadline {
            // The child here is the docker client; stopping what it started is
            // the caller's job.
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        thread::sleep(Duration::from_millis(200));
    };

    let output = match captured {
        None => String::new(),
        Some(mut file) => {
            use std::io::{Read as _, Seek as _};
            file.rewind().context("failed to read captured output")?;
            // Lossy: a suite's output is whatever bytes its tests happened to
            // print.
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)
                .context("failed to read captured output")?;
            String::from_utf8_lossy(&bytes).into_owned()
        }
    };
    Ok(ProcessRun {
        ok: status.is_some_and(|status| status.success()),
        timed_out: status.is_none(),
        output,
    })
}

mod coloring;
mod junit;
mod markdown;
mod report;
mod selection;
#[cfg(test)]
mod tests;
