//! Tests of the word parser, among them every snapshot test.

use anyhow::Result;
use indoc::indoc;
use insta::assert_ron_snapshot;
use pretty_assertions::assert_matches;
use rstest::rstest;

use super::*;
use crate::{WordParseError, tokenizer};

#[derive(serde::Serialize, serde::Deserialize)]
struct ParseTestResults<'a> {
    input: &'a str,
    result: Vec<WordPieceWithSource>,
}

fn test_parse(word: &str) -> Result<ParseTestResults<'_>> {
    let parsed = parse(word, &ParserOptions::default())?;
    Ok(ParseTestResults {
        input: word,
        result: parsed,
    })
}

#[test]
fn parse_ansi_c_quoted_text() -> Result<()> {
    assert_ron_snapshot!(test_parse(r"$'hi\nthere\t'")?);
    Ok(())
}

#[test]
fn parse_ansi_c_quoted_escape_seq() -> Result<()> {
    assert_ron_snapshot!(test_parse(r"$'\\'")?);
    Ok(())
}

#[test]
fn parse_tilde_with_out_of_range_dir_stack_index() -> Result<()> {
    // Regression: the dir-stack index was unwrapped, so a run of digits too
    // large for a `usize` panicked the parser. It should fall through to
    // being treated as a user name, which is what bash does with it.
    // `~N` and `~-N` fall through to a user name; `~+N` cannot, because '+'
    // is not a valid user-name character, so it stays literal text. Both
    // match what bash does with an out-of-range index.
    let parsed = parse("~99999999999999999999", &ParserOptions::default())?;
    assert_eq!(parsed.len(), 1);
    assert_matches!(
        parsed[0].piece,
        WordPiece::TildeExpansion(TildeExpr::UserHome(_))
    );

    let parsed = parse("~-99999999999999999999", &ParserOptions::default())?;
    assert_eq!(parsed.len(), 1);
    assert_matches!(
        parsed[0].piece,
        WordPiece::TildeExpansion(TildeExpr::UserHome(_))
    );

    let parsed = parse("~+99999999999999999999", &ParserOptions::default())?;
    assert_eq!(parsed.len(), 1);
    assert_matches!(parsed[0].piece, WordPiece::Text(_));

    Ok(())
}

#[test]
fn parse_tilde_with_in_range_dir_stack_index() -> Result<()> {
    let parsed = parse("~+2", &ParserOptions::default())?;
    assert_eq!(parsed.len(), 1);
    assert_matches!(
        parsed[0].piece,
        WordPiece::TildeExpansion(TildeExpr::NthDirFromTopOfDirStack { n: 2, plus_used: _ })
    );

    Ok(())
}

#[test]
fn parse_tilde_after_colon() -> Result<()> {
    let opts = ParserOptions {
        tilde_expansion_after_colon: true,
        ..ParserOptions::default()
    };

    let parsed = parse("a:~", &opts)?;

    // Should have: Text("a:"), TildeExpansion("")
    assert_eq!(parsed.len(), 2);
    assert_matches!(parsed[0].piece, WordPiece::Text(_));
    assert_matches!(parsed[1].piece, WordPiece::TildeExpansion(_));

    Ok(())
}

