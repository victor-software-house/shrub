//! Tests completion specs, completion commands and the options they set.

use std::time::Duration;

use anyhow::Result;
use assert_fs::fixture::{FileTouch, PathChild, PathCreateDir};
use indoc::indoc;
use rstest::rstest;
use tokio::time;

use crate::common::{TestShell, candidate_texts};

/// Like bash, a completion command (`complete -C`) gets the `COMP_*` variables
/// exported to it, and they aren't left set afterwards. Running it doesn't
/// change `$?`.
#[tokio::test(flavor = "multi_thread")]
async fn completion_command_gets_comp_vars() -> Result<()> {
    let mut test_shell = TestShell::new().await?;

    test_shell
        // The command exits 0 (its arguments go to `true`), unlike the `false` before it.
        .run("complete -C 'printenv COMP_LINE COMP_POINT; true' cmd; false")
        .await?;

    let completions = test_shell.complete_end_of_line_full("cmd x").await?;
    assert_eq!(candidate_texts(&completions), ["5", "cmd x"]);

    test_shell
        .run("status=$?; [[ -v COMP_LINE ]] && line=set")
        .await?;
    assert_eq!(test_shell.get_var("status").as_deref(), Some("1"));
    assert_eq!(test_shell.get_var("line"), None);

    Ok(())
}

