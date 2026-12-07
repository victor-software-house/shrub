//! Tests of history queries and searches.

use super::*;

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
                                if let Some(max) = max_events.and_then(|m| usize::try_from(m).ok())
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

/// Searches and iterators over history can be held across an await in a
/// spawned task.
#[test]
fn searches_are_send_and_sync() {
    const fn assert_send_sync<T: Send + Sync>(_: &T) {}

    let history = history(&["a"]);
    assert_send_sync(&history.iter());
    assert_send_sync(&history.search(Query::default()));
}
