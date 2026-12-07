//! Process management

use std::pin::Pin;
use std::process::Output;
use std::{fmt, io};

use futures::FutureExt;

use crate::{error, sys};

/// A waitable future that will yield the results of a child process's
/// execution.
pub(crate) type WaitableChildProcess =
    Pin<Box<dyn Future<Output = Result<Output, io::Error>> + Send + Sync>>;

/// Tracks a child process being awaited.
pub struct ChildProcess {
    /// A waitable future that will yield the results of a child process's
    /// execution.
    exec_future: WaitableChildProcess,
    /// If available, the process ID of the child.
    pid: Option<sys::process::ProcessId>,
    /// If available, the process group ID of the child.
    pgid: Option<sys::process::ProcessId>,
}

impl fmt::Debug for ChildProcess {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChildProcess")
            .field("pid", &self.pid)
            .field("pgid", &self.pgid)
            .finish_non_exhaustive()
    }
}

impl ChildProcess {
    /// Wraps a child process and its future.
    #[must_use]
    pub fn new(
        child: sys::process::Child,
        pid: Option<sys::process::ProcessId>,
        group_id: Option<sys::process::ProcessId>,
    ) -> Self {
        Self {
            exec_future: Box::pin(child.wait_with_output()),
            pid,
            pgid: group_id,
        }
    }

    /// Returns the process's ID.
    #[must_use]
    pub const fn pid(&self) -> Option<sys::process::ProcessId> {
        self.pid
    }

    /// Returns the process's group ID.
    #[must_use]
    pub const fn pgid(&self) -> Option<sys::process::ProcessId> {
        self.pgid
    }

    /// Waits for the process to exit.
    ///
    /// # Errors
    ///
    /// Returns [`error::ErrorKind::PlatformError`] or
    /// [`error::ErrorKind::IoError`] if registering the signal listeners,
    /// checking for a stopped child, or waiting on the child fails.
    pub async fn wait(&mut self) -> Result<ProcessWaitResult, error::Error> {
        let mut sigtstp = sys::signal::tstp_signal_listener()?;
        let mut sigchld = sys::signal::chld_signal_listener()?;

        // The child may have stopped before there were listeners to hear about
        // it (e.g., straight after `fg` resumed it).
        if let Some(pid) = self.pid
            && sys::signal::poll_for_stopped_child(pid)?
        {
            return Ok(ProcessWaitResult::Stopped);
        }

        loop {
            tokio::select! {
                output = &mut self.exec_future => {
                    break Ok(ProcessWaitResult::Completed(output?))
                },
                // Only this child's stop counts: another wait may be under way at the same time
                // (e.g., a background job's), for a child of its own, and the terminal's stop
                // may reach the shell without stopping this child.
                _ = sigtstp.recv() => {
                    if self.poll_for_stop()? {
                        break Ok(ProcessWaitResult::Stopped);
                    }
                },
                _ = sigchld.recv() => {
                    if self.poll_for_stop()? {
                        break Ok(ProcessWaitResult::Stopped);
                    }
                },
                _ = sys::signal::await_ctrl_c() => {
                    // SIGINT got thrown. Handle it and continue looping. The child should
                    // have received it as well, and either handled it or ended up getting
                    // terminated (in which case we'll see the child exit).
                },
            }
        }
    }

    /// Returns whether the process has stopped, consuming its stop status.
    fn poll_for_stop(&self) -> Result<bool, error::Error> {
        self.pid
            .map_or(Ok(false), sys::signal::poll_for_stopped_children)
    }

    pub(crate) fn poll(&mut self) -> Option<Result<Output, error::Error>> {
        let checkable_future = &mut self.exec_future;
        checkable_future
            .now_or_never()
            .map(|result| result.map_err(Into::into))
    }
}

/// Represents the result of waiting for an executing process.
#[derive(Debug)]
pub enum ProcessWaitResult {
    /// The process completed.
    Completed(Output),
    /// The process stopped and has not yet completed.
    Stopped,
}
