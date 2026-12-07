//! Tests the arguments and range a completion function sees.

use anyhow::Result;
use indoc::indoc;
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
/// the one before it (`$3`), and `COMP_WORDS`/`COMP_CWORD`, for each input with
/// the cursor at its `|`.
async fn check_completion_function_args(cases: &[(&str, &str)]) -> Result<()> {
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

    for (input, expected) in cases {
        test_shell.set_var("CAPTURED", "")?;
        test_shell.complete_at_marker(input).await?;
        assert_eq!(
            test_shell.get_var("CAPTURED").as_deref(),
            Some(*expected),
            "{input}"
        );
    }

    Ok(())
}

// Expected values in the tests below were captured from bash 5.3 by pressing
// Tab at the cursor.

#[tokio::test(flavor = "multi_thread")]
#[expect(
    clippy::too_many_lines,
    reason = "one case per cursor position checked against bash"
)]
async fn completion_function_args_match_bash() -> Result<()> {
    check_completion_function_args(&[
        ("mycmd aa|", "$2=<aa> $3=<mycmd> CWORD=1 WORDS=<mycmd,aa>"),
        ("mycmd aa |", "$2=<> $3=<aa> CWORD=2 WORDS=<mycmd,aa,>"),
        ("mycmd a|b", "$2=<a> $3=<mycmd> CWORD=1 WORDS=<mycmd,ab>"),
        ("mycmd |aa", "$2=<> $3=<mycmd> CWORD=1 WORDS=<mycmd,aa>"),
        (
            "mycmd aa|  bb",
            "$2=<aa> $3=<mycmd> CWORD=1 WORDS=<mycmd,aa,bb>",
        ),
        (
            "mycmd aa | bb",
            "$2=<> $3=<aa> CWORD=2 WORDS=<mycmd,aa,,bb>",
        ),
        ("mycmd aa |bb", "$2=<> $3=<aa> CWORD=2 WORDS=<mycmd,aa,bb>"),
        (
            "mycmd --owner=|",
            "$2=<> $3=<--owner> CWORD=2 WORDS=<mycmd,--owner,=>",
        ),
        (
            "mycmd --owner=|val",
            "$2=<> $3=<=> CWORD=3 WORDS=<mycmd,--owner,=,val>",
        ),
        (
            "mycmd --owner|=val",
            "$2=<--owner> $3=<--owner> CWORD=2 WORDS=<mycmd,--owner,=,val>",
        ),
        (
            "mycmd a:|=val",
            "$2=<> $3=<a> CWORD=2 WORDS=<mycmd,a,:=,val>",
        ),
        ("mycmd a:|", "$2=<> $3=<a> CWORD=2 WORDS=<mycmd,a,:>"),
        (
            r#"mycmd "a b|"#,
            r#"$2=<a b> $3=<mycmd> CWORD=1 WORDS=<mycmd,"a b>"#,
        ),
        (
            "mycmd 'a b|",
            "$2=<a b> $3=<mycmd> CWORD=1 WORDS=<mycmd,'a b>",
        ),
        (
            "mycmd a'b c|",
            "$2=<b c> $3=<mycmd> CWORD=1 WORDS=<mycmd,a'b c>",
        ),
        (
            "mycmd 'a b'|",
            "$2=<'a b'> $3=<mycmd> CWORD=1 WORDS=<mycmd,'a b'>",
        ),
        (
            "mycmd 'a b'c|",
            "$2=<'a b'c> $3=<mycmd> CWORD=1 WORDS=<mycmd,'a b'c>",
        ),
        (
            r"mycmd a\ b|",
            r"$2=<a\ b> $3=<mycmd> CWORD=1 WORDS=<mycmd,a\ b>",
        ),
        (
            r#"mycmd "a:b|"#,
            r#"$2=<a:b> $3=<mycmd> CWORD=1 WORDS=<mycmd,"a:b>"#,
        ),
        (
            r#"mycmd x="a b|"#,
            r#"$2=<a b> $3=<=> CWORD=3 WORDS=<mycmd,x,=,"a b>"#,
        ),
        (
            "mycmd --opt='a b|",
            "$2=<a b> $3=<=> CWORD=3 WORDS=<mycmd,--opt,=,'a b>",
        ),
        (
            r"mycmd a\:b|",
            r"$2=<a\:b> $3=<mycmd> CWORD=1 WORDS=<mycmd,a\:b>",
        ),
        (
            r#"mycmd "a\"b c|"#,
            r#"$2=<a\"b c> $3=<mycmd> CWORD=1 WORDS=<mycmd,"a\"b c>"#,
        ),
        (
            "mycmd 'a:b' c:|",
            "$2=<> $3=<c> CWORD=3 WORDS=<mycmd,'a:b',c,:>",
        ),
        (
            r#"mycmd a"b"c:d|"#,
            r#"$2=<d> $3=<:> CWORD=3 WORDS=<mycmd,a"b"c,:,d>"#,
        ),
        ("mycmd a@b|", "$2=<@b> $3=<@> CWORD=3 WORDS=<mycmd,a,@,b>"),
        (
            "mycmd a:@b|",
            "$2=<@b> $3=<:@> CWORD=3 WORDS=<mycmd,a,:@,b>",
        ),
        ("mycmd a@|", "$2=<@> $3=<a> CWORD=2 WORDS=<mycmd,a,@>"),
        (
            r"mycmd a\@b|",
            r"$2=<a\@b> $3=<mycmd> CWORD=1 WORDS=<mycmd,a\@b>",
        ),
        (
            r#"mycmd "a@b|"#,
            r#"$2=<a@b> $3=<mycmd> CWORD=1 WORDS=<mycmd,"a@b>"#,
        ),
        (
            "mycmd $'a b|",
            "$2=<a b> $3=<mycmd> CWORD=1 WORDS=<mycmd,$'a b>",
        ),
        ("mycmd a >b|", "$2=<b> $3=<>> CWORD=3 WORDS=<mycmd,a,>,b>"),
        ("mycmd a>b|", "$2=<b> $3=<>> CWORD=3 WORDS=<mycmd,a,>,b>"),
    ])
    .await
}

