use rstest::rstest;

use super::*;

#[test]
fn completion_word_like_readline() {
    let word_with = |delims: &str, input: &str, cursor: usize| {
        let delims: Vec<char> = delims.chars().collect();
        let word = find_completion_word(input, &delims, cursor);
        // The word is in a quote if it's replaced from just before its
        // text.
        let quote = (word.range.len() > word.text.len())
            .then(|| input.get(word.range.start..)?.chars().next())
            .flatten();
        (word.text, quote)
    };
    // ast-grep-ignore: no-escaped-newline -- a set of characters
    let word = |input: &str, cursor: usize| word_with(" \t\n\"'><=;|&(:", input, cursor);
    let unquoted = |text: &str| (text.to_owned(), None);
    let quoted = |text: &str, q| (text.to_owned(), Some(q));

    assert_eq!(word("", 0), unquoted(""));
    assert_eq!(word("ls fo", 5), unquoted("fo"));
    assert_eq!(word("ls fo", 4), unquoted("f"));
    assert_eq!(word("ls ", 3), unquoted(""));
    assert_eq!(word("ls --opt=", 9), unquoted(""));
    assert_eq!(word("ls --opt=val", 12), unquoted("val"));
    assert_eq!(word("ls --opt=val", 9), unquoted(""));
    assert_eq!(word("ls --opt=val", 8), unquoted("--opt"));
    assert_eq!(word("ls a:=b", 5), unquoted(""));
    assert_eq!(word("ls a\\:b", 7), unquoted("a\\:b"));
    assert_eq!(word(r#"ls "a b"c=d"#, 11), unquoted("d"));
    assert_eq!(word("ls 'a b'c", 9), unquoted("'a b'c"));
    assert_eq!(word("ls é:ü", 8), unquoted("ü"));

    // A break char that's a special prefix starts the word.
    // ast-grep-ignore: no-escaped-newline -- a set of characters
    let word = |input: &str, cursor: usize| word_with(" \t\n\"'><=;|&(:@", input, cursor);
    assert_eq!(word("ls a@b", 6), unquoted("@b"));
    assert_eq!(word("ls a:@b", 7), unquoted("@b"));
    assert_eq!(word("ls a@:b", 7), unquoted("b"));
    assert_eq!(word("ls a@", 5), unquoted("@"));

    // In an open quote, the word's text starts after the quote, wherever it
    // opened.
    assert_eq!(word("ls 'a b:c", 9), quoted("a b:c", '\''));
    assert_eq!(word("ls x'a b", 8), quoted("a b", '\''));
    assert_eq!(word(r#"ls --x="a"#, 9), quoted("a", '"'));
    assert_eq!(word(r#"ls "a\"b"#, 8), quoted(r#"a\"b"#, '"'));
    // A `$'...'` quote opens at its `$`, and a backslash in it escapes a
    // quote too.
    assert_eq!(word("ls $'a b", 8), quoted("a b", '$'));
    assert_eq!(word(r"ls $'a\'b c", 11), quoted(r"a\'b c", '$'));
    // But `$$` is the shell's PID, so a quote after it is an ordinary one.
    assert_eq!(word("ls $$'a b", 9), quoted("a b", '\''));
    // Backslashes are literal in single quotes, and an escaped quote opens
    // nothing.
    assert_eq!(word(r"ls 'a\'b", 8), unquoted(r"'a\'b"));
    assert_eq!(word(r"ls \'a", 6), unquoted(r"\'a"));
}

#[test]
fn line_words_like_bash() {
    fn words(input: &str, cursor: usize) -> (Vec<&str>, Option<usize>, Option<&str>, Option<&str>) {
        let words = find_line_words(input, &[' ', '='], cursor);
        (
            words.comp_words.clone(),
            words.cword,
            words.command_name(),
            words.preceding_word(),
        )
    }

    assert_eq!(words("", 0), (vec![], None, None, None));
    assert_eq!(
        words("ls fo", 5),
        (vec!["ls", "fo"], Some(1), Some("ls"), Some("ls"))
    );
    // The first word's preceding word is itself.
    assert_eq!(
        words("ls", 2),
        (vec!["ls"], Some(0), Some("ls"), Some("ls"))
    );
    // In whitespace, an empty word is inserted at the cursor.
    assert_eq!(
        words("ls  x", 3),
        (vec!["ls", "", "x"], Some(1), Some("ls"), Some("ls"))
    );
    assert_eq!(
        words("ls ", 3),
        (vec!["ls", ""], Some(1), Some("ls"), Some("ls"))
    );
    // A word starting at the cursor wins over one ending there.
    assert_eq!(
        words("ls a=b", 5),
        (vec!["ls", "a", "=", "b"], Some(3), Some("ls"), Some("="))
    );
}

#[rstest]
#[case::space_separated_words("one two", " ", &[("one", 0), ("two", 4)])]
#[case::run_of_whitespace("one \t two", " \t", &[("one", 0), ("two", 6)])]
#[case::only_word_breaks("    ", " ", &[])]
#[case::lone_break_char(":", ":", &[(":", 0)])]
#[case::run_of_break_chars("a:::b", ": ", &[("a", 0), (":::", 1), ("b", 4)])]
#[case::trailing_run_of_break_chars("a:=", ":= ", &[("a", 0), (":=", 1)])]
#[case::break_chars_between_spaces(
    "a: : :b",
    ": ",
    &[("a", 0), (":", 1), (":", 3), (":", 5), ("b", 6)]
)]
#[case::break_char_inside_word(
    "one two:three",
    ": ",
    &[("one", 0), ("two", 4), (":", 7), ("three", 8)]
)]
#[case::quote_is_not_a_break("one'two", "'", &[("one'two", 0)])]
// Like bash, a quote opens anywhere, even after a word-break char,
// and ends a run of them.
#[case::quote_opens_after_break_char(
    r#"a'b c' x="d e"#,
    r#" ="'"#,
    &[("a'b c'", 0), ("x", 7), ("=", 8), (r#""d e"#, 9)]
)]
#[case::break_char_in_single_quotes("one 'two:three'", ": ", &[("one", 0), ("'two:three'", 4)])]
#[case::escaped_quote_and_double_quotes(
    "one \\'two \"two four\"",
    ": ",
    &[("one", 0), ("\\'two", 4), (r#""two four""#, 10)]
)]
fn completion_tokenization(
    #[case] input: &str,
    #[case] word_breaks: &str,
    #[case] expected_words: &[(&str, usize)],
) {
    let word_breaks: Vec<char> = word_breaks.chars().collect();
    let words: Vec<(String, usize)> = comp_words(input, &word_breaks)
        .into_iter()
        .map(|w| (w.text.to_owned(), w.start))
        .collect();
    let expected_words: Vec<(String, usize)> = expected_words
        .iter()
        .map(|&(text, start)| (text.to_owned(), start))
        .collect();
    assert_eq!(words, expected_words, "{input:?}");
}
