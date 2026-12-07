use super::*;

#[test]
fn test_backslash_escape() {
    assert_eq!(quote_if_needed("a", QuoteMode::BackslashEscape), "a");
    assert_eq!(quote_if_needed("a b", QuoteMode::BackslashEscape), r"a\ b");
    assert_eq!(quote_if_needed("", QuoteMode::BackslashEscape), "''");
}

#[test]
fn test_leading_hash_and_tilde_need_quoting() {
    // Like bash: a `#` starting a word, and a `~` starting it or following
    // `=` or `:`.
    assert_eq!(quote_if_needed("#a", QuoteMode::BackslashEscape), r"\#a");
    assert_eq!(quote_if_needed("~/x", QuoteMode::BackslashEscape), r"\~/x");
    assert_eq!(quote_if_needed("a=~", QuoteMode::BackslashEscape), r"a=\~");
    assert_eq!(quote_if_needed("a:~", QuoteMode::BackslashEscape), r"a:\~");
    assert_eq!(quote_if_needed("#a", QuoteMode::SingleQuote), "'#a'");
    assert_eq!(quote_if_needed("~", QuoteMode::SingleQuote), "'~'");
    // Elsewhere, they're ordinary chars.
    assert_eq!(quote_if_needed("a#", QuoteMode::SingleQuote), "a#");
    assert_eq!(quote_if_needed("a~", QuoteMode::SingleQuote), "a~");
    // A multibyte char before them doesn't change that.
    assert_eq!(quote_if_needed("é=~", QuoteMode::BackslashEscape), r"é=\~");
    assert_eq!(quote_if_needed("é~", QuoteMode::BackslashEscape), "é~");
    assert_eq!(quote_if_needed("é#", QuoteMode::BackslashEscape), "é#");
}

#[test]
fn test_single_quote_escape() {
    assert_eq!(quote_if_needed("a", QuoteMode::SingleQuote), "a");
    assert_eq!(quote_if_needed("a b", QuoteMode::SingleQuote), "'a b'");
    assert_eq!(quote_if_needed("", QuoteMode::SingleQuote), "''");
    assert_eq!(quote_if_needed("'", QuoteMode::SingleQuote), r"\'");

    // The quoted run on either side of an escaped quote is kept even when
    // it's empty; only a string that is *nothing but* a single
    // quote loses its surrounding quotes.
    assert_eq!(quote_if_needed("a'b", QuoteMode::SingleQuote), r"'a'\''b'");
    assert_eq!(
        quote_if_needed("a''b", QuoteMode::SingleQuote),
        r"'a'\'''\''b'"
    );
    assert_eq!(quote_if_needed("'a", QuoteMode::SingleQuote), r"''\''a'");
    assert_eq!(quote_if_needed("a'", QuoteMode::SingleQuote), r"'a'\'''");
    assert_eq!(quote_if_needed("''", QuoteMode::SingleQuote), r"''\'''\'''");
}

#[test]
fn test_single_quote_never_upgrades() {
    // Unlike `quote`, this never reaches for ANSI-C quoting; control
    // characters are emitted literally.
    assert_eq!(single_quote("a\tb"), "'a\tb'");
    // ast-grep-ignore: no-escaped-newline -- a newline character inside a word
    assert_eq!(single_quote("a\nb"), "'a\nb'");
    assert_eq!(single_quote("a"), "'a'");

    // ...whereas `quote` does upgrade for the same input.
    assert_eq!(quote_if_needed("a\tb", QuoteMode::SingleQuote), r"$'a\tb'");
}

fn assert_echo_expands_to(unexpanded: &str, expected: &str) {
    assert_eq!(
        String::from_utf8(
            expand_backslash_escapes(unexpanded, EscapeExpansionMode::EchoBuiltin)
                .unwrap()
                .0
        )
        .unwrap(),
        expected
    );
}

#[test]
fn test_echo_expansion() {
    assert_echo_expands_to("a", "a");
    assert_echo_expands_to(r"\M", "\\M");
    // ast-grep-ignore: no-escaped-newline -- what echo's `\n` expands to
    assert_echo_expands_to(r"a\nb", "a\nb");
    assert_echo_expands_to(r"\a", "\x07");
    assert_echo_expands_to(r"\b", "\x08");
    assert_echo_expands_to(r"\e", "\x1b");
    assert_echo_expands_to(r"\f", "\x0c");
    assert_echo_expands_to(r"\n", "\n");
    assert_echo_expands_to(r"\r", "\r");
    assert_echo_expands_to(r"\t", "\t");
    assert_echo_expands_to(r"\v", "\x0b");
    assert_echo_expands_to(r"\\", "\\");
    assert_echo_expands_to(r"\'", "\\'");
    assert_echo_expands_to(r#"\""#, r#"\""#);
    assert_echo_expands_to(r"\?", "\\?");
    assert_echo_expands_to(r"\0", "\0");
    assert_echo_expands_to(r"\00", "\0");
    assert_echo_expands_to(r"\000", "\0");
    assert_echo_expands_to(r"\081", "\081");
    assert_echo_expands_to(r"\0101", "A");
    assert_echo_expands_to(r"abc\", "abc\\");
    assert_echo_expands_to(r"\x41", "A");
    assert_echo_expands_to(r"\xf0\x9f\x90\x8d", "🐍");
    assert_echo_expands_to(r"\u2620", "☠");
    assert_echo_expands_to(r"\U0001f602", "😂");
}
