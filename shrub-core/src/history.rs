//! Facilities for tracking and persisting the shell's command history.

use std::collections::BTreeSet;
use std::fmt::{self, Debug, Formatter};
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, ErrorKind, IntoInnerError, Read, Write};
use std::ops::Range;
use std::path::Path;

use jiff::Timestamp;

use crate::error;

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

/// Encapsulates query parameters for searching through history.
#[derive(Debug, Default)]
pub struct Query {
    /// Whether to search forward or backward
    pub direction: Direction,
    /// Optionally, clamp results to events with a timestamp strictly after
    /// this.
    pub not_at_or_before_time: Option<EventTimestamp>,
    /// Optionally, clamp results to events with a timestamp strictly before
    /// this.
    pub not_at_or_after_time: Option<EventTimestamp>,
    /// Optionally, clamp results to events with an ID equal strictly after
    /// this.
    pub not_at_or_before_id: Option<EventId>,
    /// Optionally, clamp results to events with an ID equal strictly before
    /// this.
    pub not_at_or_after_id: Option<EventId>,
    /// Optionally, maximum number of events to retrieve
    pub max_events: Option<i64>,
    /// Optionally, a string-based filter on command line.
    pub command_line_filter: Option<CommandLineFilter>,
}

impl Query {
    /// Checks if the query includes the given event.
    ///
    /// # Arguments
    ///
    /// * `event` - The event to check.
    #[must_use]
    pub fn includes(&self, event: &Event) -> bool {
        // Filter based on not_at_or_before_time.
        if let Some(not_at_or_before_time) = &self.not_at_or_before_time
            && event
                .timestamp
                .is_some_and(|ts| ts <= *not_at_or_before_time)
        {
            return false;
        }

        // Filter based on not_at_or_after_time
        if let Some(not_at_or_after_time) = &self.not_at_or_after_time
            && event
                .timestamp
                .is_some_and(|ts| ts >= *not_at_or_after_time)
        {
            return false;
        }

        // Filter based on not_at_or_before_id
        if self
            .not_at_or_before_id
            .is_some_and(|query_id| event.id <= query_id)
        {
            return false;
        }

        // Filter based on not_at_or_after_id
        if self
            .not_at_or_after_id
            .is_some_and(|query_id| event.id >= query_id)
        {
            return false;
        }

        // Filter based on command_line_filter
        if let Some(command_line_filter) = &self.command_line_filter {
            match command_line_filter {
                CommandLineFilter::Prefix(prefix) => {
                    if !event.command_line.starts_with(prefix) {
                        return false;
                    }
                }
                CommandLineFilter::Suffix(suffix) => {
                    if !event.command_line.ends_with(suffix) {
                        return false;
                    }
                }
                CommandLineFilter::Contains(contains) => {
                    if !event.command_line.contains(contains) {
                        return false;
                    }
                }
                CommandLineFilter::Exact(exact) => {
                    if event.command_line != *exact {
                        return false;
                    }
                }
            }
        }

        true
    }
}

/// Represents the direction of a search operation.
#[derive(Debug, Default)]
pub enum Direction {
    /// Search forward from the oldest part of history.
    #[default]
    Forward,
    /// Search backward from the youngest part of history.
    Backward,
}

/// Filter criteria for command lines.
#[derive(Debug)]
pub enum CommandLineFilter {
    /// The command line must start with this string.
    Prefix(String),
    /// The command line must end with this string.
    Suffix(String),
    /// The command line must contain this string.
    Contains(String),
    /// The command line must match this string exactly.
    Exact(String),
}

/// Represents a search operation.
#[derive(Debug)]
pub struct Search<'a> {
    /// The history to search through.
    history: &'a History,
    /// The positions of the events left to search: those within the query's ID
    /// bounds.
    positions: Range<usize>,
    /// The query to apply.
    query: Query,
    /// Count of events returned so far.
    count: usize,
}

