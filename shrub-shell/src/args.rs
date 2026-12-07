//! Types for shrub command-line parsing.

use std::io;
use std::io::IsTerminal;
use std::path::PathBuf;

use clap::Parser;
use clap::builder::{Styles, styling};
use indoc::indoc;

use crate::{events, productinfo};

const SHORT_DESCRIPTION: &str =
    "Bo[u]rn[e] RUsty SHell 🦀 (https://github.com/victor-software-house/shrub)";

const LONG_DESCRIPTION: &str = indoc! {r"
    shrub is a bash-compatible, Rust-implemented, POSIX-style shell.

    shrub is distributed under the terms of the MIT license. If you encounter any issues or discrepancies in behavior from bash, please report them at https://github.com/victor-software-house/shrub.

    For more information, visit https://github.com/victor-software-house/shrub."};

// The second usage form is indented to line up under the first, past clap's
// "Usage: " prefix.
const USAGE: &str = color_print::cstr!(
    // ast-grep-ignore: no-escaped-newline -- TODO(#111)
    "<bold>shrub</bold> <italics>[OPTIONS]</italics>... <italics>[SCRIPT_PATH [SCRIPT_ARGS]...]</italics>\n       <bold>shrub</bold> <italics>[OPTIONS]</italics>... -c <italics>COMMAND_STRING [NAME [ARGS]...]</italics>"
);

const VERSION: &str = const_format::concatcp!(
    productinfo::PRODUCT_VERSION,
    " (",
    productinfo::PRODUCT_GIT_VERSION,
    ")"
);

const HEADING_STANDARD_OPTIONS: &str = "Standard shell options";

const HEADING_CONFIG_OPTIONS: &str = "Configuration options";

const HEADING_UI_OPTIONS: &str = "User interface options";

const HEADING_EXPERIMENTAL_OPTIONS: &str = "*Experimental* options (unstable)";

/// Identifies the input backend to use for the shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum InputBackendName {
    /// Richest input backend, based on reedline. Not available on WASI or other
    /// wasm targets.
    Reedline,
    /// The `vt` backend's line editing, drawn with backspaces alone and listing
    /// ambiguous completions straight away: output that test harnesses can
    /// follow. Available only on Unix.
    Basic,
    /// Most minimal input backend.
    Minimal,
    /// Line editing with completion and history, drawn with VT100-style escape
    /// sequences; needs no terminal library. Available only on Unix.
    Vt,
}

/// Parsed command-line arguments for the shrub shell.
#[derive(Clone, Debug, Parser)]
#[clap(name = productinfo::PRODUCT_NAME,
       version = VERSION,
       about = SHORT_DESCRIPTION,
       long_about = LONG_DESCRIPTION,
       author,
       override_usage = USAGE,
       disable_help_flag = true,
       disable_version_flag = true,
       styles = shrub_help_styles())]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one field per command-line flag of bash and shrub"
)]
pub struct CommandLineArgs {
    /// Display usage information.
    #[clap(long = "help", action = clap::ArgAction::HelpShort)]
    pub help: Option<bool>,

    /// Display shell version.
    #[clap(long = "version", action = clap::ArgAction::Version)]
    pub version: Option<bool>,

    /// Path to TOML-based `shrub` config file (overrides default location).
    #[clap(long = "config", value_name = "FILE", help_heading = HEADING_CONFIG_OPTIONS)]
    pub config_file: Option<PathBuf>,

    /// Disable loading of TOML-based `shrub` config file.
    #[clap(long = "no-config", help_heading = HEADING_CONFIG_OPTIONS)]
    pub no_config: bool,

    /// Enable `noclobber` shell option.
    #[arg(short = 'C', help_heading = HEADING_STANDARD_OPTIONS)]
    pub disallow_overwriting_regular_files_via_output_redirection: bool,

    /// Execute the command given as the first operand and then exit.
    ///
    /// Only an input to parsing: `try_parse_from` moves the command string into
    /// `command`, which is what everything else consults.
    #[arg(short = 'c', help_heading = HEADING_STANDARD_OPTIONS)]
    pub(crate) command_string_mode: bool,

