//! Restoring a snapshot into a fresh shell.

use anyhow::Result;
use ctl_fixture::{fixture, suite};
use indoc::indoc;
use pretty_assertions::assert_eq;
use shrub_core::ShellVariable;
use shrub_core::snapshot::{
    NotKept, RestoreFailure, ShellSnapshot, SnapshotOptions, UncopiedResource,
};

use super::{new_shell, output, restored, run};

#[tokio::test]
async fn a_restored_shell_prints_the_same_state() -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("shell");
    dir.dir("sub");
    let mut shell = new_shell(dir.path()).await?;
    let setup = fixture!("snapshot/setup.bash").text();
    assert_eq!(run(&mut shell, &setup).await?, 1);

    let (mut fresh, snapshot) = restored(&shell, dir.path()).await?;
    // shrub prints a here-document's body right after its operator, so the
    // source of a function holding one does not parse back; the snapshot
    // names it instead of keeping it.
    assert_eq!(
        snapshot.not_kept,
        vec![NotKept {
            resource: UncopiedResource::Function,
            name: "greet".to_owned(),
        }]
    );
    assert!(snapshot.functions.contains_key("count"));
    assert_eq!(
        fresh.snapshot(&SnapshotOptions::default())?,
        ShellSnapshot {
            not_kept: vec![],
            ..snapshot
        }
    );

    // Through the API, so no command resets `$?` in the original shell.
    assert!(shell.undefine_func("greet"));
    let probe = fixture!("snapshot/probe.bash").text();
    let before = output(&mut shell, &probe).await?;
    let after = output(&mut fresh, &probe).await?;
    assert_eq!(after, before);
    assert!(before.starts_with("status 1\n"), "{before}");
    assert!(
        before.ends_with(indoc! {"
            <a>
            <b c>
        "}),
        "{before}"
    );
    Ok(())
}

#[tokio::test]
async fn nothing_in_a_snapshot_runs_as_a_command() -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("shell");
    let canary = dir.path().join("canary");
    let touch = format!(r#"touch "{}""#, canary.display());
    let mut shell = new_shell(dir.path()).await?;

    shell.set_env_global("V", ShellVariable::new(format!("$({touch})")))?;
    shell
        .aliases_mut()
        .insert(format!("x$({touch})"), touch.clone());
    shell
        .aliases_mut()
        // ast-grep-ignore: no-escaped-newline -- a newline in an alias name
        .insert("a;b\nc".to_owned(), touch.clone());
    run(
        &mut shell,
        &format!("trap '{touch}' USR1; f() {{ {touch}; }}"),
    )
    .await?;

    let (fresh, _) = restored(&shell, dir.path()).await?;
    assert!(!canary.exists());
    assert_eq!(
        fresh.env_str("V").as_deref(),
        Some(format!("$({touch})").as_str())
    );
    assert_eq!(fresh.aliases(), shell.aliases());
    Ok(())
}

#[tokio::test]
async fn restore_replaces_functions_aliases_and_traps() -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("shell");
    let shell = new_shell(dir.path()).await?;
    let snapshot = shell.snapshot(&SnapshotOptions::default())?;

    let mut fresh = new_shell(dir.path()).await?;
    run(
        &mut fresh,
        "f() { :; }; alias x=y; trap 'echo t' USR1; enable -n printf",
    )
    .await?;
    fresh.restore_snapshot(snapshot)?;

    assert_eq!(
        output(&mut fresh, "declare -f; alias -p; trap -p; enable -n").await?,
        ""
    );
    Ok(())
}

#[tokio::test]
async fn functions_parse_under_the_restored_options() -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("shell");
    let mut shell = new_shell(dir.path()).await?;
    run(&mut shell, "shopt -s extglob; f() { echo @(a|b); }").await?;

    let snapshot = shell.snapshot(&SnapshotOptions::default())?;
    assert_eq!(snapshot.shopt_options.get("extglob"), Some(&true));
    let mut fresh = new_shell(dir.path()).await?;
    run(&mut fresh, "shopt -u extglob").await?;
    let report = fresh.restore_snapshot(snapshot)?;

    assert_eq!(report.failed, Vec::<RestoreFailure>::new());
    assert_eq!(
        output(&mut fresh, "declare -f f").await?,
        output(&mut shell, "declare -f f").await?
    );
    Ok(())
}
