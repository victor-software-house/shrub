//! Tests of nested expansions and the bodies of command substitutions.

use anyhow::Result;
use indoc::indoc;
use pretty_assertions::{assert_eq, assert_matches};
use rstest::rstest;

use crate::tokenizer::{
    MAX_EXPANSION_NESTING, Token, TokenizerError, TokenizerOptions, command_substitution_body,
    tokenize_str,
};

#[rstest]
// Extglob-like text inside `${...}` is just text.
#[case::extglob_text_in_parameter_expansion("${u:-a@(}")]
// `$$` is a parameter; neither a `{` nor a `'` after it starts
// anything.
#[case::brace_after_double_dollar("$${u")]
#[case::quote_after_double_dollar("$$'a\\'x")]
// Nor does a `'` after an escaped `$`.
#[case::quote_after_escaped_dollar("\\$'a\\'x")]
// Brackets nest in `$[...]`, as in array subscripts, but not those
// in quotes or nested expansions.
#[case::subscript_in_legacy_arithmetic("$[ a[1] + 1 ]")]
#[case::nested_subscripts_in_legacy_arithmetic("$[ a[ a[0] ] ]")]
#[case::parameter_expansion_in_legacy_arithmetic("$[ ${a[1]} + 1 ]")]
#[case::legacy_arithmetic_in_subscript("$[ $[1] + a[$[0]] ]")]
#[case::quoted_bracket_in_legacy_arithmetic(r#"$[ "[" ]"#)]
// A `$'` in double quotes starts nothing, even in an extglob.
#[case::dollar_quote_in_double_quotes_in_extglob(r#"@("$'x'")"#)]
// Blanks inside `${...}` are kept as they are.
#[case::tab_in_parameter_expansion("\"${x:-a\tb}\"")]
fn tokenize_words_verbatim(#[case] word: &str) {
    assert_matches!(
        tokenize_str(word),
        Ok(tokens) if matches!(tokens.as_slice(), [Token::Word(w, _)] if w == word),
        "for {word:?}"
    );
}

#[rstest]
#[case::command_substitution("$(", ")")]
#[case::command_substitution_in_double_quotes(r#""$("#, r#")""#)]
#[case::parameter_expansion("${x:-", "}")]
#[case::legacy_arithmetic_expansion("$[", "]")]
fn tokenize_deeply_nested_expansions_is_bounded(#[case] open: &str, #[case] close: &str) {
    // The input chooses how deeply expansions nest, and consuming them
    // recurses, so the nesting must be bounded rather than overflow
    // the stack.
    let input = std::format!("echo {}x{}", open.repeat(10_000), close.repeat(10_000));
    assert_matches!(
        tokenize_str(input.as_str()),
        Err(TokenizerError::ExpansionNestingTooDeep),
        "for {open:?}"
    );
}

#[test]
fn tokenize_nesting_up_to_limit() {
    let nested = |depth: u32| {
        let depth = usize::try_from(depth).unwrap();
        tokenize_str(&std::format!(
            "echo {}x{}",
            "$(".repeat(depth),
            ")".repeat(depth)
        ))
    };
    nested(MAX_EXPANSION_NESTING).unwrap();
    assert_matches!(
        nested(MAX_EXPANSION_NESTING + 1),
        Err(TokenizerError::ExpansionNestingTooDeep)
    );
}

#[test]
fn tokenize_unterminated_backquote() {
    assert_matches!(
        tokenize_str("`"),
        Err(TokenizerError::UnterminatedBackquote(_))
    );
}

#[test]
fn tokenize_unterminated_command_substitution() {
    // $( is consumed before the tokenizer knows whether it's $( or $((,
    // so it goes through consume_nested_expansion and yields
    // UnterminatedExpansion.
    assert_matches!(
        tokenize_str("$("),
        Err(TokenizerError::UnterminatedExpansion)
    );
}

#[test]
fn command_substitution_body_stops_at_closing_paren() -> Result<()> {
    let options = TokenizerOptions::default();
    assert_eq!(
        command_substitution_body("echo hi) rest", &options)?,
        "echo hi"
    );
    assert_eq!(
        command_substitution_body(r#"echo ")" (a)) rest"#, &options)?,
        r#"echo ")" (a)"#
    );
    assert_eq!(
        command_substitution_body(
            indoc! {r#"
                cat <<'EOF'
                "it's ) `
                EOF
                ) rest"#},
            &options
        )?,
        indoc! {r#"
            cat <<'EOF'
            "it's ) `
            EOF
        "#}
    );
    // A `)` right after the newline that starts a here-doc body belongs to
    // the body.
    assert_eq!(
        command_substitution_body(
            indoc! {r"
                cat <<E
                )
                E
                ) rest"},
            &options
        )?,
        indoc! {r"
            cat <<E
            )
            E
        "}
    );
    assert_eq!(
        command_substitution_body(
            indoc! {r"
                cat <<E
                )
                E
                echo after) rest"},
            &options
        )?,
        indoc! {r"
            cat <<E
            )
            E
            echo after"}
    );
    // A here-doc left open by the command (or by a substitution nested in
    // it) doesn't matter: only the text before the `)` is wanted,
    // and any body would follow it.
    assert_eq!(
        command_substitution_body("cat <<EOF) rest\n", &options)?,
        "cat <<EOF"
    );
    assert_eq!(
        command_substitution_body("echo $(cat <<EOF)) rest\n", &options)?,
        "echo $(cat <<EOF)"
    );
    // A quoted `)` in an extglob closes neither the pattern nor the
    // command.
    assert_eq!(
        command_substitution_body(r#"printf "%s" @(")")) rest"#, &options)?,
        r#"printf "%s" @(")")"#
    );
    // Multi-byte characters inside and after the command.
    assert_eq!(
        command_substitution_body("echo “é”) ü", &options)?,
        "echo “é”"
    );
    Ok(())
}

#[test]
fn command_substitution_body_unterminated() {
    let options = TokenizerOptions::default();
    assert_matches!(
        command_substitution_body("echo hi", &options),
        Err(TokenizerError::UnterminatedExpansion)
    );
    assert_matches!(
        command_substitution_body("echo 'hi)", &options),
        Err(TokenizerError::UnterminatedSingleQuote(_))
    );
}

#[test]
fn tokenize_unterminated_arithmetic_expansion() {
    assert_matches!(
        tokenize_str("$(("),
        Err(TokenizerError::UnterminatedExpansion)
    );
}

#[test]
fn tokenize_unterminated_legacy_arithmetic_expansion() {
    assert_matches!(
        tokenize_str("$["),
        Err(TokenizerError::UnterminatedExpansion)
    );
}

#[test]
fn tokenize_unterminated_parameter_expansion() {
    assert_matches!(
        tokenize_str("${x"),
        Err(TokenizerError::UnterminatedVariable)
    );
}
