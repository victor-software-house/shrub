//! Whether a `$` or backquote appears inside double quotes.

use super::state::QuoteMode;

/// Where a `$` or backquote appears relative to double quotes, which the
/// tokenizer's quote state doesn't always track (e.g., within an extglob
/// pattern).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DoubleQuote {
    /// Not inside double quotes, where `$'...'` is ANSI-C quoting.
    Outside,
    /// Inside double quotes, where `$'` starts nothing.
    Inside,
}

impl DoubleQuote {
    /// Returns whether `mode` puts a char inside double quotes.
    pub(super) const fn of(mode: &QuoteMode) -> Self {
        if matches!(mode, QuoteMode::Double(_)) { Self::Inside } else { Self::Outside }
    }
}
