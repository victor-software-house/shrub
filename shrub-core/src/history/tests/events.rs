//! Tests of adding, updating and removing history events.

use super::*;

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
