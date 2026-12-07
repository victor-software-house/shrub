//! Nested expansions, whose contents are tokenized as a frame of their own.

use std::io::BufRead;
use std::mem;

use super::quoting::DoubleQuote;
use super::state::{HereState, HereTag, QuoteMode, TokenParseState};
use super::{
    Token, TokenEndReason, TokenizeResult, Tokenizer, TokenizerError, TokenizerOptions, UnreadChars,
};

/// An expansion delimited by brackets, whose contents are tokenized recursively
/// (as a [`ExpansionFrame`] of their own) while it's consumed as part of a
/// word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NestedExpansion {
    /// `$(...)`
    CommandSubstitution,
    /// `$((...))`
    ArithmeticExpansion,
    /// `$[...]`
    LegacyArithmeticExpansion,
    /// `${...}`
    ParameterExpansion,
}

impl NestedExpansion {
    /// Returns the character that closes the expansion.
    pub(super) const fn closing_char(self) -> char {
        match self {
            Self::CommandSubstitution | Self::ArithmeticExpansion => ')',
            Self::LegacyArithmeticExpansion => ']',
            Self::ParameterExpansion => '}',
        }
    }

    /// Returns whether the expansion's contents are arithmetic, where `<<` is a
    /// shift.
    pub(super) const fn is_arithmetic(self) -> bool {
        matches!(
            self,
            Self::ArithmeticExpansion | Self::LegacyArithmeticExpansion
        )
    }

    /// Returns the character that, in the expansion's contents, pairs with its
    /// closing char: the `(` of `$( (a) )`, or the `[` of `$[ a[1] ]`. Bash
    /// doesn't pair braces in `${...}`.
    const fn opening_char(self) -> Option<char> {
        match self {
            Self::CommandSubstitution | Self::ArithmeticExpansion => Some('('),
            Self::LegacyArithmeticExpansion => Some('['),
            Self::ParameterExpansion => None,
        }
    }

    /// Returns how many closing chars end the expansion, counting from just
    /// after its opening: two for `$((`, whose opening leaves two parens
    /// open, and one otherwise.
    const fn closers_after_opening(self) -> usize {
        match self {
            Self::ArithmeticExpansion => 2,
            Self::CommandSubstitution
            | Self::LegacyArithmeticExpansion
            | Self::ParameterExpansion => 1,
        }
    }

    /// Returns the error for input that ends before the expansion is closed.
    const fn unterminated_error(self) -> TokenizerError {
        match self {
            Self::ParameterExpansion => TokenizerError::UnterminatedVariable,
            Self::CommandSubstitution
            | Self::ArithmeticExpansion
            | Self::LegacyArithmeticExpansion => TokenizerError::UnterminatedExpansion,
        }
    }
}

/// Tokenizer state belonging to one frame of the stack of nested expansions
/// being tokenized; the bottom frame is the top level of the input, outside any
/// expansion. Consuming a nested expansion pushes a fresh frame for its
/// contents and pops it at the expansion's end, as bash saves and restores its
/// parser state around a command substitution. The stack is the
/// recursion itself: each enclosing frame is held by the call consuming the
/// expansion nested in it.
#[derive(Clone, Debug, Default)]
pub(super) struct ExpansionFrame {
    /// The expansion whose contents this frame is, if any (none at the bottom).
    pub(super) expansion: Option<NestedExpansion>,
    /// How many frames enclose this one; see [`MAX_EXPANSION_NESTING`].
    depth: u32,
    /// Current state of parsing here-documents.
    pub(super) here_state: HereState,
    /// Ordered queue of here tags for which we're still looking for matching
    /// here-document bodies.
    pub(super) current_here_tags: Vec<HereTag>,
    /// How many closing chars (see [`NestedExpansion::closing_char`]) the
    /// expansion needs before it ends. Its contents may use the closing
    /// char too, paired with an opener of their own (see
    /// [`NestedExpansion::opening_char`]); each opener read needs one more.
    pub(super) closers_needed: usize,
    /// How many parens of the `((...))` command being read are still open, if
    /// any (zero outside one). Within one, `<<` is a shift rather than a
    /// here-document operator. (In an arithmetic expansion's contents, `<<`
    /// is always a shift; see [`NestedExpansion::is_arithmetic`].)
    pub(super) arithmetic_command_parens: usize,
}

