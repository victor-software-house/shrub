//! Execution logic for running shell commands.
//!
//! # Why this module is unsafe
//!
//! 1. Safe code cannot do it. The shell under test runs in a new session, so
//!    that it cannot open `/dev/tty` or get the terminal's signals, and the
//!    child must call `setsid` before `exec`. `CommandExt::setsid` is unstable,
//!    and `CommandExt::process_group` makes a process group, not a session, so
//!    the call goes through the unsafe `CommandExt::pre_exec`.
//! 2. Speed is not the reason.
//! 3. The unsafe operation is that `pre_exec` registration, in
//!    `run_command_with_stdin`.

#[cfg(pty)]
use std::io::Cursor;
#[cfg(pty)]
use std::os::unix::process::ExitStatusExt;
#[cfg(unix)]
use std::os::unix::{fs::PermissionsExt, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::time::{Duration, Instant};
use std::{env, fs};

use anyhow::{Context, Result};
use assert_fs::fixture::{FileWriteStr, PathChild};
use descape::UnescapeExt;
#[cfg(pty)]
use expectrl::process::unix::{Signal, WaitStatus};
#[cfg(pty)]
use expectrl::session;
#[cfg(unix)]
use nix::unistd;

use crate::config::{ShellConfig, WhichShell};
use crate::testcase::{ShellInvocation, TestCase, TestCaseSet, TestFile};

/// Default timeout for test commands in seconds.
pub(crate) const DEFAULT_TIMEOUT_IN_SECONDS: u64 = 15;

/// Result of running a shell command.
#[derive(Debug)]
pub struct RunResult {
    /// Exit status of the command.
    pub exit_status: ExitStatus,
    /// Standard output.
    pub stdout: String,
    /// Standard error.
    pub stderr: String,
    /// Duration of the command.
    pub duration: Duration,
}

impl TestCase {
    /// Runs this test case with the given shell configuration.
    ///
    /// # Errors
    ///
    /// Returns an error when the shell cannot be spawned, when driving it
    /// through a pseudo-terminal fails or its output is not valid UTF-8, or
    /// when an expectation the test case waits for is never met.
    pub fn run_shell(
        &self,
        shell_config: &ShellConfig,
        working_dir: &assert_fs::TempDir,
    ) -> Result<RunResult> {
        let test_cmd = self.create_command_for_shell(shell_config, working_dir);

        let result = if self.pty {
            self.run_command_with_pty(test_cmd)?
        } else {
            self.run_command_with_stdin(test_cmd)?
        };

        Ok(result)
    }

    /// Creates the test files in the given temporary directory.
    ///
    /// # Errors
    ///
    /// Returns an error when a test file sets both `contents` and
    /// `source_path`, when its `source_path` is absolute or cannot be read, or
    /// when writing the file or setting its permissions fails.
    pub fn create_test_files_in(
        &self,
        temp_dir: &assert_fs::TempDir,
        test_case_set: &TestCaseSet,
    ) -> Result<()> {
        for test_file in test_case_set
            .common_test_files
            .iter()
            .chain(self.test_files.iter())
        {
            Self::create_test_file(temp_dir, test_file, &test_case_set.source_dir)?;
        }

        Ok(())
    }

    fn create_test_file(
        temp_dir: &assert_fs::TempDir,
        test_file: &TestFile,
        source_dir: &Path,
    ) -> Result<()> {
        let test_file_path = temp_dir.child(test_file.path.as_path());

        if let Some(source_path) = &test_file.source_path {
            if !test_file.contents.is_empty() {
                return Err(anyhow::anyhow!(
                    "test file {} has both contents and source_path",
                    test_file_path.to_string_lossy()
                ));
            }

            if source_path.is_absolute() {
                return Err(anyhow::anyhow!(
                    "source_path {} is not a relative path",
                    source_path.to_string_lossy()
                ));
            }

            let abs_source_path = source_dir.join(source_path);

            let source_contents = fs::read_to_string(&abs_source_path)
                .with_context(|| format!("reading {}", abs_source_path.to_string_lossy()))?;

            test_file_path.write_str(source_contents.as_str())?;
        } else {
            test_file_path.write_str(test_file.contents.as_str())?;
        }

        #[cfg(unix)]
        if test_file.executable {
            // chmod u+x
            let mut perms = test_file_path.metadata()?.permissions();
            perms.set_mode(perms.mode() | 0o100);
            fs::set_permissions(test_file_path, perms)?;
        }

        Ok(())
    }

    /// Constructs a `Command` to invoke the given shell binary, optionally
    /// prepending a launcher (e.g., `["wasmtime", "run", "--"]`). When a
    /// launcher is provided, the first element becomes the program to execute
    /// and the rest are passed as leading arguments before the shell binary
    /// path.
    fn new_shell_command(shell_path: &Path, launcher: Option<&[String]>) -> Command {
        if let Some([program, leading_args @ ..]) = launcher {
            let mut cmd = Command::new(program);
            cmd.args(leading_args);
            cmd.arg(shell_path);
            cmd
        } else {
            Command::new(shell_path)
        }
    }

    fn create_command_for_shell(
        &self,
        shell_config: &ShellConfig,
        working_dir: &assert_fs::TempDir,
    ) -> Command {
        let (mut test_cmd, coverage_target_dir) = match self.invocation {
            ShellInvocation::ExecShellBinary => match &shell_config.which {
                WhichShell::ShellUnderTest(name) => {
                    let cli_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
                    #[expect(
                        clippy::unwrap_used,
                        reason = "the crate's manifest directory sits inside the workspace"
                    )]
                    let default_target_dir = || cli_dir.parent().unwrap().join("target");
                    let target_dir = env::var("CARGO_TARGET_DIR")
                        .ok()
                        .map_or_else(default_target_dir, PathBuf::from);
                    (
                        Self::new_shell_command(name, shell_config.launcher.as_deref()),
                        Some(target_dir),
                    )
                }
                // Launcher only applies to the shell under test; the oracle is
                // invoked directly.
                WhichShell::NamedShell(name) => (Self::new_shell_command(name, None), None),
            },
        };

        if matches!(shell_config.which, WhichShell::ShellUnderTest(_)) {
            for arg in &self.additional_test_args {
                test_cmd.arg(arg);
            }
        }

        for arg in &shell_config.default_args {
            if !self.removed_default_args.contains(arg) {
                test_cmd.arg(arg);
            }
        }

        // Clear all environment vars for consistency.
        test_cmd.args(&self.args).env_clear();

        // Set locale to C for consistent behavior across systems.
        test_cmd.env("LC_ALL", "C");
        // Hard-code a well known prompt for PS1.
        test_cmd.env("PS1", "test$ ");
        // Try to get decent backtraces when problems get hit.
        test_cmd.env("RUST_BACKTRACE", "1");
        // Compute a PATH that contains what we need.
        test_cmd.env("PATH", shell_config.compute_test_path_var());

        // Set up any env vars needed for collecting coverage data.
        if let Some(coverage_target_dir) = &coverage_target_dir {
            test_cmd.env("CARGO_LLVM_COV_TARGET_DIR", coverage_target_dir);
            test_cmd.env(
                "LLVM_PROFILE_FILE",
                coverage_target_dir.join("shrub-%p-%40m.profraw"),
            );
        }

        for (k, v) in &self.env {
            test_cmd.env(k, v);
        }

        if let Some(home_dir) = &self.home_dir {
            let abs_home_dir = if home_dir.is_relative() {
                working_dir.join(home_dir)
            } else {
                home_dir.to_owned()
            };

            test_cmd.env("HOME", abs_home_dir.to_string_lossy().to_string());
        }

        test_cmd.current_dir(working_dir.to_string_lossy().to_string());

        test_cmd
    }

    // Must keep the same signature as the `cfg(pty)` arm below, which does use
    // `self`.
    #[cfg(not(pty))]
    #[expect(clippy::unused_self, reason = "signature must match the cfg(pty) arm")]
    fn run_command_with_pty(&self, _cmd: Command) -> Result<RunResult> {
        Err(anyhow::anyhow!("pty test not supported on this platform"))
    }

    #[cfg(pty)]
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "WaitStatus's variants differ by target"
    )]
    fn run_command_with_pty(&self, cmd: Command) -> Result<RunResult> {
        use expectrl::Expect;
        use expectrl::process::Termios as _;

        let mut log = Vec::new();
        let writer = Cursor::new(&mut log);

        let start_time = Instant::now();
        let mut p = session::log(expectrl::Session::spawn(cmd)?, writer)?;
        p.set_echo(true)?;
        if let Some(timeout) = self.timeout_in_seconds {
            p.set_expect_timeout(Some(Duration::from_secs(timeout)));
        }

        if let Some(stdin) = &self.stdin {
            for line in stdin.lines() {
                if let Some(expectation) = line.strip_prefix("#expect:") {
                    if let Err(inner) = p.expect(expectation) {
                        return Ok(RunResult {
                            exit_status: ExitStatus::from_raw(1),
                            stdout: read_expectrl_log(log).unwrap_or_default(),
                            stderr: std::format!("failed to expect '{expectation}': {inner}"),
                            duration: start_time.elapsed(),
                        });
                    }
                } else if let Some(control_code) = line.strip_prefix("#send:") {
                    match control_code.to_lowercase().as_str() {
                        "ctrl+d" => p.send(expectrl::ControlCode::EndOfTransmission)?,
                        "tab" => p.send(expectrl::ControlCode::HorizontalTabulation)?,
                        "enter" => p.send(expectrl::ControlCode::LineFeed)?,
                        _ => (),
                    }
                } else if line.trim() == "#expect-prompt" {
                    if let Err(inner) = p.expect("test$ ") {
                        return Ok(RunResult {
                            exit_status: ExitStatus::from_raw(1),
                            stdout: read_expectrl_log(log).unwrap_or_default(),
                            stderr: std::format!("failed to expect prompt: {inner}"),
                            duration: start_time.elapsed(),
                        });
                    }
                } else {
                    p.send(line)?;
                }
            }
        }

        if let Err(inner) = p.expect(expectrl::Eof) {
            return Ok(RunResult {
                exit_status: ExitStatus::from_raw(1),
                stdout: read_expectrl_log(log).unwrap_or_default(),
                stderr: std::format!("failed to expect EOF: {inner}"),
                duration: start_time.elapsed(),
            });
        }

        let mut wait_status = p.get_process().status()?;

        if matches!(wait_status, WaitStatus::StillAlive) {
            // Try to terminate it safely.
            p.get_process_mut().kill(Signal::SIGTERM)?;
            wait_status = p.get_process().wait()?;
        }

        let duration = start_time.elapsed();
        let output = read_expectrl_log(log)?;
        let cleaned = make_expectrl_output_readable(output);

        match wait_status {
            WaitStatus::Exited(_, code) => Ok(RunResult {
                exit_status: ExitStatus::from_raw(code),
                stdout: cleaned,
                stderr: String::new(),
                duration,
            }),
            WaitStatus::Signaled(_, _, _) => Err(anyhow::anyhow!("process was signaled")),
            _ => Err(anyhow::anyhow!(
                "unexpected status for process: {wait_status:?}"
            )),
        }
    }

    #[cfg_attr(
        not(unix),
        expect(
            unused_mut,
            reason = "only the unix `pre_exec` hook mutates the command"
        )
    )]
    fn run_command_with_stdin(&self, mut cmd: Command) -> Result<RunResult> {
        #[cfg(unix)]
        #[expect(
            unsafe_code,
            reason = "pre_exec is unsafe, and neither std nor nix starts a new session in the child safely"
        )]
        // SAFETY: `pre_exec` requires a closure that is safe to run in a
        // forked child of a process that may have other threads: no
        // allocation, no lock, no `std::env`. The closure calls only
        // `setsid`, which is async-signal-safe (signal-safety(7)), ignores
        // its result and allocates nothing.
        unsafe {
            cmd.pre_exec(|| {
                let _ = unistd::setsid();
                Ok(())
            })
        };

        let mut test_cmd = assert_cmd::Command::from_std(cmd);

        test_cmd.timeout(Duration::from_secs(
            self.timeout_in_seconds
                .unwrap_or(DEFAULT_TIMEOUT_IN_SECONDS),
        ));

        if let Some(stdin) = &self.stdin {
            test_cmd.write_stdin(stdin.as_bytes());
        }

        let start_time = Instant::now();
        let cmd_result = test_cmd.output()?;
        let duration = start_time.elapsed();

        Ok(RunResult {
            exit_status: cmd_result.status,
            stdout: String::from_utf8_lossy(cmd_result.stdout.as_slice()).to_string(),
            stderr: String::from_utf8_lossy(cmd_result.stderr.as_slice()).to_string(),
            duration,
        })
    }
}