    /// The command string to run, taken from the first operand when `-c` is
    /// given. Not a clap argument itself (hence `skip`): bash parses options
    /// first and only then takes the command from the first operand, so options
    /// may sit between the two, as in `bash -c -l 'echo hi'`.
    #[arg(skip)]
    pub command: Option<String>,

    /// Enable error-on-exit behavior.
    #[clap(short = 'e', help_heading = HEADING_STANDARD_OPTIONS)]
    pub exit_on_nonzero_command_exit: bool,

    /// Disable pathname expansion (also known as filename globbing).
    #[clap(short = 'f', help_heading = HEADING_STANDARD_OPTIONS)]
    pub disable_pathname_expansion: bool,

    /// Run in interactive mode.
    #[clap(short = 'i', help_heading = HEADING_STANDARD_OPTIONS)]
    pub interactive: bool,

    /// Inherit the specified file descriptors injected by the parent process.
    #[clap(long = "inherit-fd", value_name = "FD", help_heading = HEADING_STANDARD_OPTIONS)]
    pub inherited_fds: Vec<i32>,

    /// Make shell act as if it had been invoked as a login shell.
    #[clap(short = 'l', long = "login", help_heading = HEADING_STANDARD_OPTIONS)]
    pub login: bool,

    /// Do not execute commands.
    #[clap(short = 'n', help_heading = HEADING_STANDARD_OPTIONS)]
    pub do_not_execute_commands: bool,

    /// Don't use readline for input.
    #[clap(long = "noediting", help_heading = HEADING_STANDARD_OPTIONS)]
    pub no_editing: bool,

    /// Don't process any profile/login files (`/etc/profile`,
    /// `~/.bash_profile`, `~/.bash_login`, `~/.profile`).
    #[clap(long = "noprofile", help_heading = HEADING_STANDARD_OPTIONS)]
    pub no_profile: bool,

    /// Don't process "rc" files if the shell is interactive (e.g., `~/.bashrc`,
    /// `~/.shrubrc`).
    #[clap(long = "norc", help_heading = HEADING_STANDARD_OPTIONS)]
    pub no_rc: bool,

    /// Don't inherit environment variables from the calling process.
    #[clap(long = "noenv", help_heading = HEADING_STANDARD_OPTIONS)]
    pub do_not_inherit_env: bool,

    /// Enable option (`set -o` option).
    #[clap(short = 'o', value_name = "OPTION", help_heading = HEADING_STANDARD_OPTIONS)]
    pub enabled_options: Vec<String>,

    /// Disable option (`set -o` option).
    #[clap(long = "+o", value_name = "OPTION", hide = true, help_heading = HEADING_STANDARD_OPTIONS)]
    pub disabled_options: Vec<String>,

    /// Enable `shopt` option.
    #[clap(short = 'O', value_name = "SHOPT_OPTION", help_heading = HEADING_STANDARD_OPTIONS)]
    pub enabled_shopt_options: Vec<String>,

    /// Disable `shopt` option.
    #[clap(long = "+O", value_name = "SHOPT_OPTION", hide = true, help_heading = HEADING_STANDARD_OPTIONS)]
    pub disabled_shopt_options: Vec<String>,

    /// Disable non-POSIX extensions.
    #[clap(long = "posix", help_heading = HEADING_STANDARD_OPTIONS)]
    pub posix: bool,

    /// Path to the rc file to load in interactive shells (instead of
    /// `bash.bashrc` and `~/.bashrc`).
    #[clap(long = "rcfile", alias = "init-file", value_name = "FILE", help_heading = HEADING_STANDARD_OPTIONS)]
    pub rc_file: Option<PathBuf>,

    /// Read commands from standard input.
    #[clap(short = 's', help_heading = HEADING_STANDARD_OPTIONS)]
    pub read_commands_from_stdin: bool,

    /// Run in `sh` compatibility mode, as if run as `/bin/sh`.
    #[clap(long = "sh")]
    pub sh_mode: bool,

    /// Run only one command and then exit.
    #[clap(short = 't', help_heading = HEADING_STANDARD_OPTIONS)]
    pub exit_after_one_command: bool,

