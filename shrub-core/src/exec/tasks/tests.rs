use std::future::pending;
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::task;

use super::*;

/// A running task ends at its next await once its tasks are aborted, and
/// the abort completes only after it has; a task started afterwards
/// never runs.
#[tokio::test]
async fn abort_and_wait_ends_running_tasks_and_refuses_later_ones() {
    let tasks = ShellTasks::default();
    let ticks = Arc::new(AtomicU64::new(0));
    let running = tasks.spawn({
        let ticks = Arc::clone(&ticks);
        async move {
            while ticks.fetch_add(1, Ordering::SeqCst) < u64::MAX {
                task::yield_now().await;
            }
        }
    });
    while ticks.load(Ordering::SeqCst) == 0 {
        task::yield_now().await;
    }

    tasks.abort_and_wait().await;
    let seen = ticks.load(Ordering::SeqCst);
    task::yield_now().await;
    assert_eq!(
        ticks.load(Ordering::SeqCst),
        seen,
        "the task ticked after the abort"
    );
    assert!(running.await.is_err(), "an aborted task yields an error");

    let ran = Arc::new(AtomicU64::new(0));
    let later = tasks.spawn({
        let ran = Arc::clone(&ran);
        async move {
            ran.fetch_add(1, Ordering::SeqCst);
        }
    });
    assert!(later.await.is_err(), "a task started after the abort ends");
    assert_eq!(
        ran.load(Ordering::SeqCst),
        0,
        "a task started after the abort never runs"
    );
}

/// `abort` returns at once; the running task ends at its next await, and
/// a task started afterwards never runs.
#[tokio::test]
async fn abort_ends_running_tasks_without_waiting() {
    let tasks = ShellTasks::default();
    let running = tasks.spawn(pending::<()>());
    tasks.abort();
    assert!(running.await.is_err(), "the running task ends");

    let ran = Arc::new(AtomicU64::new(0));
    let later = tasks.spawn({
        let ran = Arc::clone(&ran);
        async move {
            ran.fetch_add(1, Ordering::SeqCst);
        }
    });
    assert!(later.await.is_err(), "a task started after the abort ends");
    assert_eq!(
        ran.load(Ordering::SeqCst),
        0,
        "a task started after the abort never runs"
    );
}

/// Aborting tasks that are all done completes at once.
#[tokio::test]
async fn abort_and_wait_with_nothing_running_completes() -> Result<(), error::Error> {
    let tasks = ShellTasks::default();
    assert_eq!(tasks.spawn(async { 7 }).await?, 7);
    tasks.abort_and_wait().await;
    Ok(())
}
