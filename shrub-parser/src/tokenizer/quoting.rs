//! Whether a `$` or backquote appears inside double quotes.

use super::QuoteMode;

/// Whether a `$` or backquote appears inside double quotes, which the
/// tokenizer's quote state doesn't always track (e.g., within an extglob
/// pattern).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Quoting {
    /// Not inside double quotes, where `$'...'` is ANSI-C quoting.
    OutsideDoubleQuotes,
    /// Inside double quotes, where `$'` starts nothing.
    InDoubleQuotes,
}

impl Quoting {
    /// Returns whether `mode` puts a char inside double quotes.
    pub(super) const fn of(mode: &QuoteMode) -> Self {
        if matches!(mode, QuoteMode::Double(_)) {
            Self::InDoubleQuotes
        } else {
            Self::OutsideDoubleQuotes
        }
    }
}
