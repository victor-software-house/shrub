use std::str;

use rstest::rstest;

use super::*;

/// Returns a terminal `columns` wide to play what's drawn on.
fn terminal(columns: usize) -> vt100::Parser {
    vt100::Parser::new(24, u16::try_from(columns).unwrap(), 0)
}

/// Plays `output` on `terminal`, translating newlines to CR LF, as
/// terminals do in raw mode.
fn play(terminal: &mut vt100::Parser, output: &[u8]) {
    let output = str::from_utf8(output).unwrap().replace('\n', "\r\n");
    terminal.process(output.as_bytes());
}

/// Returns the rows `terminal` shows, up to the last that isn't blank, and
/// the cursor's row and column.
fn shown(terminal: &vt100::Parser) -> (Vec<String>, (usize, usize)) {
    let screen = terminal.screen();
    let mut rows: Vec<String> = screen
        .rows(0, screen.size().1)
        .map(|row| row.trim_end().to_owned())
        .collect();
    while rows.last().is_some_and(String::is_empty) {
        rows.pop();
    }
    let (row, column) = screen.cursor_position();
    (rows, (usize::from(row), usize::from(column)))
}

/// Starts lines below output that didn't end with a newline, and where
/// output that did end with one left the cursor.
#[rstest]
#[case::nothing("", &["$ ab"])]
#[case::a_finished_line("done\n", &["done", "$ ab"])]
#[case::one_char("h", &["h", "$ ab"])]
#[case::an_unfinished_line("hello", &["hello", "$ ab"])]
#[case::a_row_but_one_column("1234567", &["1234567", "$ ab"])]
#[case::a_full_row("12345678", &["12345678", "$ ab"])]
fn starts_lines_on_their_own_rows(
    #[case] output: &str,
    #[case] expected: &[&str],
) -> io::Result<()> {
    const COLUMNS: usize = 8;
    let mut terminal = terminal(COLUMNS);
    play(&mut terminal, output.replace('\n', "\r\n").as_bytes());

    let mut out = vec![];
    VtRenderer::start_on_own_row(&mut out, COLUMNS)?;
    VtRenderer::default().draw(&mut out, "$ ", "ab", 2, COLUMNS)?;
    play(&mut terminal, &out);

    let (rows, _) = shown(&terminal);
    assert_eq!(rows, expected, "after {output:?}");
    Ok(())
}

/// Draws `text` after a prompt on a narrow screen, as a sequence of edits,
/// and checks the screen and cursor after each.
#[test]
fn redraws_in_place_across_wrapped_rows() -> io::Result<()> {
    const COLUMNS: usize = 5;
    let prompt = "\x01\x1b[1m\x02$\x1b[0m ";
    let mut terminal = terminal(COLUMNS);
    let mut renderer = VtRenderer::default();

    // Each step is the text, the cursor's position in it, and the cursor's
    // expected row and column.
    let mut draws = |text: &str, cursor: usize, row: usize, column: usize| -> io::Result<()> {
        let mut out = vec![];
        renderer.draw(&mut out, prompt, text, cursor, COLUMNS)?;
        play(&mut terminal, &out);

        let (rows, position) = shown(&terminal);
        assert_eq!(
            rows.concat(),
            format!("$ {text}").trim_end(),
            "drawing {text:?}"
        );
        assert_eq!(position, (row, column), "drawing {text:?}");
        Ok(())
    };
    draws("", 0, 0, 2)?;
    draws("abc", 3, 1, 0)?;
    draws("abcdefg", 7, 1, 4)?;
    draws("abcdefgh", 8, 2, 0)?;
    draws("abcdefgh", 1, 0, 3)?;
    draws("abcd", 4, 1, 1)?;
    draws("a", 0, 0, 2)?;

    // Finishing leaves the line and moves to a fresh row.
    let mut out = vec![];
    renderer.finish(&mut out, prompt, "abcdefgh", COLUMNS)?;
    play(&mut terminal, &out);
    let (rows, position) = shown(&terminal);
    assert_eq!(rows.concat(), "$ abcdefgh");
    assert_eq!(position, (2, 0));

    Ok(())
}

/// Returns the cell where a terminal that's `columns` wide draws the char
/// after `before`, wrapping as it does if that char doesn't fit on the
/// row. For a char that takes no cells (e.g., a combining accent), it's
/// the cell where the next char that does would go.
fn cell_after(before: &str, next: char, columns: usize) -> (usize, usize) {
    let probe = if next.width().unwrap_or(0) == 0 { 'X' } else { next };
    let mut terminal = terminal(columns);
    play(&mut terminal, format!("{before}{probe}").as_bytes());

    // The probe is the last thing written, so it's in the last cell in use.
    let screen = terminal.screen();
    let (rows, cols) = screen.size();
    (0..rows)
        .flat_map(|row| (0..cols).map(move |col| (row, col)))
        .rfind(|&(row, col)| {
            screen
                .cell(row, col)
                .is_some_and(|cell| cell.has_contents() && !cell.is_wide_continuation())
        })
        .map(|(row, col)| (usize::from(row), usize::from(col)))
        .unwrap()
}

