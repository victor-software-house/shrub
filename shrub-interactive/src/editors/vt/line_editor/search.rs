//! Incremental history search (Ctrl-R) while editing a line.

use shrub_core::interfaces::InputFunction;

use super::{Action, History, LineEditor};
use crate::editors::vt::line_buffer::LineBuffer;

/// The state of an incremental history search (Ctrl-R).
pub(super) struct Search {
    query: String,
    /// The history entry last found, if there is one.
    found: Option<usize>,
    /// Whether the query, as it is, matches nothing more; what was last found
    /// is still shown.
    failed: bool,
    /// What to go back to if the search is cancelled.
    original: LineBuffer,
    original_index: Option<usize>,
}

/// What became of a search, given an action.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SearchStep {
    /// The search took the action.
    Taken,
    /// The search ended, keeping what it found; the action is to take effect as
    /// usual.
    Ended,
}

impl LineEditor<'_> {
    pub(in crate::editors::vt) const fn searching(&self) -> bool {
        self.search.is_some()
    }

    /// While searching, the prompt shows the search instead.
    pub(super) fn search_prompt(&self) -> Option<String> {
        self.search.as_ref().map(|search| {
            let failed = if search.failed { "failed " } else { "" };
            std::format!("({failed}reverse-i-search)`{}': ", search.query)
        })
    }

    pub(super) fn start_search(&mut self) {
        self.search = Some(Search {
            query: String::new(),
            found: None,
            failed: false,
            original: self.buffer.clone(),
            original_index: self.history_index,
        });
    }

    /// Takes an action while searching, as readline's incremental search does:
    /// typing extends the query, Backspace shortens it, Ctrl-R finds an older
    /// match, Ctrl-G cancels the search, and Escape ends it. Anything else ends
    /// the search, and is then to take effect as usual.
    pub(in crate::editors::vt) fn search_step(
        &mut self,
        action: &Action,
        history: &(impl History + ?Sized),
    ) -> SearchStep {
        let Some(mut search) = self.search.take() else {
            return SearchStep::Ended;
        };

        match action {
            Action::Insert(c) => {
                search.query.push(*c);
                // The current match may still match.
                let start = search.found.map_or(search.original_index, |i| Some(i + 1));
                self.search_from(&mut search, start, history);
            }
            Action::Function(InputFunction::BackwardDeleteChar) => {
                search.query.pop();
                let start = search.original_index;
                self.search_from(&mut search, start, history);
            }
            Action::Function(InputFunction::ReverseSearchHistory) => {
                let start = search.found.or(search.original_index);
                self.search_from(&mut search, start, history);
            }
            Action::Function(InputFunction::Abort) => {
                self.show_history_entry(search.original_index, history);
                self.buffer = search.original;
                return SearchStep::Taken;
            }
            Action::Unbound { escape: true } => return SearchStep::Taken,
            Action::Function(_) | Action::Command(_) | Action::Unbound { escape: false } => {
                return SearchStep::Ended;
            }
        }

        self.search = Some(search);
        SearchStep::Taken
    }

    /// Searches for the query in history, back from (and not including) the
    /// given entry, or from the newest for `None`, and shows the most
    /// recent match, with the cursor at the start of what matched. If
    /// nothing matches, what was shown stays, as it does for an empty
    /// query, which matches nothing.
    fn search_from(
        &mut self,
        search: &mut Search,
        start: Option<usize>,
        history: &(impl History + ?Sized),
    ) {
        if search.query.is_empty() {
            search.found = None;
            search.failed = false;
            return;
        }

        let end = history.len();
        let end = start.map_or(end, |start| start.min(end));
        let found = (0..end).rev().find_map(|index| {
            let offset = history.get(index)?.find(&search.query)?;
            Some((index, offset))
        });

        search.failed = found.is_none();
        if let Some((index, offset)) = found {
            search.found = Some(index);
            self.show_history_entry(Some(index), history);
            self.buffer.move_to(offset);
        }
    }
}