/// Reads and processes the expectrl log output.
///
/// # Errors
///
/// Returns an error when the log is not valid UTF-8.
///
/// # Panics
///
/// Panics when a line starting with `read:` is not of the form
/// `read: "..."`, that is, lacks the opening `read: "` prefix or the closing
/// quote.
#[cfg(pty)]
#[expect(
    clippy::unwrap_used,
    reason = r#"expectrl logs each read as `read: "..."`, as documented under Panics"#
)]
pub(crate) fn read_expectrl_log(log: Vec<u8>) -> Result<String> {
    let output_str = String::from_utf8(log)?;
    let output: String = output_str
        .lines()
        .filter(|line| line.starts_with("read:"))
        .map(|line| {
            line.strip_prefix(r#"read: ""#)
                .unwrap()
                .strip_suffix('"')
                .unwrap()
        })
        .collect();

    Ok(output)
}

/// Makes expectrl output human-readable by unescaping and stripping ANSI codes.
///
/// # Panics
///
/// Panics when `output` contains an invalid escape sequence, which expectrl's
/// logging does not produce.
pub(crate) fn make_expectrl_output_readable<S: AsRef<str>>(output: S) -> String {
    // Unescape the escaping done by expectrl's logging mechanism.
    #[expect(
        clippy::unwrap_used,
        reason = "expectrl's logging writes only valid escape sequences"
    )]
    let unescaped = output.as_ref().to_unescaped().unwrap().to_string();

    // Remove VT escape sequences.
    strip_ansi_escapes::strip_str(unescaped)
}
