//! Parser for shell words, used in expansion and other contexts.
//!
//! Implements support for:
//!
//! - Text quoting (single, double, ANSI C).
//! - Escape sequences.
//! - Tilde prefixes.
//! - Parameter expansion expressions.
//! - Command substitution expressions.
//! - Arithmetic expansion expressions.

use crate::{ParserOptions, SourceSpan, ast, error, parser};

mod brace;
mod grammar;
mod parameter_expr;
mod pieces;

pub use brace::{BraceExpression, BraceExpressionMember, BraceExpressionOrText};
use grammar::expansion_parser;
pub use parameter_expr::{MatchScope, ParameterExpr, ParameterTransformOp};
pub use pieces::{
    Parameter, ParameterTest, SpecialParameter, TildeExpr, WordPiece, WordPieceWithSource,
};

/// Parse a word into its constituent pieces.
///
/// # Arguments
///
/// * `word` - The word to parse.
/// * `options` - The parser options to use.
///
/// # Errors
///
/// Returns [`crate::WordParseError::Word`] if `word` is not a valid word, such
/// as one with a malformed expansion.
pub fn parse(
    word: &str,
    options: &ParserOptions,
) -> Result<Vec<WordPieceWithSource>, error::WordParseError> {
    cacheable_parse(word, options)
}

#[cached::macros::cached(
    max_size = 64,
    key = "(String, ParserOptions)",
    convert = r#"{ (word.to_owned(), options.to_owned()) }"#
)]
fn cacheable_parse(
    word: &str,
    options: &ParserOptions,
) -> Result<Vec<WordPieceWithSource>, error::WordParseError> {
    tracing::debug!(target: "expansion", "Parsing word '{}'", word);

    let pieces = expansion_parser::unexpanded_word(word, options)
        .map_err(|err| error::WordParseError::Word(word.to_owned(), err.into()))?;

    tracing::debug!(target: "expansion", "Parsed word '{}' => {{{:?}}}", word, pieces);

    Ok(pieces)
}

/// Parse a heredoc body, treating `"` and `'` as literal characters.
///
/// # Arguments
///
/// * `word` - The heredoc body to parse.
/// * `options` - The parser options to use.
///
/// # Errors
///
/// Returns [`crate::WordParseError::Word`] if `word` is not a valid heredoc
/// body, such as one with a malformed expansion.
pub fn parse_heredoc(
    word: &str,
    options: &ParserOptions,
) -> Result<Vec<WordPieceWithSource>, error::WordParseError> {
    expansion_parser::unexpanded_heredoc_word(word, options)
        .map_err(|err| error::WordParseError::Word(word.to_owned(), err.into()))
}

/// Parse the given word into a parameter expression.
///
/// # Arguments
///
/// * `word` - The word to parse.
/// * `options` - The parser options to use.
///
/// # Errors
///
/// Returns [`crate::WordParseError::Parameter`] if `word` is not a valid
/// parameter expression.
pub fn parse_parameter(
    word: &str,
    options: &ParserOptions,
) -> Result<Parameter, error::WordParseError> {
    expansion_parser::parameter(word, options)
        .map_err(|err| error::WordParseError::Parameter(word.to_owned(), err.into()))
}

/// Parse brace expansion from a given word .
///
/// # Arguments
///
/// * `word` - The word to parse.
/// * `options` - The parser options to use.
///
/// # Errors
///
/// Returns [`crate::WordParseError::BraceExpansion`] if `word` cannot be parsed
/// for brace expansion.
///
/// # Panics
///
/// Panics if a sequence increment (the `n` in `{a..b..n}`) is a digit string
/// that does not fit in an `i64`, because the increment is parsed with
/// `unwrap`.
pub fn parse_brace_expansions(
    word: &str,
    options: &ParserOptions,
) -> Result<Option<Vec<BraceExpressionOrText>>, error::WordParseError> {
    expansion_parser::brace_expansions(word, options)
        .map_err(|err| error::WordParseError::BraceExpansion(word.to_owned(), err.into()))
}

/// Parses a scalar assignment from a given word.
///
/// A parenthesized value is treated as scalar text; see
/// [`parse_compound_assignment`] for reinterpreting such a value as a
/// compound one.
///
/// # Arguments
///
/// * `word` - The word to parse.
/// * `options` - The parser options to use.
///
/// # Errors
///
/// Returns [`crate::WordParseError::Word`] if `word` is not a valid
/// `name=value` assignment.
pub fn parse_scalar_assignment(
    word: &str,
    options: &ParserOptions,
) -> Result<ast::Assignment, error::WordParseError> {
    expansion_parser::name_equals_scalar_value(word, options)
        .map_err(|err| error::WordParseError::Word(word.to_owned(), err.into()))
}

/// Parses text as a compound assignment value, returning its optionally-keyed
/// element words. Returns `None` if the text is not a well-formed compound
/// value.
///
/// This exists so that text which only becomes recognizable as a compound value
/// *after* expansion can be reinterpreted without reconstructing and re-parsing
/// a whole assignment word.
///
/// # Arguments
///
/// * `value` - The candidate compound value text, including its enclosing
///   parentheses.
/// * `options` - The parser options to use.
#[must_use]
pub fn parse_compound_assignment(
    value: &str,
    options: &ParserOptions,
) -> Option<Vec<(Option<ast::Word>, ast::Word)>> {
    let elements = parser::parse_compound_assignment(value, options)?;
    parse_array_elements(elements.iter(), options).ok()
}

/// Parses an array assignment from a given word and its array elements.
///
/// # Arguments
///
/// * `word` - The assignment name and equals sign to parse.
/// * `elements` - The array element words to parse.
/// * `options` - The parser options to use.
pub(crate) fn parse_array_assignment(
    word: &str,
    elements: &[&String],
    options: &ParserOptions,
) -> Result<ast::Assignment, &'static str> {
    #[expect(
        clippy::map_err_ignore,
        reason = "the error type is `&'static str`, which has no place for a source"
    )]
    let (assignment_name, append) =
        expansion_parser::name_equals(word, options).map_err(|_| "not array assignment word")?;

    Ok(ast::Assignment {
        name: assignment_name,
        value: ast::AssignmentValue::Array(parse_array_elements(
            elements.iter().copied(),
            options,
        )?),
        append,
        loc: SourceSpan::default(),
    })
}

/// Parses literal array element text into optionally-keyed element words.
///
/// # Arguments
///
/// * `elements` - The array element texts to parse.
/// * `options` - The parser options to use.
fn parse_array_elements<'a>(
    elements: impl IntoIterator<Item = &'a String>,
    options: &ParserOptions,
) -> Result<Vec<(Option<ast::Word>, ast::Word)>, &'static str> {
    elements
        .into_iter()
        .map(|element| {
            #[expect(
                clippy::map_err_ignore,
                reason = "the error type is `&'static str`, which has no place for a source"
            )]
            let (key, value) = expansion_parser::literal_array_element(element, options)
                .map_err(|_| "invalid array element in literal")?;
            Ok((
                key.map(|key| ast::Word::new(key.as_str())),
                ast::Word::new(value.as_str()),
            ))
        })
        .collect()
}

#[cfg(test)]
#[expect(clippy::panic_in_result_fn, reason = "assertions in fallible tests")]
mod tests;
