use std::collections::VecDeque;
use std::io::ErrorKind;
use std::time::Duration;

use indoc::indoc;
use rstest::rstest;
use shrub_core::completion::{Spec, SpecName};
use shrub_core::history::Event;

use super::*;

mod bindings;
mod completion;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

/// What a test terminal sends, in turn.
enum Chunk {
    /// Bytes, arriving together.
    Bytes(Vec<u8>),
    /// A pause: nothing more arrives while the reader waits.
    Pause,
    /// A read interrupted by a signal.
    Interrupted,
}

fn bytes(input: impl AsRef<[u8]>) -> Chunk {
    Chunk::Bytes(input.as_ref().to_vec())
}

/// A terminal that sends the given chunks, and reports a width.
struct FakeTerminal {
    columns: Option<usize>,
    input: VecDeque<Chunk>,
}

impl FakeTerminal {
    fn new(input: impl IntoIterator<Item = Chunk>) -> Self {
        Self {
            columns: Some(80),
            input: input.into_iter().collect(),
        }
    }
}

impl Terminal for FakeTerminal {
    fn enable_raw_mode(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn disable_raw_mode(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn columns(&self) -> Option<usize> {
        self.columns
    }

    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while let Some(chunk) = self.input.pop_front() {
            match chunk {
                Chunk::Bytes(bytes) => {
                    let count = bytes.len().min(buf.len());
                    buf[..count].copy_from_slice(&bytes[..count]);
                    if count < bytes.len() {
                        self.input.push_front(Chunk::Bytes(bytes[count..].to_vec()));
                    }
                    return Ok(count);
                }
                Chunk::Pause => {}
                Chunk::Interrupted => {
                    return Err(ErrorKind::Interrupted.into());
                }
            }
        }
        Ok(0)
    }

    fn wait_for_input(&mut self, _timeout: Duration) -> io::Result<bool> {
        Ok(match self.input.front() {
            Some(Chunk::Pause) => {
                self.input.pop_front();
                false
            }
            Some(_) => true,
            None => false,
        })
    }
}

/// How reading a program ended, comparably.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Input(String),
    Bound(String),
    Eof,
    Interrupted,
}

impl From<ReadResult> for Outcome {
    fn from(result: ReadResult) -> Self {
        match result {
            ReadResult::Input(text) => Self::Input(text),
            ReadResult::BoundCommand(command) => Self::Bound(command),
            ReadResult::Eof => Self::Eof,
            ReadResult::Interrupted => Self::Interrupted,
        }
    }
}

fn input(text: &str) -> Outcome {
    Outcome::Input(text.to_owned())
}

fn reader() -> LineReader {
    LineReader::default()
}

fn basic_reader() -> LineReader {
    LineReader {
        style: Style::Basic,
        ..LineReader::default()
    }
}

async fn shell() -> crate::ShellRef {
    let shell = shrub_core::Shell::builder()
        .profile(shrub_core::ProfileLoadBehavior::Skip)
        .rc(shrub_core::RcLoadBehavior::Skip)
        .build()
        .await
        .unwrap();
    Arc::new(Mutex::new(shell))
}

/// A shell with the given history, oldest first.
async fn shell_with_history(entries: &[&str]) -> crate::ShellRef {
    let mut shell = shrub_core::Shell::builder()
        .interactive(true)
        .profile(shrub_core::ProfileLoadBehavior::Skip)
        .rc(shrub_core::RcLoadBehavior::Skip)
        .build()
        .await
        .unwrap();
    for entry in entries {
        shell.history_mut().unwrap().add(Event::new(*entry));
    }
    Arc::new(Mutex::new(shell))
}

/// A shell that completes the arguments of `cmd` from `words`.
async fn shell_completing(words: &str) -> crate::ShellRef {
    let shell = shell().await;
    shell.lock().await.completion_config_mut().set(
        SpecName::Command("cmd"),
        Spec {
            word_list: Some(words.to_owned()),
            ..Default::default()
        },
    );
    shell
}

/// Reads a program from the terminal sending `chunks`, with the prompt
/// `prompt`; returns how reading ended and what was drawn.
async fn read_with(
    reader: &mut LineReader,
    shell: &crate::ShellRef,
    prompt: &str,
    chunks: Vec<Chunk>,
) -> (Outcome, String) {
    let prompt = InteractivePrompt {
        prompt: prompt.to_owned(),
        continuation_prompt: "> ".to_owned(),
        ..Default::default()
    };
    let mut terminal = FakeTerminal::new(chunks);
    let mut out = vec![];
    let result = reader
        .read_program(shell, &prompt, &mut terminal, &mut out)
        .await
        .unwrap();
    (result.into(), String::from_utf8(out).unwrap())
}

/// Reads a program from `keys`, with a `$ ` prompt.
async fn read(
    reader: &mut LineReader,
    shell: &crate::ShellRef,
    keys: impl AsRef<[u8]>,
) -> (Outcome, String) {
    read_with(reader, shell, "$ ", vec![bytes(keys)]).await
}

