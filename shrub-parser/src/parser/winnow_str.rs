//! String-based winnow parser

use winnow::error::{ContextError, ErrMode, StrContext};

use crate::ast;
use crate::parser::{ParserOptions, SourceName};

/// Type alias for parser error
type PError = ErrMode<ContextError>;

/// Parse a shell program from a string with full source location tracking
///
/// This is not yet implemented.
///
/// # Errors
///
/// Always returns [`ErrMode::Cut`], because the winnow string parser is not
/// yet implemented.
pub fn parse_program(
    _input: &str,
    _options: &ParserOptions,
    _source_name: &SourceName,
) -> Result<ast::Program, PError> {
    let mut error = ContextError::new();
    error.push(StrContext::Label(
        "request: the winnow string parser is not yet implemented",
    ));
    Err(ErrMode::Cut(error))
}
