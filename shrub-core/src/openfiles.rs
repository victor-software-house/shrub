//! Managing files open within a shell instance.

use std::fmt::{Display, Formatter};
use std::fs::File;
use std::io::{IsTerminal, PipeReader, PipeWriter, Read, Stderr, Stdin, Stdout, Write};
#[cfg(unix)] // ast-grep-ignore: platform-cfg-outside-sys -- std::os::fd is Unix-only
use std::os::fd::{BorrowedFd, OwnedFd};
use std::process::Stdio;
use std::sync::Arc;
use std::{fmt, io};

#[cfg(feature = "serde")]
use serde::de;

use crate::{error, sys};

mod table;

pub use table::{OpenFileEntry, OpenFiles};

/// A trait representing a stream that can be read from and written to.
/// This is used for custom stream implementations in `OpenFile`.
///
/// Types that implement this trait are expected to be cloneable via the
/// `clone_box` function.
pub trait Stream: Read + Write + Send + Sync {
    /// Clones the stream into a boxed trait object.
    fn clone_box(&self) -> Box<dyn Stream>;

    /// Converts the stream into an `OwnedFd`. Returns an error if the operation
    /// is not supported or if it fails.
    ///
    /// # Errors
    ///
    /// Implementations return an error if the stream has no underlying
    /// descriptor or duplicating it fails.
    #[cfg(unix)] // ast-grep-ignore: platform-cfg-outside-sys -- OwnedFd is Unix-only
    fn try_clone_to_owned(&self) -> Result<OwnedFd, error::Error>;

    /// Borrows the stream as a `BorrowedFd`. Returns an error if the operation
    /// is not supported or if it fails.
    ///
    /// # Errors
    ///
    /// Implementations return an error if the stream has no underlying
    /// descriptor.
    #[cfg(unix)] // ast-grep-ignore: platform-cfg-outside-sys -- BorrowedFd is Unix-only
    fn try_borrow_as_fd(&self) -> Result<BorrowedFd<'_>, error::Error>;
}

/// Represents a file open in a shell context.
///
/// File- and pipe-backed variants hold their handle behind an [`Arc`], so
/// cloning an `OpenFile` shares the underlying descriptor by reference count.
/// The shell opens a fresh context for each subshell, command substitution,
/// background job, and function call and runs them as in-process tasks against
/// one process-wide descriptor table (rather than via `fork(2)` like a
/// traditional shell); sharing the descriptor keeps deeply nested or highly
/// concurrent execution from exhausting that table. A descriptor is duplicated
/// for real only when an independently owned copy is needed to hand to an
/// external child process — see `OpenFile::try_clone_to_owned` and
/// the `Stdio` conversion below.
pub enum OpenFile {
    /// The original standard input this process was started with.
    Stdin(Stdin),
    /// The original standard output this process was started with.
    Stdout(Stdout),
    /// The original standard error this process was started with.
    Stderr(Stderr),
    /// A file open for reading or writing.
    File(Arc<File>),
    /// A read end of a pipe.
    PipeReader(Arc<PipeReader>),
    /// A write end of a pipe.
    PipeWriter(Arc<PipeWriter>),
    /// A custom stream.
    Stream(Box<dyn Stream>),
}

impl fmt::Debug for OpenFile {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stdin(stdin) => f.debug_tuple("Stdin").field(stdin).finish(),
            Self::Stdout(stdout) => f.debug_tuple("Stdout").field(stdout).finish(),
            Self::Stderr(stderr) => f.debug_tuple("Stderr").field(stderr).finish(),
            Self::File(file) => f.debug_tuple("File").field(file).finish(),
            Self::PipeReader(reader) => f.debug_tuple("PipeReader").field(reader).finish(),
            Self::PipeWriter(writer) => f.debug_tuple("PipeWriter").field(writer).finish(),
            Self::Stream(_) => f.debug_tuple("Stream").finish_non_exhaustive(),
        }
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for OpenFile {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            Self::Stdin(_) => serializer.serialize_str("stdin"),
            Self::Stdout(_) => serializer.serialize_str("stdout"),
            Self::Stderr(_) => serializer.serialize_str("stderr"),
            Self::File(_) => serializer.serialize_str("file"),
            Self::PipeReader(_) => serializer.serialize_str("pipe_reader"),
            Self::PipeWriter(_) => serializer.serialize_str("pipe_writer"),
            Self::Stream(_) => serializer.serialize_str("stream"),
        }
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for OpenFile {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        match String::deserialize(deserializer)?.as_str() {
            "stdin" => return Ok(io::stdin().into()),
            "stdout" => return Ok(io::stdout().into()),
            "stderr" => return Ok(io::stderr().into()),
            "file" | "pipe_reader" | "pipe_writer" | "stream" => (),
            _ => return Err(de::Error::custom("invalid open file")),
        }

        // TODO(serde): Figure out something better to do with open pipes and
        // files.
        null().map_err(de::Error::custom)
    }
}

