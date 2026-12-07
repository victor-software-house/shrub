//! Facilities for tracking and persisting the shell's command history.

use std::collections::BTreeSet;
use std::fmt::{self, Debug, Formatter};
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, ErrorKind, IntoInnerError, Read, Write};
use std::path::Path;

use jiff::Timestamp;

use crate::error;

mod query;

pub use query::{CommandLineFilter, Direction, Query, Search};

/// What [`History::flush`] writes, and where in the file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FlushOptions {
    /// Add to the end of the file. When false, the file's contents are
    /// replaced.
    pub append: bool,
    /// Write only the events not saved yet, and mark them saved.
    pub unsaved_events_only: bool,
    /// Write each event's timestamp on a line before the event.
    pub write_timestamps: bool,
}

/// Represents a unique identifier for a history event.
type EventId = i64;

/// Interface for querying and manipulating the shell's recorded history of
/// commands.
// TODO(history): support maximum event count
#[derive(Clone, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct History {
    /// The events, oldest first. Their IDs only increase, so they're in ID
    /// order too, which finds an event by ID (by binary search) without a
    /// separate map from IDs to events.
    events: rpds::VectorSync<Event>,
    next_id: EventId,
}

impl Debug for History {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("History")
            .field("events", &self.events.len())
            .field("next_id", &self.next_id)
            .finish()
    }
}

impl History {
    /// Constructs a new `History` instance, with its contents initialized from
    /// the given readable stream. If errors are encountered reading lines
    /// from the stream, unreadable lines will be skipped but the call will
    /// still return successfully, with a warning logged. Like bash, an entry
    /// the stream gives no timestamp gets the time it's read.
    ///
    /// # Arguments
    ///
    /// * `reader` - The readable stream to import history from.
    ///
    /// # Errors
    ///
    /// Returns [`error::Failure::IoError`] if reading from `reader` fails
    /// with an error other than invalid data, which is skipped.
    pub fn import(reader: impl Read) -> Result<Self, error::Error> {
        let mut history = Self::default();
        let read_time = Timestamp::now();

        let buf_reader = BufReader::new(reader);

        let mut next_timestamp = None;
        for line_result in buf_reader.lines() {
            let line = match line_result {
                Ok(line) => line,
                // If we couldn't decode the line due to invalid data (perhaps
                // it wasn't valid UTF8?), skip it and make a best-effort
                // attempt to proceed on. We'll later warn the user.
                Err(err) if err.kind() == ErrorKind::InvalidData => {
                    tracing::warn!("unreadable history line; {err}");
                    continue;
                }
                // In the event of other kinds of errors, return an error
                // result. We don't want to get stuck in a failing I/O loop.
                Err(err) => {
                    return Err(err.into());
                }
            };

            // Look for timestamp comments; ignore other comment lines.
            if let Some(comment) = line.strip_prefix("#") {
                if let Ok(seconds_since_epoch) = comment.trim().parse() {
                    next_timestamp = EventTimestamp::from_second(seconds_since_epoch).ok();
                } else {
                    next_timestamp = None;
                }

                continue;
            }

            let event = Event {
                id: history.next_id,
                command_line: line,
                timestamp: Some(next_timestamp.take().unwrap_or(read_time)),
                dirty: false,
            };

            history.add(event);
        }

        Ok(history)
    }

    /// Tries to retrieve a history event by its unique identifier. Returns
    /// `None` if no event is found.
    ///
    /// # Arguments
    ///
    /// * `id` - The unique identifier of the history event to retrieve.
    #[must_use]
    pub fn get_by_id(&self, id: EventId) -> Option<&Event> {
        self.position_of(id)
            .and_then(|index| self.events.get(index))
    }

    /// Replaces the history event with the given ID with a new event. Returns
    /// an error if the event cannot be updated.
    ///
    /// # Arguments
    ///
    /// * `id` - The unique identifier of the history event to update.
    /// * `event` - The new history event to replace the old one.
    ///
    /// # Errors
    ///
    /// Returns [`error::Failure::HistoryEventNotFound`] if no event has the
    /// given ID.
    pub fn update_by_id(&mut self, id: EventId, event: Event) -> Result<(), error::Error> {
        let index = self
            .position_of(id)
            .ok_or(error::Failure::HistoryEventNotFound)?;
        // The event keeps its ID, so the events stay in ID order.
        self.events.set_mut(index, Event { id, ..event });
        Ok(())
    }

