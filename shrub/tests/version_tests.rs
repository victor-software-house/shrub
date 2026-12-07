//! Integration tests for shrub shell
//!
//! Most CLI tests have been moved to YAML format in
//! tests/fixtures/cases/shrub/cli.yaml. This file contains tests that require
//! dynamic value comparison.

// For now, only compile this for Unix-like platforms (Linux, macOS).
#![cfg(unix)]
#![cfg(test)]
#![expect(clippy::panic_in_result_fn, reason = "assertions in fallible tests")]

use std::path::Path;
use std::process::Command;

use anyhow::Context;

#[test]
fn get_version_variables() -> anyhow::Result<()> {
    let shell_path = assert_cmd::cargo::cargo_bin!("shrub");
    let shrub_ver_str = get_shrub_variable(shell_path, "SHRUB_VERSION")?;
    let bash_ver_str = get_variable(shell_path, "BASH_VERSION")?;

    assert_eq!(shrub_ver_str, env!("CARGO_PKG_VERSION"));
    assert_ne!(
        shrub_ver_str, bash_ver_str,
        "Should differ for scripting use-case"
    );

    Ok(())
}

/// Returns the value of `var` in the shrub at `shell_path`, run without a
/// configuration file.
fn get_shrub_variable(shell_path: &Path, var: &str) -> anyhow::Result<String> {
    let mut cmd = Command::new(shell_path);
    cmd.arg("--no-config");
    read_variable(&mut cmd, var)
}

/// Returns the value of `var` in the shell at `shell_path`, run with only
/// options bash takes too.
fn get_variable(shell_path: &Path, var: &str) -> anyhow::Result<String> {
    read_variable(&mut Command::new(shell_path), var)
}

/// Returns the value of `var` that `cmd` prints when run without startup
/// files.
fn read_variable(cmd: &mut Command, var: &str) -> anyhow::Result<String> {
    let output = cmd
        .arg("--norc")
        .arg("--noprofile")
        .arg("-c")
        .arg(format!("echo -n ${{{var}}}"))
        .output()
        .with_context(|| format!("failed to retrieve {var}"))?
        .stdout;
    Ok(String::from_utf8(output)?)
}
