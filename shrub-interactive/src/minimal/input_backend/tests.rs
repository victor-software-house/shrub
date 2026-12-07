use std::io::Cursor;
use std::sync::Arc;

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
    // ast-grep-ignore: no-escaped-newline -- TODO(#111)
    assert_reads("echo one\necho two\n", "echo one\n").await;
}

#[tokio::test]
async fn accumulates_until_complete() {
    // ast-grep-ignore: no-escaped-newline -- TODO(#111)
    assert_reads("true &&\necho yes\n", "true &&\necho yes\n").await;
    assert_reads(
        // ast-grep-ignore: no-escaped-newline -- TODO(#111)
        "if true\nthen\necho yes\nfi\necho after\n",
        // ast-grep-ignore: no-escaped-newline -- TODO(#111)
        "if true\nthen\necho yes\nfi\n",
    )
    .await;
    // ast-grep-ignore: no-escaped-newline -- TODO(#111)
    assert_reads("cat <<EOF\nbody\nEOF\n", "cat <<EOF\nbody\nEOF\n").await;
    // ast-grep-ignore: no-escaped-newline -- TODO(#111)
    assert_reads("echo a\\\nb\n", "echo a\\\nb\n").await;
}

#[tokio::test]
async fn returns_incomplete_input_at_end_of_input() {
    // Truncated mid-construct: hand it over anyway so the parser reports
    // the error.
    // ast-grep-ignore: no-escaped-newline -- TODO(#111)
    assert_reads("if true\nthen\n", "if true\nthen\n").await;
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
        // ast-grep-ignore: no-escaped-newline -- TODO(#111)
        &mut Cursor::new(b"if true\nthen\necho hi\nfi\n".as_slice()),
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
        // ast-grep-ignore: no-escaped-newline -- TODO(#111)
        &mut Cursor::new(b"if true\nthen\necho hi\nfi\n".as_slice()),
        &mut prompts,
    )
    .unwrap();

    assert_eq!(prompts, Vec::<u8>::new());
}
