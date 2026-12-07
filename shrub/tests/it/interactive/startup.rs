//! How the shell starts: as a login shell, with `-s`, and with an rc file.

use std::os::unix::process::CommandExt as _;

use ctl_fixture::fixture;
use expectrl::Expect;

use super::{SessionExt as _, start_shell_session_with};

#[test]
fn login_shell_via_argv0_shows_prompt() -> anyhow::Result<()> {
    let mut session = start_shell_session_with(|cmd| {
        cmd.arg("--norc").arg0("-shrub");
    })?;

    session.expect_prompt()?;
    let login_shell_output = session.exec_output("shopt -q login_shell && echo login")?;
    assert!(login_shell_output.contains("login"));

    session.exit()?;

    Ok(())
}

#[test]
fn dash_s_with_positional_args_is_interactive() -> anyhow::Result<()> {
    // With `-s`, trailing words are positional parameters and commands still
    // come from stdin -- so at a terminal the shell is interactive, and
    // `PROMPT_COMMAND` and the zsh-style hooks (which are gated on that)
    // run.
    let mut session = start_shell_session_with(|cmd| {
        cmd.args(["--norc", "-s", "myarg"]);
    })?;

    session.expect_prompt()?;

    // N.B. The markers are computed, so the echoed command line can't satisfy
    // the assertion.
    let output = session.exec_output(r#"echo "FLAGS[${-//[!i]/}] ARG[$1]""#)?;
    assert_eq!(
        output.trim(),
        "FLAGS[i] ARG[myarg]",
        "expected an interactive shell with $1 set"
    );

    session.exec_output("PROMPT_COMMAND='echo PC-RAN'")?;
    let output = session.exec_output("echo done")?;
    assert_eq!(
        output.trim().lines().collect::<Vec<_>>(),
        ["done", "PC-RAN"],
        "PROMPT_COMMAND didn't run"
    );

    session.exit()?;

    Ok(())
}

#[test]
fn zsh_style_hook_state_is_visible_to_rc_files() -> anyhow::Result<()> {
    // The generic YAML harness always passes --norc, so this ordering check
    // must use a PTY session that can load a dedicated rc file.
    let rc_file = fixture!("rc/zsh_style_hook_state.bash");

    let mut session = start_shell_session_with(|cmd| {
        cmd.arg("--enable-zsh-hooks")
            .arg("--rcfile")
            .arg(rc_file.path());
    })?;

    session.expect("RC-GUARD[defined] RC-ARRAYS[precmd|preexec]")?;
    session.expect("RC-PRECMD")?;
    session.expect_prompt()?;

    let output = session.exec_output("echo trigger")?;
    assert!(output.contains("RC-PRECMD"));

    session.exit()?;

    Ok(())
}
