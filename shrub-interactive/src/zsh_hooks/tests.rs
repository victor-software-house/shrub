use rstest::rstest;
use shrub_core::extensions::DefaultShellExtensions;

use super::*;

/// Builds an interactive shell that zsh-style hooks would dispatch for,
/// with `guard_readonly` marked readonly beforehand so the assignments in
/// [`init`] must fail.
async fn interactive_shell_with_readonly(
    guard_readonly: &str,
) -> Result<shrub_core::Shell<DefaultShellExtensions>, ShellError> {
    let shell = shrub_core::Shell::builder()
        .interactive(true)
        .profile(shrub_core::ProfileLoadBehavior::Skip)
        .rc(shrub_core::RcLoadBehavior::Skip)
        .build()
        .await?;

    with_readonly(shell, guard_readonly)
}

/// Builds a shell that isn't interactive in the `$-` sense, with
/// `guard_readonly` marked readonly beforehand.
async fn non_interactive_shell_with_readonly(
    guard_readonly: &str,
) -> Result<shrub_core::Shell<DefaultShellExtensions>, ShellError> {
    let shell = shrub_core::Shell::builder()
        .interactive(false)
        .profile(shrub_core::ProfileLoadBehavior::Skip)
        .rc(shrub_core::RcLoadBehavior::Skip)
        .build()
        .await?;

    with_readonly(shell, guard_readonly)
}

/// Marks `guard_readonly` readonly in `shell`.
fn with_readonly(
    mut shell: shrub_core::Shell<DefaultShellExtensions>,
    guard_readonly: &str,
) -> Result<shrub_core::Shell<DefaultShellExtensions>, ShellError> {
    let mut var = shrub_core::ShellVariable::new("inherited");
    var.set_readonly();
    shell.env_mut().set_global(guard_readonly, var)?;

    Ok(shell)
}

fn hooks_enabled() -> InteractiveOptions {
    InteractiveOptions {
        zsh_style_hooks: true,
        ..Default::default()
    }
}

/// Claiming the contract only partway would advertise hooks shrub never
/// registered, so all four assignments are load-bearing and a rejection
/// is fatal. Unit-tested because only an embedder assigning before us
/// can reach this state. The failure variant is pinned too: a bare
/// `is_err()` would also pass on a panic or an unrelated failure.
#[rstest]
#[case::bash_preexec_imported("bash_preexec_imported")]
#[case::bp_imported("__bp_imported")]
#[case::precmd_functions(PRECMD_FUNCTIONS)]
#[case::preexec_functions(PREEXEC_FUNCTIONS)]
#[tokio::test]
async fn init_fails_if_any_state_is_readonly(#[case] name: &str) -> Result<(), ShellError> {
    let mut shell = interactive_shell_with_readonly(name).await?;
    let result = init(&mut shell, &hooks_enabled());
    assert!(
        matches!(&result, Err(ShellError::Shell(e))
                if matches!(e.failure(), shrub_core::Failure::ReadonlyVariable)),
        "readonly '{name}' should have failed initialization as a readonly \
             violation; got: {result:?}"
    );

    Ok(())
}

/// A shell the hooks won't dispatch for is left completely alone -- the
/// readonly state that would otherwise fail the assignments proves
/// nothing was written. (A shell that never reads commands
/// interactively is the caller's business, and the `-c` and script
/// cases are covered end to end by
/// `tests/fixtures/cases/shrub/zsh_hooks.yaml`.)
#[tokio::test]
async fn init_is_inert_when_hooks_are_off() -> Result<(), ShellError> {
    // Enabled, but the shell isn't interactive in the `$-` sense.
    let mut shell = non_interactive_shell_with_readonly("bash_preexec_imported").await?;
    init(&mut shell, &hooks_enabled())?;
    assert!(shell.env_var(PRECMD_FUNCTIONS).is_none());

    // Interactive, but the option is off.
    let mut shell = interactive_shell_with_readonly("bash_preexec_imported").await?;
    init(&mut shell, &InteractiveOptions::default())?;
    assert!(shell.env_var(PRECMD_FUNCTIONS).is_none());

    Ok(())
}
