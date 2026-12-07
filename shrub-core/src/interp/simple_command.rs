//! Simple commands: expanding their words and aliases, and running them.

use std::io::Write as _;

use itertools::Itertools;
use shrub_parser::ast::{self, CommandAffix};

use super::assignment::{apply_assignment, expand_assignment};
use super::redirect::setup_redirect;
use super::substitution::setup_process_substitution;
use super::{ExecuteInPipeline, ExecutionParameters, PipelineExecutionContext};
use crate::commands::{self, CommandArg};
use crate::env::{EnvironmentScope, ExportMode};
use crate::results::{ExecutionResult, ExecutionSpawnResult};
use crate::shell::Shell;
use crate::{error, expansion, extensions};

#[async_trait::async_trait]
#[expect(
    clippy::too_many_lines,
    reason = "the steps of running a simple command share their locals"
)]
impl<SE: extensions::ShellExtensions> ExecuteInPipeline<SE> for ast::SimpleCommand {
    async fn execute_in_pipeline(
        &self,
        mut context: PipelineExecutionContext<'_, SE>,
        mut params: ExecutionParameters,
    ) -> Result<ExecutionSpawnResult, error::Error> {
        let prefix_iter = self.prefix.as_ref().map_or_default(|s| s.0.iter());
        let suffix_iter = self.suffix.as_ref().map_or_default(|s| s.0.iter());
        let cmd_name_items = self
            .word_or_name
            .as_ref()
            .map(|won| CommandAffix::Word(won.clone()));

        let mut assignments = vec![];
        let mut args: Vec<CommandArg> = vec![];
        let mut command_takes_assignments = false;

        // Capture the status change count before expansion, so we can detect
        // if expansion (e.g., command substitution) set an exit status.
        let status_change_count_before_expansion = context.shell.last_exit_status_change_count();

        for item in prefix_iter.chain(cmd_name_items.iter()).chain(suffix_iter) {
            match item {
                CommandAffix::IoRedirect(redirect) => {
                    if let Err(e) = setup_redirect(&mut context.shell, &mut params, redirect).await
                    {
                        writeln!(params.stderr(&context.shell), "error: {e}")?;
                        return Ok(ExecutionResult::general_error().into());
                    }
                }
                CommandAffix::ProcessSubstitution(kind, subshell_command) => {
                    let (installed_fd_num, substitution_file) = setup_process_substitution(
                        &context.shell,
                        &params,
                        kind,
                        subshell_command,
                    )?;

                    params
                        .open_files
                        .set_fd(installed_fd_num, substitution_file);

                    args.push(CommandArg::String(std::format!(
                        "/dev/fd/{installed_fd_num}"
                    )));
                }
                CommandAffix::AssignmentWord(assignment, word) => {
                    if args.is_empty() {
                        // If we haven't yet seen any arguments, then this must
                        // be a proper
                        // scoped assignment. Add it to the list we're
                        // accumulating.
                        assignments.push(assignment);
                    } else if command_takes_assignments {
                        // This looks like an assignment, and the command
                        // being invoked is a
                        // well-known builtin that takes arguments that need
                        // to function like
                        // assignments (but which are processed by the
                        // builtin).
                        let expanded =
                            expand_assignment(&mut context.shell, &params, assignment).await?;
                        args.push(CommandArg::Assignment(expanded));
                    } else {
                        // This *looks* like an assignment, but it's really
                        // a string we should
                        // fully treat as a regular looking
                        // argument.
                        let mut next_args = expansion::full_expand_and_split_word(
                            &mut context.shell,
                            &params,
                            word,
                        )
                        .await?
                        .into_iter()
                        .map(CommandArg::String)
                        .collect();
                        args.append(&mut next_args);
                    }
                }
                CommandAffix::Word(arg) => {
                    let mut next_args =
                        expansion::full_expand_and_split_word(&mut context.shell, &params, arg)
                            .await?;

                    if args.is_empty()
                        && let Some(cmd_name) = next_args.first()
                    {
                        // Aliases are only expanded when `expand_aliases`
                        // is enabled; it's
                        // enabled by default for interactive shells.
                        if context.shell.options().expand_aliases
                            && let Some(alias_value) =
                                context.shell.aliases().get(cmd_name.as_str())
                        {
                            //
                            // TODO(#57): This is a total hack; aliases are
                            // supposed to be
                            // handled much earlier in the process.
                            //
                            // N.B. Tokenizing first releases our borrow of
                            // the shell's aliases,
                            // so we can take a mutable borrow of the shell
                            // to expand the words.
                            let alias_words = tokenize_alias_body(&context.shell, alias_value);
                            let mut alias_pieces =
                                expand_words(&mut context.shell, &params, alias_words).await?;

                            next_args.remove(0);
                            alias_pieces.append(&mut next_args);

                            next_args = alias_pieces;
                        }

                        // Check if we're going to be invoking a special
                        // declaration builtin.
                        // That will change how we parse and process args.
                        // (An alias with an
                        // empty body leaves us with no words at all.)
                        if let Some(first_arg) = next_args.first()
                            && context
                                .shell
                                .builtins()
                                .get(first_arg.as_str())
                                .is_some_and(|r| !r.disabled && r.declaration_builtin)
                        {
                            command_takes_assignments = true;
                        }
                    }

                    let mut next_args = next_args.into_iter().map(CommandArg::String).collect();
                    args.append(&mut next_args);
                }
            }
        }

        // If we have a command, then execute it.
        if let Some(CommandArg::String(cmd_name)) = args.first() {
            let cmd_name = cmd_name.clone();
            let mut stderr = params.stderr(&context.shell);

            let (owned_shell, parent_shell) = match context.shell {
                commands::ShellForCommand::ParentShell(shell) => (None, shell),
                commands::ShellForCommand::OwnedShell { target, parent } => (Some(target), parent),
            };

            let shell = if let Some(owned_shell) = owned_shell {
                commands::ShellForCommand::OwnedShell {
                    target: owned_shell,
                    parent: parent_shell,
                }
            } else {
                commands::ShellForCommand::ParentShell(parent_shell)
            };

            let context = PipelineExecutionContext {
                shell,
                process_group_id: context.process_group_id,
            };

            match execute_command(context, params, cmd_name, &assignments, args).await {
                Ok(result) => Ok(result),
                Err(err) => {
                    let _ = parent_shell.display_error(&mut stderr, &err);

                    let result = err.into_result(parent_shell);
                    Ok(result.into())
                }
            }
        } else {
            // No command to run; assignments must be applied to this shell.
            for assignment in assignments {
                // Apply the assignment. Don't mark as fatal - let errors be
                // handled at the program level so multiple
                // complete_commands can execute independently.
                apply_assignment(
                    assignment,
                    &mut context.shell,
                    &params,
                    ExportMode::Leave,
                    None,
                    EnvironmentScope::Global,
                )
                .await?;
            }

            // Assignment-only statements clear $_ (set to empty string).
            // This matches bash behavior where assignments don't have a "last
            // argument".
            context.shell.update_last_arg_variable(None);

            // We need to set the last exit status to indicate assignment
            // success, but only if there was no status set during
            // expansion. We use the status count captured before
            // expansion to detect if command substitution (or other
            // expansion) set an exit status.
            if status_change_count_before_expansion == context.shell.last_exit_status_change_count()
            {
                context.shell.set_last_exit_status(0);
            }

            // Return the last exit status we have; in some cases, an expansion
            // might result in a non-zero exit status stored in the shell.
            Ok(ExecutionResult::new(context.shell.last_exit_status()).into())
        }
    }
}

