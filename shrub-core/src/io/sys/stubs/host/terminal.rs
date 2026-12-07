//! Terminal utilities.

use std::io;
use std::path::PathBuf;

use crate::{error, openfiles, sys, terminal};

/// Terminal configuration.
#[derive(Clone, Debug)]
pub struct Config;

impl Config {
    /// Creates a new `Config` from the actual terminal attributes of the
    /// terminal associated with the given file descriptor.
    ///
    /// # Arguments
    ///
    /// * `_file` - A reference to the open terminal.
    ///
    /// # Errors
    ///
    /// This stub implementation always succeeds.
    #[expect(
        clippy::unnecessary_wraps,
        reason = "the Unix twin in `io/sys/unix/host/terminal.rs` returns an error when `tcgetattr` fails"
    )]
    pub fn from_term(_file: &openfiles::OpenFile) -> Result<Self, error::Error> {
        Ok(Self)
    }

    /// Applies the terminal settings to the terminal associated with the given
    /// file descriptor.
    ///
    /// # Arguments
    ///
    /// * `_file` - A reference to the open terminal.
    ///
    /// # Errors
    ///
    /// This stub implementation always succeeds.
    #[expect(
        clippy::unnecessary_wraps,
        reason = "the Unix twin in `io/sys/unix/host/terminal.rs` returns an error when `tcsetattr` fails"
    )]
    #[expect(
        clippy::unused_self,
        reason = "the Unix twin in `io/sys/unix/host/terminal.rs` applies the configuration it holds"
    )]
    pub fn apply_to_term(&self, _file: &openfiles::OpenFile) -> Result<(), error::Error> {
        Ok(())
    }

    /// Applies the given high-level terminal settings to this configuration.
    /// Does not modify any terminal itself.
    ///
    /// # Arguments
    ///
    /// * `_settings` - The high-level terminal settings to apply to this
    ///   configuration.
    #[expect(
        clippy::unused_self,
        reason = "the Unix twin in `io/sys/unix/host/terminal.rs` updates the configuration it holds"
    )]
    pub fn update(&mut self, _settings: &terminal::Settings) {}
}

/// Get the process ID of this process's parent.
///
/// This is a stub implementation that returns `None`.
#[must_use]
pub const fn get_parent_process_id() -> Option<sys::process::ProcessId> {
    None
}

/// Get the process group ID for this process's process group.
///
/// This is a stub implementation that returns `None`.
#[must_use]
pub const fn get_process_group_id() -> Option<sys::process::ProcessId> {
    None
}

/// Get the foreground process ID of the attached terminal.
///
/// This is a stub implementation that returns `None`.
#[must_use]
pub const fn get_foreground_pid() -> Option<sys::process::ProcessId> {
    None
}

/// Move the specified process to the foreground of the attached terminal.
///
/// This is a stub implementation that takes no action.
///
/// # Errors
///
/// This stub implementation always succeeds.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the Unix twin in `io/sys/unix/host/terminal.rs` returns an error when `tcsetpgrp` fails"
)]
pub fn move_to_foreground(_pid: sys::process::ProcessId) -> Result<(), error::Error> {
    Ok(())
}

/// Moves the current process to the foreground of the attached terminal.
///
/// This is a stub implementation that returns `None`.
///
/// # Errors
///
/// This stub implementation always succeeds.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the Unix twin in `io/sys/unix/host/terminal.rs` returns an error when `getpgid` fails"
)]
pub fn move_self_to_foreground() -> Result<(), io::Error> {
    Ok(())
}

/// Tries to get the path of the terminal device associated with the attached
/// terminal.
///
/// This is a stub implementation that always returns `None`.
#[must_use]
pub const fn try_get_terminal_device_path() -> Option<PathBuf> {
    None
}

/// Returns the width, in columns, of the terminal associated with the given
/// file.
///
/// This is a stub implementation that always returns `None`.
#[must_use]
pub const fn get_columns(_file: &openfiles::OpenFile) -> Option<usize> {
    None
}
