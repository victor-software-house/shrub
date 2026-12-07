//! Filesystem utilities.
//!
//! # Why this module is unsafe
//!
//! 1. Safe code cannot do it. Outside Android, the default `PATH` comes from
//!    `confstr(_CS_PATH)`, which neither the standard library nor nix wraps, so
//!    `confstr` calls libc's function, which writes through a raw pointer.
//! 2. Speed is not the reason.
//! 3. The unsafe operations are the two `libc::confstr` calls and the
//!    `Vec::set_len` that records what the second one wrote, in `confstr`.

use std::borrow::Cow;
use std::env::SplitPaths;
use std::ffi::OsStr;
#[cfg(not(target_os = "android"))]
use std::ffi::OsString;
use std::fs::{File, FileType};
#[cfg(not(target_os = "android"))]
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::FileTypeExt;
pub use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
#[cfg(not(target_os = "android"))]
use std::ptr;
use std::{env, io};

use nix::unistd;
use nix::unistd::AccessFlags;

use crate::error;
use crate::sys::fs::PathExt;

#[cfg(target_os = "android")]
// _PATH_DEFPATH in https://android.googlesource.com/platform/bionic/+/refs/heads/main/libc/include/paths.h
const ANDROID_DEFPATH: &str = "/product/bin:/apex/com.android.runtime/bin:/apex/com.android.art/bin:/apex/com.android.virt/bin:/system_ext/bin:/system/bin:/system/xbin:/odm/bin:/vendor/bin:/vendor/xbin";

impl PathExt for Path {
    fn readable(&self) -> bool {
        unistd::access(self, AccessFlags::R_OK).is_ok()
    }

    fn writable(&self) -> bool {
        unistd::access(self, AccessFlags::W_OK).is_ok()
    }

    fn executable(&self) -> bool {
        unistd::access(self, AccessFlags::X_OK).is_ok()
    }

    fn exists_and_is_block_device(&self) -> bool {
        try_get_file_type(self).is_some_and(|ft| ft.is_block_device())
    }

    fn exists_and_is_char_device(&self) -> bool {
        try_get_file_type(self).is_some_and(|ft| ft.is_char_device())
    }

    fn exists_and_is_fifo(&self) -> bool {
        try_get_file_type(self).is_some_and(|ft: FileType| ft.is_fifo())
    }

    fn exists_and_is_socket(&self) -> bool {
        try_get_file_type(self).is_some_and(|ft| ft.is_socket())
    }

    fn exists_and_is_setgid(&self) -> bool {
        const S_ISGID: u32 = 0o2000;
        let file_mode = try_get_file_mode(self);
        file_mode.is_some_and(|mode| mode & S_ISGID != 0)
    }

    fn exists_and_is_setuid(&self) -> bool {
        const S_ISUID: u32 = 0o4000;
        let file_mode = try_get_file_mode(self);
        file_mode.is_some_and(|mode| mode & S_ISUID != 0)
    }

    fn exists_and_is_sticky_bit(&self) -> bool {
        const S_ISVTX: u32 = 0o1000;
        let file_mode = try_get_file_mode(self);
        file_mode.is_some_and(|mode| mode & S_ISVTX != 0)
    }

    fn get_device_and_inode(&self) -> Result<(u64, u64), error::Error> {
        let metadata = self.metadata()?;
        Ok((metadata.dev(), metadata.ino()))
    }
}

fn try_get_file_type(path: &Path) -> Option<FileType> {
    path.metadata().map(|metadata| metadata.file_type()).ok()
}

fn try_get_file_mode(path: &Path) -> Option<u32> {
    path.metadata().map(|metadata| metadata.mode()).ok()
}

/// Splits a platform-specific PATH-like value into individual paths.
///
/// On Unix, this delegates to [`std::env::split_paths`].
pub fn split_paths<T: AsRef<OsStr> + ?Sized>(s: &T) -> SplitPaths<'_> {
    env::split_paths(s)
}

