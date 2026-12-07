use rstest::rstest;

use super::*;

/// Returns a buffer for `marked`, with the cursor where `|` is.
fn buffer(marked: &str) -> LineBuffer {
    let cursor = marked.find('|').unwrap_or_default();
    let mut buffer = LineBuffer::default();
    buffer.set(marked.replacen('|', "", 1), cursor);
    buffer
}

/// Shows a buffer with `|` at the cursor.
fn marked(buffer: &LineBuffer) -> String {
    let mut s = buffer.text().to_owned();
    s.insert(buffer.cursor(), '|');
    s
}

#[test]
fn moves_by_characters() {
    let mut b = buffer("aé|界b");
    b.left();
    assert_eq!(marked(&b), "a|é界b");
    b.right();
    b.right();
    assert_eq!(marked(&b), "aé界|b");
    b.backspace();
    assert_eq!(marked(&b), "aé|b");
    b.delete();
    assert_eq!(marked(&b), "aé|");
    b.delete();
    assert_eq!(marked(&b), "aé|");
}

#[test]
fn moves_by_words() {
    let mut b = buffer("echo foo-bar  baz|");
    b.word_left();
    assert_eq!(marked(&b), "echo foo-bar  |baz");
    b.word_left();
    assert_eq!(marked(&b), "echo foo-|bar  baz");
    b.word_right();
    assert_eq!(marked(&b), "echo foo-bar|  baz");
    b.home();
    b.word_left();
    assert_eq!(marked(&b), "|echo foo-bar  baz");
}

#[test]
fn kills_text() {
    let mut b = buffer("ls -l foo/bar|");
    assert_eq!(b.kill_word_before(), "bar");
    assert_eq!(marked(&b), "ls -l foo/|");
    assert_eq!(b.kill_big_word_before(), "foo/");
    assert_eq!(marked(&b), "ls -l |");
    b.home();
    assert_eq!(b.kill_word_after(), "ls");
    assert_eq!(marked(&b), "| -l ");
    assert_eq!(b.kill_to_end(), " -l ");
    assert_eq!(marked(&b), "|");

    let mut b = buffer("abc|def");
    assert_eq!(b.kill_to_start(), "abc");
    assert_eq!(marked(&b), "|def");
}

#[test]
fn kills_whitespace_before_words() {
    let mut b = buffer("   |");
    assert_eq!(b.kill_big_word_before(), "   ");
    assert_eq!(marked(&b), "|");
}

#[rstest]
#[case::cursor_after_one_character("a|")]
#[case::cursor_before_one_character("|a")]
#[case::empty("|")]
#[case::cursor_at_start("|ab")]
fn transposes_only_when_there_are_two_characters(#[case] marked_text: &str) {
    let mut b = buffer(marked_text);
    b.transpose();
    assert_eq!(marked(&b), marked_text);
}

#[test]
fn transposes_characters() {
    let mut b = buffer("ab|c");
    b.transpose();
    assert_eq!(marked(&b), "acb|");
    b.transpose();
    assert_eq!(marked(&b), "abc|");
}

#[test]
fn replaces_ranges() {
    let mut b = buffer("cat RE|");
    b.replace(4..6, "README.txt ");
    assert_eq!(marked(&b), "cat README.txt |");
}

#[test]
fn keeps_the_cursor_on_a_character_boundary() {
    let mut b = LineBuffer::default();
    // Offset 2 is inside `é`, and 9 is past the end.
    b.set("aé".to_owned(), 2);
    assert_eq!(marked(&b), "a|é");
    b.set("aé".to_owned(), 9);
    assert_eq!(marked(&b), "aé|");
}

#[test]
fn moves_and_kills_by_words_of_any_script() {
    let mut b = buffer("echo café naïve 日本語|");
    b.word_left();
    assert_eq!(marked(&b), "echo café naïve |日本語");
    b.word_left();
    assert_eq!(marked(&b), "echo café |naïve 日本語");
    b.word_right();
    assert_eq!(marked(&b), "echo café naïve| 日本語");
    assert_eq!(b.kill_word_before(), "naïve");
    assert_eq!(marked(&b), "echo café | 日本語");
    assert_eq!(b.kill_word_after(), " 日本語");
    assert_eq!(b.kill_big_word_before(), "café ");
    assert_eq!(marked(&b), "echo |");
}

#[test]
fn transposes_multibyte_characters() {
    let mut b = buffer("é|ñ");
    b.transpose();
    assert_eq!(marked(&b), "ñé|");
    b.transpose();
    assert_eq!(marked(&b), "éñ|");
    let mut b = buffer("a界|");
    b.transpose();
    assert_eq!(marked(&b), "界a|");
}

#[test]
fn edits_a_character_at_a_time_even_when_characters_combine() {
    // Like readline, the cursor moves over, and backspace deletes, one
    // character: an accent that combines with the letter before it is one
    // too.
    let mut b = buffer("e\u{301}|x");
    b.backspace();
    assert_eq!(marked(&b), "e|x");
    b.insert("\u{301}");
    b.left();
    assert_eq!(marked(&b), "e|\u{301}x");
    b.delete();
    assert_eq!(marked(&b), "e|x");
}

#[test]
fn kills_and_replaces_around_multibyte_characters() {
    let mut b = buffer("日本|語");
    assert_eq!(b.kill_to_end(), "語");
    assert_eq!(b.kill_to_start(), "日本");
    b.insert("café");
    // `é` is the two bytes at 3..5.
    b.replace(3..5, "e\u{301}");
    assert_eq!(marked(&b), "cafe\u{301}|");
}
