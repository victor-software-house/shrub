//! Which files a file name completion offers.

/// Which files [`super::get_file_completions`] offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FileFilter {
    /// Every file and directory.
    All,
    /// Only directories.
    Directories,
}
