use shrub_core::interfaces::{Key, KeyAction, KeyBindings as _, KeySequence, KeyStroke};

use super::*;

fn ctrl(c: char) -> KeyStroke {
    KeyStroke {
        control: true,
        ..Key::Character(c).into()
    }
}

async fn bind(reader: &LineReader, keys: Vec<KeyStroke>, action: KeyAction) {
    reader
        .bindings
        .lock()
        .await
        .bind(KeySequence::Strokes(keys), action)
        .unwrap();
}

async fn bind_command(reader: &LineReader, keys: Vec<KeyStroke>, command: &str) {
    bind(reader, keys, KeyAction::ShellCommand(command.to_owned())).await;
}

async fn define_macro(reader: &LineReader, keys: Vec<KeyStroke>, target: &[u8]) {
    reader
        .bindings
        .lock()
        .await
        .define_macro(
            KeySequence::Strokes(keys),
            KeySequence::Bytes(vec![target.to_vec()]),
        )
        .unwrap();
}

#[tokio::test]
async fn starts_with_the_line_a_bound_command_left() {
    let mut reader = reader();
    reader.next_line = Some(("echo x".to_owned(), 4));
    let (outcome, _) = read(&mut reader, &shell().await, b"y\r").await;
    assert_eq!(outcome, input("echoy x\n"));
}

#[tokio::test]
async fn runs_commands_bound_to_keys_with_the_line_set_aside() {
    let mut reader = reader();
    bind_command(&reader, vec![ctrl('x')], "cmd").await;
    let shell = shell().await;

    let (outcome, drawn) = read(&mut reader, &shell, b"ab\x02\x18").await;
    assert_eq!(outcome, Outcome::Bound("cmd".to_owned()));
    assert_eq!(reader.bound_line, Some(("ab".to_owned(), 1)));
    assert_eq!(shown(&drawn), (vec![], (0, 0)));
}