impl<'a> Search<'a> {
    /// Constructs a new search against the provided history, querying *all*
    /// events.
    ///
    /// # Arguments
    ///
    /// * `history` - The history to search through.
    #[must_use]
    pub fn all(history: &'a History) -> Self {
        Self::new(history, Query::default())
    }

    /// Constructs a new search against the provided history, using the given
    /// query.
    ///
    /// # Arguments
    ///
    /// * `history` - The history to search through.
    /// * `query` - The query to use.
    #[must_use]
    pub fn new(history: &'a History, query: Query) -> Self {
        // The events within the query's ID bounds are a run of them, since
        // they're in ID order: search just those positions.
        let start = query.not_at_or_before_id.map_or(0, |id| {
            id.checked_add(1)
                .map_or(history.events.len(), |id| history.position_before(id))
        });
        let end = query
            .not_at_or_after_id
            .map_or(history.events.len(), |id| history.position_before(id));

        Self {
            history,
            positions: start..end.max(start),
            query,
            count: 0,
        }
    }
}

impl<'a> Iterator for Search<'a> {
    type Item = &'a Event;

    fn next(&mut self) -> Option<Self::Item> {
        // Once we hit the limit, we stop searching.
        if self.query.max_events.is_some_and(|max_events| {
            usize::try_from(max_events).is_ok_and(|max_events| self.count >= max_events)
        }) {
            return None;
        }

        loop {
            let index = match self.query.direction {
                Direction::Forward => self.positions.next(),
                Direction::Backward => self.positions.next_back(),
            }?;
            let event = self.history.events.get(index)?;
            if self.query.includes(event) {
                self.count += 1;
                return Some(event);
            }
        }
    }
}

#[cfg(test)]
#[expect(clippy::panic_in_result_fn, reason = "assertions in a fallible test")]
// ast-grep-ignore: inline-test-module -- TODO(#111)
mod tests {
    use std::fs;

    use ctl_fixture::suite;
    use indoc::indoc;

    use super::*;

    fn history(lines: &[&str]) -> History {
        let mut history = History::default();
        for line in lines {
            history.add(Event::new(*line));
        }
        history
    }

