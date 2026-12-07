//! Tests of here-documents and their tags.

use anyhow::Result;
use indoc::{formatdoc, indoc};
use pretty_assertions::{assert_eq, assert_matches};

use crate::tokenizer::{Token, TokenizerError, tokenize_str};

#[test]
fn tokenize_unterminated_here_doc() {
    let result = tokenize_str(indoc! {r"
            cat <<HERE
            SOMETHING
        "});
    assert_matches!(
        result,
        Err(TokenizerError::UnterminatedHereDocuments(tags, _)) if tags == "`HERE`"
    );
}

#[test]
fn tokenize_here_tag_with_unterminated_expansion() {
    // An expansion in a here tag, left open at the end of the input. What's
    // inside it (often just blanks here) is part of the tag's word,
    // not a tag of its own, so the input simply ends mid-expansion.
    for input in [
        "<<E$[\t\t",
        "<<-E$[\t\t",
        "<<E$(\t\t",
        "<<E$((\t\t",
        "<<E\"$[\t\t",
        "x <<$(( )",
        "cat <<'' $(",
    ] {
        assert_matches!(
            tokenize_str(input),
            Err(TokenizerError::UnterminatedExpansion),
            "for {input:?}"
        );
    }
}

#[test]
fn tokenize_here_doc_with_empty_quoted_tag_at_end_of_input() {
    // Tags that are empty once unquoted, with the input ending before any
    // body. An empty tag matches anywhere, but only a body can end
    // at it, and none has started.
    for input in ["cat <<'' ", r#"cat <<"" "#] {
        assert_matches!(
            tokenize_str(input),
            Err(TokenizerError::UnterminatedHereDocuments(..)),
            "for {input:?}"
        );
    }
}

#[test]
fn tokenize_here_tag_containing_expansions() {
    for tag in ["$(x)", "E${x}", "$((1 + 2))", "$[1]", "$(echo  a)", "\r"] {
        let input = formatdoc! {"
            cat <<{tag}
            body
            {tag}
        "};
        assert_matches!(
            tokenize_str(input.as_str()),
            Ok(tokens) if tokens.iter().any(|t| matches!(t, Token::Word(w, _) if w == "body\n")),
            "for {input:?}"
        );
    }
}

#[test]
fn tokenize_missing_here_tag_reports_what_was_found() {
    for (input, found) in [
        ("cat <<\n", "\n"),
        ("cat <<;", ";"),
        (
            indoc! {r"
                cat <<)|$(
                )"},
            ")",
        ),
        ("echo $(cat <<  )", ")"),
        ("echo $(cat <<)", ")"),
        (r#"echo "$(cat <<-)""#, ")"),
    ] {
        assert_matches!(
            tokenize_str(input),
            Err(TokenizerError::MissingHereTag(actual)) if actual == found,
            "for {input:?}"
        );
    }
}

#[test]
fn tokenize_input_ending_where_here_tag_expected_is_incomplete() {
    // More input could still supply the tag, as after a line continuation.
    // (Input ending right at the operator, even after a line
    // continuation, is left to the parser.)
    for input in ["cat << ", "cat << \\\n"] {
        assert_matches!(
            tokenize_str(input),
            Err(e) if e.is_incomplete(),
            "for {input:?}"
        );
    }
}

#[test]
fn tokenize_here_doc_operator_in_parameter_expansion_is_literal() {
    // Bash recognizes no operators directly inside `${...}`.
    for word in ["${x:-<<}", "${x:-<< foo}", "${x:-a<<b}", "${x:-<<-EOF}"] {
        let input = std::format!("echo {word}\n");
        assert_matches!(
            tokenize_str(input.as_str()),
            Ok(tokens) if tokens.iter().any(|t| matches!(t, Token::Word(w, _) if w == word)),
            "for {input:?}"
        );
    }
}

// The body is read from the lines after the substitution's, ahead of
// any other here-documents pending by then, and becomes part of
// the substitution's text.
const HERE_DOCS_LEFT_OPEN_BY_SUBSTITUTIONS: &[(&str, &[&str])] = &[
    (
        indoc! {r#"
            x="$(cat <<EOF)"
            body
            EOF
        "#},
        &[
            indoc! {r#"
                x="$(cat <<EOF
                body
                EOF
                )""#},
            "\n",
        ],
    ),
    (
        indoc! {r#"
            echo "[$(cat <<EOF | tr a-z A-Z)]"
            body
            EOF
        "#},
        &[
            "echo",
            indoc! {r#"
                "[$(cat <<EOF | tr a-z A-Z
                body
                EOF
                )]""#},
            "\n",
        ],
    ),
    (
        indoc! {"
            echo \"[$(cat <<A; cat <<-B)]\"
            a
            A
            \tb
            \tB
        "},
        &[
            "echo",
            indoc! {r#"
                "[$(cat <<A; cat <<-B
                a
                A
                b
                B
                )]""#},
            "\n",
        ],
    ),
    (
        indoc! {r#"
            echo "[$(echo $(cat <<EOF))]"
            body
            EOF
        "#},
        &[
            "echo",
            indoc! {r#"
                "[$(echo $(cat <<EOF
                body
                EOF
                ))]""#},
            "\n",
        ],
    ),
    (
        indoc! {r#"
            echo "[${x:-$(cat <<EOF)}]"
            body
            EOF
        "#},
        &[
            "echo",
            indoc! {r#"
                "[${x:-$(cat <<EOF
                body
                EOF
                )}]""#},
            "\n",
        ],
    ),
    (
        indoc! {r#"
            cat <<A; echo "[$(cat <<B)]"
            b
            B
            a
            A
        "#},
        &[
            "cat",
            "<<",
            "A",
            "a\n",
            "A",
            ";",
            "echo",
            indoc! {r#"
                "[$(cat <<B
                b
                B
                )]""#},
            "\n",
        ],
    ),
    (
        indoc! {r#"
            echo "[$(cat <<A)]" "[$(cat <<B)]"
            a
            A
            b
            B
        "#},
        &[
            "echo",
            indoc! {r#"
                "[$(cat <<A
                a
                A
                )]""#},
            indoc! {r#"
                "[$(cat <<B
                b
                B
                )]""#},
            "\n",
        ],
    ),
];

#[test]
fn tokenize_here_doc_left_open_by_command_substitution() -> Result<()> {
    for &(input, expected) in HERE_DOCS_LEFT_OPEN_BY_SUBSTITUTIONS {
        let tokens = tokenize_str(input)?;
        let token_strs: Vec<_> = tokens.iter().map(Token::to_str).collect();
        assert_eq!(token_strs, expected, "for {input:?}");
    }

    // The rest of the line keeps its place in the input, and the next line
    // follows the body.
    let tokens = tokenize_str(indoc! {r#"
        echo "$(cat <<EOF)" x
        body
        EOF
        y
    "#})?;
    let positions: Vec<_> = tokens
        .iter()
        .map(|t| {
            (
                t.to_str(),
                t.location().start.line,
                t.location().start.column,
            )
        })
        .collect();
    assert_eq!(
        positions,
        [
            ("echo", 1, 1),
            (
                indoc! {r#"
                    "$(cat <<EOF
                    body
                    EOF
                    )""#},
                1,
                6,
            ),
            ("x", 1, 21),
            ("\n", 1, 22),
            ("y", 4, 1),
            ("\n", 4, 2),
        ]
    );

    Ok(())
}

#[test]
fn tokenize_unterminated_here_doc_names_its_tag() {
    assert_matches!(
        tokenize_str(indoc! {r"
            cat <<]|$[
            ]"}),
        Err(TokenizerError::UnterminatedHereDocuments(tags, _)) if tags == "`]`"
    );
}

#[test]
fn tokenize_missing_here_tag() {
    let result = tokenize_str(indoc! {r"
            cat <<
        "});
    assert_matches!(
        result,
        Err(TokenizerError::MissingHereTag(found)) if found == "\n"
    );
}
