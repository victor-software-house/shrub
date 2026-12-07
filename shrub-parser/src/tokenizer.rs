//! Breaking shell input into tokens.

use std::io::{BufRead, BufReader};

use utf8_chars::BufReadCharsExt;

use crate::{SourcePosition, SourceSpan};

mod char_reader;
mod error;
mod expansion;
mod here_tag;
mod quoting;
mod scan;
mod state;
use char_reader::CharReader;
pub use error::TokenizerError;
use expansion::ExpansionFrame;
pub(crate) use expansion::{
    MAX_EXPANSION_NESTING, command_substitution_body, legacy_arithmetic_expansion_body,
};
use state::CrossTokenParseState;

#[derive(Clone, Debug)]
pub(crate) enum TokenEndReason {
    /// End of input was reached.
    EndOfInput,
    /// An unescaped newline char was reached.
    UnescapedNewLine,
    /// The next char (not yet consumed) closes the nested expansion being
    /// tokenized. Never carries a token, so here-document bookkeeping can't
    /// hold it back.
    ExpansionClosingChar,
    /// A non-newline blank char was reached.
    NonNewLineBlank,
    /// A here-document's body is starting.
    HereDocumentBodyStart,
    /// A here-document's body was terminated.
    HereDocumentBodyEnd,
    /// A here-document's end tag was reached.
    HereDocumentEndTag,
    /// An operator was started.
    OperatorStart,
    /// An operator was terminated.
    OperatorEnd,
    /// Some other condition was reached.
    Other,
}

/// Compatibility alias for `SourceSpan`.
pub type TokenLocation = SourceSpan;

/// Represents a token extracted from a shell script.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "arbitrary", derive(arbitrary::Arbitrary))]
#[cfg_attr(
    any(test, feature = "serde"),
    derive(PartialEq, Eq, serde::Serialize, serde::Deserialize)
)]
pub enum Token {
    /// An operator token.
    Operator(String, SourceSpan),
    /// A word token.
    Word(String, SourceSpan),
}

impl Token {
    /// Returns the string value of the token.
    #[must_use]
    pub fn to_str(&self) -> &str {
        match self {
            Self::Operator(s, _) | Self::Word(s, _) => s,
        }
    }

    /// Returns the location of the token in the source script.
    #[must_use]
    pub const fn location(&self) -> &SourceSpan {
        match self {
            Self::Operator(_, l) | Self::Word(_, l) => l,
        }
    }
}

#[cfg(feature = "diagnostics")]
impl From<&Token> for miette::SourceSpan {
    fn from(token: &Token) -> Self {
        let start = token.location().start.as_ref();
        Self::new(start.into(), token.location().length())
    }
}

/// Encapsulates the result of tokenizing a shell script.
#[derive(Clone, Debug)]
pub(crate) struct TokenizeResult {
    /// Reason for tokenization ending.
    pub reason: TokenEndReason,
    /// The token that was extracted, if any.
    pub token: Option<Token>,
}

/// Encapsulates a sequence of tokens.
#[derive(Debug)]
pub(crate) struct Tokens<'a> {
    /// Sequence of tokens.
    pub tokens: &'a [Token],
}

/// Options controlling how the tokenizer operates.
#[derive(Clone, Debug, Hash, Eq, PartialEq)]
pub struct TokenizerOptions {
    /// Whether or not to enable extended globbing patterns (extglob).
    pub enable_extended_globbing: bool,
    /// Whether or not to operate in POSIX compliance mode.
    pub posix_mode: bool,
    /// Whether or not we're running in SH emulation mode.
    pub sh_mode: bool,
}

impl Default for TokenizerOptions {
    fn default() -> Self {
        Self {
            enable_extended_globbing: true,
            posix_mode: false,
            sh_mode: false,
        }
    }
}

/// A tokenizer for shell scripts.
pub(crate) struct Tokenizer<'a, R: ?Sized + BufRead> {
    char_reader: CharReader<utf8_chars::Chars<'a, R>>,
    /// Chars read ahead and put back, to be read again before any further
    /// input; see [`Tokenizer::read_here_doc_bodies_left_pending`].
    unread: Option<UnreadChars>,
    /// Whether to read the bodies of here-documents left pending when a nested
    /// expansion ends;
    /// see [`Tokenizer::read_here_doc_bodies_left_pending`].
    /// [`command_substitution_body`] doesn't: it wants only the text before
    /// the `)`, and the bodies follow it.
    read_bodies_left_pending: bool,
    cross_state: CrossTokenParseState,
    options: TokenizerOptions,
}

