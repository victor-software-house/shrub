//! Command execution

use std::borrow::Cow;
use std::ffi::OsStr;
use std::fmt::{Debug, Display, Formatter};
use std::io::{Read, Write};
use std::ops::{Deref, DerefMut};
use std::process::Stdio;
use std::{fmt, io};

use shrub_parser::ast;
use shrub_process::Spawn;

mod environment;
mod invoke;
mod simple;
pub use self::environment::CommandEnvironment;
pub(crate) use self::invoke::{invoke_command_in_subshell_and_get_output, invoke_shell_function};
pub use self::simple::SimpleCommand;
pub(crate) use self::simple::on_preexecute;
use crate::extensions::{self, ShellExtensions};
use crate::openfiles::{OpenFile, OpenFiles};
use crate::{
    ExecutionParameters, ExecutionResult, Failure, Shell, ShellFd, error, escape, options,
    processes, sys,
};

/// Encapsulates the result of waiting for a command to complete.
pub enum CommandWaitResult {
    /// The command completed.
    CommandCompleted(ExecutionResult),
    /// The command was stopped before it completed.
    CommandStopped(ExecutionResult, processes::ChildProcess),
}

impl Debug for CommandWaitResult {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::CommandCompleted(_) => f.debug_tuple("CommandCompleted").finish_non_exhaustive(),
            Self::CommandStopped(..) => f.debug_tuple("CommandStopped").finish_non_exhaustive(),
        }
    }
}

/// Represents the context for executing a command.
pub struct ExecutionContext<'a, SE: ShellExtensions = extensions::DefaultShellExtensions> {
    /// The shell in which the command is being executed.
    pub shell: &'a mut Shell<SE>,
    /// The name of the command being executed.
    pub command_name: String,
    /// The parameters for the execution.
    pub params: ExecutionParameters,
}

impl<SE: ShellExtensions> Debug for ExecutionContext<'_, SE> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExecutionContext")
            .field("command_name", &self.command_name)
            .field("params", &self.params)
            .finish_non_exhaustive()
    }
}

impl<SE: ShellExtensions> ExecutionContext<'_, SE> {
    /// Returns the standard input file; usable with `write!` et al.
    #[must_use]
    pub fn stdin(&self) -> impl Read + 'static {
        self.params.stdin(self.shell)
    }

    /// Returns the standard output file; usable with `write!` et al.
    #[must_use]
    pub fn stdout(&self) -> impl Write + 'static {
        self.params.stdout(self.shell)
    }

    /// Returns the standard error file; usable with `write!` et al.
    #[must_use]
    pub fn stderr(&self) -> impl Write + 'static {
        self.params.stderr(self.shell)
    }

    /// Returns the file descriptor with the given number. Returns `None`
    /// if the file descriptor is not open.
    ///
    /// # Arguments
    ///
    /// * `fd` - The file descriptor number to retrieve.
    #[must_use]
    pub fn try_fd(&self, fd: ShellFd) -> Option<OpenFile> {
        self.params.try_fd(self.shell, fd)
    }

    /// Iterates over all open file descriptors.
    pub fn iter_fds(&self) -> impl Iterator<Item = (ShellFd, OpenFile)> {
        self.params.iter_fds(self.shell)
    }
}

/// An argument to a command.
#[derive(Clone, Debug)]
pub enum CommandArg {
    /// A simple string argument.
    String(String),
    /// An assignment/declaration; typically treated as a string, but will
    /// be specially handled by a limited set of built-in commands.
    Assignment(ast::Assignment),
}

impl Display for CommandArg {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::String(s) => f.write_str(s),
            Self::Assignment(a) => write!(f, "{a}"),
        }
    }
}

impl From<String> for CommandArg {
    fn from(s: String) -> Self {
        Self::String(s)
    }
}

impl From<&String> for CommandArg {
    fn from(value: &String) -> Self {
        Self::String(value.clone())
    }
}

impl CommandArg {
    const fn to_string_len_hint(&self) -> usize {
        match self {
            Self::String(s) => s.len(),
            Self::Assignment(_) => 0,
        }
    }

    pub(crate) fn quote_for_tracing(&self) -> Cow<'_, str> {
        match self {
            Self::String(s) => escape::quote_if_needed(s, escape::QuoteMode::SingleQuote),
            Self::Assignment(a) => {
                let mut s = a.name.to_string();
                let op = if a.append { "+=" } else { "=" };
                s.push_str(op);
                s.push_str(&escape::quote_if_needed(
                    a.value.to_string().as_str(),
                    escape::QuoteMode::SingleQuote,
                ));
                s.into()
            }
        }
    }
}

/// Encapsulates a possibly-owned reference to a `Shell` for command execution.
pub enum ShellForCommand<'a, SE: ShellExtensions> {
    /// The command is run in the same shell as its parent; the provided
    /// mutable reference allows modifying the parent shell.
    ParentShell(&'a mut Shell<SE>),
    /// The command is run in its own owned shell (which is also provided).
    OwnedShell {
        /// The owned shell.
        target: Box<Shell<SE>>,
        /// The parent shell.
        parent: &'a mut Shell<SE>,
    },
}

