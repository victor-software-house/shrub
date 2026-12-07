//! Suspending, resuming and ending pipelines and the programs they run.

use anyhow::Context;
use expectrl::Expect;
use indoc::indoc;

use super::{
    ProcessState, SessionExt as _, assert_no_process_left, start_shell_session, terminal_modes,
    wait_for_state,
};

#[test_with::executable(sh, sleep)]
#[test]
fn resume_suspended_pipeline_in_foreground() -> anyhow::Result<()> {
    let mut session = start_shell_session()?;
    session.expect_prompt()?;

    // `fg` must continue every process of the pipeline, and give the terminal
    // to their group, or Ctrl+C can't end the pipeline. Each stage runs
    // through `sh -c`, so that it is a program even when shrub has a builtin
    // of that name.
    session.send_line("sh -c 'exec sleep 30' | sh -c 'echo ready-$((1 + 1)); exec sleep 31'")?;
    session.expect("ready-2")?;
    session.suspend()?;
    session
        .expect_prompt()
        .context("Prompt after suspending pipeline")?;

    // (`fg` shows the job's command once it has continued it.)
    session.send_line("fg")?;
    session.expect("exec sleep 31")?;
    session.interrupt()?;
    session
        .expect_prompt()
        .context("Prompt after interrupting the resumed pipeline")?;

    let jobs_output = session.exec_output("jobs")?;
    assert_eq!(jobs_output.trim(), "", "the pipeline should be gone");

    session.exit()?;

    Ok(())
}

#[test_with::executable(sh, sleep)]
#[test]
fn resume_suspended_pipeline_after_its_leader_exits() -> anyhow::Result<()> {
    let mut session = start_shell_session()?;
    session.expect_prompt()?;

    // The pipeline's first program leads its process group, which outlives it:
    // `fg` must give the terminal to the group, not to the first program
    // left. (The second program waits for the first to exit before it's
    // ready.)
    session.send_line("sh -c 'exit 0' | sh -c 'cat; echo ready-$((1 + 1)); exec sleep 32'")?;
    session.expect("ready-2")?;
    session.suspend()?;
    session
        .expect_prompt()
        .context("Prompt after suspending pipeline")?;

    // (`fg` shows the job's command once it has continued it.)
    session.send_line("fg")?;
    session.expect("exec sleep 32")?;
    session.interrupt()?;
    session
        .expect_prompt()
        .context("Prompt after interrupting the resumed pipeline")?;

    let jobs_output = session.exec_output("jobs")?;
    assert_eq!(jobs_output.trim(), "", "the pipeline should be gone");

    session.exit()?;

    Ok(())
}

#[test_with::executable(sh, sleep, pgrep)]
#[test]
fn kill_suspended_pipeline() -> anyhow::Result<()> {
    let mut session = start_shell_session()?;
    session.expect_prompt()?;

    session
        .send_line("sh -c 'exec sleep 1017' | sh -c 'echo ready-$((1 + 1)); exec sleep 1018'")?;
    session.expect("ready-2")?;
    session.suspend()?;
    session
        .expect_prompt()
        .context("Prompt after suspending pipeline")?;

    // Killing the job kills all of its pipeline's processes.
    session.send_line("kill -9 %1; wait")?;
    session.expect_prompt()?;
    let jobs_output = session.exec_output("jobs")?;
    assert_eq!(jobs_output.trim(), "", "the job should be gone");
    assert_no_process_left(&mut session, "^sleep 101[78]$")?;

    session.exit()?;

    Ok(())
}

#[test_with::executable(sh, sleep, pgrep)]
#[test]
fn terminate_suspended_pipeline() -> anyhow::Result<()> {
    let mut session = start_shell_session()?;
    session.expect_prompt()?;

    session
        .send_line("sh -c 'exec sleep 1027' | sh -c 'echo ready-$((1 + 1)); exec sleep 1028'")?;
    session.expect("ready-2")?;
    session.suspend()?;
    session
        .expect_prompt()
        .context("Prompt after suspending pipeline")?;

    // A stopped job sent a request to terminate is continued, so that it acts
    // on it.
    session.send_line("kill -TERM %1; wait")?;
    session.expect_prompt()?;
    let jobs_output = session.exec_output("jobs")?;
    assert_eq!(jobs_output.trim(), "", "the job should be gone");
    assert_no_process_left(&mut session, "^sleep 102[78]$")?;

    session.exit()?;

    Ok(())
}

