//! Snapshot tests of the parser, with the helpers they share.

mod and_or_lists;
mod assignments;
mod complex;
mod compound_commands;
mod extended_test;
mod functions;
mod here_docs;
mod pipelines;
mod redirections;
mod simple_commands;

use std::io::Cursor;

use anyhow::Result;

use crate::ast::Program;
use crate::parser::{Parser, ParserOptions};

/// Wrapper struct for serializing parse results with input context
#[derive(serde::Serialize)]
pub(super) struct ParseResult<'a, T> {
    pub input: &'a str,
    pub result: &'a T,
}

/// Macro to assert snapshots with location information redacted.
/// This makes snapshots stable across parser changes that only affect source
/// locations.
#[macro_export]
macro_rules! assert_snapshot_redacted {
    ($value:expr) => {{
        let mut settings = insta::Settings::clone_current();
        settings.add_redaction(".**.loc", "[location]");
        settings.bind(|| {
            insta::assert_ron_snapshot!($value);
        });
    }};
}

/// Parses the input and returns the program for snapshot testing.
pub(super) fn test_with_snapshot(input: &str) -> Result<Program> {
    Parser::new(Cursor::new(input), &ParserOptions::default())
        .parse_program()
        // ast-grep-ignore: no-escaped-newline -- TODO(#111)
        .map_err(|e| anyhow::anyhow!("Peg parser failed: {e}\nInput: {input}"))
}