/// A prompt of narrow chars.
const NARROW_PROMPT: &str = "$ ";

/// A prompt that starts with a wide char.
const WIDE_PROMPT: &str = "界> ";

/// A prompt with escape sequences that take no room, marked as readline
/// marks them.
const STYLED_PROMPT: &str = "\x01\x1b[1m\x02$\x1b[0m ";

/// Draws lines of wide, narrow, and combining chars on narrow terminals,
/// with the cursor at each char in turn, and checks against a terminal
/// emulator that the line shows in full and the cursor is on the char
/// it's at: where the terminal draws that char, which for a wide char
/// that doesn't fit on what's left of a row is the start of the next.
#[rstest]
#[case::wide_after_narrow("abc界d")]
#[case::only_wide("界界界界")]
#[case::wide_between_narrow("a界b界c")]
#[case::combining_accent("e\u{301}界x")]
#[case::wide_and_long("日本語のテキスト")]
fn places_the_cursor_on_wide_and_combining_chars_across_rows(
    #[case] text: &str,
    #[values(NARROW_PROMPT, WIDE_PROMPT, STYLED_PROMPT)] prompt: &str,
    #[values(3, 4, 5, 6, 7, 8, 9)] columns: usize,
) -> io::Result<()> {
    let mut renderer = VtRenderer::default();
    let mut terminal = terminal(columns);
    let shown_prompt = visible_text(prompt);
    let case = format!("{prompt:?} {text:?} in {columns} columns");
    // The rows lose the spaces at their ends, including the
    // prompt's when what follows it wraps;
    // the texts have none of their own.
    let expected = format!("{shown_prompt}{text}").replace(' ', "");
    let without_spaces = |rows: &[String]| rows.concat().replace(' ', "");

    let boundaries = text.char_indices().map(|(i, _)| i).chain([text.len()]);
    for cursor in boundaries {
        let mut out = vec![];
        renderer.draw(&mut out, prompt, text, cursor, columns)?;
        play(&mut terminal, &out);

        let (rows, position) = shown(&terminal);
        assert_eq!(without_spaces(&rows), expected, "{case}");
        let (head, tail) = text.split_at(cursor);
        let before = format!("{shown_prompt}{head}");
        let next = tail.chars().next().unwrap_or('X');
        assert_eq!(
            position,
            cell_after(&before, next, columns),
            "{case}, cursor at {cursor}"
        );
    }

    // Finishing leaves the line in place, and the cursor at the
    // start of the row after it.
    let mut out = vec![];
    renderer.finish(&mut out, prompt, text, columns)?;
    play(&mut terminal, &out);
    let (rows, position) = shown(&terminal);
    assert_eq!(without_spaces(&rows), expected, "{case}");
    assert_eq!(position, (rows.len(), 0), "{case}");
    Ok(())
}

/// Draws lines in turn with backspaces alone, and checks that the terminal
/// shows each, with the cursor in place, however it differs from the last:
/// shorter, longer, changed mid-line, with chars that take two cells or
/// none, or with a different prompt.
#[test]
fn redraws_with_backspaces() -> io::Result<()> {
    let mut renderer = BackspaceRenderer::default();
    let mut terminal = terminal(80);

    // Each step is the prompt, the text, and the cursor's position in it.
    let mut draws = |prompt: &str, text: &str, cursor: usize| -> io::Result<()> {
        let mut out = vec![];
        renderer.draw(&mut out, prompt, text, cursor)?;
        play(&mut terminal, &out);

        let (rows, position) = shown(&terminal);
        assert_eq!(
            rows.concat(),
            format!("{prompt}{text}").trim_end(),
            "drawing {text:?}"
        );
        let column = cells(prompt) + text.get(..cursor).map_or(0, cells);
        assert_eq!(
            position,
            (0, column),
            "drawing {text:?} with cursor at {cursor}"
        );
        Ok(())
    };
    draws("$ ", "", 0)?;
    draws("$ ", "cmd abcdef", 10)?;
    draws("$ ", "cmd b", 5)?;
    draws("$ ", "cmd b 界", 5)?;
    draws("$ ", "cmd xyz 界", 7)?;
    draws("$ ", "cmd xyz 界", 0)?;
    draws("$ ", "cmd e 界", 5)?;
    draws("$ ", "cmd e\u{301} 界", 7)?;
    draws("$ ", "cmd x 界", 5)?;
    draws("$ ", "cmd 界", 4)?;
    draws("$ ", "cmd 界x", 8)?;
    draws("(reverse-i-search)`x': ", "cmd 界x", 7)?;
    draws("$ ", "cmd", 3)?;

    Ok(())
}