    /// Removes the nth event from the history (counting from 0, the oldest).
    /// Returns whether there was such an event to remove.
    pub fn remove_nth_event(&mut self, n: usize) -> bool {
        let len = self.events.len();
        if n >= len {
            return false;
        }

        // Take off the events from the nth on, and put back those after it: so
        // removing a recent event (as `fc -s` does its own) touches only
        // the few after it.
        let after: Vec<Event> = (n + 1..len)
            .filter_map(|i| self.events.get(i).cloned())
            .collect();
        for _ in n..len {
            self.events.drop_last_mut();
        }
        for event in after {
            self.events.push_back_mut(event);
        }

        true
    }

    /// Keeps only the events that `keep` returns true for, in order. Their IDs
    /// don't change.
    pub fn retain(&mut self, mut keep: impl FnMut(&Event) -> bool) {
        let Some(first_removed) = self.events.iter().position(|event| !keep(event)) else {
            return;
        };

        // As in `remove_nth_event`, rebuild only from the first event removed
        // on.
        let kept: Vec<Event> = self
            .events
            .iter()
            .skip(first_removed + 1)
            .filter(|event| keep(event))
            .cloned()
            .collect();
        for _ in first_removed..self.events.len() {
            self.events.drop_last_mut();
        }
        for event in kept {
            self.events.push_back_mut(event);
        }
    }

    /// Adds a new history event. Returns the unique identifier of the newly
    /// added event.
    ///
    /// # Arguments
    ///
    /// * `event` - The history event to add.
    pub fn add(&mut self, mut event: Event) -> EventId {
        let id = self.next_id;

        event.id = id;
        self.next_id += 1;

        self.events.push_back_mut(event);

        id
    }

    /// Deletes a history event by its unique identifier. An ID with no matching
    /// event is ignored.
    ///
    /// # Arguments
    ///
    /// * `id` - The unique identifier of the history event to delete.
    pub fn delete_event_by_id(&mut self, id: EventId) {
        if let Some(index) = self.position_of(id) {
            self.remove_nth_event(index);
        }
    }

    /// Clears all history events.
    pub fn clear(&mut self) {
        self.events = rpds::VectorSync::new_sync();
    }

    /// Flushes the history to backing storage (if relevant).
    ///
    /// # Arguments
    ///
    /// * `history_file_path` - The path to the history file.
    /// * `options` - What to write, and whether to add it to the end of the
    ///   file.
    ///
    /// # Errors
    ///
    /// Returns [`error::Failure::IoError`] if the history file cannot be
    /// opened or written. Items stay marked unsaved when writing fails.
    pub fn flush(
        &mut self,
        history_file_path: impl AsRef<Path>,
        options: FlushOptions,
    ) -> Result<(), error::Error> {
        let FlushOptions {
            append,
            unsaved_events_only,
            write_timestamps,
        } = options;

        // Open the file
        let mut file_options = File::options();

        if append {
            file_options.append(true);
        } else {
            file_options.write(true).truncate(true);
        }

        let mut file = BufWriter::new(file_options.create(true).open(history_file_path.as_ref())?);

        let mut written = Vec::new();
        for (index, event) in self.events.iter().enumerate() {
            if unsaved_events_only && !event.dirty {
                continue;
            }

            if write_timestamps && let Some(timestamp) = event.timestamp {
                writeln!(file, "#{}", timestamp.as_second())?;
            }

            writeln!(file, "{}", event.command_line)?;

            if unsaved_events_only {
                written.push(index);
            }
        }

        // Only once they're all written out, mark the events saved: if writing
        // fails, they stay unsaved, so a later flush retries them.
        file.into_inner().map_err(IntoInnerError::into_error)?;
        for index in written {
            if let Some(event) = self.events.get_mut(index) {
                event.dirty = false;
            }
        }

        Ok(())
    }

