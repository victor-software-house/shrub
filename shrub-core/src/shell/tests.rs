use std::time::{Duration, Instant};

use ctl_fixture::suite;
use tokio::time;

use super::*;
use crate::error;
use crate::variables::{DeclaredShape, ShellVariable};

/// `$_` round-trips through a snapshot, unset included, so an embedder that
/// saves before running commands of its own gets back exactly what was
/// there -- not an empty string. (The interactive loop can't reach the
/// unset case: every command resets `$_`.)
#[tokio::test]
async fn saved_command_status_round_trips_last_arg() -> Result<(), error::Error> {
    let mut shell = Shell::builder()
        .profile(ProfileLoadBehavior::Skip)
        .rc(RcLoadBehavior::Skip)
        .build()
        .await?;

    shell.update_last_arg_variable(Some(String::from("saved")));
    let with_value = shell.save_command_status();

    shell.env.unset("_")?;
    let while_unset = shell.save_command_status();

    shell.restore_command_status(with_value);
    assert_eq!(shell.env_str("_").as_deref(), Some("saved"));

    shell.restore_command_status(while_unset);
    assert_eq!(shell.env_str("_"), None);

    Ok(())
}

/// A copy from `fork_state` has tasks of its own: once they are aborted,
/// a background job the copy starts never runs, and the shell it was
/// copied from runs its own as before.
#[tokio::test]
async fn an_aborted_copy_starts_no_background_job() -> Result<(), error::Error> {
    let suite = suite!();
    let dir = suite.scenario("cwd");
    let mut shell = Shell::builder()
        .profile(ProfileLoadBehavior::Skip)
        .rc(RcLoadBehavior::Skip)
        .working_dir(dir.path().to_path_buf())
        .build()
        .await?;
    let mut copy = shell.fork_state();
    copy.tasks().abort_and_wait().await;

    // `touch` is an external command: shrub-core alone has no builtins.
    let source = crate::SourceOrigin::from("test");
    let params = copy.default_exec_params();
    copy.run_string("touch copy.txt &", &source, &params)
        .await?;
    let params = shell.default_exec_params();
    shell
        .run_string("touch shell.txt &", &source, &params)
        .await?;

    let deadline = Instant::now() + Duration::from_secs(10);
    while !dir.join("shell.txt").exists() {
        assert!(Instant::now() < deadline, "the shell's own job did not run");
        time::sleep(Duration::from_millis(10)).await;
    }
    // The copy's job, had it started, ran beside the shell's.
    time::sleep(Duration::from_millis(200)).await;
    assert!(!dir.join("copy.txt").exists(), "the aborted copy's job ran");
    Ok(())
}

#[tokio::test]
async fn unset_env_str_contract_is_independent_of_ifs_default() -> Result<(), error::Error> {
    let mut shell = Shell::builder()
        .profile(ProfileLoadBehavior::Skip)
        .rc(RcLoadBehavior::Skip)
        .build()
        .await?;

    shell.env.set_global(
        "IFS",
        ShellVariable::new(crate::ShellValue::Unset(DeclaredShape::Untyped)),
    )?;
    assert_eq!(shell.env_str("IFS").as_deref(), Some(""));
    assert_eq!(shell.ifs(), " \t\n");

    shell.env.set_global("IFS", ShellVariable::new(""))?;
    assert_eq!(shell.env_str("IFS").as_deref(), Some(""));
    assert_eq!(shell.ifs(), "");

    Ok(())
}