/// Moving the cursor, and finishing the line, write no more than they must:
/// what test harnesses expect, having been written for readline.
#[test]
fn moves_with_backspaces_and_finishes_in_place() -> io::Result<()> {
    let mut renderer = BackspaceRenderer::default();
    let drawn = |renderer: &mut BackspaceRenderer, text: &str, cursor: usize| {
        let mut out = vec![];
        renderer.draw(&mut out, "$ ", text, cursor).map(|()| out)
    };

    assert_eq!(drawn(&mut renderer, "alias foo", 9)?, b"$ alias foo");
    assert_eq!(drawn(&mut renderer, "alias foo", 8)?, b"\x08");
    assert_eq!(drawn(&mut renderer, "alias foo", 6)?, b"\x08\x08");
    assert_eq!(drawn(&mut renderer, "alias foo", 7)?, b"f");

    let mut out = vec![];
    renderer.finish(&mut out, "$ ", "alias foo")?;
    assert_eq!(out, b"\n");

    Ok(())
}

#[test]
fn measures_only_visible_text() {
    assert_eq!(display_width("\x01\x1b[1;32m\x02~/x\x01\x1b[0m\x02 $ "), 6);
    assert_eq!(display_width("\x1b]0;title\x07> "), 2);
    assert_eq!(display_width("\x1b]0;title\x1b\\> "), 2);
    assert_eq!(display_width("界> "), 4);
    // Other escapes take the char after them; other controls take no room.
    assert_eq!(display_width("\x1b7\t> "), 2);
}

/// Draws a sequence of lines with `renderer`, then finishes the last, and
/// returns what the terminal shows.
fn draw_all(
    renderer: &mut Renderer,
    lines: &[(&str, usize)],
    finish: &str,
) -> io::Result<(Vec<String>, (usize, usize))> {
    let mut out = vec![];
    for (text, cursor) in lines {
        renderer.draw(&mut out, "$ ", text, *cursor, 80)?;
    }
    renderer.finish(&mut out, "$ ", finish, 80)?;
    let mut terminal = terminal(80);
    play(&mut terminal, &out);
    Ok(shown(&terminal))
}

#[rstest]
fn draws_in_either_style(#[values(Style::Vt, Style::Basic)] style: Style) -> io::Result<()> {
    let mut renderer = Renderer::new(style);
    let (rows, position) = draw_all(&mut renderer, &[("ab", 2), ("abc", 1)], "abcd")?;
    assert_eq!(rows, ["$ abcd"], "{style:?}");
    assert_eq!(position, (1, 0), "{style:?}");
    Ok(())
}

#[rstest]
fn starts_afresh_after_a_reset(#[values(Style::Vt, Style::Basic)] style: Style) -> io::Result<()> {
    let mut renderer = Renderer::new(style);
    let mut out = vec![];
    renderer.draw(&mut out, "$ ", "ab", 2, 80)?;
    out.extend_from_slice(b"\n");
    renderer.reset();
    renderer.finish(&mut out, "$ ", "cd", 80)?;

    let mut terminal = terminal(80);
    play(&mut terminal, &out);
    assert_eq!(shown(&terminal).0, ["$ ab", "$ cd"], "{style:?}");
    Ok(())
}

#[test]
fn finishes_with_backspaces_by_drawing_what_changed() -> io::Result<()> {
    let mut renderer = BackspaceRenderer::default();
    let mut out = vec![];
    renderer.draw(&mut out, "$ ", "ab", 1)?;
    out.clear();
    renderer.finish(&mut out, "$ ", "abc")?;
    assert_eq!(out, b"bc\n");

    // With nothing drawn yet, it draws the whole line.
    out.clear();
    renderer.finish(&mut out, "$ ", "x")?;
    assert_eq!(out, b"$ x\n");
    Ok(())
}

#[test]
fn shows_control_characters_in_caret_notation() {
    assert_eq!(shown_text("plain", 2), (Cow::Borrowed("plain"), 2));
    assert_eq!(
        // ast-grep-ignore: no-escaped-newline -- a mix of control characters
        shown_text("a\nb\t\x1b[m\x7f\u{85}é", 2),
        (Cow::Owned("a^Jb^I^[[m^?\u{FFFD}é".to_owned()), 3)
    );
}

/// Both styles draw control characters in caret notation, with the cursor
/// after them where it should be.
#[rstest]
fn draws_control_characters_in_caret_notation(
    #[values(Style::Vt, Style::Basic)] style: Style,
) -> io::Result<()> {
    let mut renderer = Renderer::new(style);
    let mut out = vec![];
    // ast-grep-ignore: no-escaped-newline -- a newline shown as ^J
    renderer.draw(&mut out, "$ ", "ab\ncd", 4, 80)?;
    let mut terminal = terminal(80);
    play(&mut terminal, &out);
    assert_eq!(
        shown(&terminal),
        (vec!["$ ab^Jcd".to_owned()], (0, 7)),
        "{style:?}"
    );
    Ok(())
}

#[test]
fn treats_a_zero_width_terminal_as_one_column_wide() -> io::Result<()> {
    let mut renderer = VtRenderer::default();
    let mut out = vec![];
    renderer.draw(&mut out, "", "ab", 1, 0)?;
    let mut terminal = terminal(1);
    play(&mut terminal, &out);
    assert_eq!(
        shown(&terminal),
        (vec!["a".to_owned(), "b".to_owned()], (1, 0))
    );
    Ok(())
}
