//! Brace expressions and the bounds of their sequences.

/// Represents a sub-word that is either a brace expression or some other word
/// text.
#[derive(Clone, Debug)]
#[cfg_attr(
    any(test, feature = "serde"),
    derive(PartialEq, Eq, serde::Serialize, serde::Deserialize)
)]
pub enum BraceExpressionOrText {
    /// A brace expression.
    Expr(BraceExpression),
    /// Other word text.
    Text(String),
}

/// Represents a brace expression to be expanded.
pub type BraceExpression = Vec<BraceExpressionMember>;

/// Member of a brace expression.
#[derive(Clone, Debug)]
#[cfg_attr(
    any(test, feature = "serde"),
    derive(PartialEq, Eq, serde::Serialize, serde::Deserialize)
)]
pub enum BraceExpressionMember {
    /// An inclusive numerical sequence.
    NumberSequence {
        /// Start of the sequence.
        start: i64,
        /// Inclusive end of the sequence.
        end: i64,
        /// Increment value.
        increment: i64,
        /// Width to zero pad each member out to, set when either bound was
        /// written with a leading zero.
        zero_padded_width: Option<usize>,
    },
    /// An inclusive character sequence.
    CharSequence {
        /// Start of the sequence.
        start: char,
        /// Inclusive end of the sequence.
        end: char,
        /// Increment value.
        increment: i64,
    },
    /// Child text or expressions.
    Child(Vec<BraceExpressionOrText>),
}

/// Parses one bound of a numeric brace sequence, e.g. `-007`.
///
/// Returns `None` when the bound does not fit in an `i64`, which lets the
/// sequence rule decline rather than panic on something like
/// `{99999999999999999999..1}`.
///
/// The sign goes to the parser along with the digits, so `i64::MIN` is accepted
/// even though its digits alone are one past `i64::MAX`.
///
/// # Arguments
///
/// * `text` - The bound as it was written, sign included.
pub(super) fn parse_sequence_bound(text: &str) -> Option<i64> {
    text.parse().ok()
}

/// Returns the width the members of a numeric brace sequence should be zero
/// padded out to, or `None` if they should be written as plain numbers.
///
/// A leading zero in either bound asks for padding, and the width is then the
/// longer of the two bounds as they were written, sign included. A lone `0` is
/// not a leading zero, and neither is a zero that follows a `+`.
///
/// # Arguments
///
/// * `start` - The start bound as it was written.
/// * `end` - The end bound as it was written.
pub(super) fn zero_padded_width(start: &str, end: &str) -> Option<usize> {
    fn has_leading_zero(bound: &str) -> bool {
        let digits = bound.strip_prefix('-').unwrap_or(bound);
        digits.len() > 1 && digits.starts_with('0')
    }

    (has_leading_zero(start) || has_leading_zero(end)).then(|| start.len().max(end.len()))
}

#[cfg(test)]
#[expect(clippy::panic_in_result_fn, reason = "assertions in fallible tests")]
mod tests;