pub(crate) fn get_default_executable_search_paths() -> Vec<PathBuf> {
    #[cfg(target_os = "android")]
    {
        env::split_paths(ANDROID_DEFPATH).collect()
    }
    #[cfg(not(target_os = "android"))]
    {
        // standard hard-coded defaults for executable search path
        vec![
            "/usr/local/sbin".into(),
            "/usr/local/bin".into(),
            "/usr/sbin".into(),
            "/usr/bin".into(),
            "/sbin".into(),
            "/bin".into(),
        ]
    }
}

/// Retrieves the platform-specific set of paths that should contain standard
/// system utilities. Used by `command -p`, for example.
#[must_use]
pub fn get_default_standard_utils_paths() -> Vec<PathBuf> {
    //
    // Try to call confstr(_CS_PATH). If that fails, can't find a string value,
    // or finds an empty string, then we'll fall back to hard-coded
    // defaults.
    //

    if let Ok(Some(cs_path)) = confstr_cs_path()
        && !cs_path.as_os_str().is_empty()
    {
        return split_paths(&cs_path).collect();
    }

    #[cfg(target_os = "android")]
    {
        env::split_paths(ANDROID_DEFPATH).collect()
    }
    #[cfg(not(target_os = "android"))]
    {
        // standard hard-coded defaults
        vec![
            "/bin".into(),
            "/usr/bin".into(),
            "/sbin".into(),
            "/usr/sbin".into(),
            "/etc".into(),
            "/usr/etc".into(),
        ]
    }
}

#[cfg_attr(
    target_os = "android",
    expect(
        clippy::unnecessary_wraps,
        reason = "the Android path is a constant and cannot fail"
    )
)]
fn confstr_cs_path() -> Result<Option<PathBuf>, io::Error> {
    #[cfg(target_os = "android")]
    {
        Ok(Some(PathBuf::from(ANDROID_DEFPATH)))
    }
    #[cfg(not(target_os = "android"))]
    {
        let value = confstr(libc::_CS_PATH)?;

        Ok(value.map(PathBuf::from))
    }
}

/// A wrapper for [`nix::libc::confstr`]. Returns a value for the default PATH
/// variable which indicates where all the POSIX.2 standard utilities can be
/// found.
///
/// N.B. We would strongly prefer to use a safe API exposed (in an idiomatic
/// way) by nix or similar. Until that exists, we accept the need to make the
/// unsafe call directly.
#[cfg(not(target_os = "android"))]
#[expect(unsafe_code, reason = "confstr has no safe wrapper in std or nix")]
fn confstr(name: libc::c_int) -> Result<Option<OsString>, io::Error> {
    // SAFETY: `confstr` writes at most `len` bytes to `buf`. With `len` 0 it
    // writes nothing, so the null `buf` is never written; it returns the size
    // the value needs, terminator included (POSIX `confstr`).
    let required_size = unsafe { libc::confstr(name, ptr::null_mut(), 0) };

    // When confstr returns 0, it either means there's no value associated with
    // _CS_PATH, or _CS_PATH is considered invalid (and not present) on this
    // platform. In both cases, we treat it as a non-existent value and
    // return None.
    if required_size == 0 {
        return Ok(None);
    }

    let mut buffer = Vec::<u8>::with_capacity(required_size);

    // SAFETY: `confstr` writes at most `len` bytes to `buf`. `buf` points to
    // `buffer`'s allocation, which holds `buffer.capacity()` bytes and lives
    // across the call, and `len` is that capacity. `c_char` is one byte on
    // every platform Rust supports, so the bytes it writes are valid `u8`s.
    let final_size = unsafe { libc::confstr(name, buffer.as_mut_ptr().cast(), buffer.capacity()) };

    if final_size == 0 {
        return Err(io::Error::last_os_error());
    }

    // Per the docs on `confstr`, it *may* return a size larger than the
    // provided buffer. In our usage we wouldn't expect to see this, as
    // we've first queried the required size. However, we defensively check
    // for this case and return an error if it happens.
    if final_size > buffer.capacity() {
        return Err(io::Error::other(
            "confstr needed more space than advertised",
        ));
    }

    // SAFETY: `set_len` requires a length at most the capacity, with every
    // byte below it initialized. `final_size` is at most `buffer.capacity()`,
    // checked above, and `confstr` wrote the value and its terminator, which
    // is `final_size` bytes when they fit in `len`.
    unsafe { buffer.set_len(final_size) };

    // The last byte is a null terminator. We assert that it is.
    if !matches!(buffer.pop(), Some(0)) {
        return Err(io::Error::other(
            "confstr did not null-terminate the returned string",
        ));
    }

    Ok(Some(OsString::from_vec(buffer)))
}

