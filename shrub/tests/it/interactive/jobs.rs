//! Suspending, resuming and backgrounding a single program.

use anyhow::Context;
use expectrl::Expect;

use super::{SessionExt as _, start_shell_session};

#[test_with::executable(ping)]
#[test]
fn run_suspend_and_fg() -> anyhow::Result<()> {
    let mut session = start_shell_session()?;

    // Ping localhost in a loop; wait for at least one response.
    session.expect_prompt()?;
    session.send_line("ping -c 1000000 127.0.0.1")?;
    session
        .expect("bytes from")
        .context("Initial ping invocation output")?;

    // Suspend and resume a handful of times to make sure it pauses and
    // resumes reliably.
    for _ in 0..5 {
        // Suspend.
        session.suspend()?;
        session.expect_prompt()?;

        // Run `jobs` to see the suspended job.
        let jobs_output = session.exec_output("jobs")?;
        assert!(jobs_output.contains("ping"));

        // Bring the job to the foreground.
        session.send_line("fg")?;
        session.expect("ping").context("Foregrounded ping")?;
    }

    // Ctrl+C to cancel the ping.
    session.interrupt()?;
    session.expect("loss")?;
    session.expect_prompt()?;

    // Exit the shell.
    session.exit()?;

    Ok(())
}

#[test_with::executable(ping)]
#[test]
fn run_in_bg_then_fg() -> anyhow::Result<()> {
    let mut session = start_shell_session()?;

    // Ping localhost in a loop; wait for at least one response.
    session.expect_prompt()?;
    session.send_line("ping -c 1000000 127.0.0.1")?;
    session.expect("bytes from")?;

    // Suspend and send to background.
    session.suspend()?;
    session.expect_prompt()?;

    // Run `jobs` to see the suspended job.
    let jobs_output = session.exec_output("jobs")?;
    assert!(jobs_output.contains("ping"));

    // Send the job to the background.
    session.send_line("bg")?;
    session.expect_prompt()?;

    // Make sure ping is still running asynchronously.
    session.expect("bytes from")?;

    // Kill the job; make sure it's done.
    session.send_line("kill %1")?;
    session.expect_prompt()?;
    session.send_line("wait")?;
    session.expect_prompt()?;

    // Make sure the jobs are gone.
    let jobs_output = session.exec_output("jobs")?;
    assert_eq!(jobs_output.trim(), "");

    // Exit the shell.
    session.exit()?;

    Ok(())
}

#[test_with::executable(sh, sleep)]
#[test]
fn suspend_program_while_background_jobs_wait() -> anyhow::Result<()> {
    let mut session = start_shell_session()?;
    session.expect_prompt()?;

    // Background jobs wait for programs of their own while the foreground
    // program runs; the foreground program's stop is for its own wait
    // alone. (Which wait hears of it first varies, so more background jobs
    // make for a likelier failure without the fix.)
    session.send_line("for i in {1..16}; do { sleep 5; } & done")?;
    session.expect_prompt()?;
    session.send_line("sh -c 'echo ready-$((1 + 1)); exec sleep 1061'")?;
    session.expect("ready-2")?;
    session.suspend()?;
    session
        .expect_prompt()
        .context("Prompt after suspending the program")?;

    let jobs_output = session.exec_output("jobs")?;
    let stopped: Vec<&str> = jobs_output
        .lines()
        .filter_map(|line| {
            let (job, command) = line.split_once('\t')?;
            let (_, state) = job.rsplit_once([']', '+', '-'])?;
            (state == "Stopped").then_some(command)
        })
        .collect();
    assert_eq!(
        stopped,
        ["sh -c 'echo ready-$((1 + 1)); exec sleep 1061'"],
        "unexpected jobs: {jobs_output}"
    );

    session.send_line("kill -9 %+")?;
    session.expect_prompt()?;

    session.exit()?;

    Ok(())
}

#[test_with::executable(sleep)]
#[test]
fn stop_signal_to_shell_leaves_background_jobs_alone() -> anyhow::Result<()> {
    let mut session = start_shell_session()?;
    session.expect_prompt()?;

    // A stop signal that reaches the shell stops none of the programs that
    // background jobs are waiting for, so none of them is taken to be
    // stopped.
    session.send_line("{ sleep 3; echo bg-$((1 + 1)); } &")?;
    session.expect_prompt()?;
    // (The background job's program has started by the time the signal is
    // sent.)
    let output =
        session.exec_output("sleep 0.5; kill -TSTP $$; sleep 1; echo marker-$((1 + 2))")?;
    assert_eq!(output.trim(), "marker-3", "unexpected output");

    session.exit()?;

    Ok(())
}
