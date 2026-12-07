//! The `shopt` option table.

use std::collections::HashMap;
use std::sync::LazyLock;

use super::ShellOptionDef;

pub(super) static SHOPT_OPTIONS: LazyLock<HashMap<&'static str, ShellOptionDef>> =
    LazyLock::new(|| {
        HashMap::from([
            (
                "autocd",
                ShellOptionDef::new(
                    |options| options.auto_cd,
                    |options, value| options.auto_cd = value,
                ),
            ),
            (
                "array_expand_once",
                ShellOptionDef::new(
                    |options| options.array_expand_once,
                    |options, value| options.array_expand_once = value,
                ),
            ),
            (
                "assoc_expand_once",
                ShellOptionDef::new(
                    |options| options.assoc_expand_once,
                    |options, value| options.assoc_expand_once = value,
                ),
            ),
            (
                "bash_source_fullpath",
                ShellOptionDef::new(
                    |options| options.bash_source_full_path,
                    |options, value| options.bash_source_full_path = value,
                ),
            ),
            (
                "cdable_vars",
                ShellOptionDef::new(
                    |options| options.cdable_vars,
                    |options, value| options.cdable_vars = value,
                ),
            ),
            (
                "cdspell",
                ShellOptionDef::new(
                    |options| options.cd_autocorrect_spelling,
                    |options, value| options.cd_autocorrect_spelling = value,
                ),
            ),
            (
                "checkhash",
                ShellOptionDef::new(
                    |options| options.check_hashtable_before_command_exec,
                    |options, value| options.check_hashtable_before_command_exec = value,
                ),
            ),
            (
                "checkjobs",
                ShellOptionDef::new(
                    |options| options.check_jobs_before_exit,
                    |options, value| options.check_jobs_before_exit = value,
                ),
            ),
            (
                "checkwinsize",
                ShellOptionDef::new(
                    |options| options.check_window_size_after_external_commands,
                    |options, value| options.check_window_size_after_external_commands = value,
                ),
            ),
            (
                "cmdhist",
                ShellOptionDef::new(
                    |options| options.save_multiline_cmds_in_history,
                    |options, value| options.save_multiline_cmds_in_history = value,
                ),
            ),
            (
                "compat31",
                ShellOptionDef::new(
                    |options| options.compat31,
                    |options, value| options.compat31 = value,
                ),
            ),
            (
                "compat32",
                ShellOptionDef::new(
                    |options| options.compat32,
                    |options, value| options.compat32 = value,
                ),
            ),
            (
                "compat40",
                ShellOptionDef::new(
                    |options| options.compat40,
                    |options, value| options.compat40 = value,
                ),
            ),
            (
                "compat41",
                ShellOptionDef::new(
                    |options| options.compat41,
                    |options, value| options.compat41 = value,
                ),
            ),
            (
                "compat42",
                ShellOptionDef::new(
                    |options| options.compat42,
                    |options, value| options.compat42 = value,
                ),
            ),
            (
                "compat43",
                ShellOptionDef::new(
                    |options| options.compat43,
                    |options, value| options.compat43 = value,
                ),
            ),
            (
                "compat44",
                ShellOptionDef::new(
                    |options| options.compat44,
                    |options, value| options.compat44 = value,
                ),
            ),
            (
                "complete_fullquote",
                ShellOptionDef::new(
                    |options| options.quote_all_metachars_in_completion,
                    |options, value| options.quote_all_metachars_in_completion = value,
                ),
            ),
            (
                "direxpand",
                ShellOptionDef::new(
                    |options| options.expand_dir_names_on_completion,
                    |options, value| options.expand_dir_names_on_completion = value,
                ),
            ),
            (
                "dirspell",
                ShellOptionDef::new(
                    |options| options.autocorrect_dir_spelling_on_completion,
                    |options, value| options.autocorrect_dir_spelling_on_completion = value,
                ),
            ),
            (
                "dotglob",
                ShellOptionDef::new(
                    |options| options.glob_matches_dotfiles,
                    |options, value| options.glob_matches_dotfiles = value,
                ),
            ),
            (
                "execfail",
                ShellOptionDef::new(
                    |options| options.exit_on_exec_fail,
                    |options, value| options.exit_on_exec_fail = value,
                ),
            ),
            (
                "expand_aliases",
                ShellOptionDef::new(
                    |options| options.expand_aliases,
                    |options, value| options.expand_aliases = value,
                ),
            ),
            (
                "extdebug",
                ShellOptionDef::new(
                    |options| options.enable_debugger,
                    |options, value| options.enable_debugger = value,
                ),
            ),
            (
                "extglob",
                ShellOptionDef::new(
                    |options| options.extended_globbing,
                    |options, value| options.extended_globbing = value,
                ),
            ),
            (
                "extquote",
                ShellOptionDef::new(
                    |options| options.extquote,
                    |options, value| options.extquote = value,
                ),
            ),
            (
                "failglob",
                ShellOptionDef::new(
                    |options| options.fail_expansion_on_globs_without_match,
                    |options, value| options.fail_expansion_on_globs_without_match = value,
                ),
            ),
            (
                "force_fignore",
                ShellOptionDef::new(
                    |options| options.force_fignore,
                    |options, value| options.force_fignore = value,
                ),
            ),
            (
                "globasciiranges",
                ShellOptionDef::new(
                    |options| options.glob_ranges_use_c_locale,
                    |options, value| options.glob_ranges_use_c_locale = value,
                ),
            ),
            (
                "globskipdots",
                ShellOptionDef::new(
                    |options| options.glob_skip_dots,
                    |options, value| options.glob_skip_dots = value,
                ),
            ),
            (
                "globstar",
                ShellOptionDef::new(
                    |options| options.enable_star_star_glob,
                    |options, value| options.enable_star_star_glob = value,
                ),
            ),
            (
                "gnu_errfmt",
                ShellOptionDef::new(
                    |options| options.errors_in_gnu_format,
                    |options, value| options.errors_in_gnu_format = value,
                ),
            ),
            (
                "histappend",
                ShellOptionDef::new(
                    |options| options.append_to_history_file,
                    |options, value| options.append_to_history_file = value,
                ),
            ),
            (
                "histreedit",
                ShellOptionDef::new(
                    |options| options.allow_reedit_failed_history_subst,
                    |options, value| options.allow_reedit_failed_history_subst = value,
                ),
            ),
            (
                "histverify",
                ShellOptionDef::new(
                    |options| options.allow_modifying_history_substitution,
                    |options, value| options.allow_modifying_history_substitution = value,
                ),
            ),
            (
                "hostcomplete",
                ShellOptionDef::new(
                    |options| options.enable_hostname_completion,
                    |options, value| options.enable_hostname_completion = value,
                ),
            ),
            (
                "huponexit",
                ShellOptionDef::new(
                    |options| options.send_sighup_to_all_jobs_on_exit,
                    |options, value| options.send_sighup_to_all_jobs_on_exit = value,
                ),
            ),
            (
                "inherit_errexit",
                ShellOptionDef::new(
                    |options| options.command_subst_inherits_errexit,
                    |options, value| options.command_subst_inherits_errexit = value,
                ),
            ),
            (
                "interactive_comments",
                ShellOptionDef::new(
                    |options| options.interactive_comments,
                    |options, value| options.interactive_comments = value,
                ),
            ),
            (
                "lastpipe",
                ShellOptionDef::new(
                    |options| options.run_last_pipeline_cmd_in_current_shell,
                    |options, value| options.run_last_pipeline_cmd_in_current_shell = value,
                ),
            ),
            (
                "lithist",
                ShellOptionDef::new(
                    |options| options.embed_newlines_in_multiline_cmds_in_history,
                    |options, value| options.embed_newlines_in_multiline_cmds_in_history = value,
                ),
            ),
            (
                "localvar_inherit",
                ShellOptionDef::new(
                    |options| options.local_vars_inherit_value_and_attrs,
                    |options, value| options.local_vars_inherit_value_and_attrs = value,
                ),
            ),
            (
                "localvar_unset",
                ShellOptionDef::new(
                    |options| options.localvar_unset,
                    |options, value| options.localvar_unset = value,
                ),
            ),
            (
                "login_shell",
                ShellOptionDef::new(
                    |options| options.login_shell,
                    |options, value| options.login_shell = value,
                ),
            ),
            (
                "mailwarn",
                ShellOptionDef::new(
                    |options| options.mail_warn,
                    |options, value| options.mail_warn = value,
                ),
            ),
            (
                "no_empty_cmd_completion",
                ShellOptionDef::new(
                    |options| options.no_empty_cmd_completion,
                    |options, value| options.no_empty_cmd_completion = value,
                ),
            ),
            (
                "nocaseglob",
                ShellOptionDef::new(
                    |options| options.case_insensitive_pathname_expansion,
                    |options, value| options.case_insensitive_pathname_expansion = value,
                ),
            ),
            (
                "nocasematch",
                ShellOptionDef::new(
                    |options| options.case_insensitive_conditionals,
                    |options, value| options.case_insensitive_conditionals = value,
                ),
            ),
            (
                "noexpand_translation",
                ShellOptionDef::new(
                    |options| options.no_expand_translation,
                    |options, value| options.no_expand_translation = value,
                ),
            ),
            (
                "nullglob",
                ShellOptionDef::new(
                    |options| options.expand_non_matching_patterns_to_null,
                    |options, value| options.expand_non_matching_patterns_to_null = value,
                ),
            ),
            (
                "patsub_replacement",
                ShellOptionDef::new(
                    |options| options.patsub_replacement,
                    |options, value| options.patsub_replacement = value,
                ),
            ),
            (
                "progcomp",
                ShellOptionDef::new(
                    |options| options.programmable_completion,
                    |options, value| options.programmable_completion = value,
                ),
            ),
            (
                "progcomp_alias",
                ShellOptionDef::new(
                    |options| options.programmable_completion_alias,
                    |options, value| options.programmable_completion_alias = value,
                ),
            ),
            (
                "promptvars",
                ShellOptionDef::new(
                    |options| options.expand_prompt_strings,
                    |options, value| options.expand_prompt_strings = value,
                ),
            ),
            (
                "restricted_shell",
                ShellOptionDef::new(
                    |options| options.restricted_shell,
                    |options, value| options.restricted_shell = value,
                ),
            ),
            (
                "shift_verbose",
                ShellOptionDef::new(
                    |options| options.shift_verbose,
                    |options, value| options.shift_verbose = value,
                ),
            ),
            (
                "sourcepath",
                ShellOptionDef::new(
                    |options| options.source_builtin_searches_path,
                    |options, value| options.source_builtin_searches_path = value,
                ),
            ),
            (
                "varredir_close",
                ShellOptionDef::new(
                    |options| options.var_redir_close,
                    |options, value| options.var_redir_close = value,
                ),
            ),
            (
                "xpg_echo",
                ShellOptionDef::new(
                    |options| options.echo_builtin_expands_escape_sequences,
                    |options, value| options.echo_builtin_expands_escape_sequences = value,
                ),
            ),
        ])
    });
