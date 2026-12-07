//! Running a program, a builtin or a function, and command substitution.

use std::ffi::OsStr;
use std::io;

use itertools::Itertools;
use shrub_parser::ast;
use shrub_process::{Group, Spawned, Terminal};

use super::{
    CommandArg, CommandEnvironment, ExecutionContext, compose_spawn, missing_cgroup, process_error,
};
use crate::exec::interp::{self, Execute, ProcessGroupPolicy};
use crate::extensions::ShellExtensions;
use crate::openfiles::OpenFiles;
use crate::results::ExecutionSpawnResult;
use crate::{
    ExecutionControlFlow, ExecutionExitCode, ExecutionParameters, ExecutionResult, Failure, Shell,
    builtins, error, functions, processes, sys, trace_categories,
};

pub(crate) fn execute_external_command(
    context: ExecutionContext<'_, impl ShellExtensions>,
    executable_path: &str,
    process_group_id: Option<i32>,
    argv0_override: Option<&str>,
    args: &[CommandArg],
) -> Result<ExecutionSpawnResult, error::Error> {
    // Filter out the args; we only want strings.
    let cmd_args = args
        .iter()
        .filter_map(
            |e| {
                if let CommandArg::String(s) = e { Some(s) } else { None }
            },
        )
        .collect::<Vec<_>>();

    // Before we lose ownership of the open files, figure out if stdin will be a
    // terminal.
    let child_stdin_is_terminal = context
        .try_fd(OpenFiles::STDIN_FD)
        .is_some_and(|f| f.is_terminal());

    // Figure out if we should be setting up a new process group.
    let new_pg = matches!(
        context.params.process_group_policy,
        ProcessGroupPolicy::NewProcessGroup
    );

    // Compose the request that encapsulates what we want to launch. argv[0]
    // defaults to context.command_name (the user-facing name of the command)
    // unless the caller specified an explicit override.
    let argv0 = argv0_override.unwrap_or(context.command_name.as_str());
    let spawn = compose_spawn(
        &context,
        executable_path,
        argv0,
        cmd_args.as_slice(),
        CommandEnvironment::Exported,
    )?;

    // Set up process group state.
    let (group, terminal) = if new_pg {
        if child_stdin_is_terminal && context.shell.options().external_cmd_leads_session {
            (Group::New, Terminal::LeadSession)
        } else if child_stdin_is_terminal {
            (Group::New, Terminal::TakeForeground)
        } else {
            (Group::New, Terminal::Keep)
        }
    } else if let Some(pgid) = process_group_id {
        // We need to join an established process group.
        (Group::Join(pgid), Terminal::Keep)
    } else {
        (Group::Same, Terminal::Keep)
    };
    let spawn = spawn
        .group(group)
        .terminal(terminal)
        .kill_on_drop(context.shell.options().kill_external_commands_on_drop);

    // When tracing is enabled, report.
    tracing::debug!(
        target: trace_categories::COMMANDS,
        "Spawning: cmd='{} {}'",
        spawn.program().to_string_lossy(),
        spawn.arguments().map(OsStr::to_string_lossy).join(" ")
    );

    match shrub_process::spawn(spawn) {
        Ok(Spawned {
            child,
            pid,
            process_group,
        }) => {
            if pid.is_none() {
                tracing::warn!("could not retrieve pid for child process");
            }
            Ok(ExecutionSpawnResult::StartedProcess(
                processes::ChildProcess::new(child, pid, process_group),
            ))
        }
        Err(spawn_err) => {
            if context.shell.options().interactive {
                sys::terminal::move_self_to_foreground()?;
            }

            Err(spawn_error(context, spawn_err))
        }
    }
}

