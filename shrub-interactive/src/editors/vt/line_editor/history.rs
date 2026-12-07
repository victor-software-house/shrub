//! The history a line editor browses, and moving through it.

use std::io;
use std::io::Write;

use shrub_core::history;

use super::LineEditor;
use crate::editors::vt::line_buffer::LineBuffer;

/// The history a [`LineEditor`] browses and searches: entries numbered from 0,
/// the oldest. It's consulted only as history is browsed or searched, an entry
/// at a time, rather than copied for each line.
pub(crate) trait History {
    /// Returns how many entries there are.
    fn len(&self) -> usize;

    /// Returns the given entry, if there is one.
    fn get(&self, index: usize) -> Option<&str>;
}

/// History that may be missing (as a shell that keeps none has), and is then
/// empty.
impl<T: History + ?Sized> History for Option<&T> {
    fn len(&self) -> usize {
        self.map_or(0, History::len)
    }

    fn get(&self, index: usize) -> Option<&str> {
        self.and_then(|history| history.get(index))
    }
}

#[cfg(test)]
impl History for [String] {
    fn len(&self) -> usize {
        <[String]>::len(self)
    }

    fn get(&self, index: usize) -> Option<&str> {
        <[String]>::get(self, index).map(String::as_str)
    }
}

impl History for history::History {
    fn len(&self) -> usize {
        self.count()
    }

    fn get(&self, index: usize) -> Option<&str> {
        Self::get(self, index).map(|item| item.command_line.as_str())
    }
}

impl LineEditor<'_> {
    pub(super) fn history_previous(
        &mut self,
        history: &(impl History + ?Sized),
        out: &mut impl Write,
    ) -> io::Result<()> {
        let previous = self
            .history_index
            .unwrap_or_else(|| history.len())
            .checked_sub(1);
        if previous.is_some() {
            self.show_history_entry(previous, history);
            Ok(())
        } else {
            self.bell(out)
        }
    }

    pub(super) fn history_next(
        &mut self,
        history: &(impl History + ?Sized),
        out: &mut impl Write,
    ) -> io::Result<()> {
        if let Some(index) = self.history_index {
            let next = Some(index + 1).filter(|&next| next < history.len());
            self.show_history_entry(next, history);
            Ok(())
        } else {
            self.bell(out)
        }
    }

    /// Shows the given history entry (or, for `None`, the line being entered),
    /// setting that line aside whenever it's left.
    pub(super) fn show_history_entry(
        &mut self,
        index: Option<usize>,
        history: &(impl History + ?Sized),
    ) {
        if index == self.history_index {
            return;
        }
        if self.history_index.is_none() {
            self.draft = Some(self.buffer.clone());
        }

        self.history_index = index;
        self.buffer = match index.and_then(|index| history.get(index)) {
            Some(entry) => LineBuffer::new(entry),
            None => self.draft.take().unwrap_or_default(),
        };
    }
}
