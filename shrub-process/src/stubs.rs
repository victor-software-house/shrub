//! The child setup where no step can run between the fork and `exec`: a
//! request that asks for one fails, so no process runs without the setup it
//! was meant to have.

use std::ffi::CStr;
use std::io;
use std::process::Command;
#[cfg(not(windows))]
use std::process::{self, ExitStatus, Output};

#[cfg(windows)]
use tokio::process::{self, Child};

use crate::{Error, Spawn};

/// The command for `request`.
pub(crate) fn command(request: &mut Spawn) -> Result<Command, Error> {
    let options = &request.options;
    if options.cgroup_procs.is_some() {
        return Err(Error::Unsupported("joining a cgroup"));
    }
    if !options.pids_limits.is_empty() {
        return Err(Error::Unsupported("checking process counts"));
    }
    if options.open_file_limit.is_some() {
        return Err(Error::Unsupported("setting an open-file limit"));
    }
    if options.process_limit.is_some() {
        return Err(Error::Unsupported("setting a process limit"));
    }
    // `argv[0]`, the process group and the terminal are Unix's; elsewhere
    // the child runs as the platform starts it.
    Ok(request.base_command())
}

/// Spawns `command` on tokio's process driver.
#[cfg(windows)]
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "the parameter is the value of the request's kill-on-drop setting, passed on to tokio"
)]
pub(crate) fn spawn(command: Command, kill_on_drop: bool) -> io::Result<Child> {
    let mut command = process::Command::from(command);
    command.kill_on_drop(kill_on_drop);
    command.spawn()
}

/// Spawns `command`; there is no kill on drop here.
#[cfg(not(windows))]
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "the parameter is the value of the request's kill-on-drop setting, which the Unix and Windows twins pass on to tokio"
)]
pub(crate) fn spawn(mut command: Command, _kill_on_drop: bool) -> io::Result<Child> {
    Ok(Child {
        inner: command.spawn()?,
    })
}

/// Refuses: this platform cannot replace a process.
pub(crate) fn exec(_command: Command) -> Error {
    Error::Unsupported("replacing the process")
}

/// Whether nothing exists at `path`. No command joins a cgroup here, so a
/// spawn never fails for a missing `cgroup.procs` file.
pub(crate) const fn is_missing(_path: &CStr) -> bool {
    false
}

/// A started child, where tokio has no process driver.
#[cfg(not(windows))]
#[derive(Debug)]
pub struct Child {
    inner: process::Child,
}

#[cfg(not(windows))]
impl Child {
    /// The child's process id, which this platform does not report.
    #[must_use]
    #[expect(
        clippy::unused_self,
        reason = "matches tokio's `Child::id`, the Unix and Windows twin, which reads the id from `self`"
    )]
    pub const fn id(&self) -> Option<u32> {
        None
    }

    /// Waits for the child to exit.
    ///
    /// # Errors
    ///
    /// The I/O error from waiting on the child.
    #[expect(
        clippy::unused_async,
        clippy::unused_async_trait_impl,
        reason = "matches the signature of tokio's Child"
    )]
    pub async fn wait(&mut self) -> io::Result<ExitStatus> {
        self.inner.wait()
    }

    /// Waits for the child to exit and collects its output.
    ///
    /// # Errors
    ///
    /// The I/O error from waiting on the child or collecting its output.
    #[expect(
        clippy::unused_async,
        clippy::unused_async_trait_impl,
        reason = "matches the signature of tokio's Child"
    )]
    pub async fn wait_with_output(self) -> io::Result<Output> {
        self.inner.wait_with_output()
    }
}
