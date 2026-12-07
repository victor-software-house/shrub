use std::io;

use shrub_core::history::{CommandLineFilter, Direction, History, Item, ItemTimestamp, Query};
use tokio::runtime::Handle;
use tokio::sync::MutexGuard;
use tokio::task;

use crate::refs;

pub(crate) struct ReedlineHistory<SE: shrub_core::ShellExtensions> {
    pub shell: refs::ShellRef<SE>,
}

impl<SE: shrub_core::ShellExtensions> ReedlineHistory<SE> {
    fn lock_shell(&self) -> MutexGuard<'_, shrub_core::Shell<SE>> {
        task::block_in_place(|| Handle::current().block_on(self.shell.lock()))
    }
}

impl<SE: shrub_core::ShellExtensions> reedline::History for ReedlineHistory<SE> {
    /// Updates or adds a new item to the saved history.
    ///
    /// # Arguments
    ///
    /// * `h` - The history item to save.
    fn save(&mut self, h: reedline::HistoryItem) -> reedline::Result<reedline::HistoryItem> {
        //
        // TODO(history): Evaluate a way to rationalize between this and the
        // shared history saving. For now, we need to do nothing here to
        // avoid duplicate history items since we are auto-updating the
        // history in a non-reedline-specific way.
        //

        // let shrub_item = reedline_history_item_to_shrub(&item);
        // let mut shell = self.lock_shell();
        // let history = get_shell_history_mut(&mut shell)?;
        //
        // if let Some(id) = &item.id {
        //     history
        //         .update_by_id(id.0, shrub_item)
        //         .map_err(shrub_error_to_reedline)?;
        // } else {
        //     let id =
        // history.add(shrub_item).map_err(shrub_error_to_reedline)?;
        //     item.id = Some(reedline::HistoryItemId(id));
        // }

        Ok(h)
    }

    /// Loads a history item by its ID.
    ///
    /// # Arguments
    ///
    /// * `id` - The ID of the history item to load.
    fn load(&self, id: reedline::HistoryItemId) -> reedline::Result<reedline::HistoryItem> {
        let shell = self.lock_shell();

        // Get the history, retrieve the item, and translate the item it into
        // reedline's format.
        get_shell_history(&shell)?
            .get_by_id(id.0)
            .map_err(shrub_error_to_reedline)?
            .ok_or({
                reedline::ReedlineError(reedline::ReedlineErrorVariants::OtherHistoryError(
                    "history item not found",
                ))
            })
            .map(shrub_history_item_to_reedline)
    }

    /// Counts all history items matching the given query.
    ///
    /// # Arguments
    ///
    /// * `query` - The search query to match against history items.
    fn count(&self, query: reedline::SearchQuery) -> reedline::Result<i64> {
        let query = reedline_history_query_into_shrub(query)?;

        let shell = self.lock_shell();
        let count = get_shell_history(&shell)?
            .search(query)
            .map_err(shrub_error_to_reedline)?
            .count();
        drop(shell);

        Ok(i64::try_from(count).unwrap_or(i64::MAX))
    }

    /// Searches through history, returning all items matching the given query.
    ///
    /// # Arguments
    ///
    /// * `query` - The search query to match against history items.
    fn search(&self, query: reedline::SearchQuery) -> reedline::Result<Vec<reedline::HistoryItem>> {
        let query = reedline_history_query_into_shrub(query)?;
        let shell = self.lock_shell();
        let items = get_shell_history(&shell)?
            .search(query)
            .map_err(shrub_error_to_reedline)?
            .map(|item| {
                // Translate the item into reedline's format.
                shrub_history_item_to_reedline(item)
            })
            .collect::<Vec<_>>();
        drop(shell);

        Ok(items)
    }

    /// Update a history item.
    ///
    /// # Arguments
    ///
    /// * `id` - The ID of the history item to update.
    /// * `updater` - A function that takes a history item and returns an
    ///   updated history item.
    fn update(
        &mut self,
        id: reedline::HistoryItemId,
        updater: &dyn Fn(reedline::HistoryItem) -> reedline::HistoryItem,
    ) -> reedline::Result<()> {
        // TODO(history): Understand atomicity expectations of reedline.
        let item = self.load(id)?;
        let updated_item = updater(item);
        self.save(updated_item)?;

        Ok(())
    }

    /// Delete all history items.
    fn clear(&mut self) -> reedline::Result<()> {
        let mut shell = self.lock_shell();

        // Get the history, retrieve the item, and translate the item it into
        // reedline's format.
        get_shell_history_mut(&mut shell)?
            .clear()
            .map_err(shrub_error_to_reedline)
    }

    /// Delete the history item with the given ID.
    ///
    /// # Arguments
    ///
    /// * `h` - The ID of the history item to delete.
    fn delete(&mut self, h: reedline::HistoryItemId) -> reedline::Result<()> {
        let mut shell = self.lock_shell();

        get_shell_history_mut(&mut shell)?
            .delete_item_by_id(h.0)
            .map_err(shrub_error_to_reedline)
    }

    /// Sync all history items to backing storage.
    fn sync(&mut self) -> io::Result<()> {
        let mut shell = self.lock_shell();
        shell.save_history().map_err(io::Error::other)
    }

    /// Retrieves a unique ID for the current session.
    fn session(&self) -> Option<reedline::HistorySessionId> {
        // Not implemented for now.
        None
    }
}

fn shrub_history_item_to_reedline(item: &Item) -> reedline::HistoryItem {
    let mut rl_item = reedline::HistoryItem::from_command_line(item.command_line.as_str());
    rl_item.id = Some(reedline::HistoryItemId(item.id));
    rl_item.start_timestamp = item
        .timestamp
        .map(|ts| reedline::HistoryTimestamp::from_millis(ts.as_millisecond()));

    rl_item
}