/// Opens a null file that will discard all I/O.
///
/// # Errors
///
/// Returns [`crate::error::ErrorKind::IoError`] if `/dev/null` cannot be opened
/// for reading and writing.
pub fn open_null_file() -> Result<File, error::Error> {
    let f = File::options().read(true).write(true).open("/dev/null")?;

    Ok(f)
}

/// Gives the platform an opportunity to handle a special file path (e.g.
/// `/dev/null`).
///
/// # Errors
///
/// This implementation never returns `Some`, so it reports no error.
#[must_use]
pub const fn try_open_special_file(_path: &Path) -> Option<Result<File, io::Error>> {
    None
}

/// Returns the path to the system-wide shell profile script.
#[must_use]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the twins in `sys/windows/fs.rs` and `sys/wasm/fs.rs` return `None`"
)]
pub fn get_system_profile_path() -> Option<&'static Path> {
    Some(Path::new("/etc/profile"))
}

/// Returns the path to the system-wide shell rc script.
#[must_use]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the twins in `sys/windows/fs.rs` and `sys/wasm/fs.rs` return `None`"
)]
pub fn get_system_rc_path() -> Option<&'static Path> {
    Some(Path::new("/etc/bash.bashrc"))
}

/// Returns true if the string contains a path separator character.
///
/// On Unix, only `/` is considered a path separator.
#[must_use]
pub fn contains_path_separator(s: &str) -> bool {
    s.contains('/')
}

/// Returns true if the string ends with a path separator character.
///
/// On Unix, only `/` is considered a path separator.
#[must_use]
pub fn ends_with_path_separator(s: &str) -> bool {
    s.ends_with('/')
}

/// Returns the string with a trailing path separator removed, if present.
///
/// On Unix, only `/` is considered a path separator.
#[must_use]
pub fn strip_path_separator_suffix(s: &str) -> &str {
    s.strip_suffix('/').unwrap_or(s)
}

/// Returns the platform default for case-insensitive pathname expansion.
///
/// On Unix, filesystems are typically case-sensitive, so this returns `false`.
#[must_use]
pub const fn default_case_insensitive_path_expansion() -> bool {
    false
}

/// Finds the byte index of the last path separator in the string.
///
/// On Unix, only `/` is considered a path separator.
#[must_use]
pub fn rfind_path_separator(s: &str) -> Option<usize> {
    s.rfind('/')
}

/// Splits a string on path separator characters, returning an iterator of
/// components.
///
/// On Unix, only `/` is used as a separator.
pub fn split_path_for_pattern(s: &str) -> impl Iterator<Item = &str> {
    s.split('/')
}

/// Returns the root path for an absolute pattern, if the first component
/// indicates one.
///
/// On Unix, an empty first component (from splitting a path like `/foo`)
/// indicates an absolute path rooted at `/`.
#[must_use]
pub fn pattern_path_root(first_component: &str) -> Option<PathBuf> {
    first_component.is_empty().then(|| PathBuf::from("/"))
}

/// Pushes a component onto a path for pattern expansion.
///
/// On Unix, this delegates directly to `PathBuf::push`.
pub fn push_path_for_pattern(path: &mut PathBuf, component: &str) {
    path.push(component);
}

/// Normalizes path separators for shell output.
///
/// On Unix, this is a no-op since paths already use `/`.
#[must_use]
pub const fn normalize_path_separators(s: &str) -> Cow<'_, str> {
    Cow::Borrowed(s)
}

