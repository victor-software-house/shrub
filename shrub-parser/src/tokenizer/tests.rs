//! Tests of the tokenizer, among them every snapshot test.

use anyhow::Result;
use ctl_fixture::fixture;
use indoc::{formatdoc, indoc};
use insta::assert_ron_snapshot;
use pretty_assertions::assert_eq;

use super::*;

mod expansions;
mod extglobs;
mod here_docs;
mod line_continuations;
mod quote_removal;

#[derive(serde::Serialize, serde::Deserialize)]
struct TokenizerResult<'a> {
    input: &'a str,
    result: Vec<Token>,
}

fn test_tokenizer(input: &str) -> Result<TokenizerResult<'_>> {
    Ok(TokenizerResult {
        input,
        result: tokenize_str(input)?,
    })
}

#[test]
fn tokenize_empty() -> Result<()> {
    let tokens = tokenize_str("")?;
    assert_eq!(tokens.len(), 0);
    Ok(())
}

#[test]
fn tokenize_line_continuation() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer(indoc! {r"
    a\
    bc"})?);
    Ok(())
}

#[test]
fn tokenize_operators() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer("a>>b")?);
    Ok(())
}

#[test]
fn tokenize_operator_followed_by_backslash() -> Result<()> {
    // The `;` ends before the escaped `b`. The `|` ends after the line
    // continuation following it (as a word would), and the `c`
    // starts on the next line.
    let input = indoc!(
        r"
            a;\b|\
              c"
    );
    assert_ron_snapshot!(test_tokenizer(input)?);
    Ok(())
}

