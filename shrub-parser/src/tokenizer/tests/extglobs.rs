//! Tests of extended glob patterns.

use anyhow::Result;
use pretty_assertions::{assert_eq, assert_matches};
use rstest::rstest;

use crate::tokenizer::{Token, TokenizerError, tokenize_str};

#[rstest]
// Quoted parens don't close the pattern.
#[case::double_quoted_close_paren(r#"@(")") y"#, [r#"@(")")"#, "y"])]
#[case::single_quoted_close_paren(r"@(a|')'|b)x y", [r"@(a|')'|b)x", "y"])]
#[case::double_quoted_open_paren(r#"@("(") y"#, [r#"@("(")"#, "y"])]
// Escaped quote inside double quotes doesn't end the quoting.
#[case::escaped_quote_in_double_quotes(r#"@("\")") y"#, [r#"@("\")")"#, "y"])]
// Backslash is literal inside single quotes.
#[case::backslash_in_single_quotes(r"@('\')x y", [r"@('\')x", "y"])]
// Escaped quote outside quotes doesn't start quoting.
#[case::escaped_double_quote(r#"@(\") y"#, [r#"@(\")"#, "y"])]
#[case::escaped_close_paren(r"@(\)) y", [r"@(\))", "y"])]
// Backslash escapes a quote inside ANSI-C quotes, but not inside
// `\$'...'`.
#[case::escaped_quote_in_ansi_c_quotes(r"@($'\'')x y", [r"@($'\'')x", "y"])]
#[case::ansi_c_quoted_close_paren(r"@($'a\')'|b) y", [r"@($'a\')'|b)", "y"])]
#[case::escaped_dollar_before_quote(r"@(\$'a\')x y", [r"@(\$'a\')x", "y"])]
// `$$` is a parameter, so a quote after it is ANSI-C only if a
// third `$` follows.
#[case::quote_after_double_dollar(r"@($$'a\')x y", [r"@($$'a\')x", "y"])]
#[case::ansi_c_quote_after_triple_dollar(r"@($$$'\'')x y", [r"@($$$'\'')x", "y"])]
// Backquotes are a region of their own: quotes inside them don't
// nest.
#[case::single_quote_in_backquotes(r"@(}`'`)x y", [r"@(}`'`)x", "y"])]
#[case::escaped_backslash_and_quote_in_backquotes(r#"@(`echo \\"`)x y"#, [r#"@(`echo \\"`)x"#, "y"])]
#[case::ansi_c_quote_in_backquotes(r"@(`$'\'`)x y", [r"@(`$'\'`)x", "y"])]
#[case::double_quoted_paren_in_backquotes(r#"@(`echo ")"`)x y"#, [r#"@(`echo ")"`)x"#, "y"])]
// Inside double quotes, `$(...)` and backquotes are nested
// constructs.
#[case::command_substitution_in_double_quotes(r#"@("$(echo ")")")x y"#, [r#"@("$(echo ")")")x"#, "y"])]
#[case::backquotes_in_double_quotes(r#"@("`echo "\)"`")x y"#, [r#"@("`echo "\)"`")x"#, "y"])]
#[case::parameter_expansion_in_double_quotes(r#"@("${u:-"}"}")x y"#, [r#"@("${u:-"}"}")x"#, "y"])]
#[case::locale_quoted_close_paren(r#"@($")")x y"#, [r#"@($")")x"#, "y"])]
// Nesting still counts unquoted parens; each quote kind hides the
// other.
#[case::nested_extglob_with_both_quote_kinds(r#"+(a|@(b|")")|'"') y"#, [r#"+(a|@(b|")")|'"')"#, "y"])]
fn tokenize_extglob_with_quotes_and_escapes(
    #[case] input: &str,
    #[case] expected: [&str; 2],
) -> Result<()> {
    let tokens = tokenize_str(input)?;
    let token_strs: Vec<_> = tokens.iter().map(Token::to_str).collect();
    assert_eq!(token_strs, expected, "input: {input}");
    Ok(())
}

// Each of these leaves a quote, backquote, or `$(` inside the extglob
// open.
#[rstest]
fn tokenize_unterminated_construct_in_extglob(
    #[values(r#"@("$(\$"\))x"#, r#"@($"$(\)")x"#, r"@(`)x", r#"@("`)")x"#)] input: &str,
) {
    assert!(tokenize_str(input).is_err(), "input: {input}");
}

#[rstest]
fn tokenize_unterminated_extglob(#[values(r"@(a", r#"@(")""#, r"@(')'", r"@(\)")] input: &str) {
    assert_matches!(
        tokenize_str(input),
        Err(TokenizerError::UnterminatedExtendedGlob(_)),
        "input: {input}"
    );
}
