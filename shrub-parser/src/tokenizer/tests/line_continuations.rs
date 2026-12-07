//! Tests of line continuations, removed wherever bash removes them.

use anyhow::Result;
use indoc::indoc;
use pretty_assertions::{assert_eq, assert_matches};
use rstest::rstest;

use crate::tokenizer::{Token, tokenize_str};

// As in bash, a line continuation is removed wherever the backslash
// isn't quoted, even splitting an operator or following a `$`.
#[rstest]
#[case::split_and_operator(
    indoc! {r"
    a&\
    &b"},
    &["a", "&&", "b"],
)]
#[case::split_pipe_and_operator(
    indoc! {r"
    a|\
    &b"},
    &["a", "|&", "b"],
)]
#[case::after_and_operator("a&&\\\n", &["a", "&&"])]
// At the end of input, it's as though the input ended right at the
// operator.
#[case::after_here_doc_operator_at_end_of_input("a <<\\\n", &["a", "<<"])]
#[case::escaped_char_after_operator("a&&\\b", &["a", "&&", "\\b"])]
#[case::split_here_doc_operator(
    indoc! {r"
        a<\
        <b
        x
        b
    "},
    &["a", "<<", "b", "x\n", "b", "\n"],
)]
#[case::escaped_char_in_here_tag(
    indoc! {r"
        a<<\b
        $x
        b
    "},
    &["a", "<<", "\\b", "$x\n", "b", "\n"],
)]
#[case::after_dollar(
    indoc! {r"
    $\
    (a) $\
    {a}"},
    &["$(a)", "${a}"],
)]
#[case::split_arithmetic_expansion_opening(
    indoc! {r"
    $(\
    (1))"},
    &["$((1))"],
)]
#[case::inside_expansions(
    indoc! {r"
    $(a\
    b) ${a\
    b} $((1+\
    1))"},
    &["$(ab)", "${ab}", "$((1+1))"],
)]
#[case::inside_double_quotes_and_backquotes(
    indoc! {r#"
    "a\
    b" `'a\
    b'`"#},
    &[r#""ab""#, "`'ab'`"],
)]
#[case::inside_extglob(
    indoc! {r#"
    @(a\
    b|"a\
    b")"#},
    &[r#"@(ab|"ab")"#],
)]
// Kept after an escaping backslash, in single quotes, and in a
// comment.
#[case::after_escaping_backslash("a\\\\\n", &["a\\\\", "\n"])]
#[case::inside_single_quotes(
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
)]
#[case::after_escaping_backslash_in_backquotes(
    indoc! {r"
    `\\
    `"},
    &[indoc! {r"
    `\\
    `"}],
)]
#[case::inside_single_quotes_in_extglob(
    indoc! {r"
    @('a\
    b')"},
    &[indoc! {r"
    @('a\
    b')"}],
)]
#[case::in_comment(
    indoc! {r"
    a #b\
    c"},
    &["a", "\n", "c"],
)]
// In a here-document's body, they're kept only if its tag is
// quoted.
#[case::in_here_doc_with_unquoted_tag(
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
)]
#[case::joined_line_before_here_tag(
    indoc! {r"
        <<a
        b\
        a
        a
    "},
    &["<<", "a", "ba\n", "a", "\n"],
)]
#[case::in_here_doc_with_quoted_tag(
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
)]
fn tokenize_line_continuations(#[case] input: &str, #[case] expected: &[&str]) -> Result<()> {
    let tokens = tokenize_str(input)?;
    let token_strs: Vec<_> = tokens.iter().map(Token::to_str).collect();
    assert_eq!(token_strs, expected, "tokenizing {input:?}");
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
