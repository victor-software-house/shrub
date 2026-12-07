//! Module defining the builder for creating shell instances.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::SystemTime;
use std::{fmt, mem};

pub use shell_builder::State as ShellBuilderState;

use super::Shell;
use crate::parser::ParserImpl;
use crate::shell::KeyBindingsHelper;
use crate::tasks::ShellTasks;
use crate::{
    ProfileLoadBehavior, RcLoadBehavior, ShellFd, ShellVariable, builtins, callstack, completion,
    env, error, extensions, functions, jobs, openfiles, options, pathcache, traps,
};

impl<SE: extensions::ShellExtensions, S: shell_builder::IsComplete> ShellBuilder<SE, S> {
    /// Returns a new shell instance created with the options provided. Runs any
    /// configuration loading as well.
    ///
    /// # Errors
    ///
    /// - An I/O error if the working directory is not given and the current
    ///   directory cannot be determined.
    /// - An error from initializing the shell's environment, such as inheriting
    ///   variables or setting the built-in ones.
    /// - Any error from [`Shell::load_config`], unless both profile and rc
    ///   loading are skipped.
    pub async fn build(self) -> Result<Shell<SE>, error::Error> {
        let mut options = self.build_settings();

        let profile = mem::take(&mut options.profile);
        let rc = mem::take(&mut options.rc);

        // Construct the shell.
        let mut shell = Shell::new(options)?;

        // Load profiles/configuration (and then history), unless skipped.
        // Callers that skip both are expected to call `load_config`
        // themselves before needing history.
        if !profile.skip() || !rc.skip() {
            shell.load_config(&profile, &rc).await?;
        }

        Ok(shell)
    }
}

impl<SE: extensions::ShellExtensions, S: shell_builder::State> ShellBuilder<SE, S> {
    /// Add a disabled option
    pub fn disable_option(mut self, option: impl Into<String>) -> Self {
        self.disabled_options.push(option.into());
        self
    }

    /// Add an enabled option
    pub fn enable_option(mut self, option: impl Into<String>) -> Self {
        self.enabled_options.push(option.into());
        self
    }

    /// Add many disabled options
    pub fn disable_options(mut self, options: impl IntoIterator<Item: Into<String>>) -> Self {
        self.disabled_options
            .extend(options.into_iter().map(Into::into));
        self
    }

    /// Add many enabled options
    pub fn enable_options(mut self, options: impl IntoIterator<Item: Into<String>>) -> Self {
        self.enabled_options
            .extend(options.into_iter().map(Into::into));
        self
    }

    /// Add a disabled shopt option
    pub fn disable_shopt_option(mut self, option: impl Into<String>) -> Self {
        self.disabled_shopt_options.push(option.into());
        self
    }

    /// Add an enabled shopt option
    pub fn enable_shopt_option(mut self, option: impl Into<String>) -> Self {
        self.enabled_shopt_options.push(option.into());
        self
    }

    /// Add many disabled shopt options
    pub fn disable_shopt_options(mut self, options: impl IntoIterator<Item: Into<String>>) -> Self {
        self.disabled_shopt_options
            .extend(options.into_iter().map(Into::into));
        self
    }

    /// Add many enabled shopt options
    pub fn enable_shopt_options(mut self, options: impl IntoIterator<Item: Into<String>>) -> Self {
        self.enabled_shopt_options
            .extend(options.into_iter().map(Into::into));
        self
    }

    /// Add a single builtin registration
    pub fn builtin(mut self, name: impl Into<String>, reg: builtins::Registration<SE>) -> Self {
        self.builtins.insert(name.into(), reg);
        self
    }

    /// Add many builtin registrations
    pub fn builtins(
        mut self,
        builtins: impl IntoIterator<Item = (String, builtins::Registration<SE>)>,
    ) -> Self {
        self.builtins.extend(builtins);
        self
    }

    /// Adds a single variable to be initialized in the shell.
    pub fn var(mut self, name: impl Into<String>, variable: ShellVariable) -> Self {
        self.vars.insert(name.into(), variable);
        self
    }
}

