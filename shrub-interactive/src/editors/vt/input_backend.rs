use std::sync::Arc;
use std::{fmt, io};

use super::display::style::Style;
use super::line_reader::LineReader;
use super::terminal::{RawMode, StdTerminal, Terminal};
use crate::input_backend::{InteractivePrompt, ReadResult};
use crate::{InputBackend, ShellError};

/// An input backend with readline-style line editing, history, and completion.
///
/// It talks to the terminal purely through bytes: it decodes keys from standard
/// input and draws on standard error, with VT100-style escape sequences or, in
/// the basic style ([`Self::with_basic_style`]), with backspaces alone. It
/// needs no terminal library, so it works wherever the terminal understands
/// those sequences, including hosts where the shell can't control the terminal
/// through the platform and instead supplies a [`Terminal`] of its own.
///
/// Its default terminal, [`StdTerminal`], works only on Unix: the Windows
/// console sends keys as bytes only in a mode that it doesn't set, and WASI has
/// no raw mode. Elsewhere, reading a line from a terminal fails, unless the
/// host supplies a [`Terminal`] that can switch to raw mode.
///
/// Key bindings start as readline's Emacs-mode defaults, and can be changed
/// with `bind`: keys and sequences of keys can be bound to readline functions
/// (those it performs), to shell commands (`bind -x`, with the line being
/// edited available in `READLINE_LINE` and `READLINE_POINT`), and to macros;
/// see [`Self::install_key_bindings`].
pub struct VtInputBackend<T: Terminal = StdTerminal> {
    terminal: T,
    reader: LineReader,
}

impl<T: Terminal> fmt::Debug for VtInputBackend<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VtInputBackend").finish_non_exhaustive()
    }
}

impl Default for VtInputBackend<StdTerminal> {
    fn default() -> Self {
        Self::new(StdTerminal::default())
    }
}

impl<T: Terminal> VtInputBackend<T> {
    /// Returns a new backend that edits on the given terminal.
    ///
    /// # Arguments
    ///
    /// * `terminal` - The terminal to edit on.
    pub fn new(terminal: T) -> Self {
        Self {
            terminal,
            reader: LineReader::default(),
        }
    }

    /// Has this backend draw and respond to Tab in a way that's simple for
    /// programs that drive the shell (e.g., test harnesses) to follow: the line
    /// is drawn with backspaces alone, so a line that wraps across rows
    /// isn't redrawn correctly; ambiguous completions are listed straight
    /// away, one per line; and the bell never rings.
    #[must_use]
    pub const fn with_basic_style(mut self) -> Self {
        self.reader.style = Style::Basic;
        self
    }

    /// Makes this backend the keeper of `shell`'s key bindings, so that
    /// bindings made with `bind` (e.g., in startup files) take effect while
    /// it reads input. Call this before running any of the shell's startup
    /// files.
    ///
    /// # Arguments
    ///
    /// * `shell` - The shell whose key bindings this backend should keep.
    pub fn install_key_bindings(
        &self,
        shell: &mut shrub_core::Shell<impl shrub_core::ShellExtensions>,
    ) {
        let bindings = Arc::clone(&self.reader.bindings);
        shell.set_key_bindings(Some(bindings));
    }
}

impl<T: Terminal> InputBackend for VtInputBackend<T> {
    async fn read_line(
        &mut self,
        shell: &crate::ShellRef<impl shrub_core::ShellExtensions>,
        prompt: InteractivePrompt,
    ) -> Result<ReadResult, ShellError> {
        self.reader.bound_line = None;

        // Without a terminal, there's nothing to edit on; just read lines.
        if !self.terminal.is_terminal() {
            return crate::MinimalInputBackend.read_line(shell, prompt).await;
        }

        let mut terminal = RawMode::enable(&mut self.terminal)?;
        let result = self
            .reader
            .read_program(shell, &prompt, &mut *terminal, &mut io::stderr())
            .await;
        let restored = terminal.restore();

        let result = result?;
        restored?;
        Ok(result)
    }

    fn get_read_buffer(&self) -> Option<(String, usize)> {
        self.reader.bound_line.clone()
    }

    fn set_read_buffer(&mut self, buffer: String, cursor: usize) {
        self.reader.next_line = Some((buffer, cursor));
    }
}

#[cfg(test)]
mod tests;
