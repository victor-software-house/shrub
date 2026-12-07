//! File descriptor utilities.

use std::iter;

use crate::{ShellFd, openfiles};

/// Stub implementation for platforms that do not support enumerating file
/// descriptors.
pub fn try_iter_open_fds() -> impl Iterator<Item = (ShellFd, openfiles::OpenFile)> {
    iter::empty()
}

/// Stub implementation for platforms that do not support opening file
/// descriptors.
#[must_use]
pub const fn try_get_file_for_open_fd(_fd: ShellFd) -> Option<openfiles::OpenFile> {
    None
}
