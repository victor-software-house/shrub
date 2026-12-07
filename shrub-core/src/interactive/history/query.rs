//! History queries and the searches that run them.

use std::ops::Range;

use super::{Event, EventId, EventTimestamp, History};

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