/// The error for an external command whose spawn failed with `spawn_err`.
fn spawn_error(
    context: ExecutionContext<'_, impl ShellExtensions>,
    spawn_err: shrub_process::Error,
) -> error::Error {
    let not_found = matches!(
        &spawn_err,
        shrub_process::Error::Spawn(error) if error.kind() == io::ErrorKind::NotFound
    );
    if !not_found {
        return process_error(context.command_name, spawn_err);
    }

    if let Some(missing) = missing_cgroup(context.shell.options()) {
        Failure::FailedToExecuteCommand(context.command_name, missing).into()
    } else if !context.shell.working_dir().exists() {
        Failure::WorkingDirMissing(context.shell.working_dir().to_owned()).into()
    } else {
        Failure::CommandNotFound(context.command_name).into()
    }
}

pub(super) async fn execute_builtin_command<SE: ShellExtensions>(
    builtin: &builtins::Registration<SE>,
    context: ExecutionContext<'_, SE>,
    args: Vec<CommandArg>,
) -> Result<ExecutionResult, error::Error> {
    // In POSIX mode, special builtins that return errors are to be treated as
    // fatal.
    let mark_errors_fatal = builtin.special_builtin && context.shell.options().posix_mode;

    match (builtin.execute_func)(context, args).await {
        Ok(result) => Ok(result),
        Err(e) => {
            // Broken pipe errors should silently return the appropriate exit
            // code
            if let Some(io_err) = e.as_io_error()
                && io_err.kind() == io::ErrorKind::BrokenPipe
            {
                return Ok(ExecutionExitCode::from(io_err).into());
            }

            Err(if mark_errors_fatal { e.into_fatal() } else { e })
        }
    }
}

pub(crate) async fn invoke_shell_function(
    function: functions::Registration,
    mut context: ExecutionContext<'_, impl ShellExtensions>,
    args: &[CommandArg],
) -> Result<ExecutionSpawnResult, error::Error> {
    let ast::FunctionBody(body, redirects) = &function.definition().body;

    // Apply any redirects specified at function definition-time.
    if let Some(redirects) = redirects {
        for redirect in &redirects.0 {
            interp::setup_redirect(context.shell, &mut context.params, redirect).await?;
        }
    }

    let positional_args = args.iter().map(ToString::to_string);

    // Enter the function; it's left however its body ends, even if it's
    // cancelled.
    let mut shell =
        context
            .shell
            .enter_function(context.command_name.as_str(), &function, positional_args)?;

    // A function executes within the current shell process and shares its
    // caller's open files, so the parameters are passed through by shared
    // reference rather than cloned. This prevents direct mutation of the
    // caller's `ExecutionParameters` open-file table, though the function
    // may still change the shell's persistent open files via builtins (e.g.
    // `exec`).
    let result = body.execute(&mut shell, &context.params).await;

    // Leave the function: pop its frame and its local variables.
    drop(shell);

    // Get the actual execution result from the body of the function.
    let mut result = result?;

    // Handle control-flow.
    match result.next_control_flow {
        ExecutionControlFlow::BreakLoop { levels: _ }
        | ExecutionControlFlow::ContinueLoop { levels: _ } => {
            return error::unimp("break or continue returned from function invocation");
        }
        ExecutionControlFlow::ReturnFromFunctionOrScript => {
            // It's now been handled.
            result.next_control_flow = ExecutionControlFlow::Normal;
        }
        ExecutionControlFlow::Normal | ExecutionControlFlow::ExitShell => {}
    }

    Ok(result.into())
}

