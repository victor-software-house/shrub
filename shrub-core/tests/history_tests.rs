//! Tests of history that depend on the platform: here, a device that's always
//! full.

#![cfg(target_os = "linux")]
#![cfg(test)]

use shrub_core::history::{Event, FlushOptions, History};

/// A flush that fails leaves the items it was to write unsaved, so a later one
/// retries them rather than losing them (e.g. after a full disk).
#[test]
fn failed_flush_leaves_events_unsaved() {
    let mut history = History::default();
    for line in ["a", "b", "c"] {
        history.add(Event::new(line));
    }

    let options = FlushOptions {
        append: true,
        unsaved_events_only: true,
        write_timestamps: false,
    };
    assert!(history.flush("/dev/full", options).is_err());
    assert!(history.iter().all(|item| item.dirty));
}