/// Plays what was drawn on an 80-column terminal, translating newlines to
/// CR LF as terminals do in raw mode; returns the rows it then shows,
/// up to the last that isn't blank, and the cursor's row and column.
fn shown(drawn: &str) -> (Vec<String>, (u16, u16)) {
    let mut terminal = vt100::Parser::new(24, 80, 0);
    terminal.process(drawn.replace('\n', "\r\n").as_bytes());
    let screen = terminal.screen();
    let mut rows: Vec<String> = screen
        .rows(0, 80)
        .map(|row| row.trim_end().to_owned())
        .collect();
    while rows.last().is_some_and(String::is_empty) {
        rows.pop();
    }
    (rows, screen.cursor_position())
}

#[tokio::test]
async fn reads_an_edited_line() {
    let (outcome, drawn) = read(&mut reader(), &shell().await, b"ech\x01x\x05o\r").await;
    assert_eq!(outcome, input("xecho\n"));
    assert_eq!(shown(&drawn), (strings(&["$ xecho"]), (1, 0)));
}

#[tokio::test]
async fn reads_lines_until_the_program_is_complete() {
    let (outcome, drawn) = read(&mut reader(), &shell().await, b"if true\rthen :\rfi\r").await;
    assert_eq!(
        outcome,
        input(indoc! {"
            if true
            then :
            fi
        "})
    );
    assert_eq!(shown(&drawn).0, ["$ if true", "> then :", "> fi"]);
}

#[tokio::test]
async fn ends_at_the_end_of_input() {
    let shell = shell().await;
    assert_eq!(read(&mut reader(), &shell, b"").await.0, Outcome::Eof);
    assert_eq!(read(&mut reader(), &shell, b"\x04").await.0, Outcome::Eof);
    // What's been entered of an incomplete program is still run.
    assert_eq!(
        read(&mut reader(), &shell, b"if true\r").await.0,
        input("if true\n")
    );
}

#[tokio::test]
async fn ctrl_d_deletes_on_a_line_that_is_not_empty() {
    let (outcome, _) = read(&mut reader(), &shell().await, b"ab\x02\x04\r").await;
    assert_eq!(outcome, input("a\n"));
}

#[tokio::test]
async fn interrupts_leaving_the_line_marked() {
    let (outcome, drawn) = read(&mut reader(), &shell().await, b"abc\x02\x02\x03").await;
    assert_eq!(outcome, Outcome::Interrupted);
    assert_eq!(shown(&drawn), (strings(&["$ abc^C"]), (1, 0)));
}

#[tokio::test]
async fn shows_the_earlier_lines_of_a_prompt_once() {
    let prompt = indoc! {"
        \x01\x1b[1m\x02info\x01\x1b[0m\x02
        $ "};
    let (outcome, drawn) =
        read_with(&mut reader(), &shell().await, prompt, vec![bytes(b"ab\r")]).await;
    assert_eq!(outcome, input("ab\n"));
    // Without the markers of non-printing text, once on a row of its own.
    let drawn = drawn.trim_start_matches([' ', '\r']);
    assert!(drawn.starts_with("\x1b[1minfo\x1b[0m\n"), "{drawn:?}");
    assert_eq!(drawn.matches("info").count(), 1, "{drawn:?}");
}

#[tokio::test]
async fn shows_all_of_a_prompt_when_drawing_the_line_afresh() {
    let shell = shell_completing("alpha1 alpha2").await;
    let prompt = indoc! {"
        info
        $ "};

    // After listing candidates.
    let (_, drawn) = read_with(
        &mut reader(),
        &shell,
        prompt,
        vec![bytes(b"cmd alpha\t\t\r")],
    )
    .await;
    assert_eq!(
        shown(&drawn).0,
        [
            "info",
            "$ cmd alpha",
            "alpha1  alpha2",
            "info",
            "$ cmd alpha"
        ]
    );

    // After clearing the screen.
    let (_, drawn) = read_with(&mut reader(), &shell, prompt, vec![bytes(b"x\x0c\r")]).await;
    assert_eq!(shown(&drawn).0, ["info", "$ x"]);
    let (_, drawn) = read_with(&mut basic_reader(), &shell, prompt, vec![bytes(b"x\x0c\r")]).await;
    assert!(!drawn.contains('\x1b'), "{drawn:?}");
    assert_eq!(
        drawn,
        indoc! {"
            info
            $ x
            info
            $ x
        "}
    );
}

#[tokio::test]
async fn shows_control_characters_in_caret_notation() {
    let shell = shell_with_history(&[indoc! {"
        for i in 1 2
        do echo $i
        done"}])
    .await;

    // A multi-line history entry takes the row it's measured to.
    let (outcome, drawn) = read_with(&mut reader(), &shell, "$ ", vec![bytes(b"\x1b[A")]).await;
    assert_eq!(outcome, Outcome::Eof);
    assert_eq!(shown(&drawn).0, ["$ for i in 1 2^Jdo echo $i^Jdone"]);
    let (outcome, drawn) = read_with(
        &mut reader(),
        &shell,
        "$ ",
        vec![bytes(b"\x1b[A\x1b[B\x1b[A\x1b[Bx\r")],
    )
    .await;
    assert_eq!(outcome, input("x\n"));
    assert_eq!(shown(&drawn), (strings(&["$ x"]), (1, 0)));
    let (outcome, _) = read_with(&mut reader(), &shell, "$ ", vec![bytes(b"\x1b[A\r")]).await;
    assert_eq!(
        outcome,
        input(indoc! {"
            for i in 1 2
            do echo $i
            done
        "})
    );

    // Escape sequences in the line are shown, not acted on by the terminal.
    let mut reader = reader();
    reader.next_line = Some(("a\tb\x1b[31mred".to_owned(), 3));
    let (_, drawn) = read(&mut reader, &shell, b"").await;
    assert_eq!(shown(&drawn).0, ["$ a^Ib^[[31mred"]);
    assert!(!drawn.contains("\x1b[31m"), "{drawn:?}");
}

#[tokio::test]
async fn decodes_keys_split_across_reads() {
    let shell = shell().await;
    let (outcome, _) = read_with(
        &mut reader(),
        &shell,
        "$ ",
        vec![bytes(b"\xe7"), bytes(b"\x95\x8c"), bytes(b"\r")],
    )
    .await;
    assert_eq!(outcome, input("界\n"));

    // The rest of an escape sequence that arrives later is still part of
    // it.
    let (outcome, _) = read_with(
        &mut reader(),
        &shell,
        "$ ",
        vec![bytes(b"ab"), bytes(b"\x1b"), bytes(b"[D"), bytes(b"x\r")],
    )
    .await;
    assert_eq!(outcome, input("axb\n"));

    // But after a pause, Escape is the Escape key, which does nothing, and
    // what follows is typed.
    let (outcome, _) = read_with(
        &mut reader(),
        &shell,
        "$ ",
        vec![bytes(b"ab\x1b"), Chunk::Pause, bytes(b"[Dx\r")],
    )
    .await;
    assert_eq!(outcome, input("ab[Dx\n"));
    let (outcome, _) = read_with(
        &mut reader(),
        &shell,
        "$ ",
        vec![bytes(b"ab\x1bO"), Chunk::Pause, bytes(b"x\r")],
    )
    .await;
    assert_eq!(outcome, input("abx\n"));
}

#[tokio::test]
async fn doesnt_swallow_keys_after_alt_bracket() {
    let (outcome, _) = read(&mut reader(), &shell().await, b"ab\x1b[\rls\r").await;
    assert_eq!(outcome, input("ab\n"));
}

#[tokio::test]
async fn retries_interrupted_reads() {
    let (outcome, _) = read_with(
        &mut reader(),
        &shell().await,
        "$ ",
        vec![Chunk::Interrupted, bytes(b"x\r")],
    )
    .await;
    assert_eq!(outcome, input("x\n"));
}

#[tokio::test]
async fn keeps_what_was_killed_from_line_to_line() {
    let mut reader = reader();
    let shell = shell().await;
    read(&mut reader, &shell, b"echo word\x17\r").await;
    let (outcome, _) = read(&mut reader, &shell, b"\x19\r").await;
    assert_eq!(outcome, input("word\n"));
}

#[rstest]
#[case::reported_width(Some(120), 120)]
#[case::zero_width(Some(0), DEFAULT_COLUMNS)]
#[case::no_width(None, DEFAULT_COLUMNS)]
fn assumes_a_width_when_the_terminal_reports_none(
    #[case] reported: Option<usize>,
    #[case] assumed: usize,
) {
    let mut terminal = FakeTerminal::new([]);
    terminal.columns = reported;
    assert_eq!(columns(&terminal), assumed);
}

#[tokio::test]
async fn edits_a_line_of_multibyte_characters() {
    let (outcome, drawn) = read(&mut reader(), &shell().await, "é界\x02\x02x\x05!\r").await;
    assert_eq!(outcome, input("xé界!\n"));
    assert_eq!(shown(&drawn), (strings(&["$ xé界!"]), (1, 0)));
}

#[tokio::test]
async fn searches_history_for_multibyte_text() {
    let (outcome, drawn) = read_with(
        &mut reader(),
        &shell_with_history(&["échec", "naïve café", "ls"]).await,
        "$ ",
        vec![bytes("\x12café\x02!\r")],
    )
    .await;
    // The match is shown with the cursor at its start; Ctrl-B ends the
    // search and moves back a character from there.
    assert_eq!(outcome, input("naïve! café\n"));
    assert!(
        drawn.contains("(reverse-i-search)`café': naïve café"),
        "{drawn:?}"
    );
}
