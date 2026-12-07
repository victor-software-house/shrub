//! Tests the arguments and range a completion function sees.

use anyhow::Result;
use indoc::indoc;
use rstest::rstest;
use shrub_builtins::ShellBuilderExt;
use shrub_core::{Error, Failure};

use crate::common::{TestShell, candidate_texts, replaced_range};

/// Tests that interactive completion sets `COMP_KEY` and `COMP_TYPE` to 9
/// (TAB).
#[tokio::test(flavor = "multi_thread")]
async fn interactive_completion_sets_comp_type_and_comp_key() -> Result<()> {
    let mut shell = shrub_core::Shell::builder()
        .profile(shrub_core::ProfileLoadBehavior::Skip)
        .rc(shrub_core::RcLoadBehavior::Skip)
        .default_builtins(shrub_builtins::BuiltinSet::BashMode)
        // Don't leave external commands running when a test drops a completion.
        .kill_external_commands_on_drop(true)
        .build()
        .await?;

    // Register a completion function that captures COMP_KEY and COMP_TYPE.
    let exec_params = shell.default_exec_params();
    let source_origin = shrub_core::SourceOrigin::default();
    shell
        .run_string(
            indoc! {r"

                _test_comp() {
                    CAPTURED_COMP_KEY=$COMP_KEY
                    CAPTURED_COMP_TYPE=$COMP_TYPE
                    COMPREPLY=(done)
                }
                complete -F _test_comp mycmd
            "}
            .to_string(),
            &source_origin,
            &exec_params,
        )
        .await?;

    // Trigger interactive completion.
    let _completions = shell.complete("mycmd ", 6).await?;

    // Check the captured values.
    let comp_key = shell
        .env()
        .get("CAPTURED_COMP_KEY")
        .map(|(_, v)| v.value().to_cow_str(&shell).to_string());
    let comp_type = shell
        .env()
        .get("CAPTURED_COMP_TYPE")
        .map(|(_, v)| v.value().to_cow_str(&shell).to_string());

    assert_eq!(comp_key.as_deref(), Some("9"), "COMP_KEY should be 9 (TAB)");
    assert_eq!(
        comp_type.as_deref(),
        Some("9"),
        "COMP_TYPE should be 9 (TAB)"
    );

    Ok(())
}

/// Tests completing right after a word-break char (e.g. `--opt=`): like
/// readline, the word being completed is the empty one after the `=`, even
/// though `COMP_WORDS` still sees `=` as its own word.
#[tokio::test(flavor = "multi_thread")]
async fn complete_after_word_break_char() -> Result<()> {
    let mut test_shell = TestShell::new().await?;
    test_shell
        .run(indoc! {r#"

            _test_comp() {
                CAPTURED="[$2][$3][${COMP_WORDS[COMP_CWORD]}]"
                COMPREPLY=(root)
            }
            complete -F _test_comp mycmd
            complete -W "root" mycmd2
        "#})
        .await?;

    let line = "mycmd --owner=";
    let completions = test_shell.complete(line, line.len()).await?;
    assert_eq!(replaced_range(&completions)?, line.len()..line.len());
    assert_eq!(candidate_texts(&completions), ["root"]);

    assert_eq!(
        test_shell.get_var("CAPTURED").as_deref(),
        Some("[][--owner][=]")
    );

    let line = "mycmd2 a:";
    let completions = test_shell.complete(line, line.len()).await?;
    assert_eq!(replaced_range(&completions)?, line.len()..line.len());
    assert_eq!(candidate_texts(&completions), ["root"]);

    // Cursor inside a run of word-break chars: still the empty word at the
    // cursor.
    let line = "mycmd2 a:=val";
    let cursor = "mycmd2 a:".len();
    let completions = test_shell.complete(line, cursor).await?;
    assert_eq!(replaced_range(&completions)?, cursor..cursor);
    assert_eq!(candidate_texts(&completions), ["root"]);

    let line = "mycmd --owner:=val";
    let cursor = "mycmd --owner:".len();
    test_shell.complete(line, cursor).await?;
    assert_eq!(
        test_shell.get_var("CAPTURED").as_deref(),
        Some("[][--owner][:=]")
    );

    Ok(())
}

/// Checks what a completion function sees for the word being completed (`$2`),
/// the one before it (`$3`), and `COMP_WORDS`/`COMP_CWORD`, for `input` with
/// the cursor at its `|`.
async fn check_completion_function_args(input: &str, expected: &str) -> Result<()> {
    let mut test_shell = TestShell::new().await?;
    test_shell
        .run(indoc! {r#"

            _test_comp() {
                local IFS=,
                CAPTURED="\$2=<$2> \$3=<$3> CWORD=$COMP_CWORD WORDS=<${COMP_WORDS[*]}>"
            }
            complete -F _test_comp mycmd
        "#})
        .await?;

    test_shell.set_var("CAPTURED", "")?;
    test_shell.complete_at_marker(input).await?;
    assert_eq!(
        test_shell.get_var("CAPTURED").as_deref(),
        Some(expected),
        "{input}"
    );

    Ok(())
}

// Expected values in the tests below were captured from bash 5.3 by pressing
// Tab at the cursor.

#[rstest]
#[case::word_end("mycmd aa|", "$2=<aa> $3=<mycmd> CWORD=1 WORDS=<mycmd,aa>")]
#[case::after_word_and_space("mycmd aa |", "$2=<> $3=<aa> CWORD=2 WORDS=<mycmd,aa,>")]
#[case::inside_word("mycmd a|b", "$2=<a> $3=<mycmd> CWORD=1 WORDS=<mycmd,ab>")]
#[case::before_word("mycmd |aa", "$2=<> $3=<mycmd> CWORD=1 WORDS=<mycmd,aa>")]
#[case::word_end_before_spaces("mycmd aa|  bb", "$2=<aa> $3=<mycmd> CWORD=1 WORDS=<mycmd,aa,bb>")]
#[case::between_spaces("mycmd aa | bb", "$2=<> $3=<aa> CWORD=2 WORDS=<mycmd,aa,,bb>")]
#[case::before_second_word("mycmd aa |bb", "$2=<> $3=<aa> CWORD=2 WORDS=<mycmd,aa,bb>")]
#[case::after_equals(
    "mycmd --owner=|",
    "$2=<> $3=<--owner> CWORD=2 WORDS=<mycmd,--owner,=>"
)]
#[case::after_equals_before_value(
    "mycmd --owner=|val",
    "$2=<> $3=<=> CWORD=3 WORDS=<mycmd,--owner,=,val>"
)]
#[case::before_equals(
    "mycmd --owner|=val",
    "$2=<--owner> $3=<--owner> CWORD=2 WORDS=<mycmd,--owner,=,val>"
)]
#[case::inside_run_of_break_chars("mycmd a:|=val", "$2=<> $3=<a> CWORD=2 WORDS=<mycmd,a,:=,val>")]
#[case::after_colon("mycmd a:|", "$2=<> $3=<a> CWORD=2 WORDS=<mycmd,a,:>")]
#[case::open_double_quote(r#"mycmd "a b|"#, r#"$2=<a b> $3=<mycmd> CWORD=1 WORDS=<mycmd,"a b>"#)]
#[case::open_single_quote("mycmd 'a b|", "$2=<a b> $3=<mycmd> CWORD=1 WORDS=<mycmd,'a b>")]
#[case::quote_opened_inside_word("mycmd a'b c|", "$2=<b c> $3=<mycmd> CWORD=1 WORDS=<mycmd,a'b c>")]
#[case::after_closed_quote("mycmd 'a b'|", "$2=<'a b'> $3=<mycmd> CWORD=1 WORDS=<mycmd,'a b'>")]
#[case::text_after_closed_quote(
    "mycmd 'a b'c|",
    "$2=<'a b'c> $3=<mycmd> CWORD=1 WORDS=<mycmd,'a b'c>"
)]
#[case::escaped_space(r"mycmd a\ b|", r"$2=<a\ b> $3=<mycmd> CWORD=1 WORDS=<mycmd,a\ b>")]
#[case::colon_in_open_double_quote(
    r#"mycmd "a:b|"#,
    r#"$2=<a:b> $3=<mycmd> CWORD=1 WORDS=<mycmd,"a:b>"#
)]
#[case::open_double_quote_after_equals(
    r#"mycmd x="a b|"#,
    r#"$2=<a b> $3=<=> CWORD=3 WORDS=<mycmd,x,=,"a b>"#
)]
#[case::open_single_quote_after_equals(
    "mycmd --opt='a b|",
    "$2=<a b> $3=<=> CWORD=3 WORDS=<mycmd,--opt,=,'a b>"
)]
#[case::escaped_colon(r"mycmd a\:b|", r"$2=<a\:b> $3=<mycmd> CWORD=1 WORDS=<mycmd,a\:b>")]
#[case::escaped_quote_in_double_quotes(
    r#"mycmd "a\"b c|"#,
    r#"$2=<a\"b c> $3=<mycmd> CWORD=1 WORDS=<mycmd,"a\"b c>"#
)]
#[case::colon_after_quoted_word("mycmd 'a:b' c:|", "$2=<> $3=<c> CWORD=3 WORDS=<mycmd,'a:b',c,:>")]
#[case::colon_after_quoted_part(
    r#"mycmd a"b"c:d|"#,
    r#"$2=<d> $3=<:> CWORD=3 WORDS=<mycmd,a"b"c,:,d>"#
)]
#[case::at_sign_inside_word("mycmd a@b|", "$2=<@b> $3=<@> CWORD=3 WORDS=<mycmd,a,@,b>")]
#[case::at_sign_after_colon("mycmd a:@b|", "$2=<@b> $3=<:@> CWORD=3 WORDS=<mycmd,a,:@,b>")]
#[case::trailing_at_sign("mycmd a@|", "$2=<@> $3=<a> CWORD=2 WORDS=<mycmd,a,@>")]
#[case::escaped_at_sign(r"mycmd a\@b|", r"$2=<a\@b> $3=<mycmd> CWORD=1 WORDS=<mycmd,a\@b>")]
#[case::at_sign_in_open_double_quote(
    r#"mycmd "a@b|"#,
    r#"$2=<a@b> $3=<mycmd> CWORD=1 WORDS=<mycmd,"a@b>"#
)]
#[case::open_ansi_c_quote("mycmd $'a b|", "$2=<a b> $3=<mycmd> CWORD=1 WORDS=<mycmd,$'a b>")]
#[case::redirection_after_space("mycmd a >b|", "$2=<b> $3=<>> CWORD=3 WORDS=<mycmd,a,>,b>")]
#[case::redirection_inside_word("mycmd a>b|", "$2=<b> $3=<>> CWORD=3 WORDS=<mycmd,a,>,b>")]
#[tokio::test(flavor = "multi_thread")]
async fn completion_function_args_match_bash(
    #[case] input: &str,
    #[case] expected: &str,
) -> Result<()> {
    check_completion_function_args(input, expected).await
}

