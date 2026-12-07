use std::borrow::Cow;
use std::io;

use clap::Parser;
use shrub_core::commands::CommandEnvironment;
use shrub_core::{ErrorKind, ExecutionExitCode, ExecutionResult, builtins, commands, error};

use crate::command::CommandCommand;

/// Exec the provided command.
#[derive(Parser)]
pub(crate) struct ExecCommand {
    /// Pass given name as zeroth argument to command.
    #[arg(short = 'a', value_name = "NAME")]
    name_for_argv0: Option<String>,

    /// Exec command with an empty environment.
    #[arg(short = 'c')]
    empty_environment: bool,

    /// Exec command as a login shell.
    #[arg(short = 'l')]
    exec_as_login: bool,

    /// Command and args.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    args: Vec<String>,
}

impl builtins::Command for ExecCommand {
    type Error = shrub_core::Error;

    async fn execute<SE: shrub_core::ShellExtensions>(
        &self,
        context: shrub_core::ExecutionContext<'_, SE>,
    ) -> Result<ExecutionResult, Self::Error> {
        if self.args.is_empty() {
            // When no arguments are present, then there's nothing for us to
            // execute -- but we need to ensure that any
            // redirections setup for this builtin get applied to the calling
            // shell instance.
            #[expect(
                clippy::needless_collect,
                reason = "the descriptors are read before context.shell is borrowed mutably"
            )]
            let fds: Vec<_> = context.iter_fds().collect();

            context.shell.replace_open_files(fds.into_iter())?;
            return Ok(ExecutionResult::success());
        }

        // If we know we're already running in a subshell, then `exec`ing is
        // actually unsafe, since it would also replace the *parent*
        // shell instance. We instead delegate to the `command` builtin
        // to perform the execution, with an expectation of returning.
        if context.shell.is_subshell() {
            if self.empty_environment || self.exec_as_login || self.name_for_argv0.is_some() {
                return error::unimp("exec with options in subshell not yet supported");
            }

            let cmd_cmd = CommandCommand {
                command_and_args: self.args.clone(),
                ..Default::default()
            };

            return cmd_cmd.execute(context).await;
        }

        // A child checks the embedder's process counts after it joins its
        // cgroup. Here the shell's own process would join instead, and its
        // count would include every thread of the shell, so the shell is not
        // replaced while counts are set; nothing has run yet.
        if !context.shell.options().spawn.pids_limits.is_empty() {
            return Err(ErrorKind::FailedToExecuteCommand(
                self.args[0].clone(),
                io::Error::new(
                    io::ErrorKind::Unsupported,
                    "exec cannot replace a shell that checks process limits",
                ),
            )
            .into());
        }

        // The shell's own process would set the embedder's process limit,
        // soft and hard, before the exec, and would keep a hard limit it
        // cannot raise again if the exec then failed, so the shell is not
        // replaced while one is set either.
        if context.shell.options().spawn.process_limit.is_some() {
            return Err(ErrorKind::FailedToExecuteCommand(
                self.args[0].clone(),
                io::Error::new(
                    io::ErrorKind::Unsupported,
                    "exec cannot replace a shell that sets a process limit",
                ),
            )
            .into());
        }

        let mut argv0 = Cow::Borrowed(self.name_for_argv0.as_ref().unwrap_or(&self.args[0]));

        if self.exec_as_login {
            argv0 = Cow::Owned(std::format!("-{argv0}"));
        }

        let spawn = commands::compose_spawn(
            &context,
            &self.args[0],
            argv0.as_str(),
            &self.args[1..],
            if self.empty_environment {
                CommandEnvironment::Empty
            } else {
                CommandEnvironment::Exported
            },
        )?;

        let exec_error = match shrub_process::exec(spawn) {
            shrub_process::Error::Spawn(error) => error,
            other @ (shrub_process::Error::Unsupported(_) | shrub_process::Error::FdMapping) => {
                return Err(commands::process_error(self.args[0].clone(), other));
            }
        };

        if exec_error.kind() != io::ErrorKind::NotFound {
            Err(ErrorKind::from(exec_error).into())
        } else if let Some(missing) = commands::missing_cgroup(context.shell.options()) {
            Err(ErrorKind::FailedToExecuteCommand(self.args[0].clone(), missing).into())
        } else {
            Ok(ExecutionExitCode::NotFound.into())
        }
    }
}