/// Resolves an owned path to the actual on-disk executable file, if any.
///
/// On Unix this is a straight passthrough: if the path is executable, the
/// path is returned unchanged (no clone). This keeps `pathsearch::next`
/// allocation-free on the happy path.
///
/// On Windows this function may append a `PATHEXT` extension and return a
/// possibly-different `PathBuf`.
#[must_use]
pub fn resolve_executable(path: PathBuf) -> Option<PathBuf> {
    path.as_path().executable().then_some(path)
}

/// Resolves a path to a potential executable.
///
/// Unix does not need PATHEXT resolution, so the path is left unchanged.
pub(crate) const fn resolve_executable_path(path: PathBuf, _working_dir: &Path) -> PathBuf {
    path
}

#[cfg(test)]
// ast-grep-ignore: inline-test-module -- TODO(#111)
mod tests {
    use super::*;

    #[test]
    fn path_separator_helpers() {
        assert!(contains_path_separator("foo/bar"));
        assert!(!contains_path_separator("foobar"));
        // Backslashes are not separators on Unix.
        assert!(!contains_path_separator(r"foo\bar"));

        assert!(ends_with_path_separator("foo/"));
        assert!(!ends_with_path_separator("foo"));
        assert!(!ends_with_path_separator(r"foo\"));

        assert_eq!(strip_path_separator_suffix("foo/"), "foo");
        assert_eq!(strip_path_separator_suffix("foo"), "foo");
        assert_eq!(strip_path_separator_suffix(r"foo\"), r"foo\");

        assert_eq!(rfind_path_separator("a/b/c"), Some(3));
        assert_eq!(rfind_path_separator("abc"), None);
    }

    #[test]
    fn split_path_for_pattern_basic() {
        let parts: Vec<_> = split_path_for_pattern("a/b/c").collect();
        assert_eq!(parts, vec!["a", "b", "c"]);

        let parts: Vec<_> = split_path_for_pattern("/a/b").collect();
        assert_eq!(parts, vec!["", "a", "b"]);

        // Backslashes are not split on Unix.
        let parts: Vec<_> = split_path_for_pattern(r"a\b").collect();
        assert_eq!(parts, vec![r"a\b"]);
    }

    #[test]
    fn pattern_path_root_absolute() {
        assert_eq!(pattern_path_root(""), Some(PathBuf::from("/")));
    }

    #[test]
    fn pattern_path_root_relative() {
        assert_eq!(pattern_path_root("foo"), None);
        // Drive-letter syntax is not recognized on Unix.
        assert_eq!(pattern_path_root("c:"), None);
    }

    #[test]
    fn push_path_for_pattern_appends_child() {
        let mut p = PathBuf::from("/home/reuben");
        push_path_for_pattern(&mut p, "foo");
        assert_eq!(p, PathBuf::from("/home/reuben/foo"));
    }

    #[test]
    fn normalize_path_separators_is_noop() {
        use std::borrow::Cow;
        assert!(matches!(
            normalize_path_separators("/foo/bar"),
            Cow::Borrowed("/foo/bar")
        ));
    }

    #[test]
    fn default_case_insensitive_is_false() {
        assert!(!default_case_insensitive_path_expansion());
    }

    #[test]
    fn resolve_executable_returns_input_unchanged() {
        // /bin/sh exists and is executable on every supported Unix host.
        let path = PathBuf::from("/bin/sh");
        let resolved = resolve_executable(path.clone());
        assert_eq!(resolved.as_deref(), Some(path.as_path()));
    }

    #[test]
    fn resolve_executable_returns_none_for_nonexistent() {
        let path = PathBuf::from("/this/path/should/not/exist/shrub-test");
        assert!(resolve_executable(path).is_none());
    }

    #[test]
    fn resolve_executable_returns_none_for_non_executable() {
        // /etc/hostname (or similar) is a regular file but not executable.
        // Use /etc/passwd which is universally present and not executable.
        let path = PathBuf::from("/etc/passwd");
        assert!(resolve_executable(path).is_none());
    }
}