/// Chars read ahead of the tokenizer and put back.
struct UnreadChars {
    /// The chars, in reverse order (the next to be read last).
    chars: Vec<char>,
    /// Where the cursor resumes once they've all been read again: where it was
    /// after reading ahead, not where it would be after the chars
    /// themselves.
    resume_at: SourcePosition,
}

/// Break the given input shell script string into tokens, returning the tokens.
///
/// # Arguments
///
/// * `input` - The shell script to tokenize.
///
/// # Errors
///
/// - [`crate::TokenizerError::UnterminatedEscapeSequence`],
///   [`crate::TokenizerError::UnterminatedSingleQuote`],
///   [`crate::TokenizerError::UnterminatedAnsiCQuote`],
///   [`crate::TokenizerError::UnterminatedDoubleQuote`],
///   [`crate::TokenizerError::UnterminatedBackquote`] or
///   [`crate::TokenizerError::UnterminatedExtendedGlob`] if the input ends
///   inside the matching quoting construct.
/// - [`crate::TokenizerError::UnterminatedVariable`],
///   [`crate::TokenizerError::UnterminatedCommandSubstitution`] or
///   [`crate::TokenizerError::UnterminatedExpansion`] if the input ends inside
///   a `${...}`, `$(...)`, `$((...))` or `$[...]` expansion.
/// - [`crate::TokenizerError::UnterminatedHereDocuments`] if the input ends
///   before the body of a declared here-document.
/// - [`crate::TokenizerError::MissingHereTag`] or
///   [`crate::TokenizerError::MissingHereTagAtEndOfInput`] if a `<<` or `<<-`
///   operator has no tag.
/// - [`crate::TokenizerError::ExpansionNestingTooDeep`] if expansions nest more
///   than 32 levels deep.
pub fn tokenize_str(input: &str) -> Result<Vec<Token>, TokenizerError> {
    tokenize_str_with_options(input, &TokenizerOptions::default())
}

/// Break the given input shell script string into tokens, returning the tokens.
///
/// # Arguments
///
/// * `input` - The shell script to tokenize.
/// * `options` - Options controlling how the tokenizer operates.
///
/// # Errors
///
/// - [`crate::TokenizerError::UnterminatedEscapeSequence`],
///   [`crate::TokenizerError::UnterminatedSingleQuote`],
///   [`crate::TokenizerError::UnterminatedAnsiCQuote`],
///   [`crate::TokenizerError::UnterminatedDoubleQuote`],
///   [`crate::TokenizerError::UnterminatedBackquote`] or
///   [`crate::TokenizerError::UnterminatedExtendedGlob`] if the input ends
///   inside the matching quoting construct.
/// - [`crate::TokenizerError::UnterminatedVariable`],
///   [`crate::TokenizerError::UnterminatedCommandSubstitution`] or
///   [`crate::TokenizerError::UnterminatedExpansion`] if the input ends inside
///   a `${...}`, `$(...)`, `$((...))` or `$[...]` expansion.
/// - [`crate::TokenizerError::UnterminatedHereDocuments`] if the input ends
///   before the body of a declared here-document.
/// - [`crate::TokenizerError::MissingHereTag`] or
///   [`crate::TokenizerError::MissingHereTagAtEndOfInput`] if a `<<` or `<<-`
///   operator has no tag.
/// - [`crate::TokenizerError::ExpansionNestingTooDeep`] if expansions nest more
///   than 32 levels deep.
pub fn tokenize_str_with_options(
    input: &str,
    options: &TokenizerOptions,
) -> Result<Vec<Token>, TokenizerError> {
    uncached_tokenize_string(input, options)
}

#[cached::macros::cached(
    name = "TOKENIZE_CACHE",
    max_size = 64,
    key = "(String, TokenizerOptions)",
    convert = r#"{ (input.to_owned(), options.to_owned()) }"#
)]
fn uncached_tokenize_string(
    input: &str,
    options: &TokenizerOptions,
) -> Result<Vec<Token>, TokenizerError> {
    uncached_tokenize_str(input, options)
}

