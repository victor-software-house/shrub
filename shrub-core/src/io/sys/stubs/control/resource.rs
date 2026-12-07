//! Signal processing utilities

use std::time::Duration;

use crate::error;

/// Returns the user and system CPU time used by the current process.
///
/// This is a stub implementation that returns zero durations.
///
/// # Errors
///
/// This stub implementation always succeeds.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the Unix twin in `io/sys/unix/control/resource.rs` returns an error when `getrusage` fails"
)]
pub fn get_self_user_and_system_time() -> Result<(Duration, Duration), error::Error> {
    Ok((Duration::ZERO, Duration::ZERO))
}

/// Returns the user and system CPU time used by child processes.
///
/// This is a stub implementation that returns zero durations.
///
/// # Errors
///
/// This stub implementation always succeeds.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the Unix twin in `io/sys/unix/control/resource.rs` returns an error when `getrusage` fails"
)]
pub fn get_children_user_and_system_time() -> Result<(Duration, Duration), error::Error> {
    Ok((Duration::ZERO, Duration::ZERO))
}
