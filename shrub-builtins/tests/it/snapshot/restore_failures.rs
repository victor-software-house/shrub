//! Restore items that cannot apply, and snapshots taken inside a scope.

use anyhow::{Result, anyhow};
use ctl_fixture::suite;
use pretty_assertions::assert_eq;
use rstest::rstest;
use shrub_core::env::EnvironmentScope;
use shrub_core::snapshot::{
    RestoreFailureReason, RestoreStep, SavedFunction, SavedValue, SavedVariable, SnapshotOptions,
};
use shrub_core::variables::ShellVariableUpdateTransform;

use super::{new_shell, run};

#[tokio::test]
async fn an_item_that_cannot_apply_is_reported_and_the_rest_apply() -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("shell");
    let shell = new_shell(dir.path()).await?;
    let mut snapshot = shell.snapshot(&SnapshotOptions::default())?;
    snapshot.working_dir = dir.path().join("gone");
    snapshot.variables.insert(
        "R".to_owned(),
        SavedVariable {
            value: SavedValue::String("other".to_owned()),
            exported: false,
            readonly: true,
            integer: false,
            nameref: false,
            trace: false,
            transform: ShellVariableUpdateTransform::None,
        },
    );
    snapshot.variables.insert(
        "KEPT".to_owned(),
        SavedVariable {
            value: SavedValue::String("yes".to_owned()),
            exported: false,
            readonly: false,
            integer: false,
            nameref: false,
            trace: false,
            transform: ShellVariableUpdateTransform::None,
        },
    );
    snapshot.functions.insert(
        "broken".to_owned(),
        SavedFunction {
            body: "() { ".to_owned(),
            exported: false,
        },
    );
    snapshot
        .traps
        .insert("NOSUCHSIGNAL".to_owned(), "echo".to_owned());
    snapshot.set_options.insert("nosuchoption".to_owned(), true);
    snapshot
        .disabled_builtins
        .insert("nosuchbuiltin".to_owned());

    let mut fresh = new_shell(dir.path()).await?;
    run(&mut fresh, "declare -r R=fixed").await?;
    let report = fresh.restore_snapshot(snapshot)?;

    let failed: Vec<_> = report
        .failed
        .iter()
        .map(|failure| (failure.step, failure.name.as_str(), failure.reason))
        .collect();
    let gone = dir.path().join("gone");
    assert_eq!(
        failed,
        vec![
            (
                RestoreStep::WorkingDir,
                gone.to_string_lossy().as_ref(),
                RestoreFailureReason::NotADirectory
            ),
            (RestoreStep::Variable, "R", RestoreFailureReason::Readonly),
            (
                RestoreStep::SetOption,
                "nosuchoption",
                RestoreFailureReason::UnknownOption
            ),
            (
                RestoreStep::Function,
                "broken",
                RestoreFailureReason::DoesNotParse
            ),
            (
                RestoreStep::Trap,
                "NOSUCHSIGNAL",
                RestoreFailureReason::UnknownSignal
            ),
            (
                RestoreStep::DisabledBuiltin,
                "nosuchbuiltin",
                RestoreFailureReason::UnknownBuiltin
            ),
        ]
    );
    assert_eq!(fresh.working_dir(), dir.path());
    assert_eq!(fresh.env_str("R").as_deref(), Some("fixed"));
    assert_eq!(fresh.env_str("KEPT").as_deref(), Some("yes"));
    Ok(())
}

#[tokio::test]
async fn a_readonly_pwd_is_reported_as_readonly() -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("shell");
    dir.dir("sub");
    let mut shell = new_shell(dir.path()).await?;
    run(&mut shell, "cd sub").await?;
    let snapshot = shell.snapshot(&SnapshotOptions::default())?;

    let mut fresh = new_shell(dir.path()).await?;
    run(&mut fresh, "readonly PWD").await?;
    let report = fresh.restore_snapshot(snapshot)?;

    let failed: Vec<_> = report
        .failed
        .iter()
        .map(|failure| (failure.step, failure.reason))
        .collect();
    assert_eq!(
        failed,
        vec![(RestoreStep::WorkingDir, RestoreFailureReason::Readonly)]
    );
    assert_eq!(fresh.working_dir(), dir.path());
    Ok(())
}

/// What a test calls inside a scope.
#[derive(Clone, Copy, Debug)]
enum ScopedCall {
    Snapshot,
    Restore,
}

#[rstest]
#[case::taking_a_snapshot(ScopedCall::Snapshot)]
#[case::restoring_a_snapshot(ScopedCall::Restore)]
#[tokio::test]
async fn a_snapshot_is_taken_and_restored_only_between_commands(
    #[case] call: ScopedCall,
) -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("shell");
    let mut shell = new_shell(dir.path()).await?;
    let snapshot = shell.snapshot(&SnapshotOptions::default())?;

    shell.env_mut().push_scope(EnvironmentScope::Local);
    let result = match call {
        ScopedCall::Snapshot => shell.snapshot(&SnapshotOptions::default()).map(|_| ()),
        ScopedCall::Restore => shell.restore_snapshot(snapshot).map(|_| ()),
    };
    shell.env_mut().pop_scope(EnvironmentScope::Local)?;

    let error = result
        .err()
        .ok_or_else(|| anyhow!("no error inside a scope"))?;
    assert!(matches!(
        error.failure(),
        shrub_core::Failure::NotBetweenCommands
    ));
    Ok(())
}
