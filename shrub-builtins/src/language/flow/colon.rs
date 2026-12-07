use shrub_core::{ExecutionResult, builtins, error};

/// No-op command.
pub(crate) struct ColonCommand {}

impl builtins::SimpleCommand for ColonCommand {
    fn get_content(
        _name: &str,
        content_type: builtins::HelpFormat,
        _options: &builtins::ContentOptions,
    ) -> Result<String, shrub_core::Error> {
        match content_type {
            builtins::HelpFormat::DetailedHelp => {
                Ok("Null command; always returns success.".into())
            }
            builtins::HelpFormat::ShortUsage => Ok(":: :".into()),
            builtins::HelpFormat::ShortDescription => Ok(": - Null command".into()),
            builtins::HelpFormat::ManPage => error::unimp("man page not yet implemented"),
        }
    }

    fn execute<SE: shrub_core::ShellExtensions, I: Iterator<Item = S>, S: AsRef<str>>(
        _context: shrub_core::ExecutionContext<'_, SE>,
        _args: I,
    ) -> Result<ExecutionResult, shrub_core::Error> {
        Ok(ExecutionResult::success())
    }
}
