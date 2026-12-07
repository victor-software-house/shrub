//! What a snapshot keeps, leaves out and names as not kept.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;
use ctl_fixture::suite;
use pretty_assertions::assert_eq;
use rstest::rstest;
use shrub_core::ShellVariable;
use shrub_core::snapshot::{NotKept, SnapshotOptions, UncopiedResource};

use super::{new_shell, run};

#[tokio::test]
async fn a_job_and_an_open_descriptor_are_named_as_not_kept() -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("shell");
    let mut shell = new_shell(dir.path()).await?;
    run(&mut shell, "sleep 30 & exec 3>/dev/null").await?;

    let snapshot = shell.snapshot(&SnapshotOptions::default())?;
    run(&mut shell, "kill %1; exec 3>&-").await?;

    assert_eq!(
        snapshot.not_kept,
        vec![
            NotKept {
                resource: UncopiedResource::Job,
                name: "%1 sleep".to_owned(),
            },
            NotKept {
                resource: UncopiedResource::OpenFile,
                name: "3".to_owned(),
            },
        ]
    );
    Ok(())
}

#[tokio::test]
async fn the_baseline_and_excluded_names_stay_out() -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("shell");
    let mut shell = new_shell(dir.path()).await?;
    let mut exported = |name: &str, value: &str| -> Result<()> {
        let mut var = ShellVariable::new(value);
        var.export();
        Ok(shell.set_env_global(name, var)?)
    };
    exported("SAME", "base")?;
    exported("CHANGED", "new")?;
    exported("SECRET", "token")?;
    let options = SnapshotOptions {
        baseline: BTreeMap::from([
            ("SAME".to_owned(), "base".to_owned()),
            ("CHANGED".to_owned(), "base".to_owned()),
            ("GONE".to_owned(), "base".to_owned()),
            ("SECRET".to_owned(), "token".to_owned()),
        ]),
        exclude: BTreeSet::from(["SECRET".to_owned()]),
    };

    let snapshot = shell.snapshot(&options)?;
    assert!(!snapshot.variables.contains_key("SAME"));
    assert!(snapshot.variables.contains_key("CHANGED"));
    assert!(!snapshot.variables.contains_key("SECRET"));
    assert_eq!(
        snapshot.unset_variables,
        BTreeSet::from(["GONE".to_owned()])
    );

    let mut fresh = new_shell(dir.path()).await?;
    fresh.set_env_global("GONE", ShellVariable::new("base"))?;
    fresh.restore_snapshot(snapshot)?;
    assert_eq!(fresh.env_str("GONE"), None);
    assert_eq!(fresh.env_str("CHANGED").as_deref(), Some("new"));
    Ok(())
}

#[rstest]
#[tokio::test]
async fn the_shells_own_variables_stay_out(
    #[values("PWD", "OLDPWD", "_", "BASHPID", "PPID", "UID", "SHLVL")] name: &str,
) -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("shell");
    let shell = new_shell(dir.path()).await?;

    let snapshot = shell.snapshot(&SnapshotOptions::default())?;
    assert!(!snapshot.variables.contains_key(name), "{name}");
    Ok(())
}
