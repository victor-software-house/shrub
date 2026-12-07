//! Execution support for shell.

use std::fs::File;
use std::io;
use std::io::{BufReader, ErrorKind, Read};
use std::iter::empty;
use std::path::Path;

use shrub_parser::ast::{ArithmeticExpr, Program};

use crate::arithmetic::Evaluatable as _;
use crate::exec::interp::Execute as _;
use crate::extensions::ShellExtensions;
use crate::{
    ExecutionControlFlow, ExecutionParameters, ExecutionResult, ProcessGroupPolicy, SourceOrigin,
    callstack, error, openfiles, trace_categories,
};

impl<SE: ShellExtensions> crate::Shell<SE> {
    /// Returns the default execution parameters for this shell.
    pub fn default_exec_params(&self) -> ExecutionParameters {
        let mut params = ExecutionParameters::default();

        params.process_group_policy = if self.options.enable_job_control {
            ProcessGroupPolicy::NewProcessGroup
        } else {
            ProcessGroupPolicy::SameProcessGroup
        };

        params
    }

    pub(in crate::shell) async fn source_if_exists(
        &mut self,
        path: impl AsRef<Path>,
        params: &ExecutionParameters,
    ) -> Result<bool, error::Error> {
        let path = path.as_ref();
        if path.exists() {
            self.source_script(path, empty::<String>(), params).await?;
            Ok(true)
        } else {
            tracing::debug!("skipping non-existent file: {}", path.display());
            Ok(false)
        }
    }

    /// Source the given file as a shell script, returning the execution result.
    ///
    /// # Arguments
    ///
    /// * `path` - The path to the file to source.
    /// * `args` - The arguments to pass to the script as positional parameters.
    /// * `params` - Execution parameters.
    ///
    /// # Errors
    ///
    /// - [`crate::error::Failure::FailedSourcingFile`] if the file cannot be
    ///   opened or is a directory.
    pub async fn source_script<S: Into<String>, P: AsRef<Path>, I: Iterator<Item = S>>(
        &mut self,
        path: P,
        args: I,
        params: &ExecutionParameters,
    ) -> Result<ExecutionResult, error::Error> {
        self.parse_and_execute_script_file(
            path.as_ref(),
            args,
            params,
            callstack::ScriptInvocation::Source,
        )
        .await
    }

    /// Parse and execute the given file as a shell script, returning the
    /// execution result.
    ///
    /// # Arguments
    ///
    /// * `path` - The path to the file to source.
    /// * `args` - The arguments to pass to the script as positional parameters.
    /// * `params` - Execution parameters.
    /// * `invocation` - How the script is being called.
    async fn parse_and_execute_script_file<
        S: Into<String>,
        P: AsRef<Path>,
        I: Iterator<Item = S>,
    >(
        &mut self,
        path: P,
        args: I,
        params: &ExecutionParameters,
        invocation: callstack::ScriptInvocation,
    ) -> Result<ExecutionResult, error::Error> {
        let path = path.as_ref();
        tracing::debug!("sourcing: {}", path.display());

        let mut options = File::options();
        options.read(true);

        let opened_file: openfiles::OpenFile = self
            .open_file(&options, path, params)
            .map_err(|e| error::Failure::FailedSourcingFile(path.to_owned(), e))?;

        if opened_file.is_dir() {
            return Err(error::Failure::FailedSourcingFile(
                path.to_owned(),
                io::Error::from(ErrorKind::IsADirectory),
            )
            .into());
        }

        let source_origin = SourceOrigin::from(path.to_owned());

        let mut result = self
            .source_file(opened_file, &source_origin, args, params, invocation)
            .await?;

        // Handle control flow at script execution boundary. If execution
        // completed with a `return`, we need to clear it since it's
        // already been "used". All other control flow types are
        // preserved.
        if matches!(
            result.next_control_flow,
            ExecutionControlFlow::ReturnFromFunctionOrScript
        ) {
            result.next_control_flow = ExecutionControlFlow::Normal;
        }

        Ok(result)
    }

    /// Source the given file as a shell script, returning the execution result.
    ///
    /// # Arguments
    ///
    /// * `file` - The file to source.
    /// * `source_origin` - Information about the source of the script.
    /// * `args` - The arguments to pass to the script as positional parameters.
    /// * `params` - Execution parameters.
    /// * `invocation` - How the script is being called.
    async fn source_file<F: Read, S: Into<String>, I: Iterator<Item = S>>(
        &mut self,
        file: F,
        source_origin: &SourceOrigin,
        args: I,
        params: &ExecutionParameters,
        invocation: callstack::ScriptInvocation,
    ) -> Result<ExecutionResult, error::Error> {
        let mut reader = BufReader::new(file);
        let mut parser = shrub_parser::Parser::new(&mut reader, &self.parser_options());

        tracing::debug!(target: trace_categories::PARSE, "Parsing sourced file: {}", source_origin.source);
        let parse_result = parser.parse_program();

        let script_positional_args = args.map(Into::into);

        self.enter_script(invocation, source_origin, script_positional_args)
            .run_parsed_result(parse_result, source_origin, params)
            .await
    }

