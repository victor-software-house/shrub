//! Reading operators, and the state an operator leaves for what follows it.

use std::io::BufRead;

use super::{Step, TokenContext};
use crate::tokenizer::state::{HereState, TokenParseState};
use crate::tokenizer::{TokenEndReason, Tokenizer, TokenizerError};

impl<R: ?Sized + BufRead> Tokenizer<'_, R> {
    /// Extends the operator in progress with `c`, or ends it before `c`.
    #[expect(
        clippy::panic_in_result_fn,
        reason = "its assertion guards an internal invariant, not the input"
    )]
    pub(super) fn operator_char(
        &mut self,
        state: &mut TokenParseState,
        c: char,
        context: TokenContext,
    ) -> Result<Step, TokenizerError> {
        //
        // We're in an operator. See if this character continues an
        // operator, or if it must be a separate token
        // (because it wouldn't make a prefix of an operator).
        //

        let mut hypothetical_token = state.current_token().to_owned();
        hypothetical_token.push(c);

        if state.unquoted() && self.is_operator(hypothetical_token.as_ref()) {
            self.consume_char()?;
            state.append_char(c);
            Ok(Step::Continue)
        } else {
            assert!(
                state.started_token(),
                "an operator character is only reached after a token has started"
            );

            //
            // N.B. If the completed operator indicates a here-document,
            // then keep track that the *next* token
            // should be the here-tag.
            //
            // In an arithmetic context, don't consider << and <<-
            // special. They're not here-docs,
            // they're either a left-shift operator or a left-shift
            // operator followed by a unary minus operator.
            //
            if context.in_arithmetic_expansion || context.in_parameter_expansion {
                // Operators have no effect here: arithmetic contents
                // are arithmetic throughout,
                // and `${...}` contents are a word, not a command.
            } else if self.cross_state.frame.arithmetic_command_parens > 0 {
                // A `((...))` command ends at the `)` that balances its
                // first `(`.
                let parens = &mut self.cross_state.frame.arithmetic_command_parens;
                if state.is_specific_operator("(") {
                    *parens += 1;
                } else if state.is_specific_operator(")") {
                    *parens -= 1;
                }
            } else if state.is_specific_operator("<<") {
                self.cross_state.frame.here_state =
                    HereState::NextTokenIsHereTag { remove_tabs: false };
            } else if state.is_specific_operator("<<-") {
                self.cross_state.frame.here_state =
                    HereState::NextTokenIsHereTag { remove_tabs: true };
            } else if state.is_specific_operator("(") && c == '(' {
                // A `((...))` command starts with this `(`.
                self.cross_state.frame.arithmetic_command_parens = 1;
            }

            let reason = if state.current_token() == "\n" {
                TokenEndReason::UnescapedNewLine
            } else {
                TokenEndReason::OperatorEnd
            };

            state
                .delimit_current_token(reason, &mut self.cross_state)
                .map(Step::from)
        }
    }

    /// Starts an operator at `c`, first ending any token in progress.
    pub(super) fn operator_start(
        &mut self,
        state: &mut TokenParseState,
        c: char,
    ) -> Result<Step, TokenizerError> {
        if state.started_token() {
            state
                .delimit_current_token(TokenEndReason::OperatorStart, &mut self.cross_state)
                .map(Step::from)
        } else {
            state.token_is_operator = true;
            self.consume_char()?;
            state.append_char(c);
            self.cross_state.frame.note_unquoted_char(c);
            Ok(Step::Continue)
        }
    }

    pub(super) const fn can_start_operator(c: char) -> bool {
        matches!(c, '&' | '(' | ')' | ';' | '\n' | '|' | '<' | '>')
    }

    fn is_operator(&self, s: &str) -> bool {
        // Handle non-POSIX operators.
        if !self.options.sh_mode && matches!(s, "<<<" | "&>" | "&>>" | ";;&" | ";&" | "|&") {
            return true;
        }

        matches!(
            s,
            "&" | "&&"
                | "("
                | ")"
                | ";"
                | ";;"
                | "\n"
                | "|"
                | "||"
                | "<"
                | ">"
                | ">|"
                | "<<"
                | ">>"
                | "<&"
                | ">&"
                | "<<-"
                | "<>"
        )
    }
}
