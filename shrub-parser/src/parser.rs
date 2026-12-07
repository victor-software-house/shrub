use std::fmt::{self, Debug};
use std::io::BufRead;
use std::path::PathBuf;

use ::peg::error::ParseError as PegParseError;

use crate::error::ParseError;
use crate::tokenizer::{Token, TokenEndReason, Tokenizer, TokenizerOptions, Tokens};
use crate::{ast, error};

pub(crate) mod peg;

pub use construction::ParserBuilder;

/// Options used to control the behavior of the parser.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one field per shell option that changes how scripts parse"
)]
pub struct ParserOptions {
    /// Whether or not to enable extended globbing (a.k.a. `extglob`).
    pub enable_extended_globbing: bool,
    /// Whether or not to enable POSIX compliance mode.
    pub posix_mode: bool,
    /// Whether or not to enable maximal compatibility with the `sh` shell.
    pub sh_mode: bool,
    /// Whether or not to perform tilde expansion for tildes at the start of
    /// words.
    pub tilde_expansion_at_word_start: bool,
    /// Whether or not to perform tilde expansion for tildes after colons.
    pub tilde_expansion_after_colon: bool,
}

impl Default for ParserOptions {
    fn default() -> Self {
        Self {
            enable_extended_globbing: true,
            posix_mode: false,
            sh_mode: false,
            tilde_expansion_at_word_start: true,
            tilde_expansion_after_colon: false,
        }
    }
}

impl ParserOptions {
    /// Returns the tokenizer options implied by these parser options.
    #[must_use]
    pub const fn tokenizer_options(&self) -> TokenizerOptions {
        TokenizerOptions {
            enable_extended_globbing: self.enable_extended_globbing,
            posix_mode: self.posix_mode,
            sh_mode: self.sh_mode,
        }
    }
}

/// The name of the source of tokens.
#[derive(Clone, Debug, Default)]
pub struct SourceName {
    /// The source of the tokens.
    pub source: String,
}

impl From<PathBuf> for SourceName {
    fn from(path: PathBuf) -> Self {
        Self {
            source: path.to_string_lossy().to_string(),
        }
    }
}

/// Implements parsing for shell programs.
pub struct Parser<R: BufRead> {
    /// The reader to use for input
    reader: R,
    /// Parsing options
    options: ParserOptions,
}

impl<R: BufRead> Debug for Parser<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Parser")
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "the builder has one setter per parser option, and each takes the option's value"
)]
mod construction {
    use std::io::BufRead;

    use bon::bon;

    use super::{Parser, ParserOptions};

    #[bon]
    impl<R: BufRead> Parser<R> {
        /// Create a new parser instance through a builder
        #[builder(
            finish_fn(doc {
                /// Instantiate a parser with the provided reader as input
            })
        )]
        pub const fn builder(
            /// The reader to use for input
            #[builder(finish_fn)]
            reader: R,

            #[builder(default = true)]
            /// Whether or not to enable extended globbing (a.k.a. `extglob`).
            enable_extended_globbing: bool,
            #[builder(default = false)]
            /// Whether or not to enable POSIX compliance mode.
            posix_mode: bool,
            #[builder(default = false)]
            /// Whether or not to enable maximal compatibility with the `sh`
            /// shell.
            sh_mode: bool,
            #[builder(default = true)]
            /// Whether or not to perform tilde expansion for tildes at the
            /// start of words.
            tilde_expansion_at_word_start: bool,
            #[builder(default = false)]
            /// Whether or not to perform tilde expansion for tildes after
            /// colons.
            tilde_expansion_after_colon: bool,
        ) -> Self {
            let options = ParserOptions {
                enable_extended_globbing,
                posix_mode,
                sh_mode,
                tilde_expansion_at_word_start,
                tilde_expansion_after_colon,
            };
            Self { reader, options }
        }
    }
}

impl<R: BufRead> Parser<R> {
    ///
    /// # Arguments
    ///
    /// * `reader` - The reader to use for input.
    /// * `options` - The options to use when parsing.
    pub fn new(reader: R, options: &ParserOptions) -> Self {
        Self {
            reader,
            options: options.clone(),
        }
    }

