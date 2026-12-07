//! Module defining the builder for creating shell instances.

use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;
use std::time::SystemTime;

use self::creation::shell_builder;
pub use self::creation::shell_builder::State as ShellBuilderState;
pub use self::creation::{CreateOptions, ShellBuilder};
use super::Shell;
use crate::parser::ParserImpl;
use crate::tasks::ShellTasks;
use crate::{
    callstack, completion, env, extensions, functions, jobs, openfiles, options, pathcache, traps,
};

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "the builder has one setter per creation switch, and each takes the switch's value"
)]
mod creation;

impl<SE: extensions::ShellExtensions> fmt::Debug for CreateOptions<SE> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CreateOptions")
            .field("disabled_options", &self.disabled_options)
            .field("enabled_options", &self.enabled_options)
            .field("disabled_shopt_options", &self.disabled_shopt_options)
            .field("enabled_shopt_options", &self.enabled_shopt_options)
            .field("vars", &self.vars)
            .field(
                "disallow_overwriting_regular_files_via_output_redirection",
                &self.disallow_overwriting_regular_files_via_output_redirection,
            )
            .field("do_not_execute_commands", &self.do_not_execute_commands)
            .field("exit_after_one_command", &self.exit_after_one_command)
            .field("interactive", &self.interactive)
            .field("login", &self.login)
            .field("no_editing", &self.no_editing)
            .field("profile", &self.profile)
            .field("rc", &self.rc)
            .field("do_not_inherit_env", &self.do_not_inherit_env)
            .field("skip_well_known_vars", &self.skip_well_known_vars)
            .field("fds", &self.fds)
            .field(
                "external_cmd_leads_session",
                &self.external_cmd_leads_session,
            )
            .field(
                "kill_external_commands_on_drop",
                &self.kill_external_commands_on_drop,
            )
            .field("working_dir", &self.working_dir)
            .field("posix", &self.posix)
            .field(
                "print_commands_and_arguments",
                &self.print_commands_and_arguments,
            )
            .field("read_commands_from_stdin", &self.read_commands_from_stdin)
            .field("shell_name", &self.shell_name)
            .field("shell_args", &self.shell_args)
            .field("shell_product_display_str", &self.shell_product_display_str)
            .field("sh_mode", &self.sh_mode)
            .field(
                "treat_unset_variables_as_error",
                &self.treat_unset_variables_as_error,
            )
            .field(
                "exit_on_nonzero_command_exit",
                &self.exit_on_nonzero_command_exit,
            )
            .field(
                "disable_pathname_expansion",
                &self.disable_pathname_expansion,
            )
            .field("verbose", &self.verbose)
            .field("parser", &self.parser)
            .field("command_string_mode", &self.command_string_mode)
            .field("max_function_call_depth", &self.max_function_call_depth)
            .field("max_kept_descriptors", &self.max_kept_descriptors)
            .field("shell_version", &self.shell_version)
            .finish_non_exhaustive()
    }
}

impl<SE: extensions::ShellExtensions> Default for Shell<SE> {
    fn default() -> Self {
        Self {
            error_formatter: SE::ErrorFormatter::default(),
            traps: traps::TrapHandlerConfig::default(),
            open_files: openfiles::OpenFiles::default(),
            working_dir: PathBuf::default(),
            env: env::ShellEnvironment::default(),
            funcs: functions::FunctionEnv::default(),
            options: options::RuntimeOptions::default(),
            jobs: jobs::JobManager::default(),
            tasks: ShellTasks::default(),
            aliases: HashMap::default(),
            last_exit_status: 0,
            last_exit_status_change_count: 0,
            last_pipeline_statuses: vec![0],
            depth: 0,
            name: None,
            args: vec![],
            version: None,
            product_display_str: None,
            call_stack: callstack::CallStack::new(),
            directory_stack: vec![],
            completion: completion::State::default(),
            builtins: HashMap::default(),
            program_location_cache: pathcache::PathCache::default(),
            last_stopwatch_time: SystemTime::now(),
            last_stopwatch_offset: 0,
            parser_impl: ParserImpl::default(),
            key_bindings: None,
            history: None,
        }
    }
}

impl Shell {
    /// Create an instance of [Shell] using the builder syntax
    pub fn builder() -> ShellBuilder<extensions::DefaultShellExtensions, shell_builder::Empty> {
        CreateOptions::builder()
    }

    /// Create an instance of [Shell] using the builder syntax, with custom
    /// extensions.
    pub fn builder_with_extensions<SE: extensions::ShellExtensions>()
    -> ShellBuilder<SE, shell_builder::Empty> {
        CreateOptions::builder()
    }
}