/// Break the given input shell script string into tokens, returning the tokens.
/// No caching is performed.
///
/// # Arguments
///
/// * `input` - The shell script to tokenize.
///
/// # Errors
///
/// - [`crate::TokenizerError::UnterminatedEscapeSequence`],
///   [`crate::TokenizerError::UnterminatedSingleQuote`],
///   [`crate::TokenizerError::UnterminatedAnsiCQuote`],
///   [`crate::TokenizerError::UnterminatedDoubleQuote`],
///   [`crate::TokenizerError::UnterminatedBackquote`] or
///   [`crate::TokenizerError::UnterminatedExtendedGlob`] if the input ends
///   inside the matching quoting construct.
/// - [`crate::TokenizerError::UnterminatedVariable`],
///   [`crate::TokenizerError::UnterminatedCommandSubstitution`] or
///   [`crate::TokenizerError::UnterminatedExpansion`] if the input ends inside
///   a `${...}`, `$(...)`, `$((...))` or `$[...]` expansion.
/// - [`crate::TokenizerError::UnterminatedHereDocuments`] if the input ends
///   before the body of a declared here-document.
/// - [`crate::TokenizerError::MissingHereTag`] or
///   [`crate::TokenizerError::MissingHereTagAtEndOfInput`] if a `<<` or `<<-`
///   operator has no tag.
/// - [`crate::TokenizerError::ExpansionNestingTooDeep`] if expansions nest more
///   than 32 levels deep.
pub fn uncached_tokenize_str(
    input: &str,
    options: &TokenizerOptions,
) -> Result<Vec<Token>, TokenizerError> {
    let mut reader = BufReader::new(input.as_bytes());
    let mut tokenizer = Tokenizer::new(&mut reader, options);

    let mut tokens = vec![];
    loop {
        match tokenizer.next_token()? {
            TokenizeResult {
                token: Some(token),
                reason: _,
            } => tokens.push(token),
            TokenizeResult {
                reason: TokenEndReason::EndOfInput,
                token: _,
            } => break,
            _ => (),
        }
    }

    Ok(tokens)
}

impl<'a, R: ?Sized + BufRead> Tokenizer<'a, R> {
    pub(crate) fn new(reader: &'a mut R, options: &TokenizerOptions) -> Self {
        Tokenizer {
            options: options.clone(),
            char_reader: CharReader::new(reader.chars()),
            unread: None,
            read_bodies_left_pending: true,
            cross_state: CrossTokenParseState {
                cursor: SourcePosition {
                    index: 0,
                    line: 1,
                    column: 1,
                },
                queued_tokens: vec![],
                frame: ExpansionFrame::default(),
            },
        }
    }

    pub(crate) fn current_location(&self) -> SourcePosition {
        self.cross_state.cursor.clone()
    }
}

impl<R: ?Sized + BufRead> Iterator for Tokenizer<'_, R> {
    type Item = Result<TokenizeResult, TokenizerError>;

    fn next(&mut self) -> Option<Self::Item> {
        match self.next_token() {
            Ok(result) => result.token.is_some().then_some(Ok(result)),
            Err(e) => Some(Err(e)),
        }
    }
}

/// Returns `s` with its quoting removed, as the shell's quote removal does.
///
/// Removes quote chars that open or close a quote, and backslashes that escape
/// the char after them. As in the shell, a backslash is literal in single
/// quotes, and in double quotes it escapes only `$`, `` ` ``, `"`, `\`, and
/// newline. Unlike the shell's line continuation, an escaped newline is kept.
/// Nothing is expanded, and `$'...'` and `$"..."` aren't treated specially.
///
/// # Arguments
///
/// * `s` - The string to unquote.
#[must_use]
pub fn unquote_str(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    // The quote (`'` or `"`) the next char is in, if any.
    let mut quote = None;
    let mut chars = s.chars().peekable();

    while let Some(c) = chars.next() {
        match (c, quote) {
            ('\\', None) => result.extend(chars.next()),
            ('\\', Some('"')) => {
                if !matches!(chars.peek(), Some('$' | '`' | '"' | '\\' | '\n')) {
                    result.push(c);
                }
                result.extend(chars.next());
            }
            (_, Some(q)) if c == q => quote = None,
            ('\'' | '"', None) => quote = Some(c),
            _ => result.push(c),
        }
    }

    result
}

#[cfg(test)]
mod tests;
