//! Anonymous pipes backed by the operating system.

use std::io::PipeReader;
pub(crate) use std::io::pipe;

use crate::error;

/// Asks the operating system for a buffer of `size` bytes for the pipe that
/// `reader` reads from.
///
/// On Linux and Android this sets the pipe's size with `F_SETPIPE_SZ`. On
/// other platforms it does nothing and returns `Ok(())`.
///
/// # Errors
///
/// [`crate::error::Failure::InputTooLarge`] if `size` does not fit in an
/// `i32`, or the system error if the kernel refuses the size.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn request_buffer_size(reader: &PipeReader, size: usize) -> Result<(), error::Error> {
    use std::os::fd::AsFd as _;

    use nix::fcntl::{self, FcntlArg};

    let len =
        i32::try_from(size).map_err(|_err| error::Error::from(error::Failure::InputTooLarge))?;
    fcntl::fcntl(reader.as_fd(), FcntlArg::F_SETPIPE_SZ(len))?;
    Ok(())
}

/// Asks the operating system for a buffer of `size` bytes for the pipe that
/// `reader` reads from.
///
/// Only Linux and Android let a program set a pipe's size, so here this does
/// nothing and returns `Ok(())`.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the Linux and Android version fails when the kernel refuses the size"
)]
pub(crate) const fn request_buffer_size(
    _reader: &PipeReader,
    _size: usize,
) -> Result<(), error::Error> {
    Ok(())
}