/// What opening a file to write it does with what the file already holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WriteMode {
    /// Empty the file first.
    Truncate,
    /// Add to the end of the file.
    Append,
}

/// Returns an open file that will discard all I/O.
///
/// # Errors
///
/// Returns an error if the platform null device cannot be opened.
pub fn null() -> Result<OpenFile, error::Error> {
    let file = sys::fs::open_null_file()?;
    Ok(file.into())
}

impl Clone for OpenFile {
    fn clone(&self) -> Self {
        match self {
            Self::Stdin(_) => io::stdin().into(),
            Self::Stdout(_) => io::stdout().into(),
            Self::Stderr(_) => io::stderr().into(),
            // File and pipe handles are shared by reference count; cloning
            // never issues a syscall and so cannot fail.
            Self::File(f) => Self::File(Arc::clone(f)),
            Self::PipeReader(r) => Self::PipeReader(Arc::clone(r)),
            Self::PipeWriter(w) => Self::PipeWriter(Arc::clone(w)),
            Self::Stream(s) => Self::Stream(s.clone_box()),
        }
    }
}

impl Display for OpenFile {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stdin(_) => write!(f, "stdin"),
            Self::Stdout(_) => write!(f, "stdout"),
            Self::Stderr(_) => write!(f, "stderr"),
            Self::File(_) => write!(f, "file"),
            Self::PipeReader(_) => write!(f, "pipe reader"),
            Self::PipeWriter(_) => write!(f, "pipe writer"),
            Self::Stream(_) => write!(f, "stream"),
        }
    }
}

impl OpenFile {
    /// Converts the open file into an `OwnedFd`. For shared file/pipe handles
    /// this materializes a real duplicate via `dup(2)` so the caller
    /// receives an independently owned descriptor.
    #[cfg(unix)] // ast-grep-ignore: platform-cfg-outside-sys -- OwnedFd is Unix-only
    pub(crate) fn try_clone_to_owned(self) -> Result<OwnedFd, error::Error> {
        use std::os::fd::AsFd as _;

        match self {
            Self::Stdin(f) => Ok(f.as_fd().try_clone_to_owned()?),
            Self::Stdout(f) => Ok(f.as_fd().try_clone_to_owned()?),
            Self::Stderr(f) => Ok(f.as_fd().try_clone_to_owned()?),
            Self::File(f) => Ok(f.as_fd().try_clone_to_owned()?),
            Self::PipeReader(r) => Ok(r.as_fd().try_clone_to_owned()?),
            Self::PipeWriter(w) => Ok(w.as_fd().try_clone_to_owned()?),
            Self::Stream(s) => s.try_clone_to_owned(),
        }
    }

    /// Borrows the open file as a `BorrowedFd`.
    ///
    /// # Errors
    ///
    /// Returns an error if the operation is not supported for the underlying
    /// file type.
    #[cfg(unix)] // ast-grep-ignore: platform-cfg-outside-sys -- BorrowedFd is Unix-only
    pub fn try_borrow_as_fd(&self) -> Result<BorrowedFd<'_>, error::Error> {
        use std::os::fd::AsFd as _;

        match self {
            Self::Stdin(f) => Ok(f.as_fd()),
            Self::Stdout(f) => Ok(f.as_fd()),
            Self::Stderr(f) => Ok(f.as_fd()),
            Self::File(f) => Ok(f.as_fd()),
            Self::PipeReader(r) => Ok(r.as_fd()),
            Self::PipeWriter(w) => Ok(w.as_fd()),
            Self::Stream(s) => s.try_borrow_as_fd(),
        }
    }

    pub(crate) fn is_dir(&self) -> bool {
        match self {
            Self::Stdin(_)
            | Self::Stdout(_)
            | Self::Stderr(_)
            | Self::PipeReader(_)
            | Self::PipeWriter(_)
            | Self::Stream(_) => false,
            Self::File(file) => file.metadata().is_ok_and(|m| m.is_dir()),
        }
    }

    /// Checks if the open file is associated with a terminal.
    #[must_use]
    pub fn is_terminal(&self) -> bool {
        match self {
            Self::Stdin(f) => f.is_terminal(),
            Self::Stdout(f) => f.is_terminal(),
            Self::Stderr(f) => f.is_terminal(),
            Self::File(f) => f.is_terminal(),
            Self::PipeReader(_) | Self::PipeWriter(_) | Self::Stream(_) => false,
        }
    }
}