impl<SE: ShellExtensions> Debug for ShellForCommand<'_, SE> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::ParentShell(_) => f.debug_tuple("ParentShell").finish_non_exhaustive(),
            Self::OwnedShell {
                target: _,
                parent: _,
            } => f.debug_struct("OwnedShell").finish_non_exhaustive(),
        }
    }
}

impl<SE: ShellExtensions> Deref for ShellForCommand<'_, SE> {
    type Target = Shell<SE>;

    fn deref(&self) -> &Self::Target {
        match self {
            ShellForCommand::ParentShell(shell) => shell,
            ShellForCommand::OwnedShell { target, parent: _ } => target,
        }
    }
}

impl<SE: ShellExtensions> DerefMut for ShellForCommand<'_, SE> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match self {
            ShellForCommand::ParentShell(shell) => shell,
            ShellForCommand::OwnedShell { target, parent: _ } => target,
        }
    }
}

/// Composes the [`Spawn`] request that executes the given command: its name
/// and arguments, redirections, the shell's other open file descriptors, its
/// environment, and the shell's [`SpawnOptions`](crate::options::SpawnOptions).
///
/// # Arguments
///
/// * `context` - The execution context in which the command is being composed.
/// * `command_name` - The name of the command to execute.
/// * `argv0` - The value to use for `argv[0]` (may be different from the
///   command).
/// * `args` - The arguments to pass to the command.
/// * `environment` - The environment the command gets.
///
/// # Errors
///
/// Returns [`error::Failure::IoError`] if a redirected file descriptor cannot
/// be duplicated into a `Stdio` for the child (for example under descriptor
/// exhaustion), or an error if one of the shell's other open file descriptors
/// cannot be duplicated, or, on a platform that cannot map descriptors into a
/// child, [`error::Failure::NotSupportedOnThisPlatform`] when there is one.
/// A setup step the platform cannot take fails the spawn, in
/// [`shrub_process::spawn`] or [`shrub_process::exec`].
pub fn compose_spawn<S: AsRef<OsStr>, SE: ShellExtensions>(
    context: &ExecutionContext<'_, SE>,
    command_name: &str,
    argv0: &str,
    args: &[S],
    environment: CommandEnvironment,
) -> Result<Spawn, error::Error> {
    // The child gets exactly this environment.
    let env = environment.variables(context, command_name);

    // A file with no `#!` line runs with `/bin/sh`, as bash runs it.
    let mut spawn = Spawn::new(command_name)
        .sh_fallback(true)
        .arg0(argv0)
        .args(args.iter().map(AsRef::as_ref))
        .cwd(context.shell.working_dir())
        .env(env);

    // Redirect stdin, if applicable.
    match context.try_fd(OpenFiles::STDIN_FD) {
        Some(OpenFile::Stdin(_)) | None => (),
        Some(stdin_file) => {
            let as_stdio: Stdio = stdin_file.try_into()?;
            spawn = spawn.stdin(as_stdio);
        }
    }

    // Redirect stdout, if applicable.
    match context.try_fd(OpenFiles::STDOUT_FD) {
        Some(OpenFile::Stdout(_)) | None => (),
        Some(stdout_file) => {
            let as_stdio: Stdio = stdout_file.try_into()?;
            spawn = spawn.stdout(as_stdio);
        }
    }

    // Redirect stderr, if applicable.
    match context.try_fd(OpenFiles::STDERR_FD) {
        Some(OpenFile::Stderr(_)) | None => {}
        Some(stderr_file) => {
            let as_stdio: Stdio = stderr_file.try_into()?;
            spawn = spawn.stderr(as_stdio);
        }
    }

    // Map in the shell's other open files.
    let other_files = context.iter_fds().filter(|(fd, _)| {
        *fd != OpenFiles::STDIN_FD && *fd != OpenFiles::STDOUT_FD && *fd != OpenFiles::STDERR_FD
    });
    spawn = sys::commands::map_fds(spawn, other_files)?;

    // The embedder's setup steps reach every program the shell starts, and
    // every spawn path and `exec` compose their request here.
    Ok(spawn.options(context.shell.options().spawn.clone()))
}

/// The error for a [`shrub_process`] spawn or exec of `command_name` that
/// failed with `error`, where the cgroup or the working directory are not to
/// blame.
#[must_use]
pub fn process_error(command_name: String, error: shrub_process::Error) -> error::Error {
    match error {
        shrub_process::Error::Unsupported(step) => Failure::NotSupportedOnThisPlatform(step).into(),
        shrub_process::Error::FdMapping => Failure::FailedToCreateChild.into(),
        shrub_process::Error::Spawn(error) => {
            Failure::FailedToExecuteCommand(command_name, error).into()
        }
    }
}

/// Why a spawn or `exec` failed with a missing program, when the cause is a
/// missing cgroup.
///
/// The error for a spawn or `exec` that failed with
/// [`std::io::ErrorKind::NotFound`] because the cgroup that `options` name in
/// [`options::SpawnOptions::cgroup_procs`] is gone, or `None` when it is not;
/// see [`shrub_process::missing_cgroup`].
#[must_use]
pub fn missing_cgroup(options: &options::RuntimeOptions) -> Option<io::Error> {
    shrub_process::missing_cgroup(&options.spawn)
}
