//! Process management utilities

use std::process::ExitStatus;

pub(crate) type ProcessId = i32;

pub use shrub_process::Child;

/// Returns the number of the signal that ended a process, from its exit
/// status.
///
/// WebAssembly has no signals, so this is always `None`.
pub(crate) const fn exit_signal(_status: ExitStatus) -> Option<i32> {
    None
}

/// Returns the id of the current process.
///
/// The WebAssembly targets give a program no process id, so this is always
/// `None`.
#[must_use]
pub(crate) const fn current_process_id() -> Option<u32> {
    None
}
