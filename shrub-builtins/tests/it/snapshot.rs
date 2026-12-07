//! Integration tests for `Shell::snapshot` and `Shell::restore_snapshot`.
//!
//! The state is set up by running commands, so these tests live beside the
//! builtins that set it; each check restores a snapshot into a fresh shell,
//! with no command run in it first, and compares what the builtins print in
//! both shells.

#![cfg(unix)]
#![expect(clippy::panic_in_result_fn, reason = "assertions in fallible tests")]

use std::fs;
use std::path::Path;

use anyhow::Result;
use ctl_fixture::suite;
use indoc::formatdoc;
use pretty_assertions::assert_eq;
use shrub_builtins::{BuiltinSet, ShellBuilderExt as _};
use shrub_core::snapshot::{RestoreFailure, ShellSnapshot, SnapshotOptions};
use shrub_core::{ProfileLoadBehavior, RcLoadBehavior, Shell, ShellVariable};

mod contents;
mod restore;
mod restore_failures;
mod variable_round_trip;

async fn new_shell(dir: &Path) -> Result<Shell> {
    Ok(Shell::builder()
        .default_builtins(BuiltinSet::BashMode)
        .do_not_inherit_env(true)
        .profile(ProfileLoadBehavior::Skip)
        .rc(RcLoadBehavior::Skip)
        .kill_external_commands_on_drop(true)
        .working_dir(dir.to_path_buf())
        .build()
        .await?)
}

async fn run(shell: &mut Shell, script: &str) -> Result<u8> {
    let params = shell.default_exec_params();
    let result = shell
        .run_string(script, &shrub_core::SourceOrigin::default(), &params)
        .await?;
    Ok(u8::from(result.exit_code))
}

/// Runs `script` with its output in a file, and returns that output.
async fn output(shell: &mut Shell, script: &str) -> Result<String> {
    let suite = suite!();
    let root = suite.scenario("output");
    let path = root.join("out");
    shell.set_env_global(
        "OUT",
        ShellVariable::new(path.to_string_lossy().into_owned()),
    )?;
    run(
        shell,
        &formatdoc! {r#"
            {{
            {script}
            }} >"$OUT" 2>&1"#},
    )
    .await?;
    Ok(fs::read_to_string(path)?)
}

/// Takes a snapshot of `shell` and restores it into a fresh shell, which it
/// returns with the snapshot; the restore must apply every item.
async fn restored(shell: &Shell, dir: &Path) -> Result<(Shell, ShellSnapshot)> {
    let snapshot = shell.snapshot(&SnapshotOptions::default())?;
    let mut fresh = new_shell(dir).await?;
    let report = fresh.restore_snapshot(snapshot.clone())?;
    assert_eq!(report.failed, Vec::<RestoreFailure>::new());
    Ok((fresh, snapshot))
}
