use std::io::Cursor;
use std::sync::Arc;

use indoc::indoc;
use tokio::sync::Mutex;

use super::*;

async fn test_shell_ref() -> crate::ShellRef {
    Arc::new(Mutex::new(
        shrub_core::Shell::builder().build().await.unwrap(),
    ))
}

fn test_prompt() -> InteractivePrompt {
    InteractivePrompt {
        prompt: String::from("$ "),
        alt_side_prompt: String::new(),
        continuation_prompt: String::from("> "),
    }
}

/// Reads one program from `input`, returning what the backend accumulated.
async fn read_program(input: &str) -> ReadResult {
    let shell_ref = test_shell_ref().await;
    let mut reader = Cursor::new(input.as_bytes());

    MinimalInputBackend::read_program_from(&shell_ref, None, &mut reader, &mut Vec::new()).unwrap()
}

async fn assert_reads(input: &str, expected: &str) {
    let actual = match read_program(input).await {
        ReadResult::Input(s) => format!("Input({s:?})"),
        ReadResult::BoundCommand(s) => format!("BoundCommand({s:?})"),
        ReadResult::Eof => String::from("Eof"),
        ReadResult::Interrupted => String::from("Interrupted"),
    };

    assert_eq!(
        actual,
        format!("Input({expected:?})"),
        "for input {input:?}"
    );
}

#[tokio::test]
async fn stops_at_a_complete_program() {
    assert_reads(
        indoc! {"
            echo one
            echo two
        "},
        indoc! {"
            echo one
        "},
    )
    .await;
}

#[tokio::test]
async fn accumulates_until_complete() {
    assert_reads(
        indoc! {"
            true &&
            echo yes
        "},
        indoc! {"
            true &&
            echo yes
        "},
    )
    .await;
    assert_reads(
        indoc! {"
            if true
            then
            echo yes
            fi
            echo after
        "},
        indoc! {"
            if true
            then
            echo yes
            fi
        "},
    )
    .await;
    assert_reads(
        indoc! {"
            cat <<EOF
            body
            EOF
        "},
        indoc! {"
            cat <<EOF
            body
            EOF
        "},
    )
    .await;
    assert_reads(
        indoc! {r"
            echo a\
            b
        "},
        indoc! {r"
            echo a\
            b
        "},
    )
    .await;
}

#[tokio::test]
async fn returns_incomplete_input_at_end_of_input() {
    // Truncated mid-construct: hand it over anyway so the parser reports
    // the error.
    assert_reads(
        indoc! {"
            if true
            then
        "},
        indoc! {"
            if true
            then
        "},
    )
    .await;
}

#[tokio::test]
async fn reports_end_of_input_when_there_is_nothing_to_read() {
    assert!(matches!(read_program("").await, ReadResult::Eof));
}

#[tokio::test]
async fn displays_a_continuation_prompt_for_each_extra_line() {
    let shell_ref = test_shell_ref().await;
    let prompt = test_prompt();
    let mut prompts = Vec::new();

    MinimalInputBackend::read_program_from(
        &shell_ref,
        Some(&prompt),
        &mut Cursor::new(
            indoc! {b"
                if true
                then
                echo hi
                fi
            "}
            .as_slice(),
        ),
        &mut prompts,
    )
    .unwrap();

    assert_eq!(String::from_utf8(prompts).unwrap(), "$ > > > ");
}

#[tokio::test]
async fn displays_no_prompts_without_one_to_display() {
    let shell_ref = test_shell_ref().await;
    let mut prompts = Vec::new();

    MinimalInputBackend::read_program_from(
        &shell_ref,
        None,
        &mut Cursor::new(
            indoc! {b"
                if true
                then
                echo hi
                fi
            "}
            .as_slice(),
        ),
        &mut prompts,
    )
    .unwrap();

    assert_eq!(prompts, Vec::<u8>::new());
}