    fn command_lines<'a>(events: impl Iterator<Item = &'a Event>) -> Vec<&'a str> {
        events.map(|event| event.command_line.as_str()).collect()
    }

    /// Removing an event shifts the positions of those after it (as `history
    /// -d` shows), but no event's ID changes: an ID names its event for
    /// good.
    #[test]
    fn ids_are_stable_across_removal() {
        let mut history = history(&["a", "b", "c", "d"]);

        assert!(history.remove_nth_event(1));
        assert_eq!(
            history.get(1).map(|event| event.command_line.as_str()),
            Some("c")
        );
        assert_eq!(
            history
                .get_by_id(2)
                .map(|event| event.command_line.as_str()),
            Some("c")
        );

        history.delete_event_by_id(0);
        assert_eq!(command_lines(history.iter()), ["c", "d"]);
        assert!(history.get_by_id(0).is_none());
        assert!(history.get_by_id(1).is_none());
        assert_eq!(history.get_by_id(3).map(|event| event.id), Some(3));

        // New events still get new IDs.
        assert_eq!(history.add(Event::new("e")), 4);
        assert_eq!(
            history
                .get_by_id(4)
                .map(|event| event.command_line.as_str()),
            Some("e")
        );

        // Even after clearing history: an old ID never comes to name a new
        // event.
        history.clear();
        assert_eq!(history.add(Event::new("f")), 5);
        assert!(history.get_by_id(0).is_none());
    }

    /// Updating an event keeps its ID, whatever ID the new event carries.
    #[test]
    fn update_by_id_keeps_the_id() -> Result<(), error::Error> {
        let mut history = history(&["a", "b"]);

        history.update_by_id(
            1,
            Event {
                id: 99,
                ..Event::new("x")
            },
        )?;
        let updated = history
            .get_by_id(1)
            .map(|event| (event.id, event.command_line.as_str()));
        assert_eq!(updated, Some((1, "x")));
        assert!(history.get_by_id(99).is_none());

        assert!(history.update_by_id(7, Event::new("y")).is_err());

        Ok(())
    }

    #[test]
    fn search_by_direction_bounds_and_prefix() {
        let history = history(&["echo hi there", "ls", "echo hello world", "cd /tmp"]);
        let search = |query| command_lines(history.search(query));
        let prefix = |text: &str| Some(CommandLineFilter::Prefix(text.to_owned()));

        // The newest match, as a hint asks for...
        let newest = Query {
            direction: Direction::Backward,
            max_events: Some(1),
            command_line_filter: prefix("echo h"),
            ..Query::default()
        };
        assert_eq!(search(newest), ["echo hello world"]);

        // ...and older than a given ID, as history navigation asks for.
        let older = Query {
            direction: Direction::Backward,
            not_at_or_after_id: Some(2),
            command_line_filter: prefix("echo h"),
            ..Query::default()
        };
        assert_eq!(search(older), ["echo hi there"]);

        let newer = Query {
            not_at_or_before_id: Some(0),
            not_at_or_after_id: Some(3),
            ..Query::default()
        };
        assert_eq!(search(newer), ["ls", "echo hello world"]);

        // Newer than a given ID, with no upper bound, as moving down through
        // history asks.
        let down = Query {
            not_at_or_before_id: Some(1),
            ..Query::default()
        };
        assert_eq!(search(down), ["echo hello world", "cd /tmp"]);

        // By substring (as Ctrl-R searches) or exact match, or with no room for
        // any.
        let substring = Query {
            direction: Direction::Backward,
            command_line_filter: Some(CommandLineFilter::Contains("hel".to_owned())),
            ..Query::default()
        };
        assert_eq!(search(substring), ["echo hello world"]);
        let exact = Query {
            command_line_filter: Some(CommandLineFilter::Exact("ls".to_owned())),
            ..Query::default()
        };
        assert_eq!(search(exact), ["ls"]);
        let no_room = Query {
            max_events: Some(0),
            ..Query::default()
        };
        assert_eq!(search(no_room), Vec::<&str>::new());

        let none = Query {
            direction: Direction::Backward,
            command_line_filter: prefix("echo hix"),
            ..Query::default()
        };
        assert_eq!(search(none), Vec::<&str>::new());
    }

    /// A search finds just what checking each event would, in order, whatever
    /// its direction, ID bounds, limit, and filter -- including bounds at
    /// deleted IDs and at the extremes. And an event is found by its ID just
    /// as a scan would find it.
    #[test]
    fn search_and_get_by_id_match_a_scan() {
        for len in 0..6_i64 {
            for deleted in 0..(1 << len) {
                let mut history = History::default();
                for id in 0..len {
                    history.add(Event::new(if id % 2 == 0 { "even" } else { "odd" }));
                }
                for id in (0..len).filter(|id| deleted & (1 << id) != 0) {
                    history.delete_event_by_id(id);
                }
                let scan = || (0..history.count()).filter_map(|index| history.get(index));

                let bounds = [None, Some(EventId::MIN), Some(-1), Some(0), Some(2)]
                    .into_iter()
                    .chain([Some(len - 1), Some(len), Some(EventId::MAX)]);
                for lower in bounds.clone() {
                    for upper in bounds.clone() {
                        for backward in [false, true] {
                            for max_events in [None, Some(0), Some(1), Some(2), Some(-1)] {
                                for filter in [None, Some("odd")] {
                                    let query = || Query {
                                        direction: if backward {
                                            Direction::Backward
                                        } else {
                                            Direction::Forward
                                        },
                                        not_at_or_before_id: lower,
                                        not_at_or_after_id: upper,
                                        max_events,
                                        command_line_filter: filter
                                            .map(|f| CommandLineFilter::Prefix(f.to_owned())),
                                        ..Query::default()
                                    };

                                    let found: Vec<EventId> =
                                        history.search(query()).map(|event| event.id).collect();
                                    let mut expected: Vec<EventId> = scan()
                                        .filter(|event| query().includes(event))
                                        .map(|event| event.id)
                                        .collect();
                                    if backward {
                                        expected.reverse();
                                    }
                                    // A negative limit is no limit.
                                    if let Some(max) =
                                        max_events.and_then(|m| usize::try_from(m).ok())
                                    {
                                        expected.truncate(max);
                                    }
                                    assert_eq!(
                                        found, expected,
                                        "len {len}, deleted {deleted:b}, bounds {lower:?}..{upper:?}, backward {backward}, max {max_events:?}, filter {filter:?}"
                                    );
                                }
                            }
                        }
                    }
                }

                for id in -1..=len {
                    let by_scan = scan().find(|event| event.id == id).map(|event| event.id);
                    assert_eq!(history.get_by_id(id).map(|event| event.id), by_scan);
                }
            }
        }
    }

    /// Appending unsaved events writes just those, once; writing everything
    /// writes it all.
    #[test]
    fn flush_writes_unsaved_events_once() -> Result<(), error::Error> {
        let suite = suite!();
        let root = suite.scenario("flush");
        let path = root.join("history");
        let read = || fs::read_to_string(&path);

        // Imported events are already saved; added ones aren't.
        let mut history = History::import(&b"old\n"[..])?;
        history.add(Event::new("new1"));
        history.add(Event::new("new2"));

        history.flush(
            &path,
            FlushOptions {
                append: true,
                unsaved_events_only: true,
                write_timestamps: false,
            },
        )?;
        assert_eq!(
            read()?,
            indoc! {"
                new1
                new2
            "}
        );
        history.flush(
            &path,
            FlushOptions {
                append: true,
                unsaved_events_only: true,
                write_timestamps: false,
            },
        )?;
        assert_eq!(
            read()?,
            indoc! {"
                new1
                new2
            "}
        );

        history.flush(&path, FlushOptions::default())?;
        assert_eq!(
            read()?,
            indoc! {"
                old
                new1
                new2
            "}
        );

        Ok(())
    }

    /// Each of a query's filters, on its own. ID and time bounds are exclusive,
    /// and an event with no timestamp isn't excluded by time bounds.
    #[test]
    fn query_includes_by_each_filter() {
        let at = |seconds| EventTimestamp::from_second(seconds).ok();
        let event = |id, command_line: &str, timestamp| Event {
            id,
            command_line: command_line.to_owned(),
            timestamp,
            dirty: false,
        };

        assert!(Query::default().includes(&event(5, "echo hi", None)));

        let after_id = Query {
            not_at_or_before_id: Some(2),
            ..Query::default()
        };
        assert!(!after_id.includes(&event(2, "x", None)));
        assert!(after_id.includes(&event(3, "x", None)));
        let before_id = Query {
            not_at_or_after_id: Some(2),
            ..Query::default()
        };
        assert!(!before_id.includes(&event(2, "x", None)));
        assert!(before_id.includes(&event(1, "x", None)));

        let after_time = Query {
            not_at_or_before_time: at(100),
            ..Query::default()
        };
        assert!(!after_time.includes(&event(0, "x", at(100))));
        assert!(after_time.includes(&event(0, "x", at(101))));
        assert!(after_time.includes(&event(0, "x", None)));
        let before_time = Query {
            not_at_or_after_time: at(100),
            ..Query::default()
        };
        assert!(!before_time.includes(&event(0, "x", at(100))));
        assert!(before_time.includes(&event(0, "x", at(99))));
        assert!(before_time.includes(&event(0, "x", None)));

        for (filter, matching, other) in [
            (CommandLineFilter::Prefix("ec".to_owned()), "echo", "sec"),
            (CommandLineFilter::Suffix("ho".to_owned()), "echo", "hot"),
            (CommandLineFilter::Contains("ch".to_owned()), "echo", "cd"),
            (CommandLineFilter::Exact("echo".to_owned()), "echo", "echo "),
        ] {
            let query = Query {
                command_line_filter: Some(filter),
                ..Query::default()
            };
            assert!(query.includes(&event(0, matching, None)), "{matching:?}");
            assert!(!query.includes(&event(0, other, None)), "{other:?}");
        }
    }

    /// An empty history, positions past the end, and IDs no event has.
    #[test]
    fn empty_history_and_missing_events() -> Result<(), error::Error> {
        let mut empty = History::default();
        assert!(empty.is_empty());
        assert_eq!(empty.count(), 0);
        assert!(empty.get(0).is_none());
        assert!(empty.get_by_id(0).is_none());
        assert!(!empty.remove_nth_event(0));
        empty.delete_event_by_id(0);
        assert!(empty.update_by_id(0, Event::new("x")).is_err());
        assert_eq!(empty.iter().count(), 0);
        assert_eq!(empty.search(Query::default()).count(), 0);

        let mut history = history(&["a", "b", "c"]);
        assert!(!history.is_empty());
        assert_eq!(history.count(), 3);
        assert!(history.get(3).is_none());
        assert!(!history.remove_nth_event(3));
        history.delete_event_by_id(7);
        assert_eq!(command_lines(history.iter()), ["a", "b", "c"]);

        // Updating an event changes just it, where it is.
        history.update_by_id(1, Event::new("B"))?;
        assert_eq!(command_lines(history.iter()), ["a", "B", "c"]);
        assert_eq!(command_lines(Search::all(&history)), ["a", "B", "c"]);

        Ok(())
    }

    /// A new event is unsaved and stamped now; adding it gives it the next ID.
    #[test]
    fn new_events_are_unsaved_and_stamped() {
        let before = Timestamp::now();
        let event = Event::new("ls");
        assert!(event.dirty);
        assert!(event.timestamp.is_some_and(|ts| ts >= before));

        let mut history = history(&["a"]);
        assert_eq!(history.add(event), 1);
        assert_eq!(history.get(1).map(|event| event.id), Some(1));
    }

    /// Importing reads command lines and the timestamp comments before them
    /// (the last of several; a comment that isn't one clears it), skips
    /// unreadable lines, and leaves the events saved and numbered from 0.
    #[test]
    fn import_reads_history_files() -> Result<(), error::Error> {
        let before = Timestamp::now();
        let file = indoc! {b"
            #1700000000
            a
            #1700000005
            #not a time
            b
            #1700000001
            #1700000002
            c
            \xff\xfe
            d
        "};
        let mut history = History::import(&file[..])?;

        assert_eq!(command_lines(history.iter()), ["a", "b", "c", "d"]);
        let timestamps: Vec<_> = history.iter().map(|event| event.timestamp).collect();
        assert_eq!(
            timestamps[0],
            EventTimestamp::from_second(1_700_000_000).ok()
        );
        assert!(timestamps[1].is_some_and(|ts| ts >= before));
        assert_eq!(
            timestamps[2],
            EventTimestamp::from_second(1_700_000_002).ok()
        );
        assert!(timestamps[3].is_some_and(|ts| ts >= before));
        assert!(history.iter().all(|event| !event.dirty));
        assert_eq!(
            history.iter().map(|event| event.id).collect::<Vec<_>>(),
            [0, 1, 2, 3]
        );
        assert_eq!(history.add(Event::new("e")), 4);

        assert!(History::import(&b""[..])?.is_empty());

        Ok(())
    }

    /// Flushing appends to what's already in the file, with the timestamps of
    /// events that have them if asked; importing that reads them back.
    #[test]
    fn flush_and_import_round_trip_with_timestamps() -> Result<(), error::Error> {
        let suite = suite!();
        let root = suite.scenario("flush");
        let path = root.file("history", "existing\n");

        let mut history = History::default();
        history.add(Event {
            timestamp: EventTimestamp::from_second(1_700_000_000).ok(),
            ..Event::new("a")
        });
        history.add(Event {
            timestamp: None,
            ..Event::new("b")
        });
        history.flush(
            &path,
            FlushOptions {
                append: true,
                unsaved_events_only: true,
                write_timestamps: true,
            },
        )?;
        assert_eq!(
            fs::read_to_string(&path)?,
            indoc! {"
                existing
                #1700000000
                a
                b
            "}
        );

        let reread = History::import(File::open(&path)?)?;
        assert_eq!(command_lines(reread.iter()), ["existing", "a", "b"]);
        assert_eq!(
            reread.get(1).and_then(|event| event.timestamp),
            EventTimestamp::from_second(1_700_000_000).ok()
        );

        Ok(())
    }

    #[test]
    fn last_and_retain() {
        assert!(History::default().last().is_none());

        let mut history = history(&["a", "x", "b", "x", "c", "x"]);
        assert_eq!(
            history.last().map(|event| event.command_line.as_str()),
            Some("x")
        );

        // Keeping everything changes nothing.
        history.retain(|_| true);
        assert_eq!(
            command_lines(history.iter()),
            ["a", "x", "b", "x", "c", "x"]
        );

        // Removing some keeps the rest in order, with their IDs.
        history.retain(|event| event.command_line != "x");
        assert_eq!(command_lines(history.iter()), ["a", "b", "c"]);
        assert_eq!(
            history.iter().map(|event| event.id).collect::<Vec<_>>(),
            [0, 2, 4]
        );
        assert_eq!(
            history
                .get_by_id(4)
                .map(|event| event.command_line.as_str()),
            Some("c")
        );

        history.retain(|event| event.command_line != "a");
        assert_eq!(command_lines(history.iter()), ["b", "c"]);
        history.retain(|_| false);
        assert!(history.is_empty());
    }

    /// `HISTCONTROL` parses as bash reads it: `ignoreboth` is two values, and
    /// unknown values, empty ones, and other cases are ignored.
    #[test]
    fn history_control_parses_like_bash() {
        use HistoryControl::{EraseDups, IgnoreDups, IgnoreSpace};
        let parse = |value| {
            HistoryControl::parse_list(value)
                .into_iter()
                .collect::<Vec<_>>()
        };

        assert_eq!(parse("ignoredups"), [IgnoreDups]);
        assert_eq!(parse("ignorespace"), [IgnoreSpace]);
        assert_eq!(parse("erasedups"), [EraseDups]);
        assert_eq!(parse("ignoreboth"), [IgnoreSpace, IgnoreDups]);
        assert_eq!(parse("erasedups:ignorespace"), [IgnoreSpace, EraseDups]);
        assert_eq!(parse("bogus::ignoredups:"), [IgnoreDups]);
        assert_eq!(parse("IGNOREDUPS"), []);
        assert_eq!(parse(""), []);
    }

    /// Searches and iterators over history can be held across an await in a
    /// spawned task.
    #[test]
    fn searches_are_send_and_sync() {
        const fn assert_send_sync<T: Send + Sync>(_: &T) {}

        let history = history(&["a"]);
        assert_send_sync(&history.iter());
        assert_send_sync(&history.search(Query::default()));
    }

    /// Like bash, an entry the file gives no timestamp gets the time it's read.
    #[test]
    fn import_stamps_entries_without_timestamps() -> Result<(), error::Error> {
        let before = Timestamp::now();
        let history = History::import(
            &indoc! {b"
                #1700000000
                ls
                echo hi
            "}[..],
        )?;

        let timestamps: Vec<_> = history.iter().map(|event| event.timestamp).collect();
        assert_eq!(
            timestamps[0],
            EventTimestamp::from_second(1_700_000_000).ok()
        );
        assert!(timestamps[1].is_some_and(|ts| ts >= before));

        Ok(())
    }
}
