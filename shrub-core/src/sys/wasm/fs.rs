//! Filesystem utilities for WASM.

use std::borrow::Cow;
use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use crate::error;
use crate::sys::fs::PathExt;
pub(crate) use crate::sys::stubs::fs::MetadataExt;

impl PathExt for Path {
    fn readable(&self) -> bool {
        true
    }

    fn writable(&self) -> bool {
        true
    }

    fn executable(&self) -> bool {
        true
    }

    fn exists_and_is_block_device(&self) -> bool {
        false
    }

    fn exists_and_is_char_device(&self) -> bool {
        false
    }

    fn exists_and_is_fifo(&self) -> bool {
        false
    }

    fn exists_and_is_socket(&self) -> bool {
        false
    }

    fn exists_and_is_setgid(&self) -> bool {
        false
    }

    fn exists_and_is_setuid(&self) -> bool {
        false
    }

    fn exists_and_is_sticky_bit(&self) -> bool {
        false
    }

    fn get_device_and_inode(&self) -> Result<(u64, u64), error::Error> {
        Ok((0, 0))
    }
}

/// Splits a PATH-like value into individual paths.
///
/// On WASM, `std::env::split_paths` is not available, so this
/// implementation splits by the `:` separator.
pub fn split_paths<T: AsRef<OsStr> + ?Sized>(s: &T) -> impl Iterator<Item = PathBuf> {
    s.as_ref()
        .to_str()
        .unwrap_or_default()
        .split(':')
        .map(PathBuf::from)
        .collect::<Vec<_>>()
        .into_iter()
}

pub(crate) const fn get_default_executable_search_paths() -> Vec<PathBuf> {
    Vec::new()
}

/// Returns the default paths where standard Unix utilities are typically
/// installed. This is a stub implementation that returns an empty vector.
#[must_use]
pub const fn get_default_standard_utils_paths() -> Vec<PathBuf> {
    Vec::new()
}

/// Opens a null file that will discard all I/O.
///
/// This is a stub implementation that returns an error.
///
/// # Errors
///
/// Always returns [`crate::error::ErrorKind::NotSupportedOnThisPlatform`] on
/// this platform (opening null file).
pub fn open_null_file() -> Result<File, error::Error> {
    Err(error::ErrorKind::NotSupportedOnThisPlatform("opening null file").into())
}

/// Gives the platform an opportunity to handle a special file path (e.g.
/// `/dev/null`).
///
/// # Errors
///
/// This implementation never returns `Some`, so it reports no error.
//
// This is a stub implementation that returns no result.
#[must_use]
pub const fn try_open_special_file(_path: &Path) -> Option<Result<File, io::Error>> {
    None
}

/// Returns the path to the system-wide shell profile script.
///
/// Stub implementation that returns `None`.
#[must_use]
pub const fn get_system_profile_path() -> Option<&'static Path> {
    None
}

/// Returns the path to the system-wide shell rc script.
///
/// Stub implementation that returns `None`.
#[must_use]
pub const fn get_system_rc_path() -> Option<&'static Path> {
    None
}

/// Returns the platform default for case-insensitive pathname expansion.
///
/// In the stub implementation, this returns `false`.
#[must_use]
pub const fn default_case_insensitive_path_expansion() -> bool {
    false
}

/// Returns true if the string contains a path separator character.
///
/// In the stub implementation, only `/` is considered a path separator.
#[must_use]
pub fn contains_path_separator(s: &str) -> bool {
    s.contains('/')
}

/// Returns true if the string ends with a path separator character.
///
/// In the stub implementation, only `/` is considered a path separator.
#[must_use]
pub fn ends_with_path_separator(s: &str) -> bool {
    s.ends_with('/')
}

/// Returns the string with a trailing path separator removed, if present.
///
/// In the stub implementation, only `/` is considered a path separator.
#[must_use]
pub fn strip_path_separator_suffix(s: &str) -> &str {
    s.strip_suffix('/').unwrap_or(s)
}

/// Finds the byte index of the last path separator in the string.
///
/// In the stub implementation, only `/` is considered a path separator.
#[must_use]
pub fn rfind_path_separator(s: &str) -> Option<usize> {
    s.rfind('/')
}

/// Splits a string on path separator characters, returning an iterator of
/// components.
///
/// In the stub implementation, only `/` is used as a separator.
pub fn split_path_for_pattern(s: &str) -> impl Iterator<Item = &str> {
    s.split('/')
}

/// Returns the root path for an absolute pattern, if the first component
/// indicates one.
///
/// In the stub implementation, an empty first component indicates an absolute
/// path.
#[must_use]
pub fn pattern_path_root(first_component: &str) -> Option<PathBuf> {
    first_component.is_empty().then(|| PathBuf::from("/"))
}

/// Pushes a component onto a path for pattern expansion.
///
/// In the stub implementation, this delegates directly to `PathBuf::push`.
pub fn push_path_for_pattern(path: &mut PathBuf, component: &str) {
    path.push(component);
}

/// Normalizes path separators for shell output.
///
/// In the stub implementation, this is a no-op.
#[must_use]
pub const fn normalize_path_separators(s: &str) -> Cow<'_, str> {
    Cow::Borrowed(s)
}

/// Resolves an owned path to the actual on-disk executable file, if any.
///
/// In the stub implementation, returns the path unchanged if it is
/// executable (per the stub `PathExt`, which considers every path
/// executable).
#[must_use]
pub fn resolve_executable(path: PathBuf) -> Option<PathBuf> {
    path.as_path().executable().then_some(path)
}

/// Resolves a path to a potential executable.
///
/// Platforms without PATHEXT resolution leave the path unchanged.
pub(crate) const fn resolve_executable_path(path: PathBuf, _working_dir: &Path) -> PathBuf {
    path
}
