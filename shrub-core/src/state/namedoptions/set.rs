//! The `set` and `set -o` option tables.

use std::collections::HashMap;
use std::sync::LazyLock;

use super::ShellOptionDef;

pub(super) static SET_OPTIONS: LazyLock<HashMap<&'static str, ShellOptionDef>> =
    LazyLock::new(|| {
        HashMap::from([
            (
                "a",
                ShellOptionDef::new(
                    |options| options.export_variables_on_modification,
                    |options, value| options.export_variables_on_modification = value,
                ),
            ),
            (
                "b",
                ShellOptionDef::new(
                    |options| options.notify_job_termination_immediately,
                    |options, value| options.notify_job_termination_immediately = value,
                ),
            ),
            (
                "c",
                ShellOptionDef::new(
                    |options| options.command_string_mode,
                    |options, value| options.command_string_mode = value,
                ),
            ),
            (
                "e",
                ShellOptionDef::new(
                    |options| options.exit_on_nonzero_command_exit,
                    |options, value| options.exit_on_nonzero_command_exit = value,
                ),
            ),
            (
                "f",
                ShellOptionDef::new(
                    |options| options.disable_filename_globbing,
                    |options, value| options.disable_filename_globbing = value,
                ),
            ),
            (
                "h",
                ShellOptionDef::new(
                    |options| options.remember_command_locations,
                    |options, value| options.remember_command_locations = value,
                ),
            ),
            (
                "i",
                ShellOptionDef::new(
                    |options| options.interactive,
                    |options, value| options.interactive = value,
                ),
            ),
            (
                "k",
                ShellOptionDef::new(
                    |options| options.place_all_assignment_args_in_command_env,
                    |options, value| options.place_all_assignment_args_in_command_env = value,
                ),
            ),
            (
                "m",
                ShellOptionDef::new(
                    |options| options.enable_job_control,
                    |options, value| options.enable_job_control = value,
                ),
            ),
            (
                "n",
                ShellOptionDef::new(
                    |options| options.do_not_execute_commands,
                    |options, value| options.do_not_execute_commands = value,
                ),
            ),
            (
                "p",
                ShellOptionDef::new(
                    |options| options.real_effective_uid_mismatch,
                    |options, value| options.real_effective_uid_mismatch = value,
                ),
            ),
            (
                "t",
                ShellOptionDef::new(
                    |options| options.exit_after_one_command,
                    |options, value| options.exit_after_one_command = value,
                ),
            ),
            (
                "u",
                ShellOptionDef::new(
                    |options| options.treat_unset_variables_as_error,
                    |options, value| options.treat_unset_variables_as_error = value,
                ),
            ),
            (
                "v",
                ShellOptionDef::new(
                    |options| options.print_shell_input_lines,
                    |options, value| options.print_shell_input_lines = value,
                ),
            ),
            (
                "x",
                ShellOptionDef::new(
                    |options| options.print_commands_and_arguments,
                    |options, value| options.print_commands_and_arguments = value,
                ),
            ),
            (
                "B",
                ShellOptionDef::new(
                    |options| options.perform_brace_expansion,
                    |options, value| options.perform_brace_expansion = value,
                ),
            ),
            (
                "C",
                ShellOptionDef::new(
                    |options| options.disallow_overwriting_regular_files_via_output_redirection,
                    |options, value| {
                        options.disallow_overwriting_regular_files_via_output_redirection = value;
                    },
                ),
            ),
            (
                "E",
                ShellOptionDef::new(
                    |options| options.shell_functions_inherit_err_trap,
                    |options, value| options.shell_functions_inherit_err_trap = value,
                ),
            ),
            (
                "H",
                ShellOptionDef::new(
                    |options| options.enable_bang_style_history_substitution,
                    |options, value| options.enable_bang_style_history_substitution = value,
                ),
            ),
            (
                "P",
                ShellOptionDef::new(
                    |options| options.do_not_resolve_symlinks_when_changing_dir,
                    |options, value| options.do_not_resolve_symlinks_when_changing_dir = value,
                ),
            ),
            (
                "T",
                ShellOptionDef::new(
                    |options| options.shell_functions_inherit_debug_and_return_traps,
                    |options, value| options.shell_functions_inherit_debug_and_return_traps = value,
                ),
            ),
            (
                "s",
                ShellOptionDef::new(
                    |options| options.read_commands_from_stdin,
                    |options, value| options.read_commands_from_stdin = value,
                ),
            ),
        ])
    });

