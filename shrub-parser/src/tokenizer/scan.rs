//! Reading the next token, one step per char of input.

use std::io::BufRead;

use super::here_tag::LineEnd;
use super::{
    HereState, NestedExpansion, QuoteMode, TokenEndReason, TokenParseState, TokenizeResult,
    Tokenizer, TokenizerError,
};

mod extglob;
mod here_doc;
mod operator;

/// What `Tokenizer::next_token`'s loop does after one step.
pub(super) enum Step {
    /// Reads on: the token isn't done.
    Continue,
    /// Returns this result.
    Done(TokenizeResult),
}

impl From<Option<TokenizeResult>> for Step {
    fn from(result: Option<TokenizeResult>) -> Self {
        result.map_or(Self::Continue, Self::Done)
    }
}

/// What the expansion frame being tokenized implies for each of its tokens.
#[derive(Clone, Copy)]
pub(super) struct TokenContext {
    /// The char that closes the nested expansion, if in one.
    closing_char: Option<char>,
    /// Whether blanks are kept in tokens, as in any nested expansion.
    include_space: bool,
    /// Whether directly inside `${...}`.
    in_parameter_expansion: bool,
    /// Whether directly inside an arithmetic expansion.
    in_arithmetic_expansion: bool,
}

impl TokenContext {
    /// Returns the context of `expansion`'s contents, or of the top level.
    pub(super) fn new(expansion: Option<NestedExpansion>) -> Self {
        Self {
            closing_char: expansion.map(NestedExpansion::closing_char),
            include_space: expansion.is_some(),
            // Directly inside `${...}`, text is a word, not a command: bash
            // recognizes no here-documents, comments or extglobs there.
            in_parameter_expansion: expansion == Some(NestedExpansion::ParameterExpansion),
            in_arithmetic_expansion: expansion.is_some_and(NestedExpansion::is_arithmetic),
        }
    }
}

