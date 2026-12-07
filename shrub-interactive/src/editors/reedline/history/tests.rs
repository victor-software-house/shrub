use std::error;
use std::sync::Arc;

use reedline::History as _;
use tokio::sync::Mutex;

use super::*;

/// A count is of the items that match the query.
#[tokio::test(flavor = "multi_thread")]
async fn count_counts_matching_events() -> Result<(), Box<dyn error::Error>> {
    // An interactive shell keeps history; with no HISTFILE, it's not loaded
    // or saved.
    let mut shell = shrub_core::Shell::builder()
        .interactive(true)
        .profile(shrub_core::ProfileLoadBehavior::Skip)
        .rc(shrub_core::RcLoadBehavior::Skip)
        .var("HISTFILE", shrub_core::ShellVariable::new(""))
        .build()
        .await?;
    let history = shell.history_mut().ok_or("no history")?;
    for line in ["ls", "echo a", "echo b"] {
        history.add(Event::new(line));
    }
    let history = ReedlineHistory {
        shell: Arc::new(Mutex::new(shell)),
    };

    let everything =
        || reedline::SearchQuery::everything(reedline::SearchDirection::Backward, None);
    assert_eq!(history.count(everything())?, 3);

    let mut echo = everything();
    echo.filter = reedline::SearchFilter::from_text_search(
        reedline::CommandLineSearch::Prefix("echo".to_owned()),
        None,
    );
    assert_eq!(history.count(echo)?, 2);

    Ok(())
}

/// A time past either end of shrub's range takes that end, so a far query
/// bound keeps excluding the items beyond it.
#[test]
fn far_timestamps_clamp_to_the_range() {
    let years = 31_556_952_000 * 20_000;
    assert_eq!(
        reedline_timestamp_to_shrub(reedline::HistoryTimestamp::from_millis(years)),
        EventTimestamp::MAX
    );
    assert_eq!(
        reedline_timestamp_to_shrub(reedline::HistoryTimestamp::from_millis(-years)),
        EventTimestamp::MIN
    );
}

/// A shrub timestamp reaches reedline with its milliseconds.
#[test]
fn timestamps_keep_their_milliseconds() {
    let item = Event {
        timestamp: EventTimestamp::from_millisecond(1_700_000_000_123).ok(),
        ..Event::new("ls")
    };
    assert_eq!(
        event_to_reedline(&item).start_timestamp,
        Some(reedline::HistoryTimestamp::from_millis(1_700_000_000_123))
    );
}