/// Like bash, `COMP_WORDS` should keep a command or parameter substitution
/// together as one word, even though readline's word to complete (`$2`)
/// doesn't.
#[rstest]
#[case::open_command_substitution("mycmd $(a b|", "$2=<b> $3=<mycmd> CWORD=1 WORDS=<mycmd,$(a b>")]
#[case::closed_command_substitution(
    "mycmd $(a b)|",
    "$2=<b)> $3=<mycmd> CWORD=1 WORDS=<mycmd,$(a b)>"
)]
#[case::word_after_command_substitution(
    "mycmd $(a b) c|",
    "$2=<c> $3=<$(a b)> CWORD=2 WORDS=<mycmd,$(a b),c>"
)]
#[case::command_substitution_inside_word(
    "mycmd x$(a b)y|",
    "$2=<b)y> $3=<mycmd> CWORD=1 WORDS=<mycmd,x$(a b)y>"
)]
#[case::open_parameter_expansion("mycmd ${a:b|", "$2=<b> $3=<mycmd> CWORD=1 WORDS=<mycmd,${a:b>")]
#[expect(
    clippy::literal_string_with_formatting_args,
    reason = "the input is shell syntax"
)]
#[case::closed_parameter_expansion(
    "mycmd ${a:b}|",
    "$2=<b}> $3=<mycmd> CWORD=1 WORDS=<mycmd,${a:b}>"
)]
#[expect(
    clippy::literal_string_with_formatting_args,
    reason = "the input is shell syntax"
)]
#[case::word_after_parameter_expansion(
    "mycmd ${a:b} c|",
    "$2=<c> $3=<${a:b}> CWORD=2 WORDS=<mycmd,${a:b},c>"
)]
#[case::open_backquotes("mycmd `a b|", "$2=<b> $3=<mycmd> CWORD=1 WORDS=<mycmd,`a b>")]
#[tokio::test(flavor = "multi_thread")]
#[ignore = "TODO(completions): group $(...), ${...}, and `...` in COMP_WORDS"]
async fn completion_function_args_match_bash_in_substitutions(
    #[case] input: &str,
    #[case] expected: &str,
) -> Result<()> {
    check_completion_function_args(input, expected).await
}