impl From<Stdin> for OpenFile {
    /// Creates an `OpenFile` from standard input.
    fn from(stdin: Stdin) -> Self {
        Self::Stdin(stdin)
    }
}

impl From<Stdout> for OpenFile {
    /// Creates an `OpenFile` from standard output.
    fn from(stdout: Stdout) -> Self {
        Self::Stdout(stdout)
    }
}

impl From<Stderr> for OpenFile {
    /// Creates an `OpenFile` from standard error.
    fn from(stderr: Stderr) -> Self {
        Self::Stderr(stderr)
    }
}

impl From<File> for OpenFile {
    fn from(file: File) -> Self {
        Self::File(Arc::new(file))
    }
}

impl From<PipeReader> for OpenFile {
    fn from(reader: PipeReader) -> Self {
        Self::PipeReader(Arc::new(reader))
    }
}

impl From<PipeWriter> for OpenFile {
    fn from(writer: PipeWriter) -> Self {
        Self::PipeWriter(Arc::new(writer))
    }
}

impl TryFrom<OpenFile> for Stdio {
    type Error = error::Error;

    fn try_from(open_file: OpenFile) -> Result<Self, Self::Error> {
        // File and pipe handles are shared behind an `Arc`, so the descriptor
        // cannot be moved out; duplicate it to give the child an
        // independently owned descriptor. Duplication can fail (e.g.
        // under descriptor exhaustion), so the conversion is fallible and the
        // error is surfaced to the caller rather than silently
        // degrading the child's streams.
        match open_file {
            OpenFile::Stdin(_) | OpenFile::Stdout(_) | OpenFile::Stderr(_) => Ok(Self::inherit()),
            OpenFile::File(f) => Ok(f.try_clone()?.into()),
            OpenFile::PipeReader(r) => Ok(r.try_clone()?.into()),
            OpenFile::PipeWriter(w) => Ok(w.try_clone()?.into()),
            // Custom streams have no descriptor to hand to a child process.
            OpenFile::Stream(_) => Ok(Self::null()),
        }
    }
}

impl Read for OpenFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Stdin(f) => f.read(buf),
            Self::Stdout(_) => Err(io::Error::other(error::Failure::OpenFileNotReadable(
                "stdout",
            ))),
            Self::Stderr(_) => Err(io::Error::other(error::Failure::OpenFileNotReadable(
                "stderr",
            ))),
            // The handle is shared behind an `Arc`; read through a shared
            // reference (`&File` and `&PipeReader` both implement `Read`).
            Self::File(f) => f.as_ref().read(buf),
            Self::PipeReader(reader) => reader.as_ref().read(buf),
            Self::PipeWriter(_) => Err(io::Error::other(error::Failure::OpenFileNotReadable(
                "pipe writer",
            ))),
            Self::Stream(s) => s.read(buf),
        }
    }
}

impl Write for OpenFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Self::Stdin(_) => Err(io::Error::other(error::Failure::OpenFileNotWritable(
                "stdin",
            ))),
            Self::Stdout(f) => f.write(buf),
            Self::Stderr(f) => f.write(buf),
            // The handle is shared behind an `Arc`; write through a shared
            // reference (`&File` and `&PipeWriter` both implement `Write`).
            Self::File(f) => f.as_ref().write(buf),
            Self::PipeReader(_) => Err(io::Error::other(error::Failure::OpenFileNotWritable(
                "pipe reader",
            ))),
            Self::PipeWriter(writer) => writer.as_ref().write(buf),
            Self::Stream(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Stdin(_) | Self::PipeReader(_) => Ok(()),
            Self::Stdout(f) => f.flush(),
            Self::Stderr(f) => f.flush(),
            Self::File(f) => f.as_ref().flush(),
            Self::PipeWriter(writer) => writer.as_ref().flush(),
            Self::Stream(s) => s.flush(),
        }
    }
}
