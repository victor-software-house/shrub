//! Process management utilities

use std::process::{self, ExitStatus};

use crate::sys::commands::ExitStatusExt as _;

pub(crate) type ProcessId = i32;
pub(crate) use tokio::process::Child;

/// Returns the number of the signal that ended a process, from its exit
/// status.
///
/// On Unix this is `Some` for a process that a signal killed and `None` for
/// one that exited. Windows has no signals, so there it is always `None`.
/// The WebAssembly version in `io/sys/stubs/control/process.rs` also returns
/// `None`.
pub(crate) fn exit_signal(status: ExitStatus) -> Option<i32> {
    status.signal()
}

/// Returns the id of the current process, which is always `Some` on Unix
/// and Windows. The WebAssembly version in `io/sys/stubs/control/process.rs`
/// returns `None`.
#[must_use]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the twin in `io/sys/stubs/control/process.rs`, used on WebAssembly, returns `None`"
)]
pub(crate) fn current_process_id() -> Option<u32> {
    Some(process::id())
}
