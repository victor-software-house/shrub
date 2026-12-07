//! Pipes, file descriptors, files, terminal input, and polling.

#[cfg(windows)]
pub mod async_pipe;
pub mod fd;
pub(crate) mod fs;
pub mod input;
pub mod poll;
