//! Facts about the host the tests run on: its OS, where a launcher binary
//! lives, and which bash it has.

use std::env;
use std::path::Path;
use std::process::Command;

use anyhow::Result;

/// Get the OS ID from /etc/os-release file.
/// Returns the value of the ID field, which is the canonical OS identifier.
/// For example: "ubuntu", "opensuse-tumbleweed", "fedora", etc.
#[must_use]
pub fn get_host_os_id() -> Option<String> {
    os_release::OsRelease::new()
        .ok()
        .and_then(|info| if info.id.is_empty() { None } else { Some(info.id) })
}

/// Resolves the first element of the given launcher token list to an absolute
/// path.
///
/// This is needed because the test harness clears env vars (including `PATH`)
/// before spawning child processes, so a launcher binary referenced by name
/// (e.g., `wasmtime`) would fail to resolve at exec time.
///
/// # Errors
///
/// Returns an error when the first token is a relative name that matches no
/// file in any `PATH` directory.
pub fn resolve_launcher_path(tokens: &mut [String]) -> Result<()> {
    let Some(first) = tokens.first() else {
        return Ok(());
    };
    if Path::new(first.as_str()).is_absolute() {
        return Ok(());
    }
    let resolved = env::var_os("PATH")
        .into_iter()
        .flat_map(|p| env::split_paths(&p).collect::<Vec<_>>())
        .map(|d| d.join(first.as_str()))
        .find(|p| p.is_file())
        .ok_or_else(|| anyhow::anyhow!("could not resolve launcher binary '{first}' in PATH"))?;
    tokens[0] = resolved.to_string_lossy().into_owned();
    Ok(())
}

/// Gets the bash version string from the given bash path.
///
/// # Errors
///
/// Returns an error when the bash binary cannot be run, or when its output is
/// not valid UTF-8.
pub fn get_bash_version_str(bash_path: &Path) -> Result<String> {
    use anyhow::Context;

    let output = Command::new(bash_path)
        .arg("--norc")
        .arg("--noprofile")
        .arg("-c")
        .arg("echo -n ${BASH_VERSINFO[0]}.${BASH_VERSINFO[1]}.${BASH_VERSINFO[2]}")
        .output()
        .context("failed to retrieve bash version")?
        .stdout;

    let ver_str = String::from_utf8(output)?;

    Ok(ver_str)
}
