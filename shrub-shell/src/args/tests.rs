use std::iter;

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
