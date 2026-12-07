use std::io;
use std::io::{BufRead, IsTerminal, Write};

use crate::editing::completeness;
use crate::input_backend::{InteractivePrompt, ReadResult};
use crate::{InputBackend, ShellError};

/// Represents a minimal shell input backend, capable of taking commands from
/// standard input.
#[derive(Debug, Default)]
pub struct MinimalInputBackend;

impl InputBackend for MinimalInputBackend {
    #[expect(
        clippy::unused_async_trait_impl,
        reason = "this backend reads synchronously; the trait is async for those that don't"
    )]
    async fn read_line(
        &mut self,
        shell: &crate::ShellRef<impl shrub_core::ShellExtensions>,
        prompt: InteractivePrompt,
    ) -> Result<ReadResult, ShellError> {
        let stdin = io::stdin();
        let prompt = stdin.is_terminal().then_some(&prompt);

        Self::read_program_from(shell, prompt, &mut stdin.lock(), &mut io::stderr())
    }
}

impl MinimalInputBackend {
    /// Reads lines from the given reader until they form a complete shell
    /// program. Compound commands, here documents, and backslash
    /// continuations all span lines, so a single line is often not a
    /// program on its own.
    ///
    /// # Arguments
    ///
    /// * `shell_ref` - The shell whose parsing options decide when input is
    ///   complete.
    /// * `prompt` - The prompt to display, or `None` to display nothing.
    /// * `reader` - The source to read lines from.
    /// * `writer` - Where prompts are written.
    fn read_program_from<R: BufRead, W: Write>(
        shell_ref: &crate::ShellRef<impl shrub_core::ShellExtensions>,
        prompt: Option<&InteractivePrompt>,
        reader: &mut R,
        writer: &mut W,
    ) -> Result<ReadResult, ShellError> {
        let mut result = String::new();

        loop {
            if let Some(prompt) = prompt {
                let to_display =
                    if result.is_empty() { &prompt.prompt } else { &prompt.continuation_prompt };

                write!(writer, "{to_display}")?;
                writer.flush()?;
            }

            // Nothing more is coming; run what we have and let the parser
            // complain if it's still incomplete.
            let Some(line) = Self::read_input_line(reader)? else {
                break;
            };

            result.push_str(line.as_str());

            if !completeness::needs_more_input(shell_ref, result.as_str()) {
                break;
            }
        }

        if result.is_empty() {
            Ok(ReadResult::Eof)
        } else {
            Ok(ReadResult::Input(result))
        }
    }

    /// Reads a single line, returning `None` at end of input.
    fn read_input_line<R: BufRead>(reader: &mut R) -> Result<Option<String>, ShellError> {
        let mut input = String::new();
        let bytes_read = reader
            .read_line(&mut input)
            .map_err(ShellError::InputError)?;

        Ok((bytes_read > 0).then_some(input))
    }
}

#[cfg(test)]
mod tests;
