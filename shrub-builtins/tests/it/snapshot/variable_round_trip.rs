//! A property test: any set of variables survives a snapshot and restore.

use std::collections::BTreeMap;

use anyhow::{Result, anyhow};
use ctl_fixture::suite;
use pretty_assertions::assert_eq;
use proptest::prelude::*;
use proptest::test_runner::{Config, TestRunner};
use shrub_core::snapshot::{SavedValue, SavedVariable, SnapshotOptions};
use shrub_core::variables::{DeclaredShape, ShellVariableUpdateTransform};
use shrub_core::{Shell, ShellValue, ShellVariable};
use tokio::runtime::Builder;

use super::{new_shell, output, restored};

/// A variable as the property test draws it.
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one field per attribute flag of bash's declare"
)]
struct Drawn {
    value: SavedValue,
    exported: bool,
    readonly: bool,
    integer: bool,
    nameref: bool,
    trace: bool,
    transform: ShellVariableUpdateTransform,
}

/// Text weighted towards what quoting gets wrong, then anything at all.
fn text() -> impl Strategy<Value = String> {
    prop_oneof![
        r#"[$`\\"' \n\t\x01\x1b\x7f=\[\]é漢]{0,10}"#,
        any::<String>(),
    ]
}

fn drawn() -> impl Strategy<Value = Drawn> {
    let value = prop_oneof![
        prop_oneof![
            Just(DeclaredShape::Untyped),
            Just(DeclaredShape::IndexedArray),
            Just(DeclaredShape::AssociativeArray),
        ]
        .prop_map(SavedValue::Unset),
        text().prop_map(SavedValue::String),
        prop::collection::btree_map(any::<u64>(), text(), 0..4).prop_map(SavedValue::IndexedArray),
        prop::collection::btree_map(text(), text(), 0..4).prop_map(SavedValue::AssociativeArray),
    ];
    let transform = prop_oneof![
        Just(ShellVariableUpdateTransform::None),
        Just(ShellVariableUpdateTransform::Lowercase),
        Just(ShellVariableUpdateTransform::Uppercase),
        Just(ShellVariableUpdateTransform::Capitalize),
    ];
    (value, any::<[bool; 5]>(), transform).prop_map(
        |(value, [exported, readonly, integer, nameref, trace], transform)| Drawn {
            value,
            exported,
            readonly,
            integer,
            nameref,
            trace,
            transform,
        },
    )
}

/// Sets `drawn` in `shell` through the variable API.
fn set(shell: &mut Shell, name: &str, drawn: &Drawn) -> Result<()> {
    let mut var = ShellVariable::new(match drawn.value.clone() {
        SavedValue::Unset(unset_type) => ShellValue::Unset(unset_type),
        SavedValue::String(value) => ShellValue::String(value),
        SavedValue::IndexedArray(values) => ShellValue::IndexedArray(values),
        SavedValue::AssociativeArray(values) => ShellValue::AssociativeArray(values),
    });
    if drawn.exported {
        var.export();
    }
    if drawn.readonly {
        var.set_readonly();
    }
    if drawn.integer {
        var.treat_as_integer();
    }
    if drawn.nameref {
        var.treat_as_nameref();
    }
    if drawn.trace {
        var.enable_trace();
    }
    var.set_update_transform(drawn.transform);
    Ok(shell.set_env_global(name, var)?)
}

async fn variables_round_trip(variables: BTreeMap<String, Drawn>) -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("shell");
    let mut shell = new_shell(dir.path()).await?;
    for (name, drawn) in &variables {
        set(&mut shell, name, drawn)?;
    }

    let (mut fresh, snapshot) = restored(&shell, dir.path()).await?;
    assert_eq!(snapshot.not_kept, Vec::new());
    for (name, drawn) in &variables {
        let expected = SavedVariable {
            value: drawn.value.clone(),
            exported: drawn.exported,
            readonly: drawn.readonly,
            integer: drawn.integer,
            nameref: drawn.nameref,
            trace: drawn.trace,
            transform: drawn.transform,
        };
        assert_eq!(snapshot.variables.get(name), Some(&expected), "{name}");
    }
    assert_eq!(fresh.snapshot(&SnapshotOptions::default())?, snapshot);

    let names: Vec<_> = variables.keys().map(String::as_str).collect();
    if !names.is_empty() {
        let probe = format!("declare -p {}", names.join(" "));
        assert_eq!(
            output(&mut fresh, &probe).await?,
            output(&mut shell, &probe).await?
        );
    }
    Ok(())
}

#[test]
fn any_variables_round_trip() -> Result<()> {
    let runtime = Builder::new_current_thread().enable_all().build()?;
    let mut runner = TestRunner::new(Config {
        cases: 64,
        ..Config::default()
    });
    let variables = prop::collection::btree_map("v_[a-z0-9_]{0,8}", drawn(), 0..16);
    runner
        .run(&variables, |variables| {
            runtime
                .block_on(variables_round_trip(variables))
                .map_err(|error| TestCaseError::fail(error.to_string()))
        })
        .map_err(|error| anyhow!("{error}"))
}
