//! Keeps the embedding snippet in the repository `README.md` identical to the
//! one compiled and run as `examples/readme.rs`.

#![expect(clippy::panic_in_result_fn, reason = "assertions in a fallible test")]
use std::fs;

use anyhow::{Context as _, Result};

/// The workspace README, from the package directory that cargo and nextest
/// run each test in.
const README_PATH: &str = "../README.md";
/// The example the README snippet is copied from, from the package directory.
const EXAMPLE_PATH: &str = "examples/readme.rs";

/// Reads the file at `path`, failing with a message that names it.
fn read(path: &str) -> Result<String> {
    fs::read_to_string(path).with_context(|| format!("cannot read {path}"))
}

/// Both files may be checked out with CRLF line endings on Windows.
fn normalized(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// The first fenced `rust` block in the README.
fn readme_snippet(readme: &str) -> Option<String> {
    let readme = normalized(readme);
    let (_, rest) = readme.split_once("```rust\n")?;
    let (snippet, _) = rest.split_once("```")?;
    Some(snippet.to_owned())
}

/// The region between the `readme:start` and `readme:end` markers, with the
/// function body's indentation removed.
fn example_snippet(example: &str) -> Option<String> {
    let example = normalized(example);
    let (_, rest) = example.split_once("// readme:start\n")?;
    let (body, _) = rest.split_once("    // readme:end")?;
    let mut body = body
        .lines()
        .map(|line| line.strip_prefix("    ").unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n");
    body.push('\n');
    Some(body)
}

#[test]
fn readme_snippet_matches_example() -> Result<()> {
    let readme = readme_snippet(&read(README_PATH)?).unwrap_or_default();
    let example = example_snippet(&read(EXAMPLE_PATH)?).unwrap_or_default();

    assert!(!readme.is_empty(), "no ```rust block found in README.md");
    assert!(
        !example.is_empty(),
        "no readme:start/readme:end markers found in examples/readme.rs"
    );
    assert_eq!(
        readme, example,
        "the README.md snippet differs from examples/readme.rs"
    );
    Ok(())
}
