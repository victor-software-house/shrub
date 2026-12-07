//! Tests of importing history from a file and flushing it to one.

use std::fs;

use ctl_fixture::suite;
use indoc::indoc;

use super::*;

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
