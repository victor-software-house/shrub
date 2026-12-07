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

#[test]
fn completion_tokenization() {
    let words = |input: &str, word_breaks: &str| -> Vec<(String, usize)> {
        let word_breaks: Vec<char> = word_breaks.chars().collect();
        comp_words(input, &word_breaks)
            .into_iter()
            .map(|w| (w.text.to_owned(), w.start))
            .collect()
    };
    let expected = |words: &[(&str, usize)]| -> Vec<(String, usize)> {
        words
            .iter()
            .map(|&(text, start)| (text.to_owned(), start))
            .collect()
    };

    for (input, word_breaks, expected_words) in [
        ("one two", " ", expected(&[("one", 0), ("two", 4)])),
        ("one \t two", " \t", expected(&[("one", 0), ("two", 6)])),
        ("    ", " ", expected(&[])),
        (":", ":", expected(&[(":", 0)])),
        ("a:::b", ": ", expected(&[("a", 0), (":::", 1), ("b", 4)])),
        ("a:=", ":= ", expected(&[("a", 0), (":=", 1)])),
        (
            "a: : :b",
            ": ",
            expected(&[("a", 0), (":", 1), (":", 3), (":", 5), ("b", 6)]),
        ),
        (
            "one two:three",
            ": ",
            expected(&[("one", 0), ("two", 4), (":", 7), ("three", 8)]),
        ),
        ("one'two", "'", expected(&[("one'two", 0)])),
        // Like bash, a quote opens anywhere, even after a word-break char,
        // and ends a run of them.
        (
            r#"a'b c' x="d e"#,
            r#" ="'"#,
            expected(&[("a'b c'", 0), ("x", 7), ("=", 8), (r#""d e"#, 9)]),
        ),
        (
            "one 'two:three'",
            ": ",
            expected(&[("one", 0), ("'two:three'", 4)]),
        ),
        (
            "one \\'two \"two four\"",
            ": ",
            expected(&[("one", 0), ("\\'two", 4), (r#""two four""#, 10)]),
        ),
    ] {
        assert_eq!(words(input, word_breaks), expected_words, "{input:?}");
    }
}