    /// Parses the input into an abstract syntax tree (AST) of a shell program.
    ///
    /// # Errors
    ///
    /// - [`crate::ParseError::Tokenizing`] if the input cannot be tokenized
    ///   (see [`crate::TokenizerError`]).
    /// - [`crate::ParseError::ParsingNear`] if the tokens contain a syntax
    ///   error; it carries the position of the offending token.
    /// - [`crate::ParseError::ParsingAtEndOfInput`] if the input ends before
    ///   the program is complete.
    pub fn parse_program(&mut self) -> Result<ast::Program, ParseError> {
        //
        // References:
        //   * https://www.gnu.org/software/bash/manual/bash.html#Shell-Syntax
        //   * https://mywiki.wooledge.org/BashParser
        //   * https://aosabook.org/en/v1/bash.html
        //   * https://pubs.opengroup.org/onlinepubs/9699919799/utilities/V3_chap02.html
        //
        let tokens = self.tokenize()?;
        parse_tokens(&tokens, &self.options)
    }

    /// Parses a function definition body from the input. The body is expected
    /// to be preceded by "()", but no function name.
    ///
    /// # Errors
    ///
    /// - [`crate::ParseError::Tokenizing`] if the input cannot be tokenized
    ///   (see [`crate::TokenizerError`]).
    /// - [`crate::ParseError::ParsingNear`] if the tokens contain a syntax
    ///   error; it carries the position of the offending token.
    /// - [`crate::ParseError::ParsingAtEndOfInput`] if the input ends before
    ///   the program is complete.
    pub fn parse_function_parens_and_body(&mut self) -> Result<ast::FunctionBody, ParseError> {
        let tokens = self.tokenize()?;
        let parse_result =
            peg::token_parser::function_parens_and_body(&Tokens { tokens: &tokens }, &self.options);
        parse_result_to_error(parse_result, &tokens)
    }

    fn tokenize(&mut self) -> Result<Vec<Token>, ParseError> {
        // First we tokenize the input, according to the policy implied by
        // provided options.
        let mut tokenizer = Tokenizer::new(&mut self.reader, &self.options.tokenizer_options());

        tracing::debug!(target: "tokenize", "Tokenizing...");

        let mut tokens = vec![];
        loop {
            let result = match tokenizer.next_token() {
                Ok(result) => result,
                Err(e) => {
                    return Err(ParseError::Tokenizing {
                        inner: e,
                        position: Some(tokenizer.current_location()),
                    });
                }
            };

            let reason = result.reason;
            if let Some(token) = result.token {
                tracing::debug!(target: "tokenize", "TOKEN {}: {:?} {reason:?}", tokens.len(), token);
                tokens.push(token);
            }

            if matches!(reason, TokenEndReason::EndOfInput) {
                break;
            }
        }

        tracing::debug!(target: "tokenize", "  => {} token(s)", tokens.len());

        Ok(tokens)
    }
}

/// Parses a sequence of tokens into the abstract syntax tree (AST) of a shell
/// program.
///
/// # Arguments
///
/// * `tokens` - The tokens to parse.
/// * `options` - The options to use when parsing.
///
/// # Errors
///
/// - [`crate::ParseError::ParsingNear`] if the tokens contain a syntax error;
///   it carries the position of the offending token.
/// - [`crate::ParseError::ParsingAtEndOfInput`] if the tokens end before the
///   program is complete.
pub fn parse_tokens(tokens: &[Token], options: &ParserOptions) -> Result<ast::Program, ParseError> {
    let parse_result = peg::token_parser::program(&Tokens { tokens }, options);
    parse_result_to_error(parse_result, tokens)
}

/// Tokenizes and parses text as a compound assignment value, returning its
/// element words. Returns `None` if the text is not a well-formed compound
/// value.
///
/// # Arguments
///
/// * `input` - The text to parse.
/// * `options` - The options to use when parsing.
pub(crate) fn parse_compound_assignment(
    input: &str,
    options: &ParserOptions,
) -> Option<Vec<String>> {
    let mut parser = Parser::new(input.as_bytes(), options);
    let tokens = parser.tokenize().ok()?;
    let tokens = Tokens { tokens: &tokens };
    let elements = peg::token_parser::compound_assignment_value(&tokens, options).ok()?;
    Some(elements.into_iter().cloned().collect())
}

fn parse_result_to_error<R>(
    parse_result: Result<R, PegParseError<usize>>,
    tokens: &[Token],
) -> Result<R, ParseError>
where
    R: Debug,
{
    match parse_result {
        Ok(program) => {
            tracing::debug!(target: "parse", "PROG: {:?}", program);
            Ok(program)
        }
        Err(parse_error) => {
            tracing::debug!(target: "parse", "Parse error: {:?}", parse_error);
            Err(error::convert_peg_parse_error(&parse_error, tokens))
        }
    }
}

#[cfg(test)]
mod tests;
