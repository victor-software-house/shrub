//! How the line that may close a here-document ends.

/// How the line that may hold a here-document's end tag ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LineEnd {
    /// The line ends with a newline, which the end tag then includes.
    Newline,
    /// The input ends before the line's newline.
    EndOfInput,
}