    /// Treat expansion of an unset variable as an error.
    #[clap(short = 'u', help_heading = HEADING_STANDARD_OPTIONS)]
    pub treat_unset_variables_as_error: bool,

    /// Print input when it's processed.
    #[clap(short = 'v', long = "verbose", help_heading = HEADING_STANDARD_OPTIONS)]
    pub verbose: bool,

    /// Print commands as they execute.
    #[clap(short = 'x', help_heading = HEADING_STANDARD_OPTIONS)]
    pub print_commands_and_arguments: bool,

    /// Enable xtrace and configure for the given output file.
    #[clap(long = "xtrace-file", value_name = "FILE", help_heading = HEADING_UI_OPTIONS)]
    pub xtrace_file_path: Option<PathBuf>,

    /// Disable bracketed paste.
    #[clap(long = "disable-bracketed-paste", help_heading = HEADING_UI_OPTIONS)]
    pub disable_bracketed_paste: bool,

    /// Disable colorized output.
    #[clap(long = "disable-color", help_heading = HEADING_UI_OPTIONS)]
    pub disable_color: bool,

    /// Enable syntax highlighting in input.
    #[clap(long = "enable-highlighting", help_heading = HEADING_UI_OPTIONS, default_value_t = crate::entry::DEFAULT_ENABLE_HIGHLIGHTING)]
    pub enable_highlighting: bool,

    /// Enable experimental parser (not ready for use).
    #[cfg(feature = "experimental-parser")]
    #[clap(long = "experimental-parser", help_heading = HEADING_EXPERIMENTAL_OPTIONS)]
    pub experimental_parser: bool,

    /// Enable terminal integration (**experimental**).
    #[clap(long = "enable-terminal-integration", help_heading = HEADING_EXPERIMENTAL_OPTIONS)]
    pub terminal_shell_integration: bool,

    /// Enable zsh-style preexec/precmd hooks (**experimental**).
    #[clap(long = "enable-zsh-hooks", help_heading = HEADING_EXPERIMENTAL_OPTIONS)]
    pub zsh_style_hooks: bool,

    /// Input backend.
    #[clap(long = "input-backend", value_name = "BACKEND", help_heading = HEADING_UI_OPTIONS)]
    pub input_backend: Option<InputBackendName>,

    /// Load state from the given file; the saved state should be in JSON format
    /// and overrides any non-UI command-line options provided.
    #[cfg(feature = "experimental-load")]
    #[clap(long = "load", value_name = "FILE", help_heading = HEADING_EXPERIMENTAL_OPTIONS)]
    pub load_file: Option<PathBuf>,

    /// Enable debug logging for classes of tracing events.
    #[clap(long = "debug", alias = "log-enable", value_name = "EVENT", help_heading = HEADING_UI_OPTIONS)]
    pub enabled_debug_events: Vec<events::TraceEvent>,

    /// Disable logging for classes of tracing events (takes same event types as
    /// `--debug`).
    #[clap(
        long = "disable-event",
        alias = "log-disable",
        value_name = "EVENT",
        hide_possible_values = true,
        help_heading = HEADING_UI_OPTIONS
    )]
    pub disabled_events: Vec<events::TraceEvent>,

    /// Path and arguments for script to execute (optional).
    #[clap(
        trailing_var_arg = true,
        allow_hyphen_values = false,
        value_name = "SCRIPT_PATH [SCRIPT_ARGS]..."
    )]
    pub script_args: Vec<String>,
}