/// Like bash, completion should only see the simple command containing the
/// cursor: after the last command separator, and past any leading variable
/// assignments.
#[rstest]
#[case::after_semicolon("echo x; mycmd a|", "$2=<a> $3=<mycmd> CWORD=1 WORDS=<mycmd,a>")]
#[case::after_and_list_operator("echo x && mycmd a|", "$2=<a> $3=<mycmd> CWORD=1 WORDS=<mycmd,a>")]
#[case::in_subshell("(mycmd a|", "$2=<a> $3=<mycmd> CWORD=1 WORDS=<mycmd,a>")]
#[case::after_assignment("X=1 mycmd a|", "$2=<a> $3=<mycmd> CWORD=1 WORDS=<mycmd,a>")]
#[tokio::test(flavor = "multi_thread")]
#[ignore = "TODO(completions): scope completion to the current simple command "]
async fn completion_function_args_match_bash_in_command_sequences(
    #[case] input: &str,
    #[case] expected: &str,
) -> Result<()> {
    check_completion_function_args(input, expected).await
}

/// The cursor position is a byte offset, which must be a char boundary in the
/// line.
#[rstest]
// Inside the multi-byte `é`.
#[case::inside_multibyte_char("ls é", 4)]
// Past the end of the line.
#[case::past_end_of_line("ls", 3)]
#[tokio::test(flavor = "multi_thread")]
async fn completion_position_must_be_char_boundary(
    #[case] line: &str,
    #[case] pos: usize,
) -> Result<()> {
    let mut test_shell = TestShell::new().await?;
    test_shell.complete_end_of_line_full("ls é").await.unwrap();
    let error = test_shell.complete(line, pos).await.unwrap_err();
    assert!(
        matches!(
            error.downcast_ref::<Error>().map(Error::failure),
            Some(Failure::InvalidCompletionPosition(at)) if *at == pos
        ),
        "{line:?} at {pos}: {error:?}"
    );

    Ok(())
}

/// Tests the range completions replace when the word being completed is in an
/// open quote: the candidates replace that quote too.
#[rstest]
#[case::unquoted("mycmd a", 6)]
#[case::open_single_quote("mycmd 'a", 6)]
#[case::open_double_quote_after_equals(r#"mycmd --x="a"#, 10)]
#[case::quote_opened_inside_word("mycmd x'a", 7)]
#[tokio::test(flavor = "multi_thread")]
async fn completion_range_in_open_quote(#[case] line: &str, #[case] start: usize) -> Result<()> {
    let mut test_shell = TestShell::new().await?;
    test_shell.run("complete -W 'ab' mycmd").await?;

    let completions = test_shell.complete_end_of_line_full(line).await?;
    assert_eq!(replaced_range(&completions)?, start..line.len(), "{line}");
    assert_eq!(candidate_texts(&completions), ["ab"], "{line}");

    Ok(())
}
