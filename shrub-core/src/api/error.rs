//! Error facilities

use std::{error, io};

use crate::{Shell, extensions, results};

mod failure;

pub use failure::Failure;

/// Unified error type for this crate. Contains just a failure for now,
/// but will be extended later with additional context.
#[derive(thiserror::Error, Debug)]
#[error("{failure}")]
pub struct Error {
    /// What failed.
    #[source]
    failure: Box<Failure>,

    /// Whether or not the error should be considered a "fatal" error that would
    /// result in abnormal exit of a non-interactive shell.
    fatal: bool,
}

/// Trait implementable by built-in commands to represent errors.
pub trait BuiltinError: error::Error + ConvertibleToExitCode + Send + Sync {
    /// Try to extract a reference to the underlying `std::io::Error`, if any.
    /// Implementations should return `None` if there is no inner I/O error.
    /// They should not attempt to *synthesize* an I/O error if one does not
    /// naturally exist.
    fn as_io_error(&self) -> Option<&io::Error> {
        None
    }
}

impl BuiltinError for Error {
    fn as_io_error(&self) -> Option<&io::Error> {
        self.as_io_error()
    }
}

/// Helper trait for converting values to exit codes.
pub trait ConvertibleToExitCode {
    /// Converts to an exit code.
    fn as_exit_code(&self) -> results::ExecutionExitCode;
}

impl<T> ConvertibleToExitCode for T
where
    results::ExecutionExitCode: for<'a> From<&'a T>,
{
    fn as_exit_code(&self) -> results::ExecutionExitCode {
        self.into()
    }
}

impl From<&io::Error> for results::ExecutionExitCode {
    fn from(io_err: &io::Error) -> Self {
        if io_err.kind() == io::ErrorKind::BrokenPipe {
            Self::BrokenPipe
        } else {
            Self::GeneralError
        }
    }
}

impl From<&Error> for results::ExecutionExitCode {
    fn from(error: &Error) -> Self {
        Self::from(&*error.failure)
    }
}

impl<T> From<T> for Error
where
    Failure: From<T>,
{
    fn from(convertible_to_failure: T) -> Self {
        Self {
            failure: Box::new(convertible_to_failure.into()),
            fatal: false,
        }
    }
}

impl Error {
    /// Marks this error as fatal.
    #[must_use]
    pub const fn into_fatal(mut self) -> Self {
        self.fatal = true;
        self
    }

    /// Returns whether or not this error is fatal.
    #[must_use]
    pub const fn is_fatal(&self) -> bool {
        self.fatal
    }

    /// Returns a reference to what failed.
    #[must_use]
    pub fn failure(&self) -> &Failure {
        &self.failure
    }