/// Like bash, a completion function's `COMP_*` variables aren't left set
/// afterwards, but what it leaves in other variables is.
#[tokio::test(flavor = "multi_thread")]
async fn completion_function_vars_are_not_left_set() -> Result<()> {
    let mut test_shell = TestShell::new().await?;

    test_shell
        .run(r#"_f() { seen="$COMP_LINE|${COMP_WORDS[*]}"; COMPREPLY=(xy); }; complete -F _f cmd"#)
        .await?;

    let completions = test_shell.complete_end_of_line_full("cmd x").await?;
    assert_eq!(candidate_texts(&completions), ["xy"]);
    assert_eq!(test_shell.get_var("seen").as_deref(), Some("cmd x|cmd x"));

    assert_eq!(test_shell.get_var("COMP_LINE"), None);
    assert_eq!(test_shell.get_var("COMP_POINT"), None);
    assert_eq!(test_shell.get_var("COMP_WORDS"), None);
    assert_eq!(test_shell.get_var("COMP_CWORD"), None);
    assert_eq!(test_shell.get_var("COMPREPLY"), None);

    Ok(())
}

/// Like bash, the empty-line spec (`complete -E`) applies when there's nothing
/// before the cursor and it isn't at the start of a word; otherwise, at the
/// start of a line, the initial-word spec (`complete -I`) does. Expected values
/// were captured from bash 5.3.
#[rstest]
#[case::empty_line("", 0, "empty")]
#[case::before_leading_space("  cmd", 0, "empty")]
#[case::after_leading_space("  ", 2, "initial")]
#[case::start_of_word("cmd", 0, "initial")]
#[tokio::test(flavor = "multi_thread")]
async fn empty_line_spec_completes_empty_line(
    #[case] line: &str,
    #[case] cursor: usize,
    #[case] expected: &str,
) -> Result<()> {
    let mut test_shell = TestShell::new().await?;
    test_shell
        .run("complete -E -W empty; complete -I -W initial")
        .await?;

    let completions = test_shell.complete(line, cursor).await?;
    assert_eq!(
        candidate_texts(&completions),
        [expected],
        "{line:?} at {cursor}"
    );

    Ok(())
}

/// Completion gives up, with no candidates, if a completion function keeps
/// asking for it to restart.
#[tokio::test(flavor = "multi_thread")]
async fn completion_that_keeps_restarting_gives_up() -> Result<()> {
    let mut test_shell = TestShell::new().await?;
    test_shell
        .run("_restart() { return 124; }; complete -F _restart -D")
        .await?;

    let completions = test_shell.complete_end_of_line_full("cmd xy").await?;
    assert_eq!(candidate_texts(&completions), Vec::<String>::new());

    Ok(())
}

/// Like bash, a completion function for a special spec gets bash's name for it
/// as `$1`; with no words on the line, `COMP_WORDS` is empty and `COMP_CWORD`
/// is -1; and when completing the first word, `$3` is that word. Tests each
/// input with the cursor at its `|`; expected values were captured from bash
/// 5.3.
#[rstest]
#[case::empty_line("|", "$1=<_EmptycmD_> $2=<> $3=<> CWORD=-1 NWORDS=0 WORDS=<>")]
#[case::before_leading_space("|  cmd", "$1=<_EmptycmD_> $2=<> $3=<> CWORD=0 NWORDS=2 WORDS=<,cmd>")]
#[case::after_leading_space("  |", "$1=<_InitialWorD_> $2=<> $3=<> CWORD=-1 NWORDS=0 WORDS=<>")]
#[case::inside_first_word(
    "cm|",
    "$1=<_InitialWorD_> $2=<cm> $3=<cm> CWORD=0 NWORDS=1 WORDS=<cm>"
)]
#[case::before_first_word(
    "|cmd",
    "$1=<_InitialWorD_> $2=<> $3=<cmd> CWORD=0 NWORDS=1 WORDS=<cmd>"
)]
#[case::command_argument("foo x|", "$1=<foo> $2=<x> $3=<foo> CWORD=1 NWORDS=2 WORDS=<foo,x>")]
#[tokio::test(flavor = "multi_thread")]
async fn special_spec_function_args_match_bash(
    #[case] input: &str,
    #[case] expected: &str,
) -> Result<()> {
    let mut test_shell = TestShell::new().await?;
    test_shell
        .run(indoc! {r#"

            _test_comp() {
                local IFS=,
                CAPTURED="\$1=<$1> \$2=<$2> \$3=<$3> CWORD=$COMP_CWORD NWORDS=${#COMP_WORDS[@]} WORDS=<${COMP_WORDS[*]}>"
            }
            complete -E -F _test_comp
            complete -I -F _test_comp
            complete -D -F _test_comp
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

/// A shell with a file `a b` and a directory `dir x`, and specs that complete
/// file or directory names, alone or beside the word `q r`.
async fn file_and_directory_shell() -> Result<TestShell> {
    let mut test_shell = TestShell::new().await?;
    test_shell.temp_dir.child("a b").touch()?;
    test_shell.temp_dir.child("dir x").create_dir_all()?;
    test_shell
        .run(indoc! {r"
            complete -f filecmd; complete -d dircmd
            complete -W 'q\ r' -f wfilecmd; complete -W 'q\ r' -d wdircmd"})
        .await?;
    Ok(test_shell)
}

/// Like bash, the `file` action makes a completion's candidates file names, and
/// so does the `directory` action if it finds any. Expected values were
/// captured from bash 5.3.
#[rstest]
#[case::file_action("filecmd a", "a b")]
#[case::directory_action("dircmd di", "dir x")]
// Even with no file names found, `-f` makes the other candidates file
// names...
#[case::file_action_beside_words("wfilecmd q", "q r")]
#[tokio::test(flavor = "multi_thread")]
async fn file_and_directory_actions_complete_file_names(
    #[case] line: &str,
    #[case] expected: &str,
) -> Result<()> {
    let mut test_shell = file_and_directory_shell().await?;
    let completions = test_shell.complete_end_of_line_full(line).await?;
    assert_eq!(candidate_texts(&completions), [expected], "{line}");
    assert!(completions.options.treat_as_filenames, "{line}");

    Ok(())
}

/// Like bash, the `directory` action leaves the candidates as words when it
/// finds no directories.
#[tokio::test(flavor = "multi_thread")]
async fn directory_action_without_directories_completes_words() -> Result<()> {
    let mut test_shell = file_and_directory_shell().await?;
    let completions = test_shell.complete_end_of_line_full("wdircmd q").await?;
    assert_eq!(candidate_texts(&completions), ["q r"]);
    assert!(!completions.options.treat_as_filenames);

    Ok(())
}

/// Like bash, `compopt` changes the options of the completion in progress,
/// which a `compgen` call from the completion function doesn't disturb.
#[tokio::test(flavor = "multi_thread")]
async fn compopt_survives_compgen_in_completion_function() -> Result<()> {
    let mut test_shell = TestShell::new().await?;

    test_shell
        .run(
            "_f() { compopt -o nospace; compgen -W x >/dev/null; COMPREPLY=(xy); }; complete -F _f cmd",
        )
        .await?;

    let completions = test_shell.complete_end_of_line_full("cmd x").await?;
    assert_eq!(completions.candidates, ["xy"]);
    assert!(completions.options.no_trailing_space_at_end_of_line);

    Ok(())
}

/// Like bash, a subshell of a completion function is in the completion too (so
/// `compopt` succeeds there), but `compopt` there changes only the subshell's
/// options, not the completion's.
#[tokio::test(flavor = "multi_thread")]
async fn compopt_in_subshell_does_not_change_completion() -> Result<()> {
    let mut test_shell = TestShell::new().await?;

    test_shell
        .run("_f() { (compopt -o nospace) && COMPREPLY=(xy); }; complete -F _f cmd")
        .await?;

    let completions = test_shell.complete_end_of_line_full("cmd x").await?;
    assert_eq!(completions.candidates, ["xy"]);
    assert!(!completions.options.no_trailing_space_at_end_of_line);

    Ok(())
}

/// A completion that's cancelled (e.g. by Ctrl-C) while its completion function
/// runs leaves nothing of it behind: the function's call, its variables (and
/// the `COMP_*` ones set for it), the block on traps, or the completion in
/// progress (so `compopt` acts as it does outside one).
#[tokio::test(flavor = "multi_thread")]
async fn cancelled_completion_leaves_nothing_behind() -> Result<()> {
    let mut test_shell = TestShell::new().await?;
    test_shell
        .run("_slow() { local x=1; FOO=1 _block; }; _block() { sleep 10 >/dev/null 2>&1; }; complete -F _slow mycmd")
        .await?;

    let completion = test_shell.complete_end_of_line_full("mycmd x");
    let result = time::timeout(Duration::from_millis(500), completion).await;
    assert!(result.is_err(), "the completion should have been cancelled");

    let shell = &test_shell.shell;
    assert!(!shell.in_function());
    assert!(shell.env_str("x").is_none());
    assert!(shell.env_str("FOO").is_none());

    test_shell.run("compopt -o nospace; rc=$?").await?;
    assert_eq!(test_shell.get_var("rc").as_deref(), Some("1"));

    test_shell
        .run("leaked=0; [[ -v COMP_LINE ]] && leaked=1")
        .await?;
    assert_eq!(test_shell.get_var("leaked").as_deref(), Some("0"));
    assert!(!test_shell.shell.call_stack().is_trap_delivery_suppressed());

    Ok(())
}

/// Like bash, `compopt -o nosort` in a completion function keeps the candidates
/// in the order generated.
#[tokio::test(flavor = "multi_thread")]
async fn compopt_nosort_applies_to_completion_in_progress() -> Result<()> {
    let mut test_shell = TestShell::new().await?;

    test_shell
        .run("_f() { compopt -o nosort; COMPREPLY=(xb xa xc); }; complete -F _f cmd")
        .await?;

    let completions = test_shell.complete_end_of_line_full("cmd x").await?;
    assert_eq!(completions.candidates, ["xb", "xa", "xc"]);

    Ok(())
}

/// A `compgen` call in a completion function doesn't leak its options (e.g. its
/// own `nosort`) into the completion: like bash, the candidates are still
/// sorted.
#[tokio::test(flavor = "multi_thread")]
async fn compgen_in_completion_function_keeps_sorting() -> Result<()> {
    let mut test_shell = TestShell::new().await?;

    test_shell
        .run("_f() { compgen -W x >/dev/null; COMPREPLY=(xb xa); }; complete -F _f cmd")
        .await?;

    let completions = test_shell.complete_end_of_line_full("cmd x").await?;
    assert_eq!(completions.candidates, ["xa", "xb"]);

    Ok(())
}

/// Like bash, a `complete -X` pattern's leading `!` is interpreted when
/// completing, not when the spec is registered: with extglob on by then,
/// `!(...)` is an extglob pattern.
#[tokio::test(flavor = "multi_thread")]
async fn completion_filter_is_interpreted_when_completing() -> Result<()> {
    let mut test_shell = TestShell::new().await?;

    let exec_params = test_shell.shell.default_exec_params();
    test_shell
        .shell
        .run_string(
            "shopt -u extglob; complete -W 'foo bar fab' -X '!(f*)' mycmd; shopt -s extglob"
                .to_owned(),
            &shrub_core::SourceOrigin::default(),
            &exec_params,
        )
        .await?;

    // `!(f*)` matches what doesn't start with `f`, so those are removed.
    let completions = test_shell.complete_end_of_line_full("mycmd ").await?;
    assert_eq!(completions.candidates, ["fab", "foo"]);

    Ok(())
}
