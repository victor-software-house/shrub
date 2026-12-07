//! The OSC 633 markers that bracket each command.

use anyhow::Context;
use expectrl::Expect;

use super::start_shell_session_with;

/// Terminal shell integration brackets each command with a matched pair of OSC
/// 633 markers: `E`/`C` before it runs, `D` after. A `preexec` hook that exits
/// the shell means the command never runs, so neither marker may be emitted --
/// a lone `D` desynchronizes a terminal's command tracking.
#[test]
fn osc_command_markers_stay_paired_when_preexec_exits() -> anyhow::Result<()> {
    const COMMAND_STARTED: &str = "\x1b]633;C";
    const COMMAND_FINISHED: &str = "\x1b]633;D";

    let mut session = start_shell_session_with(|cmd| {
        cmd.args([
            "--norc",
            "--enable-zsh-hooks",
            "--enable-terminal-integration",
        ]);
        // OSC 633 is emitted only for terminals known to understand it.
        cmd.env("TERM_PROGRAM", "vscode");
    })?;
    session.expect_prompt()?;

    // A command that does run gets the full pair. (`preexec` isn't defined yet
    // when this line is dispatched, so the hook doesn't fire for it.)
    session.send_line("preexec() { case $1 in stop) exit 5;; esac; }")?;
    session
        .expect(COMMAND_STARTED)
        .context("no command-started marker for a command that ran")?;
    session
        .expect(COMMAND_FINISHED)
        .context("no command-finished marker for a command that ran")?;
    session.expect_prompt()?;

    // The hook exits before this line runs, so it gets neither marker.
    session.send_line("stop")?;
    // `Eof` matches the whole remaining buffer, so the bytes seen since the
    // last prompt are the match itself; `before()` would be empty.
    let captures = session
        .expect(expectrl::Eof)
        .context("shell did not exit")?;
    let tail = String::from_utf8_lossy(captures.as_bytes()).into_owned();

    assert_eq!(
        (
            tail.matches(COMMAND_STARTED).count(),
            tail.matches(COMMAND_FINISHED).count()
        ),
        (0, 0),
        "a command that never ran emitted markers: {tail:?}"
    );

    Ok(())
}
