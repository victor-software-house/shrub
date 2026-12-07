//! The quoting a `$` or backquote appears in.

use super::QuoteMode;

/// The quoting a `$` or backquote appears in, which the tokenizer's quote
/// state doesn't always track (e.g., within an extglob pattern).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Quoting {
    /// Outside any quotes, where `$'...'` is ANSI-C quoting.
    Unquoted,
    /// Inside double quotes, where `$'` starts nothing.
    DoubleQuoted,
}

impl Quoting {
    /// Returns the quoting that `mode` puts a char in.
    pub(super) const fn of(mode: &QuoteMode) -> Self {
        if matches!(mode, QuoteMode::Double(_)) {
            Self::DoubleQuoted
        } else {
            Self::Unquoted
        }
    }
}
