//! Tests of extended glob patterns.

use anyhow::Result;
use pretty_assertions::{assert_eq, assert_matches};

use crate::tokenizer::{Token, TokenizerError, tokenize_str};

#[test]
fn tokenize_extglob_with_quotes_and_escapes() -> Result<()> {
    for (input, expected) in [
        // Quoted parens don't close the pattern.
        (r#"@(")") y"#, [r#"@(")")"#, "y"]),
        (r"@(a|')'|b)x y", [r"@(a|')'|b)x", "y"]),
        (r#"@("(") y"#, [r#"@("(")"#, "y"]),
        // Escaped quote inside double quotes doesn't end the quoting.
        (r#"@("\")") y"#, [r#"@("\")")"#, "y"]),
        // Backslash is literal inside single quotes.
        (r"@('\')x y", [r"@('\')x", "y"]),
        // Escaped quote outside quotes doesn't start quoting.
        (r#"@(\") y"#, [r#"@(\")"#, "y"]),
        (r"@(\)) y", [r"@(\))", "y"]),
        // Backslash escapes a quote inside ANSI-C quotes, but not inside
        // `\$'...'`.
        (r"@($'\'')x y", [r"@($'\'')x", "y"]),
        (r"@($'a\')'|b) y", [r"@($'a\')'|b)", "y"]),
        (r"@(\$'a\')x y", [r"@(\$'a\')x", "y"]),
        // `$$` is a parameter, so a quote after it is ANSI-C only if a
        // third `$` follows.
        (r"@($$'a\')x y", [r"@($$'a\')x", "y"]),
        (r"@($$$'\'')x y", [r"@($$$'\'')x", "y"]),
        // Backquotes are a region of their own: quotes inside them don't
        // nest.
        (r"@(}`'`)x y", [r"@(}`'`)x", "y"]),
        (r#"@(`echo \\"`)x y"#, [r#"@(`echo \\"`)x"#, "y"]),
        (r"@(`$'\'`)x y", [r"@(`$'\'`)x", "y"]),
        (r#"@(`echo ")"`)x y"#, [r#"@(`echo ")"`)x"#, "y"]),
        // Inside double quotes, `$(...)` and backquotes are nested
        // constructs.
        (r#"@("$(echo ")")")x y"#, [r#"@("$(echo ")")")x"#, "y"]),
        (r#"@("`echo "\)"`")x y"#, [r#"@("`echo "\)"`")x"#, "y"]),
        (r#"@("${u:-"}"}")x y"#, [r#"@("${u:-"}"}")x"#, "y"]),
        (r#"@($")")x y"#, [r#"@($")")x"#, "y"]),
        // Nesting still counts unquoted parens; each quote kind hides the
        // other.
        (r#"+(a|@(b|")")|'"') y"#, [r#"+(a|@(b|")")|'"')"#, "y"]),
    ] {
        let tokens = tokenize_str(input)?;
        let token_strs: Vec<_> = tokens.iter().map(Token::to_str).collect();
        assert_eq!(token_strs, expected, "input: {input}");
    }
    Ok(())
}

#[test]
fn tokenize_unterminated_construct_in_extglob() {
    // Each of these leaves a quote, backquote, or `$(` inside the extglob
    // open.
    for input in [r#"@("$(\$"\))x"#, r#"@($"$(\)")x"#, r"@(`)x", r#"@("`)")x"#] {
        assert!(tokenize_str(input).is_err(), "input: {input}");
    }
}

#[test]
fn tokenize_unterminated_extglob() {
    for input in [r"@(a", r#"@(")""#, r"@(')'", r"@(\)"] {
        assert_matches!(
            tokenize_str(input),
            Err(TokenizerError::UnterminatedExtendedGlob(_)),
            "input: {input}"
        );
    }
}