#[test]
fn parse_double_quoted_text() -> Result<()> {
    assert_ron_snapshot!(test_parse(r#""a ${b} c""#)?);
    Ok(())
}

#[test]
fn parse_gettext_double_quoted_text() -> Result<()> {
    assert_ron_snapshot!(test_parse(r#"$"a ${b} c""#)?);
    Ok(())
}

#[test]
fn parse_command_substitution() -> Result<()> {
    expansion_parser::command_substitution("$(echo hi)", &ParserOptions::default())?;

    assert_ron_snapshot!(test_parse("$(echo hi)")?);

    Ok(())
}

#[test]
fn parse_command_substitution_with_embedded_quotes() -> Result<()> {
    expansion_parser::command_substitution(r#"$(echo "hi")"#, &ParserOptions::default())?;

    assert_ron_snapshot!(test_parse(r#"$(echo "hi")"#)?);
    Ok(())
}

#[test]
fn parse_command_substitution_with_multibyte_chars() -> Result<()> {
    assert_ron_snapshot!(test_parse("é$(echo “ü”)ñ")?);
    Ok(())
}

#[test]
fn parse_command_substitution_with_embedded_extglob() -> Result<()> {
    assert_ron_snapshot!(test_parse("$(echo !(x))")?);
    Ok(())
}

#[test]
fn parse_command_sub_with_unbalanced_single_quote() -> Result<()> {
    assert_ron_snapshot!(test_parse(indoc! {r#"
        "$(cat <<'EOF'
        it's here
        EOF
        )""#})?);
    Ok(())
}

#[test]
fn parse_command_sub_with_unbalanced_backtick() -> Result<()> {
    assert_ron_snapshot!(test_parse(indoc! {r#"
        "$(cat <<'EOF'
        a ` b
        EOF
        )""#})?);
    Ok(())
}

#[test]
fn parse_command_sub_with_balanced_double_quotes() -> Result<()> {
    assert_ron_snapshot!(test_parse(indoc! {r#"
        "$(cat <<'EOF'
        "hello"
        EOF
        )""#})?);
    Ok(())
}

#[test]
fn parse_command_sub_with_balanced_single_quotes() -> Result<()> {
    assert_ron_snapshot!(test_parse(indoc! {r#"
        "$(cat <<'EOF'
        'hello'
        EOF
        )""#})?);
    Ok(())
}

#[test]
fn parse_command_sub_with_balanced_backticks() -> Result<()> {
    assert_ron_snapshot!(test_parse(indoc! {r#"
        "$(cat <<'EOF'
        `hello`
        EOF
        )""#})?);
    Ok(())
}

#[test]
fn parse_backquoted_command() -> Result<()> {
    assert_ron_snapshot!(test_parse("`echo hi`")?);
    Ok(())
}

#[test]
fn parse_backquoted_command_in_double_quotes() -> Result<()> {
    assert_ron_snapshot!(test_parse(r#""`echo hi`""#)?);
    Ok(())
}

#[rstest]
#[case::escaped_backslash_before_digit(r"`printf \\2`", r"printf \2")]
#[case::two_escaped_backslashes_before_digit(r"`printf \\\\2`", r"printf \\2")]
#[case::escaped_dollar_backquote_and_quote(r#"`echo \$x \` \" \a`"#, r#"echo $x ` \" \a"#)]
// A backslash left ending the command is escaped to keep it
// literal.
#[case::escaped_backslash_at_end(r"`printf \\`", r"printf \\")]
#[case::two_escaped_backslashes_at_end(r"`printf \\\\`", r"printf \\")]
#[case::three_escaped_backslashes_at_end(r"`printf \\\\\\`", r"printf \\\\")]
fn parse_backquoted_command_escapes(#[case] input: &str, #[case] expected: &str) -> Result<()> {
    let parsed = parse(input, &ParserOptions::default())?;
    assert_matches!(
        &parsed[..],
        [WordPieceWithSource { piece: WordPiece::BackquotedCommandSubstitution(command), start_index: _, end_index: _ }]
            if command == expected,
        "parsing {input:?}"
    );
    Ok(())
}

#[test]
fn parse_extglob_with_embedded_parameter() -> Result<()> {
    assert_ron_snapshot!(test_parse("+([$var])")?);
    Ok(())
}

#[test]
fn parse_arithmetic_expansion() -> Result<()> {
    assert_ron_snapshot!(test_parse("$((0))")?);
    Ok(())
}

#[test]
fn parse_arithmetic_expansion_with_parens() -> Result<()> {
    assert_ron_snapshot!(test_parse("$((((1+2)*3)))")?);
    Ok(())
}

#[rstest]
fn parse_arithmetic_expansion_with_unmatched_brackets(
    #[values("echo unexpected [", "1[", "a[1", "[ [")] expr: &str,
) -> Result<()> {
    // Invalid arithmetic must stay arithmetic, rather than fall back to
    // executing the expression as a command substitution.
    let word = std::format!("$(({expr}))");
    let parsed = parse(&word, &ParserOptions::default())?;
    assert_matches!(
        parsed.as_slice(),
        [WordPieceWithSource { piece: WordPiece::ArithmeticExpression(e), start_index: _, end_index: _ }] if e.text == expr,
        "for {word:?}"
    );
    Ok(())
}

#[rstest]
#[case::arithmetic_expansion("$((", "))")]
#[case::legacy_arithmetic_expansion("$[", "]")]
fn parse_arithmetic_expansion_with_deep_brackets(
    #[case] open: &str,
    #[case] close: &str,
) -> Result<()> {
    // Brackets in the expression must not grow the word parser's call
    // stack. Arithmetic evaluation can reject this expression after
    // its boundaries are found.
    let expr = std::format!("{}1{}", "[".repeat(15_000), "]".repeat(15_000));
    let word = std::format!("{open}{expr}{close}");
    let parsed = parse(&word, &ParserOptions::default())?;
    assert_matches!(
        parsed.as_slice(),
        [WordPieceWithSource { piece: WordPiece::ArithmeticExpression(e), start_index: _, end_index: _ }] if e.text == expr
    );
    Ok(())
}

#[rstest]
#[case::subscript("$[a[1]]", "a[1]")]
#[case::subscript_in_sum("$[ a[1] + 1 ]", " a[1] + 1 ")]
#[case::nested_subscripts("$[ a[ a[0] ] ]", " a[ a[0] ] ")]
#[case::expansions_in_subscript_and_sum("$[ a[$[1]] + $(printf 2) ]", " a[$[1]] + $(printf 2) ")]
#[case::quoted_bracket("$[ 'é]' ]", " 'é]' ")]
#[case::escaped_bracket("$[ \\] ]", " \\] ")]
fn parse_legacy_arithmetic_expansion_with_array_subscripts(
    #[case] word: &str,
    #[case] expr: &str,
) -> Result<()> {
    let parsed = parse(word, &ParserOptions::default())?;
    assert_matches!(
        parsed.as_slice(),
        [WordPieceWithSource { piece: WordPiece::ArithmeticExpression(e), start_index: _, end_index: _ }] if e.text == expr,
        "for {word:?}"
    );
    Ok(())
}

// As in bash, a `$` before `(` or `[` always starts an expansion; if
// none parses, the text is malformed, not literal text.
#[rstest]
fn parse_malformed_expansions_as_errors(
    #[values("a$(echo", r#""$(echo""#, "$((1 +", "$[1 +", r#""a $[1 + b""#)] word: &str,
) {
    assert!(
        parse(word, &ParserOptions::default()).is_err(),
        "for {word:?}"
    );
}

#[rstest]
fn parse_malformed_expansions_in_heredoc_as_errors(
    #[values("a $(echo hi\n", "a $(echo 'b) c\n", "a $((1 + b\n", "a $[1 + b\n")] body: &str,
) {
    assert!(
        parse_heredoc(body, &ParserOptions::default()).is_err(),
        "for {body:?}"
    );
}

fn nested_in_parameter_expansions(inner: &str) -> String {
    std::format!("{}{inner}{}\n", "${x:-".repeat(30), "}".repeat(30))
}

// Each `${...}` can match any of ~20 parameter expression forms; unless
// its parse is memoized, a failure within (e.g., an
// unterminated `$(`) is re-discovered by each form, taking time
// exponential in the nesting depth.
#[rstest]
#[case::command_substitution("$(echo")]
#[case::arithmetic_expansion("$((1 +")]
fn parse_malformed_expansions_nested_in_parameter_expansions_quickly(#[case] inner: &str) {
    let body = nested_in_parameter_expansions(inner);
    assert_matches!(
        parse_heredoc(&body, &ParserOptions::default()),
        Err(WordParseError::Word(word, _)) if word == body
    );
}

#[test]
fn parse_malformed_expansion_nested_in_quoted_parameter_expansions_quickly() {
    let quoted = std::format!(r#""{}""#, nested_in_parameter_expansions("$[1").trim_end());
    assert_matches!(
        parse(&quoted, &ParserOptions::default()),
        Err(WordParseError::Word(word, _)) if word == quoted
    );
}

#[rstest]
fn parse_lone_dollar_signs_as_text(
    #[values("$", "a$", "$ b", "$%", r#""$""#, r#""a$ b""#, r#""$'x'""#, "${x}$")] word: &str,
) -> Result<()> {
    parse(word, &ParserOptions::default())?;
    Ok(())
}

#[test]
fn parse_lone_dollar_signs_in_heredoc_as_text() -> Result<()> {
    parse_heredoc("cost: $5 $ $% \"$'x'\" a$\n", &ParserOptions::default())?;
    Ok(())
}

#[test]
fn parse_heredoc_with_command_substitutions_nested_too_deeply() -> Result<()> {
    // Here-doc bodies aren't tokenized along with the script, so the word
    // parser is the first to find nesting past the tokenizer's
    // limit; that's an error, not literal text.
    let nested = |depth: u32| {
        let depth = usize::try_from(depth).unwrap();
        std::format!("{}:{}\n", "$(".repeat(depth), ")".repeat(depth))
    };
    let limit = tokenizer::MAX_EXPANSION_NESTING;
    let options = ParserOptions::default();
    parse_heredoc(&nested(limit), &options)?;
    let too_deep = nested(limit + 1);
    assert_matches!(
        parse_heredoc(&too_deep, &options),
        Err(WordParseError::Word(word, _)) if word == too_deep
    );
    Ok(())
}

#[test]
fn test_arithmetic_word_parsing() {
    let options = ParserOptions::default();

    expansion_parser::is_arithmetic_word("a", &options).unwrap();
    expansion_parser::is_arithmetic_word("b", &options).unwrap();
    expansion_parser::is_arithmetic_word(" a + b ", &options).unwrap();
    expansion_parser::is_arithmetic_word("(a)", &options).unwrap();
    expansion_parser::is_arithmetic_word("((a))", &options).unwrap();
    expansion_parser::is_arithmetic_word("(((a)))", &options).unwrap();
    expansion_parser::is_arithmetic_word("(1+2)", &options).unwrap();
    expansion_parser::is_arithmetic_word("(1+2)*3", &options).unwrap();
    expansion_parser::is_arithmetic_word("((1+2)*3)", &options).unwrap();
}

#[test]
fn test_arithmetic_word_piece_parsing() {
    let options = ParserOptions::default();

    expansion_parser::is_arithmetic_word_piece("a", &options).unwrap();
    expansion_parser::is_arithmetic_word_piece("b", &options).unwrap();
    expansion_parser::is_arithmetic_word_piece(" a + b ", &options).unwrap();
    expansion_parser::is_arithmetic_word_piece("(a)", &options).unwrap();
    expansion_parser::is_arithmetic_word_piece("((a))", &options).unwrap();
    expansion_parser::is_arithmetic_word_piece("(((a)))", &options).unwrap();
    expansion_parser::is_arithmetic_word_piece("(1+2)", &options).unwrap();
    expansion_parser::is_arithmetic_word_piece("((1+2))", &options).unwrap();
    expansion_parser::is_arithmetic_word_piece("((1+2)*3)", &options).unwrap();
    assert!(expansion_parser::is_arithmetic_word_piece("(a", &options).is_err());
    assert!(expansion_parser::is_arithmetic_word_piece("(a))", &options).is_err());
    assert!(expansion_parser::is_arithmetic_word_piece("((a)", &options).is_err());
}

// Each case names its snapshot, since cases of one rstest function
// would otherwise share the name insta derives from it.
#[rstest]
#[case::alternatives_between_text("x{a,b}y", "brace_expansion_parsing")]
#[case::nested_alternatives("{a,b{1,2}}", "brace_expansion_parsing-2")]
fn test_brace_expansion_parsing(#[case] input: &str, #[case] snapshot: &str) -> Result<()> {
    let options = ParserOptions::default();

    assert_ron_snapshot!(
        snapshot,
        parse_brace_expansions(input, &options)?
            .ok_or_else(|| anyhow::anyhow!("Expected brace expansion to be parsed successfully"))?
    );

    Ok(())
}

#[test]
fn test_scalar_assignment_parsing() -> Result<()> {
    let options = ParserOptions::default();

    parse_scalar_assignment("x=3", &options)?;
    parse_scalar_assignment("x=", &options)?;
    parse_scalar_assignment("x[3]=a", &options)?;
    parse_scalar_assignment("x[${y[3]}]=a", &options)?;
    parse_scalar_assignment("x[y[3]]=a", &options)?;
    Ok(())
}

#[test]
fn parse_compound_assignment() {
    let options = ParserOptions::default();
    let parse = |value| super::parse_compound_assignment(value, &options);

    assert_matches!(parse("()").as_deref(), Some([]));

    assert_matches!(parse("(1 2)").as_deref(), Some([(None, first), (None, second)])
        if first.text == "1" && second.text == "2");

    assert_matches!(
        parse(r#"([key]=value "other one")"#).as_deref(),
        Some([(Some(key), value), (None, other)])
            if key.text == "key"
                && value.text == "value"
                && other.text == r#""other one""#);

    // Text that is not exclusively a compound value must not be accepted;
    // otherwise trailing shell syntax hidden in an expanded value
    // would be silently dropped.
    assert!(parse(r#"(x); printf "INJECTED\n"; #"#).is_none());
    assert!(parse("(unterminated").is_none());
    assert!(parse("plain text").is_none());
    assert!(parse("").is_none());
}
