//! Tests of line continuations, removed wherever bash removes them.

use anyhow::Result;
use indoc::indoc;
use pretty_assertions::{assert_eq, assert_matches};

use crate::tokenizer::{Token, tokenize_str};

// As in bash, a line continuation is removed wherever the backslash
// isn't quoted, even splitting an operator or following a `$`.
const LINE_CONTINUATIONS: &[(&str, &[&str])] = &[
    (
        indoc! {r"
        a&\
        &b"},
        &["a", "&&", "b"],
    ),
    (
        indoc! {r"
        a|\
        &b"},
        &["a", "|&", "b"],
    ),
    ("a&&\\\n", &["a", "&&"]),
    // At the end of input, it's as though the input ended right at the
    // operator.
    ("a <<\\\n", &["a", "<<"]),
    ("a&&\\b", &["a", "&&", "\\b"]),
    (
        indoc! {r"
            a<\
            <b
            x
            b
        "},
        &["a", "<<", "b", "x\n", "b", "\n"],
    ),
    (
        indoc! {r"
            a<<\b
            $x
            b
        "},
        &["a", "<<", "\\b", "$x\n", "b", "\n"],
    ),
    (
        indoc! {r"
        $\
        (a) $\
        {a}"},
        &["$(a)", "${a}"],
    ),
    (
        indoc! {r"
        $(\
        (1))"},
        &["$((1))"],
    ),
    (
        indoc! {r"
        $(a\
        b) ${a\
        b} $((1+\
        1))"},
        &["$(ab)", "${ab}", "$((1+1))"],
    ),
    (
        indoc! {r#"
        "a\
        b" `'a\
        b'`"#},
        &[r#""ab""#, "`'ab'`"],
    ),
    (
        indoc! {r#"
        @(a\
        b|"a\
        b")"#},
        &[r#"@(ab|"ab")"#],
    ),
    // Kept after an escaping backslash, in single quotes, and in a
    // comment.
    ("a\\\\\n", &["a\\\\", "\n"]),
    (
        indoc! {r"
        'a\
        b' $'a\
        b'"},
        &[
            indoc! {r"
            'a\
            b'"},
            indoc! {r"
            $'a\
            b'"},
        ],
    ),
    (
        indoc! {r"
        `\\
        `"},
        &[indoc! {r"
        `\\
        `"}],
    ),
    (
        indoc! {r"
        @('a\
        b')"},
        &[indoc! {r"
        @('a\
        b')"}],
    ),
    (
        indoc! {r"
        a #b\
        c"},
        &["a", "\n", "c"],
    ),
    // In a here-document's body, they're kept only if its tag is
    // quoted.
    (
        indoc! {r"
            <<a
            b\
            c\\
            d
            a
        "},
        &[
            "<<",
            "a",
            indoc! {r"
                bc\\
                d
            "},
            "a",
            "\n",
        ],
    ),
    (
        indoc! {r"
            <<a
            b\
            a
            a
        "},
        &["<<", "a", "ba\n", "a", "\n"],
    ),
    (
        indoc! {r"
            <<'a'
            \
            b
            a
        "},
        &[
            "<<",
            "'a'",
            indoc! {r"
                \
                b
            "},
            "a",
            "\n",
        ],
    ),
];

#[test]
fn tokenize_line_continuations() -> Result<()> {
    for &(input, expected) in LINE_CONTINUATIONS {
        let tokens = tokenize_str(input)?;
        let token_strs: Vec<_> = tokens.iter().map(Token::to_str).collect();
        assert_eq!(token_strs, expected, "tokenizing {input:?}");
    }
    Ok(())
}

#[test]
fn tokenize_token_after_blanks_and_line_continuation() -> Result<()> {
    // The blanks before the line continuation don't count toward where `c`
    // starts.
    assert_matches!(
        &tokenize_str(indoc! {r"
            a; \
              c"})?[..],
        [_, _, Token::Word(word, span)]
            if word == "c" && (span.start.line, span.start.column, span.start.index) == (2, 3, 7)
    );
    Ok(())
}