pub(super) static SET_O_OPTIONS: LazyLock<HashMap<&'static str, ShellOptionDef>> =
    LazyLock::new(|| {
        HashMap::from([
            (
                "allexport",
                ShellOptionDef::new(
                    |options| options.export_variables_on_modification,
                    |options, value| options.export_variables_on_modification = value,
                ),
            ),
            (
                "braceexpand",
                ShellOptionDef::new(
                    |options| options.perform_brace_expansion,
                    |options, value| options.perform_brace_expansion = value,
                ),
            ),
            (
                "emacs",
                ShellOptionDef::new(
                    |options| options.emacs_mode,
                    |options, value| options.emacs_mode = value,
                ),
            ),
            (
                "errexit",
                ShellOptionDef::new(
                    |options| options.exit_on_nonzero_command_exit,
                    |options, value| options.exit_on_nonzero_command_exit = value,
                ),
            ),
            (
                "errtrace",
                ShellOptionDef::new(
                    |options| options.shell_functions_inherit_err_trap,
                    |options, value| options.shell_functions_inherit_err_trap = value,
                ),
            ),
            (
                "functrace",
                ShellOptionDef::new(
                    |options| options.shell_functions_inherit_debug_and_return_traps,
                    |options, value| options.shell_functions_inherit_debug_and_return_traps = value,
                ),
            ),
            (
                "hashall",
                ShellOptionDef::new(
                    |options| options.remember_command_locations,
                    |options, value| options.remember_command_locations = value,
                ),
            ),
            (
                "histexpand",
                ShellOptionDef::new(
                    |options| options.enable_bang_style_history_substitution,
                    |options, value| options.enable_bang_style_history_substitution = value,
                ),
            ),
            (
                "history",
                ShellOptionDef::new(
                    |options| options.enable_command_history,
                    |options, value| options.enable_command_history = value,
                ),
            ),
            (
                "ignoreeof",
                ShellOptionDef::new(
                    |options| options.ignore_eof,
                    |options, value| options.ignore_eof = value,
                ),
            ),
            (
                "interactive-comments",
                ShellOptionDef::new(
                    |options| options.interactive_comments,
                    |options, value| options.interactive_comments = value,
                ),
            ),
            (
                "keyword",
                ShellOptionDef::new(
                    |options| options.place_all_assignment_args_in_command_env,
                    |options, value| options.place_all_assignment_args_in_command_env = value,
                ),
            ),
            (
                "monitor",
                ShellOptionDef::new(
                    |options| options.enable_job_control,
                    |options, value| options.enable_job_control = value,
                ),
            ),
            (
                "noclobber",
                ShellOptionDef::new(
                    |options| options.disallow_overwriting_regular_files_via_output_redirection,
                    |options, value| {
                        options.disallow_overwriting_regular_files_via_output_redirection = value;
                    },
                ),
            ),
            (
                "noexec",
                ShellOptionDef::new(
                    |options| options.do_not_execute_commands,
                    |options, value| options.do_not_execute_commands = value,
                ),
            ),
            (
                "noglob",
                ShellOptionDef::new(
                    |options| options.disable_filename_globbing,
                    |options, value| options.disable_filename_globbing = value,
                ),
            ),
            ("nolog", ShellOptionDef::new(|_| false, |_, _| ())),
            (
                "notify",
                ShellOptionDef::new(
                    |options| options.notify_job_termination_immediately,
                    |options, value| options.notify_job_termination_immediately = value,
                ),
            ),
            (
                "nounset",
                ShellOptionDef::new(
                    |options| options.treat_unset_variables_as_error,
                    |options, value| options.treat_unset_variables_as_error = value,
                ),
            ),
            (
                "onecmd",
                ShellOptionDef::new(
                    |options| options.exit_after_one_command,
                    |options, value| options.exit_after_one_command = value,
                ),
            ),
            (
                "physical",
                ShellOptionDef::new(
                    |options| options.do_not_resolve_symlinks_when_changing_dir,
                    |options, value| options.do_not_resolve_symlinks_when_changing_dir = value,
                ),
            ),
            (
                "pipefail",
                ShellOptionDef::new(
                    |options| options.return_last_failure_from_pipeline,
                    |options, value| options.return_last_failure_from_pipeline = value,
                ),
            ),
            (
                "posix",
                ShellOptionDef::new(
                    |options| options.posix_mode,
                    |options, value| options.posix_mode = value,
                ),
            ),
            (
                "privileged",
                ShellOptionDef::new(
                    |options| options.real_effective_uid_mismatch,
                    |options, value| options.real_effective_uid_mismatch = value,
                ),
            ),
            (
                "verbose",
                ShellOptionDef::new(
                    |options| options.print_shell_input_lines,
                    |options, value| options.print_shell_input_lines = value,
                ),
            ),
            (
                "vi",
                ShellOptionDef::new(
                    |options| options.vi_mode,
                    |options, value| options.vi_mode = value,
                ),
            ),
            (
                "xtrace",
                ShellOptionDef::new(
                    |options| options.print_commands_and_arguments,
                    |options, value| options.print_commands_and_arguments = value,
                ),
            ),
        ])
    });
