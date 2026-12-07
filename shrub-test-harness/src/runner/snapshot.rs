//! A test case's snapshot as YAML, with the files it left behind.

use std::collections::{BTreeMap, HashSet};
use std::fs;

use crate::testcase::TestCase;

/// Format snapshot data as YAML with literal block style for multiline strings.
#[cfg(feature = "insta")]
pub(super) fn format_snapshot_yaml(
    exit_code: i32,
    stdout: &str,
    stderr: &str,
    files: &BTreeMap<String, String>,
) -> String {
    use std::fmt::Write;

    let mut output = String::new();

    let _ = writeln!(output, "exit_code: {exit_code}");

    // Format stdout
    let _ = write!(output, "stdout: ");
    format_yaml_string(&mut output, stdout, 0);

    // Format stderr
    let _ = write!(output, "stderr: ");
    format_yaml_string(&mut output, stderr, 0);

    // Format files if any
    if !files.is_empty() {
        let _ = writeln!(output, "files:");
        for (filename, contents) in files {
            let _ = write!(output, "  {filename}: ");
            format_yaml_string(&mut output, contents, 2);
        }
    }

    output
}

/// Format a string as YAML, using literal block style for multiline content.
#[cfg(feature = "insta")]
fn format_yaml_string(output: &mut String, s: &str, indent: usize) {
    use std::fmt::Write;

    if s.is_empty() {
        let _ = writeln!(output, r#""""#);
    } else if s.contains('\n') {
        // Use literal block style for multiline strings
        if s.ends_with('\n') {
            let _ = writeln!(output, "|");
        } else {
            let _ = writeln!(output, "|-");
        }
        let indent_str = " ".repeat(indent + 2);
        for line in s.lines() {
            let _ = writeln!(output, "{indent_str}{line}");
        }
        // If string ends with newline but lines() doesn't capture trailing
        // empty line
        // ast-grep-ignore: no-escaped-newline -- a test for two newlines
        if s.ends_with('\n') && !s.ends_with("\n\n") {
            // Already handled by literal block indicator '|'
            // ast-grep-ignore: no-escaped-newline -- a test for two newlines
        } else if s.ends_with("\n\n") {
            // Multiple trailing newlines need explicit empty lines
            let trailing_newlines = s.len() - s.trim_end_matches('\n').len();
            for _ in 1..trailing_newlines {
                let _ = writeln!(output, "{indent_str}");
            }
        }
    } else {
        // Single line - use quoted style if contains special chars, otherwise
        // plain
        if s.contains(':')
            || s.contains('#')
            || s.contains('\'')
            || s.contains('"')
            || s.starts_with(' ')
            || s.ends_with(' ')
            || s == "true"
            || s == "false"
            || s == "null"
            || s.parse::<f64>().is_ok()
        {
            // Use double-quoted style with escapes
            let escaped = s
                .replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('\t', "\\t");
            let _ = writeln!(output, r#""{escaped}""#);
        } else {
            let _ = writeln!(output, "{s}");
        }
    }
}

/// Collect files from the temp directory, excluding test input files.
/// Returns a map of filename -> contents (as string for text files).
#[cfg(feature = "insta")]
pub(super) fn collect_temp_dir_files(
    test_temp_dir: Option<&assert_fs::TempDir>,
    test_case: &TestCase,
) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();

    let Some(temp_dir) = test_temp_dir else {
        return files;
    };

    // Get the set of input test file names to exclude
    let input_files: HashSet<_> = test_case
        .test_files
        .iter()
        .map(|f| f.path.to_string_lossy().to_string())
        .collect();

    // Walk the temp directory and collect files
    let Ok(entries) = fs::read_dir(temp_dir.path()) else {
        return files;
    };

    for entry in entries.flatten() {
        let filename = entry.file_name().to_string_lossy().to_string();

        // Skip input test files
        if input_files.contains(&filename) {
            continue;
        }

        // Skip coverage profile data
        if filename.ends_with(".profraw") {
            continue;
        }

        let path = entry.path();
        if !path.is_file() {
            continue;
        }

        // Read file contents - use lossy conversion for binary files
        if let Ok(contents) = fs::read(&path) {
            let text = String::from_utf8_lossy(&contents).to_string();
            files.insert(filename, text);
        }
    }

    files
}
