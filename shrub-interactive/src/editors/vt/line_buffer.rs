//! The line being edited, and the edits that can be made to it.

#![allow(
    clippy::string_slice,
    reason = "the cursor and the offsets derived from it are kept at char boundaries"
)]

use std::ops::Range;

/// A line of text being edited, with a cursor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct LineBuffer {
    text: String,
    /// The cursor's byte offset in `text`; always at a character boundary.
    cursor: usize,
}

impl LineBuffer {
    /// Returns a buffer holding `text`, with the cursor at its end.
    pub(super) fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let cursor = text.len();
        Self { text, cursor }
    }

    pub(super) fn text(&self) -> &str {
        &self.text
    }

    pub(super) const fn cursor(&self) -> usize {
        self.cursor
    }

    /// Replaces the buffer's text, putting the cursor at `cursor` (clamped to a
    /// character boundary within the text).
    pub(super) fn set(&mut self, text: String, cursor: usize) {
        self.text = text;
        self.move_to(cursor);
    }

    /// Moves the cursor to byte offset `cursor` (clamped to a character
    /// boundary within the text).
    pub(super) fn move_to(&mut self, cursor: usize) {
        let mut cursor = cursor.min(self.text.len());
        while !self.text.is_char_boundary(cursor) {
            cursor -= 1;
        }
        self.cursor = cursor;
    }

    pub(super) fn insert(&mut self, s: &str) {
        self.text.insert_str(self.cursor, s);
        self.cursor += s.len();
    }

    /// Replaces the text in `range` with `replacement`, leaving the cursor just
    /// after it.
    pub(super) fn replace(&mut self, range: Range<usize>, replacement: &str) {
        self.text.replace_range(range.clone(), replacement);
        self.cursor = range.start + replacement.len();
    }

    pub(super) fn backspace(&mut self) {
        let start = self.prev_char_boundary(self.cursor);
        self.text.replace_range(start..self.cursor, "");
        self.cursor = start;
    }

    pub(super) fn delete(&mut self) {
        let end = self.next_char_boundary(self.cursor);
        self.text.replace_range(self.cursor..end, "");
    }

    pub(super) fn left(&mut self) {
        self.cursor = self.prev_char_boundary(self.cursor);
    }

    pub(super) fn right(&mut self) {
        self.cursor = self.next_char_boundary(self.cursor);
    }

    pub(super) const fn home(&mut self) {
        self.cursor = 0;
    }

    pub(super) const fn end(&mut self) {
        self.cursor = self.text.len();
    }

    pub(super) fn word_left(&mut self) {
        self.cursor = self.word_start_before(is_word_char);
    }

    pub(super) fn word_right(&mut self) {
        self.cursor = self.word_end_after(is_word_char);
    }

    /// Deletes from the start of the line to the cursor, returning what was
    /// deleted.
    pub(super) fn kill_to_start(&mut self) -> String {
        self.kill(0..self.cursor)
    }

    /// Deletes from the cursor to the end of the line, returning what was
    /// deleted.
    pub(super) fn kill_to_end(&mut self) -> String {
        self.kill(self.cursor..self.text.len())
    }

    /// Deletes the whitespace-delimited word before the cursor (like readline's
    /// `unix-word-rubout`), returning what was deleted.
    pub(super) fn kill_big_word_before(&mut self) -> String {
        let start = self.word_start_before(|c| !c.is_whitespace());
        self.kill(start..self.cursor)
    }

    /// Deletes the word before the cursor, returning what was deleted.
    pub(super) fn kill_word_before(&mut self) -> String {
        let start = self.word_start_before(is_word_char);
        self.kill(start..self.cursor)
    }

    /// Deletes the word after the cursor, returning what was deleted.
    pub(super) fn kill_word_after(&mut self) -> String {
        let end = self.word_end_after(is_word_char);
        self.kill(self.cursor..end)
    }

    /// Swaps the characters before and at the cursor (or the two before it, at
    /// the end of the line), and moves the cursor past them. Does nothing
    /// unless there are two characters to swap.
    pub(super) fn transpose(&mut self) {
        let b = if self.cursor == self.text.len() {
            self.prev_char_boundary(self.cursor)
        } else {
            self.cursor
        };
        let a = self.prev_char_boundary(b);
        let c = self.next_char_boundary(b);
        if a < b && b < c {
            let swapped = std::format!("{}{}", &self.text[b..c], &self.text[a..b]);
            self.text.replace_range(a..c, &swapped);
            self.cursor = c;
        }
    }

    fn kill(&mut self, range: Range<usize>) -> String {
        let killed = self.text[range.clone()].to_owned();
        self.text.replace_range(range.clone(), "");
        self.cursor = range.start;
        killed
    }

    /// Returns the start of the char before byte offset `pos`, or 0 at the
    /// start.
    fn prev_char_boundary(&self, pos: usize) -> usize {
        self.text[..pos]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    /// Returns the end of the char at byte offset `pos`, or `pos` at the end.
    fn next_char_boundary(&self, pos: usize) -> usize {
        self.text[pos..]
            .chars()
            .next()
            .map_or(pos, |c| pos + c.len_utf8())
    }

    /// Finds the start of the word before the cursor: skips back over non-word
    /// chars, then over word chars.
    fn word_start_before(&self, in_word: impl Fn(char) -> bool) -> usize {
        self.text[..self.cursor]
            .trim_end_matches(|c| !in_word(c))
            .trim_end_matches(&in_word)
            .len()
    }

    /// Finds the end of the word after the cursor: skips over non-word chars,
    /// then over word chars.
    fn word_end_after(&self, in_word: impl Fn(char) -> bool) -> usize {
        let rest = self.text[self.cursor..]
            .trim_start_matches(|c| !in_word(c))
            .trim_start_matches(&in_word);
        self.text.len() - rest.len()
    }
}

/// Whether `c` is part of a word, for word-wise movement and deletion.
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

#[cfg(test)]
mod tests;
