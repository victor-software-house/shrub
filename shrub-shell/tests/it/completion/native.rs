//! Tests native completion of variable names and of paths after a variable.

use anyhow::Result;
use assert_fs::fixture::{FileTouch, PathChild};

use crate::common::TestShell;

/// Tests native variable completion without braces (e.g., $VAR)
#[tokio::test(flavor = "multi_thread")]
async fn native_complete_variable_names() -> Result<()> {
    let mut test_shell = TestShell::new().await?;

    // Set test variables.
    test_shell.set_var("TESTVAR1", "value1")?;
    test_shell.set_var("TESTVAR2", "value2")?;

    // Complete.
    let completions = test_shell
        .complete_end_of_line_full("echo $TESTVAR")
        .await?;
    let results: Vec<String> = completions.candidates.into_iter().collect();
    assert_eq!(results, ["$TESTVAR1", "$TESTVAR2"]);

    // Variable completions should not be treated as filenames (to avoid
    // escaping $)
    assert!(
        !completions.options.treat_as_filenames,
        "variable completions should not be treated as filenames"
    );

    Ok(())
}

/// Tests native variable completion with braces (e.g., ${VAR})
#[tokio::test(flavor = "multi_thread")]
async fn native_complete_variable_names_with_braces() -> Result<()> {
    let mut test_shell = TestShell::new().await?;

    // Set test variables.
    test_shell.set_var("TESTVAR1", "value1")?;
    test_shell.set_var("TESTVAR2", "value2")?;

    // Complete.
    let completions = test_shell
        .complete_end_of_line_full("echo ${TESTVAR")
        .await?;
    let results: Vec<String> = completions.candidates.into_iter().collect();
    assert_eq!(results, ["${TESTVAR1}", "${TESTVAR2}"]);

    // Variable completions should not be treated as filenames (to avoid
    // escaping $)
    assert!(
        !completions.options.treat_as_filenames,
        "variable completions should not be treated as filenames"
    );

    Ok(())
}

/// Tests that file completion works after a variable (e.g., $VAR/path)
#[tokio::test(flavor = "multi_thread")]
async fn native_complete_path_after_variable() -> Result<()> {
    let mut test_shell = TestShell::new().await?;

    // Create files in temp dir.
    test_shell.temp_dir.child("file1.txt").touch()?;
    test_shell.temp_dir.child("file2.txt").touch()?;

    // Set a variable pointing to the temp dir.
    let temp_path = test_shell.temp_dir.path().to_str().unwrap().to_owned();
    test_shell.set_var("MYDIR", &temp_path)?;

    // Complete files after variable expansion.
    // The completion system expands variables before completing, so results use
    // expanded paths.
    let completions = test_shell
        .complete_end_of_line_full("ls $MYDIR/file")
        .await?;
    let results: Vec<String> = completions.candidates.into_iter().collect();
    let expected = [
        std::format!("{temp_path}/file1.txt"),
        std::format!("{temp_path}/file2.txt"),
    ];
    assert_eq!(results, expected);

    // Path completions should be treated as filenames
    assert!(
        completions.options.treat_as_filenames,
        "path completions should be treated as filenames"
    );

    Ok(())
}