async fn execute_command(
    context: PipelineExecutionContext<'_, impl extensions::ShellExtensions>,
    params: ExecutionParameters,
    cmd_name: String,
    assignments: &[&ast::Assignment],
    args: Vec<CommandArg>,
) -> Result<ExecutionSpawnResult, error::Error> {
    // Run the command in a new ephemeral environment scope, for its variable
    // assignments.
    let mut scoped;
    let mut shell = match context.shell {
        commands::ShellForCommand::ParentShell(shell) => {
            // The scope is left however the command ends, even if it's
            // cancelled.
            scoped = shell.enter_scope(EnvironmentScope::Command);
            commands::ShellForCommand::ParentShell(&mut scoped)
        }
        commands::ShellForCommand::OwnedShell { mut target, parent } => {
            // The command's shell is discarded after it runs, scope and all.
            target.env_mut().push_scope(EnvironmentScope::Command);
            commands::ShellForCommand::OwnedShell { target, parent }
        }
    };

    for assignment in assignments {
        // Ensure it's tagged as exported and created in the command scope.
        apply_assignment(
            assignment,
            &mut shell,
            &params,
            ExportMode::Mark,
            Some(EnvironmentScope::Command),
            EnvironmentScope::Command,
        )
        .await?;
    }

    if shell.options().print_commands_and_arguments {
        shell
            .trace_command(
                &params,
                args.iter().map(|arg| arg.quote_for_tracing()).join(" "),
            )
            .await;
    }

    // Construct the command struct.
    let mut cmd = commands::SimpleCommand::new(shell, params, cmd_name, args);
    cmd.process_group_id = context.process_group_id;

    // Run through any pre-execution hooks as best effort.
    let _ = commands::on_preexecute(&mut cmd).await;

    // Execute
    // TODO(jobs): do we need to move self back to foreground on error here?
    cmd.execute().await
}

/// Tokenizes the body of an alias into the unexpanded words that should replace
/// the aliased command name.
///
/// This only handles alias bodies that amount to a simple sequence of words;
/// bodies containing operators (pipes, redirections, `&&`, ...) and recursive
/// expansion of chained aliases require alias substitution to happen in the
/// tokenizer instead (see issue #57).
fn tokenize_alias_body(
    shell: &Shell<impl extensions::ShellExtensions>,
    alias_value: &str,
) -> Vec<String> {
    // Tokenize the body the same way the shell would tokenize any other input
    // it's given.
    let options = shell.parser_options().tokenizer_options();

    // If we can't tokenize the body, fall back to naively splitting it on
    // whitespace.
    shrub_parser::tokenize_str_with_options(alias_value, &options).map_or_else(
        |_| {
            alias_value
                .split_ascii_whitespace()
                .map(str::to_owned)
                .collect()
        },
        |tokens| tokens.iter().map(|t| t.to_str().to_owned()).collect(),
    )
}

/// Expands the given words, with splitting enabled, yielding the fields they
/// expand to.
pub(super) async fn expand_words(
    shell: &mut Shell<impl extensions::ShellExtensions>,
    params: &ExecutionParameters,
    words: impl IntoIterator<Item = impl AsRef<str>>,
) -> Result<Vec<String>, error::Error> {
    // N.B. Expansion needs `&mut shell`, so the words have to be expanded in
    // sequence.
    let mut fields = vec![];
    for word in words {
        fields.extend(expansion::full_expand_and_split_word(shell, params, word).await?);
    }
    Ok(fields)
}
