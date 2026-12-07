//! Reading a here-document's body up to its end tag.

use std::io::BufRead;

use super::Step;
use crate::tokenizer::here_tag::LineEnd;
use crate::tokenizer::{TokenParseState, Tokenizer, TokenizerError};

impl<R: ?Sized + BufRead> Tokenizer<'_, R> {
    /// Reads a char of a here-document's body, ending the body at its end tag.
    pub(in crate::tokenizer) fn here_doc_body_char(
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
}