#[test_with::executable(sh, head, sort)]
#[test]
fn resume_pipeline_stopped_in_background() -> anyhow::Result<()> {
    let mut session = start_shell_session()?;
    session.expect_prompt()?;

    // In the background, `head` reads from the terminal, which stops the
    // pipeline; `fg` must give it the terminal, and continue it, without
    // its stopping again.
    session.send_line("sh -c 'echo ready-$((1 + 1)) >&2; exec head -n 2' | sh -c 'exec sort'")?;
    session.expect("ready-2")?;
    session.suspend()?;
    session
        .expect_prompt()
        .context("Prompt after suspending pipeline")?;
    session.send_line("bg")?;
    session.expect_prompt()?;

    // (`fg` shows the job's command once it has continued it.)
    session.send_line("fg")?;
    session.expect("exec head -n 2")?;
    session.send(indoc! {"
        zebra
        apple
    "})?;
    session
        .expect(expectrl::Regex("apple\\s+zebra"))
        .context("sorted input after resuming the pipeline")?;
    session.expect_prompt()?;

    session.exit()?;

    Ok(())
}

#[test_with::executable(sh, seq, sed, less, stty, ps)]
#[test]
fn resume_pager_of_suspended_program() -> anyhow::Result<()> {
    let mut session = start_shell_session()?;
    session.expect_prompt()?;
    let shell_pid = session.exec_output("echo $$")?.trim().parse()?;
    let initial_modes = terminal_modes(&mut session)?;

    // A program that runs a pager (as `git log` does) is stopped along with it,
    // and its other processes, which `fg` must all continue, giving them
    // the terminal.
    //
    // (The pager acts on Ctrl+Z only between reads from the terminal, by
    // putting the terminal back and stopping itself, so the test waits for
    // it to be reading before suspending it, and for it to have stopped
    // before typing again.)
    session.send_line("sh -c 'seq 1 100 | sed s/^/line-/ | less'")?;
    session.expect("line-1")?;
    wait_for_state(shell_pid, "less", ProcessState::Sleeping)?;
    session.suspend()?;
    session
        .expect_prompt()
        .context("Prompt after suspending the pager")?;
    wait_for_state(shell_pid, "less", ProcessState::Stopped)?;

    // The pager redraws and reads keys from the terminal once continued.
    session.send_line("fg")?;
    session.expect("line-1").context("pager redrawn")?;
    session.send("G")?;
    session.expect("line-100").context("pager's last line")?;

    // And it can be suspended and continued again.
    wait_for_state(shell_pid, "less", ProcessState::Sleeping)?;
    session.suspend()?;
    session
        .expect_prompt()
        .context("Prompt after suspending the pager again")?;
    wait_for_state(shell_pid, "less", ProcessState::Stopped)?;
    session.send_line("fg")?;
    session.expect("line-100").context("pager redrawn again")?;
    session.send("q")?;
    session
        .expect_prompt()
        .context("Prompt after quitting the pager")?;

    // The pager leaves the terminal as it found it.
    assert_eq!(terminal_modes(&mut session)?, initial_modes);

    session.exit()?;

    Ok(())
}

#[test_with::executable(less)]
#[test]
fn run_pipeline_interactively() -> anyhow::Result<()> {
    let mut session = start_shell_session()?;

    // Run a pipeline interactively.
    session.expect_prompt()?;
    session.send_line("echo hello | TERM=linux less")?;
    session
        .expect("hello")
        .context("Echoed text didn't show up")?;
    session.send("h")?;
    session
        .expect("SUMMARY")
        .context("less help didn't show up")?;
    session.send("q")?;
    session.send("q")?;
    session
        .expect_prompt()
        .context("Final prompt didn't show up")?;

    // Exit the shell.
    session.exit()?;

    Ok(())
}