// The line's erased while the command runs, then drawn again where it
// was, below what the command wrote, if anything, and the rest
// of the prompt.
#[rstest]
#[case::nothing_written("", &["info", "$ ab"])]
#[case::output_written("out\n", &["info", "out", "$ ab"])]
#[tokio::test]
async fn redraws_the_line_in_place_after_a_bound_command(
    #[case] written: &str,
    #[case] rows: &[&str],
) {
    let shell = shell().await;
    let prompt = indoc! {"
        info
        $ "};

    let mut reader = reader();
    bind_command(&reader, vec![ctrl('x')], "cmd").await;
    let (outcome, mut drawn) = read_with(&mut reader, &shell, prompt, vec![bytes(b"ab\x18")]).await;
    assert_eq!(outcome, Outcome::Bound("cmd".to_owned()));

    drawn.push_str(written);
    reader.next_line = reader.bound_line.take();
    let (outcome, redrawn) = read_with(&mut reader, &shell, prompt, vec![bytes(b"\r")]).await;
    drawn.push_str(&redrawn);
    assert_eq!(outcome, input("ab\n"));
    assert_eq!(shown(&drawn).0, rows);
}

#[tokio::test]
async fn redraws_the_line_below_after_a_bound_command_without_cursor_addressing() {
    let shell = shell().await;
    let prompt = indoc! {"
        info
        $ "};

    // Without cursor addressing, the line's left as it was, and drawn
    // afresh below.
    let mut reader = basic_reader();
    bind_command(&reader, vec![ctrl('x')], "cmd").await;
    let (_, mut drawn) = read_with(&mut reader, &shell, prompt, vec![bytes(b"ab\x18")]).await;
    reader.next_line = reader.bound_line.take();
    let (_, redrawn) = read_with(&mut reader, &shell, prompt, vec![bytes(b"\r")]).await;
    drawn.push_str(&redrawn);
    assert_eq!(
        drawn,
        indoc! {"
            info
            $ ab
            info
            $ ab
        "}
    );
}

#[tokio::test]
async fn runs_bound_commands_on_continuation_lines() {
    let mut reader = reader();
    bind_command(&reader, vec![ctrl('x')], "cmd").await;
    let shell = shell().await;

    // The command sees just the line it was run from, and the program goes
    // on from there once it's run.
    let (outcome, mut drawn) = read(&mut reader, &shell, b"if true; then\rf\x18").await;
    assert_eq!(outcome, Outcome::Bound("cmd".to_owned()));
    assert_eq!(reader.bound_line, Some(("f".to_owned(), 1)));

    reader.next_line = Some(("fi".to_owned(), 2));
    let (outcome, redrawn) = read(&mut reader, &shell, b"\r").await;
    drawn.push_str(&redrawn);
    assert_eq!(
        outcome,
        input(indoc! {"
            if true; then
            fi
        "})
    );
    assert_eq!(shown(&drawn).0, ["$ if true; then", "> fi"]);

    // What follows is a new program.
    let (outcome, _) = read(&mut reader, &shell, b"x\r").await;
    assert_eq!(outcome, input("x\n"));
}

#[tokio::test]
async fn bound_commands_end_a_search_and_run() {
    let mut reader = reader();
    bind_command(&reader, vec![ctrl('x')], "cmd").await;
    let (outcome, _) = read_with(
        &mut reader,
        &shell_with_history(&["echo one"]).await,
        "$ ",
        vec![bytes(b"\x12one\x18")],
    )
    .await;
    assert_eq!(outcome, Outcome::Bound("cmd".to_owned()));
    assert_eq!(reader.bound_line, Some(("echo one".to_owned(), 5)));
}

#[tokio::test]
async fn performs_functions_bound_to_keys() {
    let mut reader = reader();
    bind(
        &reader,
        vec![ctrl('x')],
        KeyAction::DoInputFunction(InputFunction::BeginningOfLine),
    )
    .await;
    // A function this backend doesn't perform leaves the key doing nothing.
    bind(
        &reader,
        vec![ctrl('t')],
        KeyAction::DoInputFunction(InputFunction::Undo),
    )
    .await;
    // A key bound to self-insert types itself.
    bind(
        &reader,
        vec![ctrl('v')],
        KeyAction::DoInputFunction(InputFunction::SelfInsert),
    )
    .await;

    let (outcome, _) = read(&mut reader, &shell().await, b"bc\x18a\x05\x14\x16\r").await;
    assert_eq!(outcome, input("abc\n"));
}

#[tokio::test]
async fn binds_keys_that_send_the_same_bytes_as_others() {
    let mut reader = reader();
    // `bind '"\C-]": ...'`, and a key readline knows as Ctrl-H, not
    // Backspace.
    bind_command(&reader, vec![ctrl(']')], "bracket").await;
    bind(
        &reader,
        vec![ctrl('h')],
        KeyAction::DoInputFunction(InputFunction::BeginningOfLine),
    )
    .await;
    let shell = shell().await;

    let (outcome, _) = read(&mut reader, &shell, b"\x1d").await;
    assert_eq!(outcome, Outcome::Bound("bracket".to_owned()));
    let (outcome, _) = read(&mut reader, &shell, b"bc\x08a\x7f\r").await;
    assert_eq!(outcome, input("bc\n"));
}

#[tokio::test]
async fn expands_macros() {
    let mut reader = reader();
    define_macro(&reader, vec![ctrl('x')], b"hi").await;
    // A macro of keys that send escape sequences.
    define_macro(&reader, vec![ctrl('o')], b"\x1b[H").await;

    let (outcome, _) = read(&mut reader, &shell().await, b"\x18 there\x0f>\r").await;
    assert_eq!(outcome, input(">hi there\n"));
}

#[tokio::test]
async fn stops_expanding_a_macro_that_expands_to_itself() {
    let mut reader = reader();
    define_macro(&reader, vec![ctrl('x')], b"\x18").await;
    let (outcome, _) = read(&mut reader, &shell().await, b"\x18a\r").await;
    assert_eq!(outcome, input("a\n"));
}

#[tokio::test]
async fn limits_how_deep_macros_expand_not_how_often() {
    let mut reader = reader();
    define_macro(&reader, vec![ctrl('x')], b"a").await;
    let keys = [vec![0x18; 150], b"\r".to_vec()].concat();
    let (outcome, _) = read(&mut reader, &shell().await, keys).await;
    assert_eq!(outcome, input(&format!("{}\n", "a".repeat(150))));
}

#[tokio::test]
async fn waits_for_the_rest_of_a_bound_sequence() {
    let mut reader = reader();
    reader
        .bindings
        .lock()
        .await
        .bind(
            KeySequence::Bytes(vec![b"\x18".to_vec(), b"e".to_vec()]),
            KeyAction::ShellCommand("edit".to_owned()),
        )
        .unwrap();
    reader
        .bindings
        .lock()
        .await
        .bind(
            KeySequence::Bytes(vec![b"\x18".to_vec(), b"\x18".to_vec(), b"x".to_vec()]),
            KeyAction::ShellCommand("long".to_owned()),
        )
        .unwrap();
    let shell = shell().await;

    let (outcome, _) = read(&mut reader, &shell, b"\x18e").await;
    assert_eq!(outcome, Outcome::Bound("edit".to_owned()));

    // Keys that turn out not to be a bound sequence take effect as usual.
    let (outcome, _) = read(&mut reader, &shell, b"\x18z\r").await;
    assert_eq!(outcome, input("z\n"));

    // When a longer sequence falls through, what follows its first key may
    // still be bound.
    let (outcome, _) = read(&mut reader, &shell, b"\x18\x18e").await;
    assert_eq!(outcome, Outcome::Bound("edit".to_owned()));
}

#[tokio::test]
async fn waits_a_little_when_bound_keys_also_start_a_longer_sequence() {
    let mut reader = reader();
    bind_command(&reader, vec![ctrl('x')], "short").await;
    bind_command(&reader, vec![ctrl('x'), ctrl('e')], "long").await;
    let shell = shell().await;

    let read_chunks =
        async |reader: &mut LineReader, chunks| read_with(reader, &shell, "$ ", chunks).await.0;
    assert_eq!(
        read_chunks(&mut reader, vec![bytes(b"\x18\x05")]).await,
        Outcome::Bound("long".to_owned())
    );
    assert_eq!(
        read_chunks(&mut reader, vec![bytes(b"\x18"), bytes(b"\x05")]).await,
        Outcome::Bound("long".to_owned())
    );
    assert_eq!(
        read_chunks(&mut reader, vec![bytes(b"\x18"), Chunk::Pause]).await,
        Outcome::Bound("short".to_owned())
    );
    // A key that doesn't continue the sequence comes after the shorter
    // one's command.
    assert_eq!(
        read_chunks(&mut reader, vec![bytes(b"\x18z\r")]).await,
        Outcome::Bound("short".to_owned())
    );
}