    /// Try to extract a reference to the underlying `std::io::Error`, if any.
    #[must_use]
    pub fn as_io_error(&self) -> Option<&io::Error> {
        match &*self.failure {
            Failure::IoError(io_err) => Some(io_err),
            Failure::BuiltinError(inner, _) => inner.as_io_error(),
            Failure::TildeWithoutValidHome
            | Failure::AssigningListToArrayMember
            | Failure::ConvertingAssociativeArrayToIndexedArray
            | Failure::ConvertingIndexedArrayToAssociativeArray
            | Failure::FailedSourcingFile(..)
            | Failure::NoSuchProcess
            | Failure::PermissionDenied
            | Failure::FailedToSendSignal
            | Failure::CannotAssignToSpecialParameter
            | Failure::CheckedExpansionError(..)
            | Failure::FunctionNotFound(..)
            | Failure::CommandNotFound(..)
            | Failure::BuiltinNotFound(..)
            | Failure::WorkingDirMissing(..)
            | Failure::FailedToExecuteCommand(..)
            | Failure::HistoryEventNotFound
            | Failure::Unimplemented(..)
            | Failure::UnimplementedAndTracked(..)
            | Failure::MissingScope
            | Failure::NotBetweenCommands
            | Failure::MissingScopeForNewVariable
            | Failure::UnexpectedScope {
                expected: _,
                actual: _,
            }
            | Failure::NotADirectory(..)
            | Failure::IsADirectory
            | Failure::NotArray
            | Failure::NoCurrentUser
            | Failure::InvalidRedirection
            | Failure::FailedRedirection(..)
            | Failure::EvalError(..)
            | Failure::IntParseError {
                s: _,
                int_type_name: _,
                radix: _,
                inner: _,
            }
            | Failure::TryIntParseError(..)
            | Failure::FromUtf8Error(..)
            | Failure::Utf8Error(..)
            | Failure::ReadonlyVariable
            | Failure::InvalidPattern(..)
            | Failure::RegexError(..)
            | Failure::InvalidRegexError(..)
            | Failure::BadSubstitution(..)
            | Failure::FailedToCreateChild
            | Failure::FormattingError(..)
            | Failure::ParseError(..)
            | Failure::FunctionParseError(..)
            | Failure::WordParseError(..)
            | Failure::TestCommandParseError(..)
            | Failure::BindingParseError(..)
            | Failure::TaskError(..)
            | Failure::InvalidSignal(..)
            | Failure::PlatformError(..)
            | Failure::InvalidUmask
            | Failure::OpenFileNotReadable(..)
            | Failure::OpenFileNotWritable(..)
            | Failure::BadFileDescriptor(..)
            | Failure::FailedPrintf(..)
            | Failure::PrintfInvalidUsage(..)
            | Failure::Interrupted
            | Failure::MaxFunctionCallDepthExceeded
            | Failure::TimeError(..)
            | Failure::TimeFormatError(..)
            | Failure::ArrayIndexOutOfRange(..)
            | Failure::UnhandledKeyCode(..)
            | Failure::NotSupportedOnThisPlatform(..)
            | Failure::HistoryNotEnabled
            | Failure::ExpandingUnsetVariable(..)
            | Failure::InternalError(..)
            | Failure::InvalidCompletionPosition(..)
            | Failure::NotInInteractiveSession
            | Failure::NotExecutingCommandString
            | Failure::InputTooLarge
            | Failure::CannotConvertToNativeFd
            | Failure::HistoryFileTooLargeToImport
            | Failure::TooManyOpenFiles
            | Failure::TooManyKeptDescriptors(..)
            | Failure::FunctionNameShadowsSpecialBuiltin { name: _ }
            | Failure::NoMatch(..) => None,
        }
    }

    /// Converts this error into the appropriate control flow based on the
    /// shell's current state. This centralizes the logic for determining
    /// how fatal errors should affect execution flow.
    ///
    /// # Arguments
    ///
    /// * `shell` - The shell instance, used to check interactive mode and
    ///   script call stack.
    pub fn to_control_flow(
        &self,
        shell: &Shell<impl extensions::ShellExtensions>,
    ) -> results::ExecutionControlFlow {
        if self.is_fatal() && !shell.options().interactive {
            results::ExecutionControlFlow::ExitShell
        } else {
            results::ExecutionControlFlow::Normal
        }
    }

    /// Converts this error into an execution result for the shell.
    ///
    /// # Arguments
    ///
    /// * `shell` - The shell instance, used to determine control flow.
    pub fn into_result(
        self,
        shell: &Shell<impl extensions::ShellExtensions>,
    ) -> results::ExecutionResult {
        let next_control_flow = self.to_control_flow(shell);
        let exit_code = results::ExecutionExitCode::from(&self);

        results::ExecutionResult {
            next_control_flow,
            exit_code,
        }
    }
}

/// Convenience function for returning an error for unimplemented functionality.
///
/// # Arguments
///
/// * `msg` - The message to include in the error
///
/// # Errors
///
/// Always returns [`Failure::Unimplemented`].
pub fn unimp<T>(msg: &'static str) -> Result<T, Error> {
    Err(Failure::Unimplemented(msg).into())
}

/// Convenience function for returning an error for *tracked*, unimplemented
/// functionality.
///
/// # Arguments
///
/// * `msg` - The message to include in the error
/// * `project_issue_id` - The GitHub issue ID where the implementation is
///   tracked.
///
/// # Errors
///
/// Always returns [`Failure::UnimplementedAndTracked`].
pub fn unimp_with_issue<T>(msg: &'static str, project_issue_id: u32) -> Result<T, Error> {
    Err(Failure::UnimplementedAndTracked(msg, project_issue_id).into())
}