impl ExpansionFrame {
    /// Notes that `c` was read unquoted from the frame's own contents (not from
    /// anything nested in them), keeping count of the closing chars the
    /// expansion needs: an opener needs one more, and a closing char that
    /// doesn't end the expansion closes an opener.
    pub(super) fn note_unquoted_char(&mut self, c: char) {
        let Some(expansion) = self.expansion else {
            return;
        };
        if expansion.opening_char() == Some(c) {
            self.closers_needed += 1;
        } else if expansion.closing_char() == c {
            // A closing char that ends the expansion is taken as such before
            // it's read as contents, so it never gets here.
            debug_assert!(self.closers_needed > 1, "read the expansion's closing char");
            self.closers_needed -= 1;
        }
    }
}

/// Maximum depth of nested expansions (see [`NestedExpansion`]) the tokenizer
/// will descend into, so deeply nested input can't overflow the stack while
/// it's tokenized. Real scripts rarely nest more than a few levels: of ~2,900
/// surveyed (including bash-completion and ble.sh), none nested more than 4.
///
/// This bounds only the tokenizer's own recursion. Words keep their nesting, so
/// later passes over them (e.g., expanding them) recurse as deeply, with stack
/// frames of their own that may be far larger (in an unoptimized build, over
/// 100 KiB per level of `${...}` expansion).
pub(crate) const MAX_EXPANSION_NESTING: u32 = 32;

/// Given the text following the `$(` that opens a command substitution, returns
/// the command's text up to (but not including) the `)` that closes it. The
/// command is tokenized to find that `)`, so quoting, nested expansions, and
/// here-document bodies are skipped over exactly as they are when tokenizing a
/// full script.
///
/// # Errors
///
/// Returns an error if the closing `)` can't be found: either the input ends
/// first ([`TokenizerError::UnterminatedExpansion`]), or tokenizing the command
/// fails before reaching it (e.g., an unterminated quote or here-document).
/// This is not a syntax check of the command itself; it's parsed separately,
/// when it is executed.
pub(crate) fn command_substitution_body<'a>(
    input: &'a str,
    options: &TokenizerOptions,
) -> Result<&'a str, TokenizerError> {
    expansion_body(input, options, NestedExpansion::CommandSubstitution)
}

/// Given the text following `$[`, returns the arithmetic expression before its
/// closing `]`. The tokenizer counts nested brackets without recursing and
/// skips quoted brackets and nested expansions. Arithmetic syntax is checked
/// separately when the expression is evaluated.
pub(crate) fn legacy_arithmetic_expansion_body<'a>(
    input: &'a str,
    options: &TokenizerOptions,
) -> Result<&'a str, TokenizerError> {
    expansion_body(input, options, NestedExpansion::LegacyArithmeticExpansion)
}

fn expansion_body<'a>(
    input: &'a str,
    options: &TokenizerOptions,
    expansion: NestedExpansion,
) -> Result<&'a str, TokenizerError> {
    let mut reader = input.as_bytes();
    let mut tokenizer = Tokenizer::new(&mut reader, options);
    tokenizer.read_bodies_left_pending = false;

    // Consume tokens through the expansion's closing character. We don't need
    // the token text collected in `state`: it's a normalized rendering, not
    // a slice of `input`.
    let mut state = TokenParseState::new(&tokenizer.cross_state.cursor);
    tokenizer.consume_nested_expansion(&mut state, expansion)?;

    // The cursor counts characters (not bytes) consumed, the last being the
    // closing character; convert the characters before it to a byte length.
    let body_len = input
        .chars()
        .take(tokenizer.cross_state.cursor.index - 1)
        .map(char::len_utf8)
        .sum();
    Ok(input.split_at(body_len).0)
}

