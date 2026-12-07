//! Helpers shared by the completion tests.

use std::env;
use std::iter::empty;
use std::ops::Range;
use std::path::PathBuf;

use anyhow::Result;
use shrub_builtins::ShellBuilderExt;
use shrub_core::completion::Completions;

/// Returns each candidate in `completions`.
pub(crate) fn candidate_texts(completions: &Completions) -> Vec<String> {
    completions.candidates.clone()
}

/// Returns the range of the line that the only candidate in `completions`
/// replaces.
pub(crate) fn replaced_range(completions: &Completions) -> Result<Range<usize>> {
    match completions.candidates.as_slice() {
        [_] => {
            let start = completions.insertion_index;
            Ok(start..start + completions.delete_count)
        }
        candidates => Err(anyhow::anyhow!(
            "expected one candidate, got {candidates:?}"
        )),
    }
}

/// A shell to complete in, with a temporary working directory.
pub(crate) struct TestShell {
    pub(crate) shell: shrub_core::Shell,
    pub(crate) temp_dir: assert_fs::TempDir,
}

const DEFAULT_BASH_COMPLETION_SCRIPT: &str = "/usr/share/bash-completion/bash_completion";

impl TestShell {
    /// Returns a shell with native completion only.
    pub(crate) async fn new() -> Result<Self> {
        let mut shell = shrub_core::Shell::builder()
            .profile(shrub_core::ProfileLoadBehavior::Skip)
            .rc(shrub_core::RcLoadBehavior::Skip)
            .default_builtins(shrub_builtins::BuiltinSet::BashMode)
            // Don't leave external commands running when a test drops a completion.
            .kill_external_commands_on_drop(true)
            .build()
            .await?;

        let temp_dir = assert_fs::TempDir::new()?;
        shell.set_working_dir(temp_dir.path())?;

        Ok(Self { shell, temp_dir })
    }

    /// Returns a shell with bash-completion loaded.
    pub(crate) async fn with_bash_completion() -> Result<Self> {
        let mut test_shell = Self::new().await?;

        let exec_params = test_shell.shell.default_exec_params();
        let source_result = test_shell
            .shell
            .source_script(
                Self::find_bash_completion_script()?.as_path(),
                empty::<String>(),
                &exec_params,
            )
            .await?;
        if !source_result.is_success() {
            return Err(anyhow::anyhow!("failed to source bash completion script"));
        }

        Ok(test_shell)
    }

    fn find_bash_completion_script() -> Result<PathBuf> {
        // See if an environmental override was provided.
        let script_path = env::var("BASH_COMPLETION_PATH").map_or_else(
            |_| PathBuf::from(DEFAULT_BASH_COMPLETION_SCRIPT),
            PathBuf::from,
        );

        if script_path.exists() {
            Ok(script_path)
        } else {
            Err(anyhow::anyhow!(
                "bash completion script not found: {}",
                script_path.display()
            ))
        }
    }

    /// Completes `line` at `pos`.
    pub(crate) async fn complete(&mut self, line: &str, pos: usize) -> Result<Completions> {
        Ok(self.shell.complete(line, pos).await?)
    }

    /// Completes `input` at its `|`, which marks the cursor (or at its end, if
    /// it has none).
    pub(crate) async fn complete_at_marker(&mut self, input: &str) -> Result<Completions> {
        let cursor = input.find('|').unwrap_or(input.len());
        let line = input.replacen('|', "", 1);
        self.complete(&line, cursor).await
    }

    /// Completes `line` at its end.
    pub(crate) async fn complete_end_of_line_full(&mut self, line: &str) -> Result<Completions> {
        self.complete(line, line.len()).await
    }

    /// Completes `line` at its end, returning the text of each candidate.
    pub(crate) async fn complete_end_of_line(&mut self, line: &str) -> Result<Vec<String>> {
        let completions = self.complete_end_of_line_full(line).await?;
        Ok(candidate_texts(&completions))
    }

    pub(crate) async fn run(&mut self, script: &str) -> Result<()> {
        let exec_params = self.shell.default_exec_params();
        self.shell
            .run_string(
                script.to_owned(),
                &shrub_core::SourceOrigin::default(),
                &exec_params,
            )
            .await?;
        Ok(())
    }

    pub(crate) fn get_var(&self, name: &str) -> Option<String> {
        self.shell
            .env()
            .get(name)
            .map(|(_, v)| v.value().to_cow_str(&self.shell).into_owned())
    }

    pub(crate) fn set_var(&mut self, name: &str, value: &str) -> Result<()> {
        self.shell
            .env_mut()
            .set_global(name, shrub_core::ShellVariable::new(value))?;
        Ok(())
    }
}
