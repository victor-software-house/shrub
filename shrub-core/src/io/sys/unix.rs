mod control;
mod host;
mod io;

pub use control::{commands, resource, signal};
pub use host::terminal;
pub(crate) use host::{env, network, users};
pub(crate) use io::fs;
pub use io::{async_pipe, fd, input, poll};
use nix::errno::Errno;

use crate::error;
pub(crate) use crate::sys::os_pipes as pipes;
pub(crate) use crate::sys::runtime::tokio_tasks as tasks;
pub use crate::sys::tokio_process as process;

/// Platform-specific errors.
#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
    /// A system error occurred.
    #[error("system error: {0}")]
    ErrnoError(#[from] Errno),
}

impl From<Errno> for error::Failure {
    fn from(err: Errno) -> Self {
        PlatformError::ErrnoError(err).into()
    }
}
