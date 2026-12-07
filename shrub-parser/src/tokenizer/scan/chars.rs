//! Reading the chars of input, and what a char means to the token in progress.

use std::io::BufRead;

use super::TokenContext;
use crate::tokenizer::state::{HereState, QuoteMode, TokenParseState};
use crate::tokenizer::{Tokenizer, TokenizerError};

impl<R: ?Sized + BufRead> Tokenizer<'_, R> {
    pub(crate) fn next_char(&mut self) -> Result<Option<char>, TokenizerError> {
        let c = match self.unread.as_mut().and_then(|unread| unread.chars.pop()) {
            Some(c) => Some(c),
            None => self
                .char_reader
                .next()
                .transpose()
                .map_err(TokenizerError::ReadError)?,
        };

        if let Some(ch) = c {
            if ch == '\n' {
                self.cross_state.cursor.line += 1;
                self.cross_state.cursor.column = 1;
            } else {
                self.cross_state.cursor.column += 1;
            }
            self.cross_state.cursor.index += 1;
        }

        if let Some(unread) = self.unread.take_if(|unread| unread.chars.is_empty()) {
            self.cross_state.cursor = unread.resume_at;
        }

        Ok(c)
    }

    pub(crate) fn consume_char(&mut self) -> Result<(), TokenizerError> {
        let _ = self.next_char()?;
        Ok(())
    }

    pub(crate) fn peek_char(&mut self) -> Result<Option<char>, TokenizerError> {
        if let Some(c) = self.unread.as_ref().and_then(|unread| unread.chars.last()) {
            return Ok(Some(*c));
        }

        self.char_reader.peek().map_or(Ok(None), |result| {
            result
                .as_ref()
                .map_or(Err(TokenizerError::FailedDecoding), |c| Ok(Some(*c)))
        })
    }

    /// Returns the char after the next one, consuming neither.
    pub(super) fn peek_second_char(&mut self) -> Result<Option<char>, TokenizerError> {
        // Any unread chars come first. They're kept in reverse order (the next
        // one last).
        let peeked = match self
            .unread
            .as_ref()
            .map_or(&[][..], |unread| unread.chars.as_slice())
        {
            [.., second, _] => return Ok(Some(*second)),
            [_] => self.char_reader.peek(),
            [] => self.char_reader.peek_second(),
        };

        match peeked {
            Some(Ok(c)) => Ok(Some(*c)),
            Some(Err(_)) => Err(TokenizerError::FailedDecoding),
            None => Ok(None),
        }
    }

    /// Consumes any line continuations (backslash-newline pairs) next in the
    /// input. Bash removes them as it reads input, before anything else
    /// sees it, except where a backslash is taken literally: right after an
    /// escaping backslash, within single quotes (including `$'...'`),
    /// in a comment, or in the body of a here-document whose tag is quoted. The
    /// tokenizer calls this wherever it reads input in which they're
    /// removed.
    pub(crate) fn skip_line_continuations(&mut self) -> Result<(), TokenizerError> {
        while self.peek_char()? == Some('\\') && self.peek_second_char()? == Some('\n') {
            self.consume_char()?;
            self.consume_char()?;
        }
        Ok(())
    }

    /// Returns whether a backslash next in the input would be taken literally,
    /// given the state of the token in progress, rather than possibly
    /// starting a line continuation; see
    /// [`Tokenizer::skip_line_continuations`].
    pub(super) fn backslash_is_literal(&self, state: &TokenParseState) -> bool {
        if state.in_escape || matches!(state.quote_mode, QuoteMode::Single(_) | QuoteMode::AnsiC(_))
        {
            return true;
        }

        // A here-document body follows the newline ending the line holding its
        // tag.
        let frame = &self.cross_state.frame;
        let in_here_doc_body = match frame.here_state {
            HereState::InHereDocs => true,
            HereState::NextLineIsHereDoc => state.is_newline(),
            HereState::None
            | HereState::NextTokenIsHereTag { remove_tabs: _ }
            | HereState::CurrentTokenIsHereTag {
                remove_tabs: _,
                operator_token_result: _,
            } => false,
        };
        if !in_here_doc_body {
            return false;
        }

        // The whole body is literal if its tag was quoted. (Otherwise, a
        // backslash escaping another is read along with it, so the next
        // one is never escaped.)
        frame
            .current_here_tags
            .first()
            .is_some_and(|tag| tag.tag_was_escaped_or_quoted)
    }
}

pub(crate) const fn is_blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

pub(super) const fn does_char_newly_affect_quoting(state: &TokenParseState, c: char) -> bool {
    // If we're currently escaped, then nothing affects quoting.
    if state.in_escape {
        return false;
    }

    match state.quote_mode {
        // When we're in a double quote or ANSI-C quote, only a subset of escape
        // sequences are recognized.
        QuoteMode::Double(_) | QuoteMode::AnsiC(_) => {
            if c == '\\' {
                // TODO(tokenizer): handle backslash in double quote
                true
            } else {
                false
            }
        }
        // When we're in a single quote, nothing affects quoting.
        QuoteMode::Single(_) => false,
        // When we're not already in a quote, then we can straightforwardly look
        // for a quote mark or backslash.
        QuoteMode::None => is_quoting_char(c),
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

pub(crate) const fn is_quoting_char(c: char) -> bool {
    matches!(c, '\\' | '\'' | '\"')
}
