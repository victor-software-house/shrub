use std::panic;
use std::sync::mpsc;
use std::time::Duration;

use super::*;

/// How long a test task waits for the test to signal it.
const TIMEOUT: Duration = Duration::from_secs(10);

/// Returns whether `result` is the error for a task that didn't finish.
fn is_task_error<T>(result: &Result<T, error::Error>) -> bool {
    result
        .as_ref()
        .is_err_and(|err| matches!(err.failure(), error::Failure::TaskError(_)))
}

/// Unwinds the way a panic does, without printing a panic message.
fn unwind() {
    panic::resume_unwind(Box::new("task unwound"));
}

#[tokio::test]
async fn spawn_yields_the_tasks_output() -> Result<(), error::Error> {
    assert_eq!(spawn(async { 42 }).await?, 42);
    Ok(())
}

#[tokio::test]
async fn spawn_yields_a_task_error_if_the_task_panics() {
    assert!(is_task_error(&spawn(async { unwind() }).await));
}

#[tokio::test]
async fn spawn_blocking_yields_the_tasks_output() -> Result<(), error::Error> {
    assert_eq!(spawn_blocking(async { 42 }).await.await?, 42);
    Ok(())
}

#[tokio::test]
async fn spawn_blocking_yields_a_task_error_if_the_task_panics() {
    assert!(is_task_error(
        &spawn_blocking(async { unwind() }).await.await
    ));
}

/// A task that blocks its thread mustn't keep the caller from going on: the
/// task here blocks until the caller signals it.
#[tokio::test]
async fn spawn_blocking_does_not_hold_up_the_caller() -> Result<(), error::Error> {
    let (sender, receiver) = mpsc::channel();
    let task = spawn_blocking(async move { receiver.recv_timeout(TIMEOUT).is_ok() }).await;

    // If the task held up the caller, it has given up by now and dropped
    // the receiver, so this fails and so does the assertion below.
    let _ = sender.send(());
    assert!(task.await?, "the task should have been signaled");

    Ok(())
}
