//! Calling a completion command or function for candidates.

use std::ops::DerefMut;

use super::{Context, Generated};
use crate::env::ExportMode;
use crate::variables::{ShellValue, ShellVariable};
use crate::{Shell, commands, env, error, escape, extensions, trace_categories};

/// Enters a scope on `shell` holding the `COMP_*` variables `vars` for a
/// completion function or command, until the returned guard is dropped -- even
/// if the completion is cancelled.
fn enter_comp_vars_scope<SE: extensions::ShellExtensions>(
    shell: &mut Shell<SE>,
    vars: impl IntoIterator<Item = (&'static str, ShellValue)>,
    export: ExportMode,
) -> Result<impl DerefMut<Target = Shell<SE>> + '_, error::Error> {
    let mut scoped = shell.enter_scope(env::EnvironmentScope::Command);
    for (name, value) in vars {
        let mut var = ShellVariable::new(value);
        match export {
            ExportMode::Mark => {
                var.export();
            }
            ExportMode::Leave => {}
        }
        scoped
            .env_mut()
            .add(name, var, env::EnvironmentScope::Command)?;
    }
    Ok(scoped)
}

/// Runs the completion command `command` (`complete -C`) to generate candidates
/// for the word `context` is generating them for: one per line of its output.
pub(super) async fn call_completion_command(
    shell: &mut Shell<impl extensions::ShellExtensions>,
    command: &str,
    context: &Context<'_>,
) -> Result<Vec<String>, error::Error> {
    let line = context.line;

    // Compose the full command line.
    let mut command_line = command.to_owned();
    for arg in line.args(context.word) {
        command_line.push(' ');
        command_line.push_str(&escape::quote_if_needed(
            arg,
            escape::QuoteMode::SingleQuote,
        ));
    }

    // Run the command in a subshell, with the variables exported to it and
    // traps blocked. Like a command substitution, it would set `$?`; the
    // user didn't run it, so leave that as it was.
    let status = shell.save_command_status();
    let mut scoped = enter_comp_vars_scope(shell, line.comp_vars(), ExportMode::Mark)?;
    let mut blocked = scoped.block_trap_delivery();
    let params = blocked.default_exec_params();
    let output =
        commands::invoke_command_in_subshell_and_get_output(&mut blocked, &params, command_line)
            .await;
    drop(blocked);
    drop(scoped);
    shell.restore_command_status(status);

    Ok(output?.lines().map(str::to_owned).collect())
}

/// Runs the completion function `function_name` (`complete -F`) to generate
/// candidates for the word `context` is generating them for: those it leaves in
/// `COMPREPLY`, unless it asks for completion to restart.
pub(super) async fn call_completion_function(
    shell: &mut Shell<impl extensions::ShellExtensions>,
    function_name: &str,
    context: &Context<'_>,
) -> Result<Generated<Vec<String>>, error::Error> {
    let line = context.line;
    let mut vars = line.comp_vars();
    vars.extend(line.comp_words_vars());

    tracing::debug!(target: trace_categories::COMPLETION, "[calling completion func '{function_name}']: {}",
        vars.iter().map(|(k, v)| std::format!("{k}={v:?}")).collect::<Vec<String>>().join(" "));

    // Set the variables in a scope of their own, left when the function returns
    // -- or when the completion is cancelled -- and block traps while it
    // runs.
    let names: Vec<_> = vars.iter().map(|(name, _)| *name).collect();
    let mut scoped = enter_comp_vars_scope(shell, vars, ExportMode::Leave)?;
    let mut blocked = scoped.block_trap_delivery();
    let params = blocked.default_exec_params();
    let invoke_result = blocked
        .invoke_function(function_name, line.args(context.word).iter(), params)
        .await
        .map(|result| u8::from(result.exit_code));

    // The function's done: unblock traps, and unset the variables.
    drop(blocked);
    drop(scoped);

    // Like bash, also unset any the function set again after unsetting them, or
    // that were set before it ran: either way, they're outside the scope
    // just left.
    for name in names {
        let _ = shell.env_mut().unset(name);
    }

    tracing::debug!(target: trace_categories::COMPLETION, "[completion function '{function_name}' returned: {invoke_result:?}]");

    let result = invoke_result.unwrap_or_else(|e| {
        tracing::warn!(target: trace_categories::COMPLETION, "error while running completion function '{function_name}': {e}");
        1 // Report back a non-zero exit code.
    });

    // Like bash, take `COMPREPLY` out of the shell even if it's discarded
    // below.
    let reply = shell.env_mut().unset("COMPREPLY")?;

    // When the function returns the special value 124, then it's a request
    // for us to restart the completion process.
    if result == 124 {
        return Ok(Generated::Restart);
    }

    tracing::debug!(target: trace_categories::COMPLETION, "[completion function yielded: {reply:?}]");

    let candidates = match reply.as_ref().map(ShellVariable::value) {
        Some(ShellValue::IndexedArray(values)) => values.values().map(ToOwned::to_owned).collect(),
        Some(ShellValue::String(s)) => vec![s.to_owned()],
        _ => Vec::new(),
    };
    Ok(Generated::Candidates(candidates))
}
