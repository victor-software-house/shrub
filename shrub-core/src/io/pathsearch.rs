//! Path searching utilities.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use crate::sys;
use crate::sys::fs::PathExt;

/// Whether a match, of a file name or of a pattern, tells upper and lower case
/// letters apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CaseSensitivity {
    /// `a` and `A` are different letters.
    Sensitive,
    /// `a` matches `A`.
    Insensitive,
}

/// Encapsulates the result of a path search.
#[derive(Debug)]
pub struct ExecutablePathSearch<PI, N> {
    paths: VecDeque<PI>,
    filename: N,
}

impl<PI, N> Iterator for ExecutablePathSearch<PI, N>
where
    PI: AsRef<Path>,
    N: AsRef<Path>,
{
    type Item = PathBuf;

    fn next(&mut self) -> Option<Self::Item> {
        while let Some(path) = self.paths.pop_front() {
            let path = PathBuf::from(path.as_ref()).join(self.filename.as_ref());

            // Ask the platform to resolve the path to an actual executable
            // file, which on Windows may involve appending a
            // PATHEXT extension. The helper takes ownership so Unix
            // — where no resolution is needed — can return the path unchanged
            // without allocating.
            //
            // A directory carries the execute bit on Unix but is never a
            // command. Filter the *resolved* path rather than the
            // input: on Windows, resolution appends a
            // PATHEXT extension, so a `prog` directory must not stop `prog.exe`
            // in the same PATH entry from being found.
            if let Some(resolved) = sys::fs::resolve_executable(path)
                && !resolved.is_dir()
            {
                return Some(resolved);
            }
        }

        None
    }
}

pub(crate) struct ExecutablePathPrefixSearch<PI> {
    paths: VecDeque<PI>,
    queued_paths: VecDeque<PathBuf>,
    filename_prefix: String,
    case: CaseSensitivity,
}

impl<PI> Iterator for ExecutablePathPrefixSearch<PI>
where
    PI: AsRef<Path>,
{
    type Item = PathBuf;

    fn next(&mut self) -> Option<Self::Item> {
        // If we already found some items and queued them, then yield one now.
        if let Some(item) = self.queued_paths.pop_front() {
            return Some(item);
        }

        while let Some(path) = self.paths.pop_front() {
            let path = PathBuf::from(path.as_ref());

            if let Ok(readdir) = path.read_dir() {
                for entry in readdir.flatten() {
                    if let Ok(mut filename) = entry.file_name().into_string() {
                        if self.case == CaseSensitivity::Insensitive {
                            filename = filename.to_ascii_lowercase();
                        }

                        if !filename.starts_with(&self.filename_prefix) {
                            continue;
                        }
                    }

                    let entry_path = entry.path();
                    if let Ok(file_type) = entry.file_type() {
                        if file_type.is_file() && entry_path.executable() {
                            self.queued_paths.push_back(entry_path);
                            continue;
                        }
                        if file_type.is_symlink() && entry_path.executable() {
                            self.queued_paths.push_back(entry_path);
                        }
                    }
                }
            }
            if let Some(item) = self.queued_paths.pop_front() {
                return Some(item);
            }
        }

        None
    }
}

/// Search for the given executable name in the provided paths.
///
/// # Arguments
///
/// * `paths` - An iterator over the paths to search.
/// * `filename` - The name of the executable file to search for.
pub fn search_for_executable<P, PI, N>(paths: P, filename: N) -> ExecutablePathSearch<PI, N>
where
    P: Iterator<Item = PI>,
    PI: AsRef<Path>,
    N: AsRef<Path>,
{
    ExecutablePathSearch {
        paths: paths.collect(),
        filename,
    }
}

/// Resolves a command name the way the shell does when it is about to run it.
///
/// Returns the first executable in search order, or -- if there is none -- the
/// first entry that exists and is not a directory, which the shell reports as
/// the command and then fails to run.
///
/// # Arguments
///
/// * `paths` - An iterator over the paths to search.
/// * `filename` - The name of the command to resolve.
pub fn resolve_command<P, PI, N>(paths: P, filename: N) -> Option<PathBuf>
where
    P: IntoIterator<Item = PI>,
    PI: AsRef<Path>,
    N: AsRef<Path>,
{
    let mut first_non_executable = None;

    for dir in paths {
        let path = dir.as_ref().join(filename.as_ref());

        // Remember the first non-directory entry seen, in case no executable
        // turns up.
        if first_non_executable.is_none() && path.metadata().is_ok_and(|m| !m.is_dir()) {
            first_non_executable = Some(path.clone());
        }

        // Resolve, then reject directories; see `ExecutablePathSearch::next`.
        if let Some(resolved) = sys::fs::resolve_executable(path)
            && !resolved.is_dir()
        {
            return Some(resolved);
        }
    }

    first_non_executable
}

pub(crate) fn search_for_executable_with_prefix<P, PI>(
    paths: P,
    filename_prefix: &str,
    case: CaseSensitivity,
) -> ExecutablePathPrefixSearch<PI>
where
    P: Iterator<Item = PI>,
    PI: AsRef<Path>,
{
    let stored_prefix = match case {
        CaseSensitivity::Insensitive => filename_prefix.to_ascii_lowercase(),
        CaseSensitivity::Sensitive => filename_prefix.into(),
    };

    ExecutablePathPrefixSearch {
        paths: paths.collect(),
        queued_paths: VecDeque::new(),
        filename_prefix: stored_prefix,
        case,
    }
}

#[cfg(test)]
mod tests;