    /// Executes the given string as a shell program, returning the resulting
    /// exit status.
    ///
    /// # Arguments
    ///
    /// * `command` - The command to execute.
    /// * `source_origin` - Information about the source of the command text.
    /// * `params` - Execution parameters.
    ///
    /// # Errors
    ///
    /// Parse and execution errors are not returned. They are displayed on the
    /// shell's stderr and folded into the exit status of the returned result.
    pub async fn run_string<S: Into<String>>(
        &mut self,
        command: S,
        source_origin: &SourceOrigin,
        params: &ExecutionParameters,
    ) -> Result<ExecutionResult, error::Error> {
        let parse_result = self.parse_string(command);
        self.run_parsed_result(parse_result, source_origin, params)
            .await
    }

    /// Executes the given command, provided to a shell executable on the
    /// command line (i.e., via `-c`).
    ///
    /// It is expected that the shell will not be used for any further execution
    /// after this command; this function will perform any necessary shell exit
    /// handling.
    ///
    /// # Arguments
    ///
    /// * `command` - The command to execute.
    ///
    /// # Errors
    ///
    /// Returns [`crate::error::Failure::NotExecutingCommandString`] if the
    /// command string frame is no longer the current call stack frame once the
    /// command finishes. Errors from the command itself are handled as in
    /// [`Self::run_string`].
    pub async fn run_dash_c_command<S: Into<String>>(
        &mut self,
        command: S,
    ) -> Result<ExecutionResult, error::Error> {
        self.start_command_string_mode();

        // Execute the command string.
        let params = self.default_exec_params();
        let source_origin = SourceOrigin::from("-c");
        let result = self.run_string(command, &source_origin, &params).await?;

        self.end_command_string_mode()?;

        // Give the shell a chance to run on-exit tasks, but ignore the result.
        let _ = self.on_exit().await;

        Ok(result)
    }

    /// Executes the given script file, returning the resulting exit status.
    ///
    /// It is expected that the shell will not be used for any further execution
    /// after this command; this function will perform any necessary shell exit
    /// handling.
    ///
    /// # Arguments
    ///
    /// * `script_path` - The path to the script file to execute.
    /// * `args` - The arguments to pass to the script as positional parameters.
    ///
    /// # Errors
    ///
    /// - [`crate::error::Failure::FailedSourcingFile`] if the file cannot be
    ///   opened or is a directory.
    /// - Errors from the script itself are reported on stderr and folded into
    ///   the returned exit status.
    pub async fn run_script<S: Into<String>, P: AsRef<Path>, I: Iterator<Item = S>>(
        &mut self,
        script_path: P,
        args: I,
    ) -> Result<ExecutionResult, error::Error> {
        let params = self.default_exec_params();
        let result = self
            .parse_and_execute_script_file(
                script_path.as_ref(),
                args,
                &params,
                callstack::ScriptInvocation::Run,
            )
            .await?;

        // Give the shell a chance to run on-exit tasks, but ignore the result.
        let _ = self.on_exit().await;

        Ok(result)
    }

    pub(crate) async fn run_parsed_result(
        &mut self,
        parse_result: Result<Program, shrub_parser::ParseError>,
        source_origin: &SourceOrigin,
        params: &ExecutionParameters,
    ) -> Result<ExecutionResult, error::Error> {
        // If parsing succeeded, run the program. If there's a parse error, it's
        // fatal (per spec).
        let result = match parse_result {
            Ok(prog) => self.run_program(prog, params).await,
            Err(parse_err) => Err(error::Error::from(error::Failure::ParseError(
                parse_err,
                source_origin.clone(),
            ))
            .into_fatal()),
        };

        // Report any errors.
        match result {
            Ok(result) => Ok(result),
            Err(err) => {
                let _ = self.display_error(&mut params.stderr(self), &err);

                let result = err.into_result(self);
                self.set_last_exit_status(result.exit_code.into());

                Ok(result)
            }
        }
    }

    /// Executes the given parsed shell program, returning the resulting exit
    /// status.
    ///
    /// # Arguments
    ///
    /// * `program` - The program to execute.
    /// * `params` - Execution parameters.
    ///
    /// # Errors
    ///
    /// Returns the error that aborts execution, such as a failed expansion or
    /// redirection. Unlike [`Self::run_string`], the error is neither displayed
    /// nor converted to an exit status.
    pub async fn run_program(
        &mut self,
        program: Program,
        params: &ExecutionParameters,
    ) -> Result<ExecutionResult, error::Error> {
        program.execute(self, params).await
    }

    /// Evaluate the given arithmetic expression, returning the result.
    ///
    /// # Errors
    ///
    /// Returns [`crate::error::Failure::EvalError`] if evaluation fails, for
    /// example on division by zero, a negative exponent, or an unset variable
    /// under `set -u`.
    pub fn eval_arithmetic(&mut self, expr: &ArithmeticExpr) -> Result<i64, error::Error> {
        Ok(expr.eval(self)?)
    }
}
