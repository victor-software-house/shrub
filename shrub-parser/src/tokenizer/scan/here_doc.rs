//! Reading a here-document's body up to its end tag.

use std::borrow::Cow;
use std::io::BufRead;

use super::Step;
use crate::tokenizer::here_tag::LineEnd;
use crate::tokenizer::state::TokenParseState;
use crate::tokenizer::{TokenEndReason, TokenizeResult, Tokenizer, TokenizerError, unquote_str};

impl<R: ?Sized + BufRead> Tokenizer<'_, R> {
    /// Reads a char of a here-document's body, ending the body at its end tag.
    pub(super) fn here_doc_body_char(
        &mut self,
        state: &mut TokenParseState,
        c: char,
    ) -> Result<Step, TokenizerError> {
        let mut result = None;
        //
        // For now, just include the character in the current token. We
        // also check if there are leading tabs to be
        // removed.
        //
        if !self.cross_state.frame.current_here_tags.is_empty()
            && self.cross_state.frame.current_here_tags[0].remove_tabs
            && (!state.started_token() || state.current_token().ends_with('\n'))
            && c == '\t'
        {
            // Consume it but don't include it.
            self.consume_char()?;
        } else {
            self.consume_char()?;
            state.append_char(c);

            // See if this was a newline character following the
            // terminating here tag.
            if c == '\n' {
                self.remove_here_end_tag(state, &mut result, LineEnd::Newline)?;
            } else if c == '\\'
                && self
                    .cross_state
                    .frame
                    .current_here_tags
                    .first()
                    .is_some_and(|tag| !tag.tag_was_escaped_or_quoted)
            {
                // In the body of a here-document whose tag isn't
                // quoted, a backslash
                // escapes the next char; take that as-is too. (It isn't
                // a newline: that would have
                // been a line continuation, already removed.)
                if let Some(escaped) = self.next_char()? {
                    state.append_char(escaped);
                }
            }
        }

        Ok(result.into())
    }

    pub(super) fn remove_here_end_tag(
        &mut self,
        state: &mut TokenParseState,
        result: &mut Option<TokenizeResult>,
        line_end: LineEnd,
    ) -> Result<bool, TokenizerError> {
        // Bail immediately if we don't even have a *starting* here tag.
        if self.cross_state.frame.current_here_tags.is_empty() {
            return Ok(false);
        }

        let next_here_tag = &self.cross_state.frame.current_here_tags[0];

        let tag_str: Cow<'_, str> = if next_here_tag.tag_was_escaped_or_quoted {
            unquote_str(next_here_tag.tag.as_str()).into()
        } else {
            next_here_tag.tag.as_str().into()
        };

        let tag_str = match line_end {
            LineEnd::Newline => tag_str.as_ref(),
            LineEnd::EndOfInput => tag_str
                .strip_suffix('\n')
                .unwrap_or_else(|| tag_str.as_ref()),
        };

        // At the end of input, the tag's line may lack its newline (`cat
        // <<EOF⏎body⏎EOF`). An empty tag would then match the nothing
        // after the last newline, which isn't a line: as in bash, its
        // body only ends at an empty line.
        if tag_str.is_empty() {
            return Ok(false);
        }

        if let Some(current_token_without_here_tag) = state.current_token().strip_suffix(tag_str) {
            // Make sure that was either the start of the here document, or
            // there was a newline between the preceding part
            // and the tag.
            if current_token_without_here_tag.is_empty()
                || current_token_without_here_tag.ends_with('\n')
            {
                state.replace_with_here_doc(current_token_without_here_tag.to_owned());

                // Delimit the end of the here-document body.
                *result = state.delimit_current_token(
                    TokenEndReason::HereDocumentBodyEnd,
                    &mut self.cross_state,
                )?;

                return Ok(true);
            }
        }
        Ok(false)
    }
}