/// Options for creating a new shell.
#[derive(Default, bon::Builder)]
#[builder(
    builder_type(
        name = ShellBuilder,
        doc {
        /// Builder for [Shell]
    }),
    finish_fn(
        name = build_settings,
        vis = "pub(self)",
    ),
    start_fn(
        vis = "pub(self)"
    )
)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one public field per independent switch a shell starts with"
)]
pub struct CreateOptions<SE: extensions::ShellExtensions = extensions::DefaultShellExtensions> {
    /// Disabled options.
    #[builder(field)]
    pub disabled_options: Vec<String>,
    /// Enabled options.
    #[builder(field)]
    pub enabled_options: Vec<String>,
    /// Disabled shopt options.
    #[builder(field)]
    pub disabled_shopt_options: Vec<String>,
    /// Enabled shopt options.
    #[builder(field)]
    pub enabled_shopt_options: Vec<String>,
    /// Registered builtins.
    #[builder(field)]
    pub builtins: HashMap<String, builtins::Registration<SE>>,
    /// Provides a set of variables to be initialized in the shell. If present,
    /// they are assigned *after* inherited or well-known variables are set
    /// (when applicable).
    #[builder(field)]
    pub vars: HashMap<String, ShellVariable>,
    /// Error behavior implementation.
    #[builder(default)]
    pub error_formatter: SE::ErrorFormatter,
    /// Disallow overwriting regular files via output redirection.
    #[builder(default)]
    pub disallow_overwriting_regular_files_via_output_redirection: bool,
    /// Do not execute commands.
    #[builder(default)]
    pub do_not_execute_commands: bool,
    /// Exit after one command.
    #[builder(default)]
    pub exit_after_one_command: bool,
    /// Whether the shell is interactive.
    #[builder(default)]
    pub interactive: bool,
    /// Whether the shell is a login shell.
    #[builder(default)]
    pub login: bool,
    /// Whether to skip using a readline-like interface for input.
    #[builder(default)]
    pub no_editing: bool,
    /// System profile loading behavior.
    #[builder(default)]
    pub profile: ProfileLoadBehavior,
    /// Rc file loading behavior.
    #[builder(default)]
    pub rc: RcLoadBehavior,
    /// Whether to skip inheriting environment variables from the calling
    /// process.
    #[builder(default)]
    pub do_not_inherit_env: bool,
    /// Whether to skip initializing well-known variables.
    #[builder(default)]
    pub skip_well_known_vars: bool,
    /// Provides a set of initial open files to be tracked by the shell.
    #[builder(default)]
    pub fds: HashMap<ShellFd, openfiles::OpenFile>,
    /// Whether to launch external commands as session leaders.
    #[builder(default)]
    pub external_cmd_leads_session: bool,
    /// Whether externally spawned commands should be killed when their spawning
    /// shell is dropped. Defaults to `false` (children outlive the shell, as a
    /// real shell requires); enable for embedded shells, where a surviving
    /// child leaks and can hold the shell's output pipe open past teardown.
    #[builder(default)]
    pub kill_external_commands_on_drop: bool,
    /// Initial working dir for the shell. If left unspecified, will be
    /// populated from the host environment.
    pub working_dir: Option<PathBuf>,
    /// Whether the shell is in POSIX compliance mode.
    #[builder(default)]
    pub posix: bool,
    /// Whether to print commands and arguments as they are read.
    #[builder(default)]
    pub print_commands_and_arguments: bool,
    /// Whether commands are being read from stdin.
    #[builder(default)]
    pub read_commands_from_stdin: bool,
    /// The name of the shell.
    pub shell_name: Option<String>,
    /// Base positional arguments for the shell (not including the shell name).
    pub shell_args: Option<Vec<String>>,
    /// Optionally provides a display string describing the version and variant
    /// of the shell.
    pub shell_product_display_str: Option<String>,
    /// Whether to run in maximal POSIX sh compatibility mode.
    #[builder(default)]
    pub sh_mode: bool,
    /// Whether to treat expansion of unset variables as an error.
    #[builder(default)]
    pub treat_unset_variables_as_error: bool,
    /// Whether to enable error-on-exit behavior.
    #[builder(default)]
    pub exit_on_nonzero_command_exit: bool,
    /// Whether to disable pathname expansion.
    #[builder(default)]
    pub disable_pathname_expansion: bool,
    /// Whether to print verbose output.
    #[builder(default)]
    pub verbose: bool,
    /// Parser implementation to use.
    #[builder(default)]
    pub parser: ParserImpl,
    /// Whether the shell is in command string mode (-c).
    #[builder(default)]
    pub command_string_mode: bool,
    /// Maximum function call depth.
    pub max_function_call_depth: Option<usize>,
    /// The most file descriptors above standard error that the shell keeps
    /// across commands; see [`options::RuntimeOptions::max_kept_descriptors`].
    /// `None` takes [`options::DEFAULT_MAX_KEPT_DESCRIPTORS`]; an embedder that
    /// wants no cap sets the runtime option to `None` after building.
    pub max_kept_descriptors: Option<usize>,
    /// Key bindings helper for the shell to use.
    pub key_bindings: Option<KeyBindingsHelper>,
    /// Shrub implementation version.
    pub shell_version: Option<String>,
}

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
