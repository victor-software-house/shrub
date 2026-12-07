//! The process counts checked before each program runs.

use std::fs;
use std::fs::File;
use std::os::fd::AsRawFd as _;
use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use ctl_fixture::{Root, suite};
use rstest::rstest;
use shrub_core::options::{PidsLimit, SpawnOptions};

use super::{new_shell, run};

/// A file standing in for a cgroup's `pids.current`, holding `content`.
fn pids_current(dir: &Root<'_>, name: &str, content: &str) -> Result<Arc<File>> {
    let path = dir.file(name, content);
    Ok(Arc::new(File::open(path)?))
}

/// Runs `touch` in a shell with `limits`, and returns its exit status and
/// whether the program ran.
async fn touch_with_pids_limits(dir: &Path, limits: Vec<PidsLimit>) -> Result<(u8, bool)> {
    let marker = dir.join("marker");
    let mut shell = new_shell(SpawnOptions {
        pids_limits: limits.into(),
        ..SpawnOptions::default()
    })
    .await?;

    let script = format!("/usr/bin/touch {}", marker.display());
    let result = run(&mut shell, &script).await?;
    Ok((u8::from(result.exit_code), marker.exists()))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_count_at_its_limit_runs_the_program() -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("count");
    let limits = vec![
        PidsLimit {
            current: pids_current(&dir, "session", "5\n")?,
            max: 5,
        },
        PidsLimit {
            current: pids_current(&dir, "total", "12")?,
            max: 20,
        },
    ];

    assert_eq!(touch_with_pids_limits(dir.path(), limits).await?, (0, true));

    Ok(())
}

#[rstest]
#[case::over_its_limit("6\n")]
#[case::not_a_number("max\n")]
#[case::empty("")]
#[case::negative("-1\n")]
#[tokio::test(flavor = "multi_thread")]
async fn a_count_over_its_limit_or_unreadable_fails_with_126_before_the_program(
    #[case] content: &str,
) -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("count");
    let limits = vec![
        PidsLimit {
            current: pids_current(&dir, "session", "1\n")?,
            max: 20,
        },
        PidsLimit {
            current: pids_current(&dir, "total", content)?,
            max: 5,
        },
    ];

    assert_eq!(
        touch_with_pids_limits(dir.path(), limits).await?,
        (126, false),
        "{content:?}"
    );

    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redirection_onto_a_count_descriptor_does_not_change_the_count_read() -> Result<()> {
    let suite = suite!();
    let dir = suite.scenario("count");
    let current = pids_current(&dir, "session", "6\n")?;
    let fd = current.as_raw_fd();
    let zero = dir.file("zero", "0\n");

    // The redirection reaches the child at the count descriptor's number.
    let out = dir.join("out");
    let mut plain = new_shell(SpawnOptions::default()).await?;
    let script = format!(
        "/bin/cat /dev/fd/{fd} {fd}<{} > {}",
        zero.display(),
        out.display()
    );
    assert!(run(&mut plain, &script).await?.is_success());
    assert_eq!(fs::read_to_string(&out)?, "0\n");

    // The check still reads the count, not the redirected file.
    let marker = dir.join("marker");
    let mut shell = new_shell(SpawnOptions {
        pids_limits: vec![PidsLimit { current, max: 5 }].into(),
        ..SpawnOptions::default()
    })
    .await?;
    let script = format!(
        "/usr/bin/touch {} {fd}<{}",
        marker.display(),
        zero.display()
    );
    let result = run(&mut shell, &script).await?;

    assert_eq!(u8::from(result.exit_code), 126);
    assert!(!marker.exists(), "the program ran over its limit");

    Ok(())
}