#[expect(
    unused,
    reason = "the conversion for saving reedline's items, which `save` leaves to shrub's own history"
)]
fn reedline_history_item_to_shrub(item: &reedline::HistoryItem) -> Item {
    // TODO(history): implement more fields when they are added to Item
    Item {
        id: item.id.map_or(0, |id| id.0),
        command_line: item.command_line.clone(),
        timestamp: item.start_timestamp.map(reedline_timestamp_to_shrub),
        dirty: true,
    }
}

/// Converts a reedline timestamp to shrub's. One outside the years -9999 to
/// 9999 that shrub's timestamps hold takes the nearer end of that range, so a
/// far query bound still excludes every item beyond it.
fn reedline_timestamp_to_shrub(timestamp: reedline::HistoryTimestamp) -> ItemTimestamp {
    let millis = timestamp.to_millis();
    ItemTimestamp::from_millisecond(millis).unwrap_or(if millis > 0 {
        ItemTimestamp::MAX
    } else {
        ItemTimestamp::MIN
    })
}

fn shrub_error_to_reedline(error: shrub_core::Error) -> reedline::ReedlineError {
    reedline::ReedlineError::from(io::Error::other(error))
}

fn reedline_history_query_into_shrub(query: reedline::SearchQuery) -> reedline::Result<Query> {
    let mut result = Query {
        direction: match query.direction {
            reedline::SearchDirection::Forward => Direction::Forward,
            reedline::SearchDirection::Backward => Direction::Backward,
        },
        max_items: query.limit,
        not_at_or_before_id: if matches!(query.direction, reedline::SearchDirection::Backward) {
            query.end_id.map(|id| id.0)
        } else {
            query.start_id.map(|id| id.0)
        },
        not_at_or_after_id: if matches!(query.direction, reedline::SearchDirection::Backward) {
            query.start_id.map(|id| id.0)
        } else {
            query.end_id.map(|id| id.0)
        },
        not_at_or_before_time: if matches!(query.direction, reedline::SearchDirection::Backward) {
            query.end_time.map(reedline_timestamp_to_shrub)
        } else {
            query.start_time.map(reedline_timestamp_to_shrub)
        },
        not_at_or_after_time: if matches!(query.direction, reedline::SearchDirection::Backward) {
            query.start_time.map(reedline_timestamp_to_shrub)
        } else {
            query.end_time.map(reedline_timestamp_to_shrub)
        },
        ..Default::default()
    };

    if let Some(cmdline_filter) = query.filter.command_line {
        result.command_line_filter = match cmdline_filter {
            reedline::CommandLineSearch::Exact(cmdline) => Some(CommandLineFilter::Exact(cmdline)),
            reedline::CommandLineSearch::Substring(cmdline) => {
                Some(CommandLineFilter::Contains(cmdline))
            }
            reedline::CommandLineSearch::Prefix(cmdline) => {
                Some(CommandLineFilter::Prefix(cmdline))
            }
        }
    }

    if query.filter.cwd_exact.is_some()
        || query.filter.cwd_prefix.is_some()
        || query.filter.exit_successful.is_some()
        || query.filter.hostname.is_some()
        || query.filter.session.is_some()
    {
        return Err(reedline::ReedlineError(
            reedline::ReedlineErrorVariants::HistoryFeatureUnsupported {
                history: "(default)",
                feature: "search filter",
            },
        ));
    }

    Ok(result)
}

fn get_shell_history<'a, SE: shrub_core::ShellExtensions>(
    shell: &'a MutexGuard<'_, shrub_core::Shell<SE>>,
) -> Result<&'a History, reedline::ReedlineError> {
    shell.history().ok_or({
        reedline::ReedlineError(reedline::ReedlineErrorVariants::HistoryFeatureUnsupported {
            history: "(default)",
            feature: "load",
        })
    })
}

fn get_shell_history_mut<'a, SE: shrub_core::ShellExtensions>(
    shell: &'a mut MutexGuard<'_, shrub_core::Shell<SE>>,
) -> Result<&'a mut History, reedline::ReedlineError> {
    shell.history_mut().ok_or({
        reedline::ReedlineError(reedline::ReedlineErrorVariants::HistoryFeatureUnsupported {
            history: "(default)",
            feature: "load",
        })
    })
}

#[cfg(test)]
#[expect(clippy::panic_in_result_fn, reason = "assertions in a fallible test")]
// ast-grep-ignore: inline-test-module -- TODO(#111)
mod tests {
    use std::error;
    use std::sync::Arc;

    use reedline::History as _;
    use tokio::sync::Mutex;

    use super::*;

    /// A count is of the items that match the query.
    #[tokio::test(flavor = "multi_thread")]
    async fn count_counts_matching_items() -> Result<(), Box<dyn error::Error>> {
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
            history.add(Item::new(line))?;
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
            ItemTimestamp::MAX
        );
        assert_eq!(
            reedline_timestamp_to_shrub(reedline::HistoryTimestamp::from_millis(-years)),
            ItemTimestamp::MIN
        );
    }

    /// A shrub timestamp reaches reedline with its milliseconds.
    #[test]
    fn timestamps_keep_their_milliseconds() {
        let item = Item {
            timestamp: ItemTimestamp::from_millisecond(1_700_000_000_123).ok(),
            ..Item::new("ls")
        };
        assert_eq!(
            shrub_history_item_to_reedline(&item).start_timestamp,
            Some(reedline::HistoryTimestamp::from_millis(1_700_000_000_123))
        );
    }
}
