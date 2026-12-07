//! The embedding snippet shown in the repository README.
//! `tests/it/readme_snippet.rs` checks that the README's copy matches the
//! marked region below, so the README can never show code that doesn't build.

use anyhow::Result;
use tokio::runtime::Builder;

async fn run() -> Result<()> {
    // readme:start
    let mut shell = shrub_core::Shell::builder().build().await?;

    let result = shell
        .run_string(
            r#"greet() { echo "Hello, $1!"; }; greet world"#,
            &shrub_core::SourceOrigin::default(),
            &shell.default_exec_params(),
        )
        .await?;

    assert!(result.is_success(), "the script exits with status 0");
    // readme:end
    Ok(())
}

fn main() -> Result<()> {
    let rt = Builder::new_multi_thread().enable_all().build()?;

    rt.block_on(run())
}