pub(crate) async fn invoke_command_in_subshell_and_get_output(
    shell: &mut Shell<impl ShellExtensions>,
    params: &ExecutionParameters,
    s: String,
) -> Result<String, error::Error> {
    // Instantiate a subshell to run the command in.
    let mut subshell = shell.clone();

    // Command substitutions don't inherit errexit by default. Only inherit it
    // when command_subst_inherits_errexit is enabled, otherwise disable
    // errexit in the subshell.
    if !shell.options().command_subst_inherits_errexit {
        subshell.options_mut().exit_on_nonzero_command_exit = false;
    }

    // Get our own set of parameters we can customize and use.
    let mut params = params.clone();
    params.process_group_policy = ProcessGroupPolicy::SameProcessGroup;

    // Set up pipe so we can read the output.
    let (reader, writer) = sys::pipes::pipe()?;
    params.set_fd(OpenFiles::STDOUT_FD, writer.into());

    let mut async_reader = sys::async_pipe::AsyncPipeReader::new(reader)?;

    // The subshell shares the shell's tasks. Taking them from the shell keeps
    // the subshell from being borrowed, and so held across the awaits below.
    let tasks = shell.tasks().clone();
    let cmd_join_handle = tasks.spawn(run_substitution_command(subshell, params, s));

    let output_str = async_reader.read_to_string().await?;

    // Now observe the command's completion.
    let run_result = cmd_join_handle.await?;
    let cmd_result = run_result?;

    // Store the status.
    shell.set_last_exit_status(cmd_result.exit_code.into());

    // Note: $_ is naturally isolated from the parent because we cloned the
    // shell to run the substitution.

    Ok(output_str)
}

async fn run_substitution_command(
    mut shell: Shell<impl ShellExtensions>,
    mut params: ExecutionParameters,
    command: String,
) -> Result<ExecutionResult, error::Error> {
    // Parse the string into a whole shell program.
    let parse_result = shell.parse_string(command);

    // Check for a command that is only an input redirection ("< file").
    // If detected, emulate `cat file` to stdout and return immediately.
    // If we failed to parse, then we'll fall below and handle it there.
    if let Ok(program) = &parse_result
        && let Some(redir) = try_unwrap_bare_input_redir_program(program)
    {
        interp::setup_redirect(&mut shell, &mut params, redir).await?;
        io::copy(&mut params.stdin(&shell), &mut params.stdout(&shell))?;
        return Ok(ExecutionResult::new(0));
    }

    // TODO(source-info): review this
    let source_origin = crate::SourceOrigin::from("main");

    // Handle the parse result using default shell behavior.
    shell
        .run_parsed_result(parse_result, &source_origin, &params)
        .await
}

// Detects a subshell command that consists solely of a single input redirection
// (e.g., "< file"), returning the IoRedirect when present.
fn try_unwrap_bare_input_redir_program(program: &ast::Program) -> Option<&ast::IoRedirect> {
    // We're looking for exactly one complete command...
    let [complete] = program.complete_commands.as_slice() else {
        return None;
    };

    // ...a single list item...
    let ast::CompoundList(items) = complete;
    let [item] = items.as_slice() else {
        return None;
    };

    // ...with a single pipeline (no && or || chaining)...
    let and_or = &item.0;
    if !and_or.additional.is_empty() {
        return None;
    }

    // ...not negated...
    let pipeline = &and_or.first;
    if pipeline.bang {
        return None;
    }

    // ...with a single command in the pipeline...
    let [ast::Command::Simple(simple_cmd)] = pipeline.seq.as_slice() else {
        return None;
    };

    // ...with no program word/name and no suffix...
    if simple_cmd.word_or_name.is_some() || simple_cmd.suffix.is_some() {
        return None;
    }

    // ...and exactly one prefix containing an I/O redirect...
    let prefix = simple_cmd.prefix.as_ref()?;
    let [ast::CommandAffix::IoRedirect(redir)] = prefix.0.as_slice() else {
        return None;
    };

    // ...that is a file input redirection to a filename, targeting stdin.
    match redir {
        ast::IoRedirect::File(
            fd,
            ast::IoFileRedirectOperator::Read,
            ast::IoFileRedirectTarget::Filename(..),
        ) if fd.is_none_or(|fd| fd == OpenFiles::STDIN_FD) => Some(redir),
        ast::IoRedirect::File(..)
        | ast::IoRedirect::HereDocument(..)
        | ast::IoRedirect::HereString(..)
        | ast::IoRedirect::OutputAndError(..) => None,
    }
}