impl<R: ?Sized + BufRead> Tokenizer<'_, R> {
    /// Consumes the rest of a nested expansion, whose opening (e.g., `$(`) has
    /// already been appended to `state`'s token, appending the rest to it
    /// as well.
    fn consume_nested_expansion(
        &mut self,
        state: &mut TokenParseState,
        expansion: NestedExpansion,
    ) -> Result<(), TokenizerError> {
        // This function and `next_token` are mutually recursive, as deep as the
        // *input* nests expansions; bound it so pathological input
        // can't overflow the stack.
        let depth = self.cross_state.frame.depth + 1;
        if depth > MAX_EXPANSION_NESTING {
            return Err(TokenizerError::ExpansionNestingTooDeep);
        }

        // Push a frame for the expansion's contents, where none of the
        // enclosing frame's state applies: they're all part of one
        // word, so none of their tokens can be (or end) a
        // here tag pending before it, and they can't be in a `((...))` command.
        // Pop it (restoring the enclosing frame) once they end.
        let frame = ExpansionFrame {
            expansion: Some(expansion),
            depth,
            closers_needed: expansion.closers_after_opening(),
            ..ExpansionFrame::default()
        };

        // Frames share the queue of tokens, but none are queued across a push
        // or pop: tokens are only read from the input (and so
        // expansions only consumed) once the queue is empty, and
        // consuming one leaves it empty.
        debug_assert!(
            self.cross_state.queued_tokens.is_empty(),
            "no tokens may be queued when an expansion frame is pushed"
        );
        let enclosing = mem::replace(&mut self.cross_state.frame, frame);
        let result = self.consume_expansion_contents(state, expansion);
        debug_assert!(
            result.is_err() || self.cross_state.queued_tokens.is_empty(),
            "consuming an expansion must leave no tokens queued"
        );
        self.cross_state.frame = enclosing;
        result
    }

    /// Consumes the tokens of a nested expansion's contents, through its
    /// closing char, appending their text to `state`'s token.
    fn consume_expansion_contents(
        &mut self,
        state: &mut TokenParseState,
        expansion: NestedExpansion,
    ) -> Result<(), TokenizerError> {
        let mut bodies = String::new();

        loop {
            let result = self.next_token()?;

            match result.reason {
                // The bodies set aside go after the rest of the line holding
                // their tags.
                TokenEndReason::UnescapedNewLine => state.append_str(&mem::take(&mut bodies)),
                TokenEndReason::ExpansionClosingChar => {
                    // The closing char comes next; consume it too.
                    let closing_char = self
                        .next_char()?
                        .ok_or_else(|| expansion.unterminated_error())?;

                    let here_state = &self.cross_state.frame.here_state;
                    if here_state.awaiting_tag() {
                        // The expansion ended right after a here-document
                        // operator, as in `$(cat <<)`.
                        return Err(TokenizerError::MissingHereTag(closing_char.to_string()));
                    } else if matches!(here_state, HereState::NextLineIsHereDoc)
                        && self.read_bodies_left_pending
                    {
                        self.read_here_doc_bodies_left_pending(state)?;
                    }

                    state.append_char(closing_char);
                    return Ok(());
                }
                TokenEndReason::EndOfInput => return Err(expansion.unterminated_error()),
                TokenEndReason::NonNewLineBlank
                | TokenEndReason::HereDocumentBodyStart
                | TokenEndReason::HereDocumentBodyEnd
                | TokenEndReason::HereDocumentEndTag
                | TokenEndReason::OperatorStart
                | TokenEndReason::OperatorEnd
                | TokenEndReason::Other => (),
            }

            append_expansion_token(state, &mut bodies, &result);
        }
    }

    /// Reads the bodies of here-documents still pending when a nested
    /// expansion's contents end, as in `$(cat <<EOF)`, completing the
    /// expansion's text: appends to `state`'s token the tokens held back
    /// for them, then the bodies, as though the line ended just before
    /// the expansion's closing char (consumed, but not yet appended).
    ///
    /// Bash accepts this (with a warning), reading the bodies from the lines
    /// after the current one, ahead of any other here-documents pending by
    /// then. So set the rest of the line aside, read the bodies, and put it
    /// back to be tokenized as though they weren't there.
    fn read_here_doc_bodies_left_pending(
        &mut self,
        state: &mut TokenParseState,
    ) -> Result<(), TokenizerError> {
        let rest_of_line_start = self.cross_state.cursor.clone();
        let mut rest_of_line = vec![];
        while let Some(c) = self.next_char()? {
            rest_of_line.push(c);
            if c == '\n' {
                break;
            }
        }

        // As when a line ends, the held tokens come out in order, with the
        // bodies (and end tags) interleaved; the bodies go after all of
        // them.
        self.cross_state.frame.here_state = HereState::InHereDocs;
        let mut bodies = String::new();
        while !matches!(self.cross_state.frame.here_state, HereState::None)
            || !self.cross_state.queued_tokens.is_empty()
        {
            let result = self.next_token()?;
            append_expansion_token(state, &mut bodies, &result);
        }
        state.append_str(&bodies);
        state.append_char('\n');

        if !rest_of_line.is_empty() {
            rest_of_line.reverse();
            let resume_at = mem::replace(&mut self.cross_state.cursor, rest_of_line_start);
            self.unread = Some(UnreadChars {
                chars: rest_of_line,
                resume_at,
            });
        }

        Ok(())
    }

    /// Consumes a `$` or backquote (`c`, the next char) and whatever expansion
    /// it begins (e.g., `$(...)`, `${...}`, `` `...` ``), appending all of
    /// it to `state`'s token. `quoting` is the quoting `c` appears in.
    pub(super) fn consume_dollar_or_backquote(
        &mut self,
        state: &mut TokenParseState,
        c: char,
        quoting: DoubleQuote,
    ) -> Result<(), TokenizerError> {
        if c == '$' {
            // Consume the '$' so we can peek beyond.
            self.consume_char()?;
            self.skip_line_continuations()?;

            // Now peek beyond to see what we have.
            let char_after_dollar_sign = self.peek_char()?;
            match char_after_dollar_sign {
                Some('(') => {
                    // Add the '$' we already consumed to the token.
                    state.append_char('$');

                    // Consume the '(' and add it to the token.
                    self.consume_char()?;
                    state.append_char('(');

                    // Check to see if this is possibly an arithmetic expression
                    // (i.e., one that starts with `$((`).
                    self.skip_line_continuations()?;
                    let expansion = if matches!(self.peek_char()?, Some('(')) {
                        // Consume the second '(' and add it to the token.
                        self.consume_char()?;
                        state.append_char('(');
                        NestedExpansion::ArithmeticExpansion
                    } else {
                        NestedExpansion::CommandSubstitution
                    };

                    self.consume_nested_expansion(state, expansion)?;
                }

                Some('[') => {
                    // Add the '$' we already consumed to the token.
                    state.append_char('$');

                    // Consume the '[' and add it to the token.
                    self.consume_char()?;
                    state.append_char('[');

                    self.consume_nested_expansion(
                        state,
                        NestedExpansion::LegacyArithmeticExpansion,
                    )?;
                }

                Some('{') => {
                    // Add the '$' we already consumed to the token.
                    state.append_char('$');

                    // Consume the '{' and add it to the token.
                    self.consume_char()?;
                    state.append_char('{');

                    self.consume_nested_expansion(state, NestedExpansion::ParameterExpansion)?;
                }
                // `$$` is a parameter of its own; whatever follows it starts
                // nothing.
                Some('$') => {
                    self.consume_char()?;
                    state.append_str("$$");
                }

                // `$'...'` is ANSI-C quoting, but only outside double quotes.
                Some('\'') if quoting == DoubleQuote::Outside => {
                    state.append_char('$');
                    state.quote_mode = QuoteMode::AnsiC(self.cross_state.cursor.clone());
                    self.consume_char()?;
                    state.append_char('\'');
                }

                _ => {
                    // This is either a different character, or else the end of
                    // the string. Either way, add the '$'
                    // we already consumed to the token.
                    state.append_char('$');
                }
            }
        } else {
            // We look for the terminating backquote. First disable normal
            // consumption and consume the starting backquote.
            let backquote_pos = self.cross_state.cursor.clone();
            self.consume_char()?;

            // Add the opening backquote to the token.
            state.append_char(c);

            // Now continue until we see an unescaped backquote.
            let mut escaping_enabled = false;
            let mut done = false;
            while !done {
                // As in bash, line continuations are removed throughout (even
                // within quotes in the command), except right
                // after an escaping backslash.
                if !escaping_enabled {
                    self.skip_line_continuations()?;
                }

                // Read (and consume) the next char.
                let next_char_in_backquote = self.next_char()?;
                if let Some(cib) = next_char_in_backquote {
                    // Include it in the token no matter what.
                    state.append_char(cib);

                    // Watch out for escaping.
                    if !escaping_enabled && cib == '\\' {
                        escaping_enabled = true;
                    } else {
                        // Look for an unescaped backquote to terminate.
                        if !escaping_enabled && cib == '`' {
                            done = true;
                        }
                        escaping_enabled = false;
                    }
                } else {
                    return Err(TokenizerError::UnterminatedBackquote(backquote_pos));
                }
            }
        }

        Ok(())
    }
}

/// Appends the text of a token from a nested expansion's contents to the
/// expansion's text in `state`'s token, except for here-document bodies (and
/// end tags): they come out ahead of the rest of the line holding their tags,
/// so they're set aside in `bodies`, to follow it.
fn append_expansion_token(
    state: &mut TokenParseState,
    bodies: &mut String,
    result: &TokenizeResult,
) {
    let text = result.token.as_ref().map_or("", Token::to_str);
    match result.reason {
        TokenEndReason::HereDocumentBodyStart => bodies.push('\n'),
        TokenEndReason::HereDocumentBodyEnd | TokenEndReason::HereDocumentEndTag => {
            bodies.push_str(text);
        }
        TokenEndReason::EndOfInput
        | TokenEndReason::UnescapedNewLine
        | TokenEndReason::ExpansionClosingChar
        | TokenEndReason::NonNewLineBlank
        | TokenEndReason::OperatorStart
        | TokenEndReason::OperatorEnd
        | TokenEndReason::Other => state.append_str(text),
    }
}