/// Like bash, `COMP_WORDS` should keep a command or parameter substitution
/// together as one word, even though readline's word to complete (`$2`)
/// doesn't.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "TODO(completions): group $(...), ${...}, and `...` in COMP_WORDS"]
#[expect(
    clippy::literal_string_with_formatting_args,
    reason = "the inputs are shell syntax"
)]
async fn completion_function_args_match_bash_in_substitutions() -> Result<()> {
    check_completion_function_args(&[
        (
            "mycmd $(a b|",
            "$2=<b> $3=<mycmd> CWORD=1 WORDS=<mycmd,$(a b>",
        ),
        (
            "mycmd $(a b)|",
            "$2=<b)> $3=<mycmd> CWORD=1 WORDS=<mycmd,$(a b)>",
        ),
        (
            "mycmd $(a b) c|",
            "$2=<c> $3=<$(a b)> CWORD=2 WORDS=<mycmd,$(a b),c>",
        ),
        (
            "mycmd x$(a b)y|",
            "$2=<b)y> $3=<mycmd> CWORD=1 WORDS=<mycmd,x$(a b)y>",
        ),
        (
            "mycmd ${a:b|",
            "$2=<b> $3=<mycmd> CWORD=1 WORDS=<mycmd,${a:b>",
        ),
        (
            "mycmd ${a:b}|",
            "$2=<b}> $3=<mycmd> CWORD=1 WORDS=<mycmd,${a:b}>",
        ),
        (
            "mycmd ${a:b} c|",
            "$2=<c> $3=<${a:b}> CWORD=2 WORDS=<mycmd,${a:b},c>",
        ),
        (
            "mycmd `a b|",
            "$2=<b> $3=<mycmd> CWORD=1 WORDS=<mycmd,`a b>",
        ),
    ])
    .await
}

/// Like bash, completion should only see the simple command containing the
/// cursor: after the last command separator, and past any leading variable
/// assignments.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "TODO(completions): scope completion to the current simple command "]
async fn completion_function_args_match_bash_in_command_sequences() -> Result<()> {
    check_completion_function_args(&[
        (
            "echo x; mycmd a|",
            "$2=<a> $3=<mycmd> CWORD=1 WORDS=<mycmd,a>",
        ),
        (
            "echo x && mycmd a|",
            "$2=<a> $3=<mycmd> CWORD=1 WORDS=<mycmd,a>",
        ),
        ("(mycmd a|", "$2=<a> $3=<mycmd> CWORD=1 WORDS=<mycmd,a>"),
        ("X=1 mycmd a|", "$2=<a> $3=<mycmd> CWORD=1 WORDS=<mycmd,a>"),
    ])
    .await
}

/// The cursor position is a byte offset, which must be a char boundary in the
/// line.
#[tokio::test(flavor = "multi_thread")]
async fn completion_position_must_be_char_boundary() -> Result<()> {
    let mut test_shell = TestShell::new().await?;
    test_shell.complete_end_of_line_full("ls é").await.unwrap();
    // Inside the multi-byte `é`, or past the end of the line.
    for (line, pos) in [("ls é", 4), ("ls", 3)] {
        let error = test_shell.complete(line, pos).await.unwrap_err();
        assert!(
            matches!(
                error.downcast_ref::<Error>().map(Error::failure),
                Some(Failure::InvalidCompletionPosition(at)) if *at == pos
            ),
            "{line:?} at {pos}: {error:?}"
        );
    }

    Ok(())
}

/// Tests the range completions replace when the word being completed is in an
/// open quote: the candidates replace that quote too.
#[tokio::test(flavor = "multi_thread")]
async fn completion_range_in_open_quote() -> Result<()> {
    let mut test_shell = TestShell::new().await?;
    test_shell.run("complete -W 'ab' mycmd").await?;

    for (line, start) in [
        ("mycmd a", 6),
        ("mycmd 'a", 6),
        (r#"mycmd --x="a"#, 10),
        ("mycmd x'a", 7),
    ] {
        let completions = test_shell.complete_end_of_line_full(line).await?;
        assert_eq!(replaced_range(&completions)?, start..line.len(), "{line}");
        assert_eq!(candidate_texts(&completions), ["ab"], "{line}");
    }

    Ok(())
}
