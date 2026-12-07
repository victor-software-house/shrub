//! Which of an adapter's tests a run selected.

use std::ffi::OsString;

/// Which of an adapter's tests a run selected. Only a whole-suite run fails a
/// phase report with no test cases and finds stale expectations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TestSelection {
    /// Every test, as a run with no adapter arguments selects.
    WholeSuite,
    /// The tests that adapter arguments named.
    Subset,
}

impl TestSelection {
    /// The selection of a run given `adapter_args`, which name a subset when
    /// there are any.
    pub(super) const fn of(adapter_args: &[OsString]) -> Self {
        if adapter_args.is_empty() { Self::WholeSuite } else { Self::Subset }
    }
}