    /// Searches through history using the given query.
    ///
    /// # Arguments
    ///
    /// * `query` - The query to use.
    pub fn search(&self, query: Query) -> impl Iterator<Item = &Event> {
        Search::new(self, query)
    }

    /// Returns whether the history contains no events.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// Returns an iterator over the history events.
    pub fn iter(&self) -> impl Iterator<Item = &Event> {
        self.events.iter()
    }

    /// Retrieves the nth history event, if it exists. Returns `None` if no such
    /// event exists. Indexing is zero-based, with an index of 0 referencing
    /// the oldest event in the history.
    ///
    /// # Arguments
    ///
    /// * `index` - The index of the history event to retrieve.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&Event> {
        self.events.get(index)
    }

    /// Returns the newest event, if there is one.
    #[must_use]
    pub fn last(&self) -> Option<&Event> {
        self.events.last()
    }

    /// Returns the number of events in the history.
    #[must_use]
    pub fn count(&self) -> usize {
        self.events.len()
    }

    /// Returns how many events have IDs less than `id`: the position of the
    /// event with that ID, if there is one.
    fn position_before(&self, id: EventId) -> usize {
        // The events are in ID order, so binary search. (By hand:
        // `slice::partition_point` needs a slice, which rpds's vector,
        // a tree, isn't.)
        let (mut low, mut high) = (0, self.events.len());
        while low < high {
            let mid = low + (high - low) / 2;
            if self.events.get(mid).is_some_and(|event| event.id < id) {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        low
    }

    /// Returns the position of the event with the given ID, if there is one.
    fn position_of(&self, id: EventId) -> Option<usize> {
        let index = self.position_before(id);
        self.events
            .get(index)
            .is_some_and(|event| event.id == id)
            .then_some(index)
    }
}

/// A value of `HISTCONTROL`, which controls what an interactive shell saves to
/// history.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, strum_macros::EnumString)]
#[strum(serialize_all = "lowercase")]
pub(crate) enum HistoryControl {
    /// Don't save a command that starts with a space.
    IgnoreSpace,
    /// Don't save a command that's the same as the last one saved.
    IgnoreDups,
    /// Both `ignorespace` and `ignoredups`.
    IgnoreBoth,
    /// Before saving a command, remove any earlier ones the same as it.
    EraseDups,
}

impl HistoryControl {
    /// Parses `HISTCONTROL`'s colon-separated values into the set of them, with
    /// `ignoreboth` as the two it stands for. Like bash, values it doesn't
    /// know are ignored.
    pub(crate) fn parse_list(value: &str) -> BTreeSet<Self> {
        value
            .split(':')
            .filter_map(|value| value.parse().ok())
            .flat_map(|control| match control {
                Self::IgnoreBoth => [Self::IgnoreSpace, Self::IgnoreDups].as_slice(),
                Self::IgnoreSpace => &[Self::IgnoreSpace],
                Self::IgnoreDups => &[Self::IgnoreDups],
                Self::EraseDups => &[Self::EraseDups],
            })
            .copied()
            .collect()
    }
}

/// Represents a timestamp for a history event.
pub type EventTimestamp = Timestamp;

/// Represents an event in the history.
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Event {
    /// The unique identifier of the history event.
    pub id: EventId,
    /// The actual command line.
    pub command_line: String,
    /// The timestamp when the command was started.
    pub timestamp: Option<EventTimestamp>,
    /// Whether or not the event is dirty, i.e., has not yet been written to
    /// backing storage.
    pub dirty: bool,
}

impl Event {
    /// Constructs a new `Event` with the given command line.
    ///
    /// # Arguments
    ///
    /// * `command_line` - The command line of the event.
    pub fn new(command_line: impl Into<String>) -> Self {
        Self {
            id: 0, // NOTE: ID will be assigned when added to the history.
            command_line: command_line.into(),
            timestamp: Some(Timestamp::now()),
            dirty: true,
        }
    }
}

#[cfg(test)]
#[expect(clippy::panic_in_result_fn, reason = "assertions in a fallible test")]
mod tests;