#[test]
fn tokenize_comment() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer(indoc! {r"
                a #comment
            "})?);
    Ok(())
}

#[test]
fn tokenize_comment_in_command_substitution() {
    // A comment inside `$( )` is a comment however many blanks precede its
    // `#`, even though blanks are kept in tokens there, so the
    // apostrophe in its text doesn't open a quote. The comment is
    // dropped from the text reconstructed for the substitution, leaving
    // just the blanks that preceded it, as written.
    for prefix in ["", " ", "  ", "   ", "\t", "\t\t", " \t", "\t "] {
        let input = formatdoc! {"
                $({prefix}# it's a comment
                )
            "};
        let tokens = tokenize_str(input.as_str()).unwrap();
        let token_strs: Vec<_> = tokens.iter().map(Token::to_str).collect();
        assert_eq!(
            token_strs,
            [
                formatdoc! {"
                        $({prefix}
                        )"}
                .as_str(),
                "\n",
            ],
            "tokenizing {input:?}"
        );
    }
}

#[test]
fn tokenize_comment_at_eof() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer(r"a #comment")?);
    Ok(())
}

#[test]
fn tokenize_empty_here_doc() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer(indoc! {r"
                cat <<HERE
                HERE
            "})?);
    Ok(())
}

#[test]
fn tokenize_here_doc() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer(indoc! {r"
                cat <<HERE
                SOMETHING
                HERE
                echo after
            "})?);
    assert_ron_snapshot!(test_tokenizer(indoc! {r"
                cat <<HERE
                SOMETHING
                HERE
            "})?);
    assert_ron_snapshot!(test_tokenizer(indoc! {r"
                cat <<HERE
                SOMETHING
                HERE

            "})?);
    assert_ron_snapshot!(test_tokenizer(indoc! {r"
                cat <<HERE
                SOMETHING
                HERE"})?);
    Ok(())
}

#[test]
fn tokenize_here_doc_with_tab_removal() -> Result<()> {
    let input = fixture!("tokenizer/here_doc_with_tab_removal.sh").text();
    assert_ron_snapshot!(test_tokenizer(&input)?);
    Ok(())
}

#[test]
fn tokenize_here_doc_with_other_tokens() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer(indoc! {r"
                cat <<EOF | wc -l
                A B C
                1 2 3
                D E F
                EOF
            "})?);
    Ok(())
}

#[test]
fn tokenize_multiple_here_docs() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer(indoc! {r"
                cat <<HERE1 <<HERE2
                SOMETHING
                HERE1
                OTHER
                HERE2
                echo after
            "})?);
    Ok(())
}

#[test]
fn tokenize_here_doc_in_command_substitution() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer(indoc! {r"
                echo $(cat <<HERE
                TEXT
                HERE
                )"})?);
    Ok(())
}

#[test]
fn tokenize_here_doc_in_double_quoted_command_substitution() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer(indoc! {r#"
                echo "$(cat <<HERE
                TEXT
                HERE
                )""#})?);
    Ok(())
}

#[test]
fn tokenize_here_doc_in_double_quoted_command_substitution_with_space() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer(indoc! {r#"
                echo "$(cat << HERE
                TEXT
                HERE
                )""#})?);
    Ok(())
}

#[test]
fn tokenize_complex_here_docs_in_command_substitution() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer(indoc! {r"
                echo $(cat <<HERE1 <<HERE2 | wc -l
                TEXT
                HERE1
                OTHER
                HERE2
                )"})?);
    Ok(())
}

#[test]
fn tokenize_simple_backquote() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer(r"echo `echo hi`")?);
    Ok(())
}

#[test]
fn tokenize_backquote_with_escape() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer(r"echo `echo\`hi`")?);
    Ok(())
}

#[test]
fn tokenize_command_substitution() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer("a$(echo hi)b c")?);
    Ok(())
}

#[test]
fn tokenize_command_substitution_with_subshell() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer("$( (:) )")?);
    Ok(())
}

#[test]
fn tokenize_command_substitution_containing_extglob() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer("echo $(echo !(x))")?);
    Ok(())
}

#[test]
fn tokenize_arithmetic_expression() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer("a$((1+2))b c")?);
    Ok(())
}

#[test]
fn tokenize_arithmetic_expression_with_space() -> Result<()> {
    // N.B. The spacing comes out a bit odd, but it gets processed okay
    // by later stages.
    assert_ron_snapshot!(test_tokenizer("$(( 1 ))")?);
    Ok(())
}

#[test]
fn tokenize_arithmetic_expression_with_parens() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer("$(( (0) ))")?);
    Ok(())
}

#[test]
fn tokenize_special_parameters() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer("$$")?);
    assert_ron_snapshot!(test_tokenizer("$@")?);
    assert_ron_snapshot!(test_tokenizer("$!")?);
    assert_ron_snapshot!(test_tokenizer("$?")?);
    assert_ron_snapshot!(test_tokenizer("$*")?);
    Ok(())
}

#[test]
fn tokenize_unbraced_parameter_expansion() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer("$x")?);
    assert_ron_snapshot!(test_tokenizer("a$x")?);
    Ok(())
}

#[test]
fn tokenize_braced_parameter_expansion() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer("${x}")?);
    assert_ron_snapshot!(test_tokenizer("a${x}b")?);
    Ok(())
}

#[test]
fn tokenize_braced_parameter_expansion_with_escaping() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer(r"a${x\}}b")?);
    Ok(())
}

#[test]
fn tokenize_whitespace() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer("1 2 3")?);
    Ok(())
}

#[test]
fn tokenize_escaped_whitespace() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer(r"1\ 2 3")?);
    Ok(())
}

#[test]
fn tokenize_single_quote() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer(r"x'a b'y")?);
    Ok(())
}

#[test]
fn tokenize_double_quote() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer(r#"x"a b"y"#)?);
    Ok(())
}

#[test]
fn tokenize_double_quoted_command_substitution() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer(r#"x"$(echo hi)"y"#)?);
    Ok(())
}

#[test]
fn tokenize_double_quoted_arithmetic_expression() -> Result<()> {
    assert_ron_snapshot!(test_tokenizer(r#"x"$((1+2))"y"#)?);
    Ok(())
}
