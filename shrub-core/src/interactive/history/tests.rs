//! Tests of the command history.

use super::*;

mod control;
mod events;
mod files;
mod search;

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
