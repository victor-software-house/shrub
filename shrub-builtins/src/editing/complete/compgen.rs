//! The `compgen` builtin, which prints the completions a spec generates.

use std::io::Write;

use clap::Parser;
use shrub_core::{ExecutionResult, builtins};

use super::CommonCompleteCommandArgs;

/// Generate command completions.
#[derive(Parser)]
pub(crate) struct CompGenCommand {
    #[clap(flatten)]
    common_args: CommonCompleteCommandArgs,

    // N.B. The word can only start with a hyphen if it's after a --.
    word: Option<String>,
}

impl builtins::Command for CompGenCommand {
    type Error = shrub_core::Error;

    async fn execute<SE: shrub_core::ShellExtensions>(
        &self,
        context: shrub_core::ExecutionContext<'_, SE>,
    ) -> Result<ExecutionResult, Self::Error> {
        let spec = self.common_args.create_spec();
        let word = self.word.as_deref().unwrap_or_default();
        let candidates = spec.generate(context.shell, word).await?;

        // We are expected to return 1 if there are no candidates, even if no
        // errors occurred along the way.
        if candidates.is_empty() {
            return Ok(ExecutionResult::general_error());
        }

        for candidate in candidates {
            writeln!(context.stdout(), "{candidate}")?;
        }

        Ok(ExecutionResult::success())
    }
}
