//! Tasks the shell runs concurrently with itself.

use std::collections::HashMap;
use std::fmt;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll};

use futures::FutureExt as _;
use futures::future::{AbortHandle, Abortable, Aborted};
use tokio::sync::Notify;

use crate::{error, sys};

/// A future that yields a task's output when it finishes.
type TaskFuture<T> = Pin<Box<dyn Future<Output = Result<T, error::Error>> + Send + Sync>>;

/// Tracks a task started on the shell's behalf. Awaiting it yields the task's
/// output, or an error if the task couldn't run to completion (e.g., it
/// panicked).
///
/// Dropping the handle doesn't stop the task.
pub struct TaskHandle<T> {
    future: TaskFuture<T>,
}

impl<T> fmt::Debug for TaskHandle<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TaskHandle").finish_non_exhaustive()
    }
}

impl<T> TaskHandle<T> {
    /// Tracks a task through a future that yields its output when it finishes.
    ///
    /// # Arguments
    ///
    /// * `future` - The future to await for the task's output.
    pub(crate) fn from_future(
        future: impl Future<Output = Result<T, error::Error>> + Send + Sync + 'static,
    ) -> Self {
        Self {
            future: Box::pin(future),
        }
    }
}

impl<T> Future for TaskHandle<T> {
    type Output = Result<T, error::Error>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        self.future.as_mut().poll(cx)
    }
}

/// Every task a shell and its subshells start.
///
/// The tasks are background jobs, coprocesses, pipeline stages, and command
/// and process substitutions. An embedder that stops a command takes the
/// handle before running it, then aborts its tasks and waits for them, so the
/// command starts nothing more: dropping the command's future stops only its
/// foreground part, and its tasks run on.
///
/// A subshell shares its parent's handle, so aborting it reaches nested
/// tasks too; [`crate::Shell::fork_state`] gives the copy a handle of its own.
#[derive(Clone, Debug, Default)]
pub struct ShellTasks {
    inner: Arc<TasksInner>,
}

#[derive(Debug, Default)]
struct TasksInner {
    state: Mutex<TasksState>,
    idle: Notify,
}

#[derive(Debug, Default)]
struct TasksState {
    /// Set by [`ShellTasks::abort_and_wait`]: a task started afterwards ends
    /// before it runs.
    aborted: bool,
    /// The abort handle of each task that has not ended, by id.
    running: HashMap<u64, AbortHandle>,
    next_id: u64,
}

impl ShellTasks {
    /// Starts running `future` concurrently with the caller, as one of these
    /// tasks.
    pub(crate) fn spawn<F>(&self, future: F) -> TaskHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        sys::tasks::spawn(self.track(future)).flatten_aborted()
    }

    /// Starts running `future`, which may block the thread it runs on, as one
    /// of these tasks, on a thread of its own so the caller's thread stays
    /// free; a builtin that walks a file system runs its walk here. Like every
    /// task, it is aborted with the others.
    pub fn spawn_blocking<F>(
        &self,
        future: F,
    ) -> impl Future<Output = TaskHandle<F::Output>> + use<F>
    where
        F: Future + Send + 'static,
        F::Output: Send + Sync + 'static,
    {
        sys::tasks::spawn_blocking(self.track(future)).map(TaskHandle::flatten_aborted)
    }

    /// Aborts every task still running, whose future is dropped at its next
    /// await, and every one started later, before it runs. It does not wait
    /// for them: a task inside a blocking call ends when the call returns.
    ///
    /// The abort is final, which is what keeps a stopped command from
    /// starting anything more: a shell sharing these tasks can run no task
    /// afterwards. Abort the tasks of a [`crate::Shell::fork_state`] copy.
    pub fn abort(&self) {
        let mut state = self.inner.lock();
        state.aborted = true;
        for handle in state.running.values() {
            handle.abort();
        }
    }

    /// Aborts these tasks at once, as [`Self::abort`] does, and completes
    /// once each running one has ended, so none starts anything more.
    pub fn abort_and_wait(&self) -> impl Future<Output = ()> + Send + 'static {
        self.abort();
        let inner = Arc::clone(&self.inner);
        async move {
            loop {
                let idle = inner.idle.notified();
                if inner.lock().running.is_empty() {
                    return;
                }
                idle.await;
            }
        }
    }

    /// `future`, ended at once when these tasks are aborted, and counted as
    /// running from now until it ends or is dropped.
    fn track<F: Future>(
        &self,
        future: F,
    ) -> impl Future<Output = Result<F::Output, Aborted>> + use<F> {
        let (handle, registration) = AbortHandle::new_pair();
        let id = {
            let mut state = self.inner.lock();
            if state.aborted {
                handle.abort();
            }
            let id = state.next_id;
            state.next_id += 1;
            state.running.insert(id, handle);
            id
        };
        let ended = Ended {
            inner: Arc::clone(&self.inner),
            id,
        };
        async move {
            let _ended = ended;
            Abortable::new(future, registration).await
        }
    }
}

impl TasksInner {
    /// The state's lock. A task that panicked under it left the state as
    /// it was, whole, so a poisoned lock is taken as it is.
    fn lock(&self) -> MutexGuard<'_, TasksState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Removes a task from the running ones when its future ends or is dropped.
struct Ended {
    inner: Arc<TasksInner>,
    id: u64,
}

impl Drop for Ended {
    fn drop(&mut self) {
        let mut state = self.inner.lock();
        state.running.remove(&self.id);
        if state.running.is_empty() {
            self.inner.idle.notify_waiters();
        }
    }
}

impl<T> TaskHandle<Result<T, Aborted>> {
    /// The task's output, with an abort as the task's error.
    fn flatten_aborted(self) -> TaskHandle<T>
    where
        T: Send + 'static,
    {
        TaskHandle::from_future(self.map(|result| {
            result.and_then(|output| {
                output.map_err(|aborted| error::Failure::TaskError(Box::new(aborted)).into())
            })
        }))
    }
}

#[cfg(test)]
#[expect(clippy::panic_in_result_fn, reason = "assertions in a fallible test")]
mod tests;
