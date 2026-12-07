//! Tasks run on tokio's runtime.

use std::future;

use futures::FutureExt as _;
use tokio::runtime::Handle;
use tokio::task;
use tokio::task::JoinError;

use crate::error;
use crate::tasks::TaskHandle;

/// Starts running a future concurrently with the caller.
///
/// # Arguments
///
/// * `future` - The future to run.
pub(crate) fn spawn<F>(future: F) -> TaskHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    TaskHandle::from_future(tokio::spawn(future).map(|r| r.map_err(join_error)))
}

/// Starts running a future that may block the thread it runs on (e.g., with
/// synchronous I/O) on a thread of its own, so it doesn't hold up the caller.
/// The returned future yields the task's handle once the caller may go on,
/// which here is right away.
///
/// This isn't an `async fn`, so the caller's future doesn't have to make room
/// for `future`.
///
/// # Arguments
///
/// * `future` - The future to run.
pub(crate) fn spawn_blocking<F>(future: F) -> impl Future<Output = TaskHandle<F::Output>>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    let handle = task::spawn_blocking(move || Handle::current().block_on(future));
    let task = TaskHandle::from_future(handle.map(|r| r.map_err(join_error)));
    future::ready(task)
}

fn join_error(err: JoinError) -> error::Error {
    error::Failure::TaskError(Box::new(err)).into()
}

#[cfg(test)]
#[expect(clippy::panic_in_result_fn, reason = "assertions in a fallible test")]
mod tests;
