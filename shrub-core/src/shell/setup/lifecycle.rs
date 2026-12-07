//! Creating a shell and copying one, as a subshell or at the same level.

use std::env as std_env;

use crate::history::History;
use crate::options::RuntimeOptions;
use crate::shell::{CreateOptions, Shell};
use crate::state::wellknownvars;
use crate::tasks::ShellTasks;
use crate::{error, extensions, jobs, openfiles};

impl<SE: extensions::ShellExtensions> Clone for Shell<SE> {
    fn clone(&self) -> Self {
        self.copy_at_depth(self.depth + 1)
    }
}

impl<SE: extensions::ShellExtensions> Shell<SE> {
    /// Returns a copy of this shell's state at the same level, not as a
    /// subshell.
    ///
    /// Unlike [`Clone::clone`], the copy keeps this shell's depth:
    /// `$BASH_SUBSHELL` is unchanged, and `exec` in it replaces the process
    /// instead of running as `command`. Its job table starts empty, so a
    /// job it starts with `&` belongs to the copy alone. A caller can run a
    /// command in the copy and then keep it in place of this shell (`*shell
    /// = copy`) or drop it.
    ///
    /// Keeping the copy drops this shell's job table: `jobs`, `wait`, `fg`
    /// and `%n` in the kept shell see only the jobs the copy started. A
    /// caller that needs this shell's jobs afterwards must not replace it.
    ///
    /// The copy's tasks are its own too ([`Self::tasks`]), so aborting them
    /// stops what a command run in the copy started and nothing of this
    /// shell's.
    #[must_use]
    pub fn fork_state(&self) -> Self {
        Self {
            tasks: ShellTasks::default(),
            ..self.copy_at_depth(self.depth)
        }
    }

    /// Returns every task this shell and its subshells start; an embedder
    /// aborts them to stop a command's background jobs along with it.
    ///
    /// An abort is final, so abort the tasks of a copy made with
    /// [`Self::fork_state`] for the one command, never a shell that runs
    /// more commands.
    pub const fn tasks(&self) -> &ShellTasks {
        &self.tasks
    }

    fn copy_at_depth(&self, depth: usize) -> Self {
        Self {
            error_formatter: self.error_formatter.clone(),
            traps: self.traps.clone(),
            open_files: self.open_files.clone(),
            working_dir: self.working_dir.clone(),
            env: self.env.clone(),
            funcs: self.funcs.clone(),
            options: self.options.clone(),
            jobs: jobs::JobTable::new(),
            tasks: self.tasks.clone(),
            aliases: self.aliases.clone(),
            last_exit_status: self.last_exit_status,
            last_exit_status_change_count: self.last_exit_status_change_count,
            last_pipeline_statuses: self.last_pipeline_statuses.clone(),
            name: self.name.clone(),
            args: self.args.clone(),
            version: self.version.clone(),
            product_display_str: self.product_display_str.clone(),
            call_stack: {
                // Subshells must not inherit the parent's "currently handling
                // signal X" state; otherwise a trap handler
                // that spawns a subshell would see itself
                // as already inside that handler and skip re-entrant delivery.
                let mut cs = self.call_stack.clone();
                cs.clear_active_trap_signals();
                cs
            },
            directory_stack: self.directory_stack.clone(),
            // A subshell of a completion function (e.g. `$(compgen ...)`) is in
            // that completion too. Like a forked subshell in bash, it changes
            // only its own copy (e.g. with `compopt`), which its parent doesn't
            // see.
            completion: self.completion.clone(),
            builtins: self.builtins.clone(),
            program_location_cache: self.program_location_cache.clone(),
            last_stopwatch_time: self.last_stopwatch_time,
            last_stopwatch_offset: self.last_stopwatch_offset,
            key_bindings: self.key_bindings.clone(),
            history: self.history.clone(),
            depth,
        }
    }
}

impl<SE: extensions::ShellExtensions> Shell<SE> {
    /// Returns a new shell instance created with the given options.
    /// Does *not* load any configuration files (e.g., bashrc).
    ///
    /// # Arguments
    ///
    /// * `options` - The options to use when creating the shell.
    pub(crate) fn new(options: CreateOptions<SE>) -> Result<Self, error::Error> {
        // Compute runtime options before moving fields out of `options`.
        let runtime_options = RuntimeOptions::defaults_from(&options);

        // Instantiate the shell with some defaults.
        let mut shell = Self {
            error_formatter: options.error_formatter,
            open_files: openfiles::OpenFiles::new(),
            options: runtime_options,
            name: options.shell_name,
            args: options.shell_args.unwrap_or_default(),
            version: options.shell_version,
            product_display_str: options.shell_product_display_str,
            working_dir: options.working_dir.map_or_else(std_env::current_dir, Ok)?,
            builtins: options.builtins,
            key_bindings: options.key_bindings,
            ..Self::default()
        };

        // Add in any open files provided.
        shell.open_files.update_from(options.fds.into_iter());

        // TODO(patterns): Without this a script that sets extglob will fail
        // because we parse the entire script with the same settings.
        shell.options.extended_globbing = true;

        // If requested, seed parameters from environment.
        if !options.do_not_inherit_env {
            wellknownvars::inherit_env_vars(&mut shell)?;
        }

        // If requested, set well-known variables.
        if !options.skip_well_known_vars {
            wellknownvars::init_well_known_vars(&mut shell)?;
        }

        // Set any provided variables.
        for (var_name, var_value) in options.vars {
            shell.env.set_global(var_name, var_value)?;
        }

        // Set up history, if relevant. The history file itself is loaded later,
        // once startup files have run, since they may change HISTFILE.
        if shell.options.enable_command_history {
            shell.history = Some(History::default());
        }

        Ok(shell)
    }
}
