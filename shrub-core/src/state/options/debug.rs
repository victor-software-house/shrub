//! The `Debug` implementation of the runtime options.

use std::fmt;

use super::RuntimeOptions;

impl fmt::Debug for RuntimeOptions {
    #[expect(clippy::too_many_lines, reason = "one field per option")]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RuntimeOptions")
            .field(
                "export_variables_on_modification",
                &self.export_variables_on_modification,
            )
            .field(
                "notify_job_termination_immediately",
                &self.notify_job_termination_immediately,
            )
            .field(
                "exit_on_nonzero_command_exit",
                &self.exit_on_nonzero_command_exit,
            )
            .field("disable_filename_globbing", &self.disable_filename_globbing)
            .field(
                "remember_command_locations",
                &self.remember_command_locations,
            )
            .field(
                "place_all_assignment_args_in_command_env",
                &self.place_all_assignment_args_in_command_env,
            )
            .field("enable_job_control", &self.enable_job_control)
            .field("do_not_execute_commands", &self.do_not_execute_commands)
            .field(
                "real_effective_uid_mismatch",
                &self.real_effective_uid_mismatch,
            )
            .field("exit_after_one_command", &self.exit_after_one_command)
            .field(
                "treat_unset_variables_as_error",
                &self.treat_unset_variables_as_error,
            )
            .field("print_shell_input_lines", &self.print_shell_input_lines)
            .field(
                "print_commands_and_arguments",
                &self.print_commands_and_arguments,
            )
            .field("perform_brace_expansion", &self.perform_brace_expansion)
            .field(
                "disallow_overwriting_regular_files_via_output_redirection",
                &self.disallow_overwriting_regular_files_via_output_redirection,
            )
            .field(
                "shell_functions_inherit_err_trap",
                &self.shell_functions_inherit_err_trap,
            )
            .field(
                "enable_bang_style_history_substitution",
                &self.enable_bang_style_history_substitution,
            )
            .field(
                "do_not_resolve_symlinks_when_changing_dir",
                &self.do_not_resolve_symlinks_when_changing_dir,
            )
            .field(
                "shell_functions_inherit_debug_and_return_traps",
                &self.shell_functions_inherit_debug_and_return_traps,
            )
            .field("emacs_mode", &self.emacs_mode)
            .field("enable_command_history", &self.enable_command_history)
            .field("ignore_eof", &self.ignore_eof)
            .field(
                "return_last_failure_from_pipeline",
                &self.return_last_failure_from_pipeline,
            )
            .field("posix_mode", &self.posix_mode)
            .field("vi_mode", &self.vi_mode)
            .field("array_expand_once", &self.array_expand_once)
            .field("assoc_expand_once", &self.assoc_expand_once)
            .field("auto_cd", &self.auto_cd)
            .field("bash_source_full_path", &self.bash_source_full_path)
            .field("cdable_vars", &self.cdable_vars)
            .field("cd_autocorrect_spelling", &self.cd_autocorrect_spelling)
            .field(
                "check_hashtable_before_command_exec",
                &self.check_hashtable_before_command_exec,
            )
            .field("check_jobs_before_exit", &self.check_jobs_before_exit)
            .field(
                "check_window_size_after_external_commands",
                &self.check_window_size_after_external_commands,
            )
            .field(
                "save_multiline_cmds_in_history",
                &self.save_multiline_cmds_in_history,
            )
            .field("compat31", &self.compat31)
            .field("compat32", &self.compat32)
            .field("compat40", &self.compat40)
            .field("compat41", &self.compat41)
            .field("compat42", &self.compat42)
            .field("compat43", &self.compat43)
            .field("compat44", &self.compat44)
            .field(
                "quote_all_metachars_in_completion",
                &self.quote_all_metachars_in_completion,
            )
            .field(
                "expand_dir_names_on_completion",
                &self.expand_dir_names_on_completion,
            )
            .field(
                "autocorrect_dir_spelling_on_completion",
                &self.autocorrect_dir_spelling_on_completion,
            )
            .field("glob_matches_dotfiles", &self.glob_matches_dotfiles)
            .field("exit_on_exec_fail", &self.exit_on_exec_fail)
            .field("expand_aliases", &self.expand_aliases)
            .field("enable_debugger", &self.enable_debugger)
            .field("extended_globbing", &self.extended_globbing)
            .field("extquote", &self.extquote)
            .field(
                "fail_expansion_on_globs_without_match",
                &self.fail_expansion_on_globs_without_match,
            )
            .field("force_fignore", &self.force_fignore)
            .field("glob_ranges_use_c_locale", &self.glob_ranges_use_c_locale)
            .field("glob_skip_dots", &self.glob_skip_dots)
            .field("enable_star_star_glob", &self.enable_star_star_glob)
            .field("errors_in_gnu_format", &self.errors_in_gnu_format)
            .field("append_to_history_file", &self.append_to_history_file)
            .field(
                "allow_reedit_failed_history_subst",
                &self.allow_reedit_failed_history_subst,
            )
            .field(
                "allow_modifying_history_substitution",
                &self.allow_modifying_history_substitution,
            )
            .field(
                "enable_hostname_completion",
                &self.enable_hostname_completion,
            )
            .field(
                "send_sighup_to_all_jobs_on_exit",
                &self.send_sighup_to_all_jobs_on_exit,
            )
            .field(
                "command_subst_inherits_errexit",
                &self.command_subst_inherits_errexit,
            )
            .field("interactive_comments", &self.interactive_comments)
            .field(
                "run_last_pipeline_cmd_in_current_shell",
                &self.run_last_pipeline_cmd_in_current_shell,
            )
            .field(
                "embed_newlines_in_multiline_cmds_in_history",
                &self.embed_newlines_in_multiline_cmds_in_history,
            )
            .field(
                "local_vars_inherit_value_and_attrs",
                &self.local_vars_inherit_value_and_attrs,
            )
            .field("localvar_unset", &self.localvar_unset)
            .field("login_shell", &self.login_shell)
            .field("mail_warn", &self.mail_warn)
            .field("no_empty_cmd_completion", &self.no_empty_cmd_completion)
            .field(
                "case_insensitive_pathname_expansion",
                &self.case_insensitive_pathname_expansion,
            )
            .field(
                "case_insensitive_conditionals",
                &self.case_insensitive_conditionals,
            )
            .field("no_expand_translation", &self.no_expand_translation)
            .field(
                "expand_non_matching_patterns_to_null",
                &self.expand_non_matching_patterns_to_null,
            )
            .field("patsub_replacement", &self.patsub_replacement)
            .field("programmable_completion", &self.programmable_completion)
            .field(
                "programmable_completion_alias",
                &self.programmable_completion_alias,
            )
            .field("expand_prompt_strings", &self.expand_prompt_strings)
            .field("restricted_shell", &self.restricted_shell)
            .field("shift_verbose", &self.shift_verbose)
            .field(
                "source_builtin_searches_path",
                &self.source_builtin_searches_path,
            )
            .field("var_redir_close", &self.var_redir_close)
            .field(
                "echo_builtin_expands_escape_sequences",
                &self.echo_builtin_expands_escape_sequences,
            )
            .field("interactive", &self.interactive)
            .field("read_commands_from_stdin", &self.read_commands_from_stdin)
            .field("command_string_mode", &self.command_string_mode)
            .field("sh_mode", &self.sh_mode)
            .field(
                "external_cmd_leads_session",
                &self.external_cmd_leads_session,
            )
            .field(
                "kill_external_commands_on_drop",
                &self.kill_external_commands_on_drop,
            )
            .field("spawn", &self.spawn)
            .field("max_function_call_depth", &self.max_function_call_depth)
            .field("max_kept_descriptors", &self.max_kept_descriptors)
            .finish_non_exhaustive()
    }
}