impl<R: ?Sized + BufRead> Tokenizer<'_, R> {
    /// Returns the next char, past any line continuations bash would remove.
    pub(super) fn peek_past_line_continuations(
        &mut self,
        state: &mut TokenParseState,
    ) -> Result<Option<char>, TokenizerError> {
        // As bash does as it reads input, drop any line continuations
        // before looking at the next char, unless the backslash
        // would be taken literally. A token not yet started
        // starts after them.
        let mut next = self.peek_char()?;
        if next == Some('\\')
            && self.peek_second_char()? == Some('\n')
            && !self.backslash_is_literal(state)
        {
            self.skip_line_continuations()?;
            if !state.started_token() {
                state.start_position = self.cross_state.cursor.clone();
            }
            next = self.peek_char()?;
        }
        Ok(next)
    }

    /// Ends the token in progress at the end of the input.
    pub(super) fn end_of_input(
        &mut self,
        state: &mut TokenParseState,
    ) -> Result<Step, TokenizerError> {
        // TODO(tokenizer): Verify we're not waiting on some terminating
        // character? Verify we're out of all quotes.
        if state.in_escape {
            return Err(TokenizerError::UnterminatedEscapeSequence);
        }
        match state.quote_mode.clone() {
            QuoteMode::None => (),
            QuoteMode::AnsiC(pos) => {
                return Err(TokenizerError::UnterminatedAnsiCQuote(pos));
            }
            QuoteMode::Single(pos) => {
                return Err(TokenizerError::UnterminatedSingleQuote(pos));
            }
            QuoteMode::Double(pos) => {
                return Err(TokenizerError::UnterminatedDoubleQuote(pos));
            }
        }

        // Verify we're not in a here document.
        if !matches!(self.cross_state.frame.here_state, HereState::None) {
            // If the input ends while a here tag is expected, finish
            // the tag in progress so it's recorded
            // (and reported below); without one, the tag
            // is missing.
            if self.cross_state.frame.here_state.awaiting_tag() && state.started_token() {
                state.delimit_current_token(TokenEndReason::EndOfInput, &mut self.cross_state)?;
            }
            if self.cross_state.frame.here_state.awaiting_tag() {
                return Err(TokenizerError::MissingHereTagAtEndOfInput);
            }

            let mut result = None;
            // Only a body can end at an end tag. Outside one, an empty
            // tag would "match" on every pass
            // without making progress, looping forever.
            if matches!(self.cross_state.frame.here_state, HereState::InHereDocs)
                && self.remove_here_end_tag(state, &mut result, LineEnd::EndOfInput)?
            {
                // If we hit end tag without a trailing newline, try to
                // get next token.
                return Ok(result.into());
            }

            let tag_names = self
                .cross_state
                .frame
                .current_here_tags
                .iter()
                .map(|tag| std::format!("`{}`", tag.tag.trim_end_matches('\n')))
                .collect::<Vec<_>>()
                .join(", ");
            let tag_positions = self
                .cross_state
                .frame
                .current_here_tags
                .iter()
                .map(|tag| std::format!("{}", tag.position))
                .collect::<Vec<_>>()
                .join(", ");
            return Err(TokenizerError::UnterminatedHereDocuments(
                tag_names,
                tag_positions,
            ));
        }

        state
            .delimit_current_token(TokenEndReason::EndOfInput, &mut self.cross_state)
            .map(Step::from)
    }

    /// Returns whether `c` is the closing char that ends the nested expansion.
    pub(super) fn closes_expansion(
        &self,
        state: &TokenParseState,
        c: char,
        context: TokenContext,
    ) -> bool {
        // Look for the closing char that ends the nested expansion being
        // consumed (one that closes an opener in its contents
        // is read like any other char, below). An operator
        // in progress is delimited first, below, so that it takes effect: a
        // newline may start a here-doc body, and a `<<` expects
        // its tag (and reports it missing). Any other
        // token in progress is delimited here, leaving the closing char to
        // be reported on its own next time around.
        state.unquoted()
            && !state.in_operator()
            && context.closing_char == Some(c)
            && self.cross_state.frame.closers_needed == 1
    }

    /// Ends the token in progress before the nested expansion's closing char.
    pub(super) fn expansion_closing_char(
        &mut self,
        state: &mut TokenParseState,
    ) -> Result<Step, TokenizerError> {
        let reason = if state.started_token() {
            TokenEndReason::Other
        } else {
            TokenEndReason::ExpansionClosingChar
        };
        state
            .delimit_current_token(reason, &mut self.cross_state)
            .map(Step::from)
    }

    /// Starts an escape or a quote at `c`.
    pub(super) fn quoting_char(
        &mut self,
        state: &mut TokenParseState,
        c: char,
    ) -> Result<Step, TokenizerError> {
        if c == '\\' {
            self.consume_char()?;
            state.in_escape = true;
            state.append_char(c);
        } else if c == '\'' {
            // (A `$'` was already taken as ANSI-C quoting where its `$`
            // was read.)
            state.quote_mode = QuoteMode::Single(self.cross_state.cursor.clone());
            self.consume_char()?;
            state.append_char(c);
        } else if c == '\"' {
            state.quote_mode = QuoteMode::Double(self.cross_state.cursor.clone());
            self.consume_char()?;
            state.append_char(c);
        }

        Ok(Step::Continue)
    }

    /// Reads an unquoted blank, which ends any token in progress.
    pub(super) fn blank(
        &mut self,
        state: &mut TokenParseState,
        c: char,
        context: TokenContext,
    ) -> Result<Step, TokenizerError> {
        let mut result = None;
        if state.started_token() {
            result = state
                .delimit_current_token(TokenEndReason::NonNewLineBlank, &mut self.cross_state)?;

            // Where blanks are kept, this one begins the next token, as
            // written.
            if context.include_space {
                return Ok(result.into());
            }
        } else if context.include_space {
            state.append_char(c);
        } else {
            // Make sure we don't include this char in the token range.
            state.start_position.column += 1;
            state.start_position.index += 1;
        }

        self.consume_char()?;

        Ok(result.into())
    }

    /// Appends `c` to the word in progress.
    pub(super) fn word_char(
        &mut self,
        state: &mut TokenParseState,
        c: char,
    ) -> Result<Step, TokenizerError> {
        self.consume_char()?;
        state.append_char(c);
        if state.unquoted() {
            self.cross_state.frame.note_unquoted_char(c);
        }
        Ok(Step::Continue)
    }

    /// Consumes a comment, up to the newline that ends it.
    pub(super) fn skip_comment(&mut self) -> Result<Step, TokenizerError> {
        // Consume the '#'.
        self.consume_char()?;

        let mut done = false;
        while !done {
            done = match self.peek_char()? {
                Some('\n') | None => true,
                _ => {
                    // Consume the peeked char; it's part of the
                    // comment.
                    self.consume_char()?;
                    false
                }
            };
        }
        // Re-start loop as if the comment never happened.
        Ok(Step::Continue)
    }

    /// Starts a word with `c`.
    pub(super) fn start_word(
        &mut self,
        state: &mut TokenParseState,
        c: char,
    ) -> Result<Step, TokenizerError> {
        // If we got here, then we don't have a token in progress and
        // we're not starting an operator. Add the
        // character to a new token.
        self.consume_char()?;
        state.append_char(c);
        self.cross_state.frame.note_unquoted_char(c);
        Ok(Step::Continue)
    }
}

/// Returns whether `c` ends the quote `state` is in.
pub(super) const fn does_char_end_quote(state: &TokenParseState, c: char) -> bool {
    !state.in_escape
        && ((matches!(
            state.quote_mode,
            QuoteMode::Single(..) | QuoteMode::AnsiC(..)
        ) && c == '\'')
            || (matches!(state.quote_mode, QuoteMode::Double(..)) && c == '\"'))
}

/// Returns whether `c` belongs to the word in progress.
pub(super) fn continues_word(state: &TokenParseState, c: char, context: TokenContext) -> bool {
    // N.B. Inside a parameter expansion, everything left belongs to the word,
    // even where no token was started: a `#` there never starts a comment
    // (e.g., `${#x}`).
    //
    // Elsewhere, the `!only_blanks_so_far` clause keeps a comment recognizable
    // inside a nested expansion. Blanks are kept in tokens there, so a `#`
    // after them follows a token in progress; being only blanks, that token
    // isn't a word, and the `#` still starts a comment (e.g., in `$(
    // #'<newline>)`).
    !state.token_is_operator
        && (context.in_parameter_expansion
            || (state.started_token() && !(c == '#' && state.only_blanks_so_far())))
}