impl CommandLineArgs {
    /// Returns a `CommandLineArgs` with all clap-defined default values.
    ///
    /// This is useful for detecting which CLI arguments were explicitly
    /// provided vs. which retained their default values (e.g., for config
    /// file merging).
    ///
    /// # Panics
    ///
    /// Panics if clap cannot parse the program name alone, which would mean an
    /// argument was declared required without a default.
    #[must_use]
    pub fn default_values() -> Self {
        // Parse with just the program name to get all defaults.
        // This won't fail because all arguments have defaults or are optional.
        #[expect(
            clippy::expect_used,
            reason = "every argument has a default or is optional, so the program name alone parses"
        )]
        Self::try_parse_from([String::from("shrub")]).expect("parsing defaults should never fail")
    }

    /// Returns whether the shell will read its commands from standard input, as
    /// opposed to running a command given with `-c` or a script named on
    /// the command line.
    ///
    /// This is the single source of truth for that question; it decides which
    /// shell mode `entry::run_in_shell` enters, whether `$-` reports `s`,
    /// whether the shell can be interactive, and which input backend gets
    /// selected.
    #[must_use]
    pub const fn will_read_commands_from_stdin(&self) -> bool {
        if self.command.is_some() {
            // -c supplies the command.
            false
        } else if self.read_commands_from_stdin {
            // -s makes any non-option arguments positional parameters, not a
            // script to run.
            true
        } else {
            // Otherwise the first non-option argument, if any, names a script
            // to run.
            self.script_args.is_empty()
        }
    }

    /// Returns whether or not the arguments indicate that the shell should run
    /// in interactive mode.
    #[must_use]
    pub fn is_interactive(&self) -> bool {
        // If -i is provided, then that overrides any further consideration; it
        // forces interactive mode.
        if self.interactive {
            return true;
        }

        // Running a -c command or a named script is not interactive.
        if !self.will_read_commands_from_stdin() {
            return false;
        }

        // If *either* stdin or stderr is not a terminal, then we're not in
        // interactive mode.
        if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
            return false;
        }

        // In all other cases, we assume interactive mode.
        true
    }
}

/// Returns clap styling to be used for command-line help.
#[doc(hidden)]
fn shrub_help_styles() -> Styles {
    Styles::styled()
        .header(
            styling::AnsiColor::Yellow.on_default()
                | styling::Effects::BOLD
                | styling::Effects::UNDERLINE,
        )
        .usage(styling::AnsiColor::Green.on_default() | styling::Effects::BOLD)
        .literal(styling::AnsiColor::Magenta.on_default() | styling::Effects::BOLD)
        .placeholder(styling::AnsiColor::Cyan.on_default())
}

#[cfg(test)]
// ast-grep-ignore: inline-test-module -- TODO(#111)
mod tests {
    use std::iter;

    use super::*;

    #[test]
    fn test_default_values() {
        let args = CommandLineArgs::default_values();
        // Verify some basic defaults
        assert!(!args.interactive);
        assert!(!args.login);
        assert!(args.command.is_none());
        assert_eq!(args.script_args, Vec::<String>::new());
    }

    #[test]
    fn test_will_read_commands_from_stdin() {
        // (arguments, whether commands will be read from stdin)
        let cases = [
            (vec![], true),
            (vec!["-i"], true),
            (vec!["-c", "echo hi"], false),
            (vec!["-c", "echo hi", "name"], false),
            // `-i` forces an interactive shell, but `-c` still supplies the
            // commands.
            (vec!["-i", "-c", "echo hi"], false),
            // `-c` is a plain flag; the command string is the first non-option
            // argument.
            (vec!["-cl", "echo hi"], false),
            (vec!["-c", "-l", "echo hi"], false),
            (vec!["script.sh"], false),
            (vec!["-i", "script.sh"], false),
            // `-s` claims the script slot, so trailing words are positional
            // parameters.
            (vec!["-s"], true),
            (vec!["-s", "myarg"], true),
            (vec!["-i", "-s", "myarg"], true),
            (vec!["-si", "myarg"], true),
            // `--` in option position is consumed as the end-of-options marker.
            (vec!["--", "script.sh"], false),
            (vec!["-s", "--", "myarg"], true),
        ];

        for (args, expected) in cases {
            // NOTE: This deliberately goes through the crate's own
            // `try_parse_from` (which takes `String`s) and not
            // `clap::Parser::try_parse_from`; only the former
            // applies shrub's `--` handling, so only the former sees what the
            // shell sees.
            let parsed = CommandLineArgs::try_parse_from(
                iter::once("shrub")
                    .chain(args.iter().copied())
                    .map(String::from),
            )
            .expect("arguments should parse");
            assert_eq!(
                parsed.will_read_commands_from_stdin(),
                expected,
                "for arguments: {args:?}"
            );
        }
    }
}
