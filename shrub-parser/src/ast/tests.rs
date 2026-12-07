use std::io::BufReader;

use indoc::indoc;
use insta::assert_snapshot;

use super::*;
use crate::{ParserOptions, SourcePosition, test_command};

fn parse(input: &str) -> Program {
    let reader = BufReader::new(input.as_bytes());
    let mut parser = crate::Parser::new(reader, &ParserOptions::default());
    parser.parse_program().unwrap()
}

#[test]
fn program_source_loc() {
    const INPUT: &str = indoc! {r"
            echo hi
            echo there
        "};

    let loc = parse(INPUT).location().unwrap();

    assert_eq!(
        *(loc.start),
        SourcePosition {
            line: 1,
            column: 1,
            index: 0
        }
    );
    assert_eq!(
        *(loc.end),
        SourcePosition {
            line: 2,
            column: 11,
            index: 18
        }
    );
}

#[test]
fn function_def_loc() {
    const INPUT: &str = indoc! {r"
            my_func() {
              echo hi
              echo there
            }

            my_func
        "};

    let program = parse(INPUT);

    let Command::Function(func_def) = &program.complete_commands[0].0[0].0.first.seq[0] else {
        panic!("expected function definition");
    };

    let loc = func_def.location().unwrap();

    assert_eq!(
        *(loc.start),
        SourcePosition {
            line: 1,
            column: 1,
            index: 0
        }
    );
    assert_eq!(
        *(loc.end),
        SourcePosition {
            line: 4,
            column: 2,
            index: 36
        }
    );
}

#[test]
fn simple_cmd_loc() {
    const INPUT: &str = indoc! {r"
            var=value somecmd arg1 arg2
        "};

    let program = parse(INPUT);

    let Command::Simple(cmd) = &program.complete_commands[0].0[0].0.first.seq[0] else {
        panic!("expected function definition");
    };

    let loc = cmd.location().unwrap();

    assert_eq!(
        *(loc.start),
        SourcePosition {
            line: 1,
            column: 1,
            index: 0
        }
    );
    assert_eq!(
        *(loc.end),
        SourcePosition {
            line: 1,
            column: 28,
            index: 27
        }
    );
}

#[test]
fn process_substitution_argument_display() {
    let program = parse("cat <(echo hi)");

    let Command::Simple(cmd) = &program.complete_commands[0].0[0].0.first.seq[0] else {
        panic!("expected simple command");
    };

    assert_snapshot!(cmd.to_string(), @"cat <( echo hi )");
}

#[test]
fn binary_test_display() {
    let expr = test_command::parse(&["1", "-eq", "2"]).unwrap();

    assert_snapshot!(expr.to_string(), @"1 -eq 2");
}
