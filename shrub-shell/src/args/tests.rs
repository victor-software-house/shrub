use std::iter;

use rstest::rstest;

use super::*;

#[test]
fn test_default_values() {
    let args = CommandLineArgs::defaults();
    // Verify some basic defaults
    assert!(!args.interactive);
    assert!(!args.login);
    assert!(args.command.is_none());
    assert_eq!(args.script_args, Vec::<String>::new());
}

#[rstest]
#[case::no_arguments(&[])]
#[case::interactive(&["-i"])]
// `-s` claims the script slot, so trailing words are positional
// parameters.
#[case::stdin_flag(&["-s"])]
#[case::stdin_flag_with_argument(&["-s", "myarg"])]
#[case::interactive_stdin_flag_with_argument(&["-i", "-s", "myarg"])]
#[case::combined_stdin_and_interactive_flags(&["-si", "myarg"])]
// `--` in option position is consumed as the end-of-options marker.
#[case::stdin_flag_then_double_dash(&["-s", "--", "myarg"])]
fn test_will_read_commands_from_stdin(#[case] args: &[&str]) {
    assert!(
        parse(args).will_read_commands_from_stdin(),
        "for arguments: {args:?}"
    );
}

#[rstest]
#[case::command_string(&["-c", "echo hi"])]
#[case::command_string_with_name(&["-c", "echo hi", "name"])]
// `-i` forces an interactive shell, but `-c` still supplies the
// commands.
#[case::interactive_command_string(&["-i", "-c", "echo hi"])]
// `-c` is a plain flag; the command string is the first non-option
// argument.
#[case::command_flag_in_group(&["-cl", "echo hi"])]
#[case::option_between_command_flag_and_string(&["-c", "-l", "echo hi"])]
#[case::script(&["script.sh"])]
#[case::interactive_script(&["-i", "script.sh"])]
// `--` in option position is consumed as the end-of-options marker.
#[case::double_dash_then_script(&["--", "script.sh"])]
fn test_will_not_read_commands_from_stdin(#[case] args: &[&str]) {
    assert!(
        !parse(args).will_read_commands_from_stdin(),
        "for arguments: {args:?}"
    );
}

/// Parses `args` as the arguments after the shell's name.
fn parse(args: &[&str]) -> CommandLineArgs {
    // NOTE: This deliberately goes through the crate's own
    // `try_parse_from` (which takes `String`s) and not
    // `clap::Parser::try_parse_from`; only the former
    // applies shrub's `--` handling, so only the former sees what the
    // shell sees.
    CommandLineArgs::try_parse_from(
        iter::once("shrub")
            .chain(args.iter().copied())
            .map(String::from),
    )
    .expect("arguments should parse")
}
