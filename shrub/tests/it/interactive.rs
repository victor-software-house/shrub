//! Interactive integration tests for shrub shell

// Only compile this for platforms supported by expectrl's pty backend.
#![cfg(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "freebsd"
))]
#![expect(clippy::panic_in_result_fn, reason = "assertions in fallible tests")]

use std::io::Stdout;
use std::process::Command;
use std::time::{Duration, Instant};
use std::{io, thread};

use expectrl::process::unix::{PtyStream, UnixProcess};
use expectrl::repl::ReplSession;
use expectrl::stream::log::LogStream;
use expectrl::{Expect, Session, session};

mod command_markers;
mod jobs;
mod key_bindings;
mod pipelines;
mod startup;

//
// Helpers
//

type ShellSession = ReplSession<Session<UnixProcess, LogStream<PtyStream, Stdout>>>;
// N.B. Comment out the above line and uncomment out the following line to
// disable logging of the session. type ShellSession =
// ReplSession<Session<UnixProcess, PtyStream>>;

trait SessionExt {
    fn suspend(&mut self) -> anyhow::Result<()>;
    fn interrupt(&mut self) -> anyhow::Result<()>;
    fn exec_output<S: AsRef<str>>(&mut self, cmd: S) -> anyhow::Result<String>;
}

impl SessionExt for ShellSession {
    fn suspend(&mut self) -> anyhow::Result<()> {
        // Send Ctrl+Z to suspend.
        self.send(expectrl::ControlCode::Substitute)?;
        Ok(())
    }

    fn interrupt(&mut self) -> anyhow::Result<()> {
        // Send Ctrl+C to interrupt.
        self.send(expectrl::ControlCode::EndOfText)?;
        Ok(())
    }

    fn exec_output<S: AsRef<str>>(&mut self, cmd: S) -> anyhow::Result<String> {
        let output = self.execute(cmd)?;
        let output_str = String::from_utf8(output)?;
        Ok(output_str)
    }
}

/// Asserts that no process at the session's terminal has a command line
/// matching `pattern`.
fn assert_no_process_left(session: &mut ShellSession, pattern: &str) -> anyhow::Result<()> {
    // (macOS's `pgrep` has no `-s` to search the session, but has `-t`, which
    // also finds processes that aren't the shell's children. It exits with
    // 1 when it finds nothing, and with 2 or more when it fails.)
    let output = session.exec_output(format!(
        r#"t=$(tty); pgrep -f -t "${{t#/dev/}}" '{pattern}'; echo "pgrep: $?""#
    ))?;
    assert_eq!(output.trim(), "pgrep: 1", "every process should be gone");
    Ok(())
}

/// A process's state, as `ps` reports it.
#[derive(Clone, Copy, Debug)]
enum ProcessState {
    /// Waiting, as for input (`S`).
    Sleeping,
    /// Stopped by a signal (`T`).
    Stopped,
}

/// Waits for the shell's descendants named `name` to be in the given state.
fn wait_for_state(shell_pid: u32, name: &str, state: ProcessState) -> anyhow::Result<()> {
    let state_code = match state {
        ProcessState::Sleeping => 'S',
        ProcessState::Stopped => 'T',
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let ps = Command::new("ps")
            .args(["-A", "-o", "pid=,ppid=,stat=,comm="])
            .output()?;
        let ps = String::from_utf8(ps.stdout)?;
        let processes: Vec<(u32, u32, &str, &str)> = ps
            .lines()
            .filter_map(|line| {
                let mut fields = line.split_whitespace();
                Some((
                    fields.next()?.parse().ok()?,
                    fields.next()?.parse().ok()?,
                    fields.next()?,
                    fields.next()?,
                ))
            })
            .collect();

        let mut descendants = vec![shell_pid];
        let mut i = 0;
        while let Some(&parent) = descendants.get(i) {
            descendants.extend(processes.iter().filter(|p| p.1 == parent).map(|p| p.0));
            i += 1;
        }

        let named: Vec<_> = processes
            .iter()
            .filter(|p| descendants.contains(&p.0) && p.3.rsplit('/').next() == Some(name))
            .collect();
        if !named.is_empty() && named.iter().all(|p| p.2.starts_with(state_code)) {
            return Ok(());
        }

        anyhow::ensure!(
            Instant::now() < deadline,
            "{name} isn't {state:?}: {named:?}"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

/// Returns whether the session's terminal reads lines, echoes input, and
/// generates signals.
fn terminal_modes(session: &mut ShellSession) -> anyhow::Result<Vec<String>> {
    let output = session.exec_output("stty -a")?;
    Ok(output
        .split(|c: char| c.is_whitespace() || c == ';')
        .filter(|mode| matches!(mode.trim_start_matches('-'), "icanon" | "echo" | "isig"))
        .map(str::to_owned)
        .collect())
}

fn start_shell_session() -> anyhow::Result<ShellSession> {
    start_shell_session_with(|cmd| _ = cmd.arg("--norc"))
}

/// Starts a shell session at a pty. `configure` is the only place arguments and
/// environment come from beyond the fixed set below, so a session says for
/// itself what it wants -- notably `--norc`, or the `--rcfile` that a session
/// wanting an rc file passes instead.
fn start_shell_session_with(configure: impl FnOnce(&mut Command)) -> anyhow::Result<ShellSession> {
    const DEFAULT_PROMPT: &str = "shrub> ";
    let shell_path = assert_cmd::cargo::cargo_bin!("shrub");

    let mut cmd = Command::new(shell_path);
    cmd.args([
        "--noprofile",
        "--no-config",
        "--disable-bracketed-paste",
        "--disable-color",
        "--input-backend=basic",
    ]);
    cmd.env("PS1", DEFAULT_PROMPT);
    cmd.env("TERM", "linux");
    configure(&mut cmd);

    let session = Session::spawn(cmd)?;

    // N.B. Comment out this line to disable logging of the session (along with
    // a similar line above).
    let session = session::log(session, io::stdout())?;

    let mut session = ReplSession::new(session, DEFAULT_PROMPT);
    session.set_echo(true);

    Ok(session)
}
