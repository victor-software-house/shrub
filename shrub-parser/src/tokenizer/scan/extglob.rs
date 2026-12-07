//! Reading extended glob patterns.

use std::io::BufRead;
use std::mem;

use super::{Step, TokenContext};
use crate::tokenizer::quoting::DoubleQuote;
use crate::tokenizer::state::TokenParseState;
use crate::tokenizer::{Tokenizer, TokenizerError};

impl<R: ?Sized + BufRead> Tokenizer<'_, R> {
    /// Returns whether `c` opens an extended glob pattern.
    pub(super) fn starts_extended_glob(
        &self,
        state: &TokenParseState,
        c: char,
        context: TokenContext,
    ) -> bool {
        // [Extension]
        // If extended globbing is enabled, the last consumed character is an
        // unquoted start of an extglob pattern, *and* if the current character
        // is an open parenthesis, then this begins an extglob pattern.
        c == '('
            && self.options.enable_extended_globbing
            && !context.in_parameter_expansion
            && state.unquoted()
            && !state.in_operator()
            && state
                .current_token()
                .ends_with(|x| Self::can_start_extglob(x))
    }

    /// Consumes an extended glob pattern whose opening `(` is `c`.
    pub(super) fn extended_glob(
        &mut self,
        state: &mut TokenParseState,
        c: char,
    ) -> Result<Step, TokenizerError> {
        // Consume the '(' and append it.
        self.consume_char()?;
        state.append_char(c);

        let mut paren_depth = 1;
        // The char that closes the current quote, and whether backslash
        // escapes within it (it doesn't in '...', but does in "..." and
        // $'...').
        let mut quote: Option<(char, bool)> = None;
        let mut after_dollar = false;

        // Keep consuming until we see the matching end ')'. Parens
        // inside quotes are literal pattern characters,
        // not delimiters. As in bash, `$(...)` and
        // `${...}` are only nested constructs inside double
        // quotes; elsewhere their parens simply count toward the
        // nesting.
        while paren_depth > 0 {
            // Only single quotes (including `$'...'`) keep line
            // continuations; double quotes don't.
            if !matches!(quote, Some(('\'', _))) {
                self.skip_line_continuations()?;
            }
            let Some(extglob_char) = self.peek_char()? else {
                return Err(TokenizerError::UnterminatedExtendedGlob(
                    self.cross_state.cursor.clone(),
                ));
            };
            let was_after_dollar = mem::take(&mut after_dollar);

            let starts_nested_construct = match quote {
                None => extglob_char == '`',
                Some(('"', _)) => matches!(extglob_char, '`' | '$'),
                Some(_) => false,
            };
            if starts_nested_construct {
                // A `$` only gets here inside double quotes, so it's
                // never taken as starting `$'..
                // .'`, which would set `state`'s quote mode rather than
                // this loop's own `quote`.
                let quoting = quote.map_or(DoubleQuote::Outside, |_| DoubleQuote::Inside);
                self.consume_dollar_or_backquote(state, extglob_char, quoting)?;
                continue;
            }

            // Include it in the token.
            self.consume_char()?;
            state.append_char(extglob_char);

            match extglob_char {
                // Take the escaped char as-is. If the input ends
                // instead, the next iteration reports the unterminated
                // extglob.
                '\\' if quote.is_none_or(|(_, escapes)| escapes) => {
                    if let Some(escaped_char) = self.next_char()? {
                        state.append_char(escaped_char);
                    }
                }
                c if quote.is_some_and(|(close, _)| close == c) => quote = None,
                _ if quote.is_some() => (),
                '\'' => quote = Some(('\'', was_after_dollar)),
                '"' => quote = Some(('"', true)),
                // `$$` is a parameter, not a `$` that could start `$'`.
                '$' => after_dollar = !was_after_dollar,
                '(' => paren_depth += 1,
                ')' => paren_depth -= 1,
                _ => (),
            }
        }

        Ok(Step::Continue)
    }

    const fn can_start_extglob(c: char) -> bool {
        matches!(c, '@' | '!' | '?' | '+' | '*')
    }
}
