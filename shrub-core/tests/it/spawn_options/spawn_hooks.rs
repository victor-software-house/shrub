//! The guard held across each spawn and the observer that sees each process.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use ctl_fixture::suite;
use shrub_core::options::{SpawnOptions, SpawnedProcess};
use tokio::time;

use super::{new_shell, run};

/// How long the background process of a script may take to start and write
/// its pid.
const BACKGROUND_WAIT: Duration = Duration::from_secs(10);

fn pids(path: &Path) -> Result<Vec<i32>> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    Ok(text.lines().map(str::parse).collect::<Result<_, _>>()?)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_observer_sees_every_external_process_with_its_pid() -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("pids");
    let file = dir.join("pids");
    let seen: Arc<Mutex<Vec<SpawnedProcess>>> = Arc::default();
    let mut shell = new_shell(SpawnOptions {
        on_spawn: Some(Arc::new({
            let seen = Arc::clone(&seen);
            move |process| seen.lock().expect("the list's lock").push(process)
        })),
        ..SpawnOptions::default()
    })
    .await?;

    // An assignment, which starts no process, then one plain command, a
    // pipeline of two and a background job: four processes, each printing
    // its own pid.
    let script = format!(
        "unused=1; \
         /bin/sh -c 'echo $$' >> {file}; \
         /bin/sh -c 'echo $$' >> {file} | /bin/sh -c 'echo $$ >> {file}'; \
         /bin/sh -c 'echo $$' >> {file} &",
        file = file.display(),
    );
    let result = run(&mut shell, &script).await?;
    assert!(result.is_success());

    let began = Instant::now();
    while pids(&file)?.len() < 4 && began.elapsed() < BACKGROUND_WAIT {
        time::sleep(Duration::from_millis(10)).await;
    }
    let mut printed = pids(&file)?;
    let mut observed: Vec<i32> = seen
        .lock()
        .expect("the list's lock")
        .iter()
        .map(|process| process.pid)
        .collect();
    printed.sort_unstable();
    observed.sort_unstable();
    assert_eq!(printed.len(), 4);
    assert_eq!(observed, printed);

    Ok(())
}

/// What a test's hooks saw, in order.
type Events = Arc<Mutex<Vec<&'static str>>>;

/// Pushes `dropped` to the events when the shell drops it.
struct Guard(Events);

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.lock().expect("the events' lock").push("dropped");
    }
}

/// Spawn options whose hooks record into `events`: `before` and a
/// [`Guard`] from `before_spawn`, `spawned` from `on_spawn`.
fn recording(events: &Events) -> SpawnOptions {
    SpawnOptions {
        before_spawn: Some(Arc::new({
            let events = Arc::clone(events);
            move || {
                events.lock().expect("the events' lock").push("before");
                Box::new(Guard(Arc::clone(&events)))
            }
        })),
        on_spawn: Some(Arc::new({
            let events = Arc::clone(events);
            move |_| events.lock().expect("the events' lock").push("spawned")
        })),
        ..SpawnOptions::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_spawn_guard_is_held_until_the_observer_returns() -> Result<()> {
    let events = Events::default();
    let mut shell = new_shell(recording(&events)).await?;

    let result = run(&mut shell, "/bin/sh -c true").await?;

    assert!(result.is_success());
    assert_eq!(
        *events.lock().expect("the events' lock"),
        ["before", "spawned", "dropped"]
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn the_spawn_guard_is_dropped_when_the_spawn_fails() -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("spawn");
    let events = Events::default();
    let mut shell = new_shell(recording(&events)).await?;

    // A name with a path separator skips the path search, so the shell
    // spawns it, and the spawn fails because no such program exists.
    let missing = dir.join("missing");
    let result = run(&mut shell, &missing.display().to_string()).await?;

    assert!(!result.is_success());
    assert_eq!(
        *events.lock().expect("the events' lock"),
        ["before", "dropped"]
    );
    Ok(())
}
