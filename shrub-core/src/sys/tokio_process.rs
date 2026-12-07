//! Process management utilities

use std::process::ExitStatus;

use crate::sys::commands::ExitStatusExt as _;

pub(crate) type ProcessId = i32;
pub(crate) use tokio::process::Child;

/// Returns the number of the signal that ended a process, from its exit
/// status.
///
/// On Unix this is `Some` for a process that a signal killed and `None` for
/// one that exited. Windows has no signals, so there it is always `None`.
/// The WebAssembly version in `sys/stubs/process.rs` also returns `None`.
pub(crate) fn exit_signal(status: ExitStatus) -> Option<i32> {
    status.signal()
}
