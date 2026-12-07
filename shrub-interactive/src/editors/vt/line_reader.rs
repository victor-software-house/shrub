//! Reading a program, a line at a time: keys in, edited lines out.

use std::io::Write;
use std::sync::Arc;
use std::{io, mem};

use shrub_core::interfaces::InputFunction;
use tokio::sync::Mutex;

use super::display::completion_list;
use super::display::render::printable;
use super::display::style::Style;
use super::keymap::{Binding, VtKeyBindings};
use super::keys::{self, KEYSEQ_TIMEOUT, KeyReader, Keypress};
use super::line_editor::{Action, KillBuffer, LineEditor, SearchStep, is_kill};
use super::terminal::Terminal;
use crate::ShellError;
use crate::editing::completeness;
use crate::input_backend::{InteractivePrompt, ReadResult};

/// Width to assume for a terminal that doesn't report one.
const DEFAULT_COLUMNS: usize = 80;

/// How many macros may expand, one within another, before a key next comes from
/// the terminal, so a macro that (directly or not) expands to itself can't loop
/// forever.
const MAX_MACRO_EXPANSIONS: usize = 100;

/// Reads programs a line at a time, editing each line as keys arrive, and keeps
/// what lasts from one line to the next: key bindings, what's been killed, and
/// the line (and the program) a bound command sets aside.
#[derive(Default)]
pub(crate) struct LineReader {
    pub style: Style,
    pub bindings: Arc<Mutex<VtKeyBindings>>,
    /// The line being edited when a bound key was pressed, while its command
    /// runs.
    pub bound_line: Option<(String, usize)>,
    /// The line to start the next read with (e.g., as left by a bound command).
    pub next_line: Option<(String, usize)>,
    /// The lines of a program entered before a bound key was pressed, to go on
    /// with once its command has run.
    unfinished_program: String,
    /// Whether the line was erased for a bound command, to be drawn again in
    /// its place once the command has run.
    redraw_in_place: bool,
    keys: KeyReader,
    kills: KillBuffer,
    /// How many macros have expanded since a key last came from the terminal.
    macro_expansions: usize,
}

/// How reading a line ended.
enum LineResult {
    /// The user entered the line.
    Line(String),
    /// Input ended.
    Eof,
    /// The user interrupted input.
    Interrupted,
    /// The user pressed a key bound to the given shell command.
    Bound(String),
}

impl LineReader {
    /// Reads lines until they form a complete program, reading keys from
    /// `terminal` and drawing on `out`.
    pub(super) async fn read_program(
        &mut self,
        shell: &crate::ShellRef<impl shrub_core::ShellExtensions>,
        prompt: &InteractivePrompt,
        terminal: &mut impl Terminal,
        out: &mut (impl Write + Send),
    ) -> Result<ReadResult, ShellError> {
        // A program that a bound command interrupted goes on where it left off.
        let mut program = mem::take(&mut self.unfinished_program);
        let mut prompt_text = if program.is_empty() {
            prompt.prompt.as_str()
        } else {
            prompt.continuation_prompt.as_str()
        };

        loop {
            match self
                .read_one_line(shell, prompt_text, terminal, out)
                .await?
            {
                LineResult::Line(line) => {
                    program.push_str(&line);
                    program.push('\n');
                    if !completeness::needs_more_input(shell, &program) {
                        return Ok(ReadResult::Input(program));
                    }
                    prompt_text = prompt.continuation_prompt.as_str();
                }
                LineResult::Eof if program.is_empty() => return Ok(ReadResult::Eof),
                LineResult::Eof => return Ok(ReadResult::Input(program)),
                LineResult::Interrupted => return Ok(ReadResult::Interrupted),
                LineResult::Bound(command) => {
                    self.unfinished_program = program;
                    return Ok(ReadResult::BoundCommand(command));
                }
            }
        }
    }

    /// Reads and edits one line of input.
    async fn read_one_line(
        &mut self,
        shell: &crate::ShellRef<impl shrub_core::ShellExtensions>,
        prompt: &str,
        terminal: &mut impl Terminal,
        out: &mut (impl Write + Send),
    ) -> Result<LineResult, ShellError> {
        // Only the prompt's last line is redrawn with the input; the rest is
        // shown once, and again only when the line is drawn afresh.
        let (prompt_above, prompt) = match prompt.rsplit_once('\n') {
            Some((above, last)) => (printable(above), last),
            None => (String::new(), prompt),
        };
        // The terminal's width is read once per line, not on every redraw: a
        // line being entered while the terminal is resized is drawn for
        // the old width until the next line.
        let columns = columns(terminal);
        let mut editor = LineEditor::new(prompt, prompt_above, self.style);
        // Output (e.g., from the last command) may not have ended with a
        // newline.
        editor.start_on_own_row(out, columns)?;
        // A line erased for a bound command is drawn again in its place, below
        // the rest of the prompt, which is still shown.
        if !mem::take(&mut self.redraw_in_place) {
            editor.show_prompt_above(out)?;
        }
        if let Some((text, cursor)) = self.next_line.take() {
            editor.buffer.set(text, cursor);
        }
        editor.draw(out, columns)?;

        loop {
            let Some(key) = self.keys.next(terminal)? else {
                editor.finish(out, columns)?;
                return Ok(LineResult::Eof);
            };
            if !key.from_macro {
                self.macro_expansions = 0;
            }

            // As at a terminal's own line editing, whatever they're bound to,
            // Ctrl-C interrupts, and Ctrl-D on an empty line ends
            // input.
            if key.bytes == [0x03] {
                // Leave the interrupted line as it was, marked as such.
                editor.buffer.end();
                editor.draw(out, columns)?;
                out.write_all(b"^C\n")?;
                return Ok(LineResult::Interrupted);
            }
            if key.bytes == [0x04] && editor.buffer.text().is_empty() && !editor.searching() {
                editor.finish(out, columns)?;
                return Ok(LineResult::Eof);
            }

            let Some(action) = self.resolve(key, terminal).await? else {
                // A macro expanded; its keys come next.
                continue;
            };

            // History is read from the shell as it's browsed or searched.
            let taken_by_search = editor.searching() && {
                let locked = shell.lock().await;
                editor.search_step(&action, &locked.history()) == SearchStep::Taken
            };
            if !taken_by_search {
                match &action {
                    Action::Command(command) => {
                        // The command runs with the line set aside for it.
                        self.redraw_in_place = editor.set_aside(out, columns)?;
                        self.bound_line =
                            Some((editor.buffer.text().to_owned(), editor.buffer.cursor()));
                        return Ok(LineResult::Bound(command.clone()));
                    }
                    Action::Function(InputFunction::Complete) => {
                        completion_list::complete(shell, &mut editor, out, columns, self.style)
                            .await?;
                    }
                    Action::Function(function) => {
                        let locked = shell.lock().await;
                        let accepted = editor.perform(
                            function,
                            &mut self.kills,
                            &locked.history(),
                            out,
                            columns,
                        )?;
                        drop(locked);
                        if let Some(line) = accepted {
                            editor.finish(out, columns)?;
                            return Ok(LineResult::Line(line));
                        }
                    }
                    Action::Insert(c) => editor.insert(*c),
                    Action::Unbound { escape: _ } => {}
                }
            }

            self.kills.chained =
                !taken_by_search && matches!(&action, Action::Function(f) if is_kill(f));
            editor.completed_last =
                !taken_by_search && action == Action::Function(InputFunction::Complete);
            editor.draw(out, columns)?;
        }
    }

    /// Works out what a pressed key does, given the key bindings, reading more
    /// keys if it starts a bound sequence. Returns `None` if the keys were
    /// bound to a macro, whose keys are then the next to act on.
    async fn resolve(
        &mut self,
        first: Keypress,
        terminal: &mut impl Terminal,
    ) -> io::Result<Option<Action>> {
        let mut held = vec![first];
        // The longest bound sequence of keys held, and what it's bound to.
        let mut bound: Option<(usize, Binding)> = None;

        loop {
            let lookup = self.bindings.lock().await.lookup(&held);
            if let Some(binding) = lookup.bound {
                bound = Some((held.len(), binding));
            }
            if !lookup.prefix {
                break;
            }

            // A longer bound sequence starts with the keys held. If they're
            // bound themselves, wait only a little for the next, as
            // readline does.
            let next = if bound.as_ref().is_some_and(|(len, _)| *len == held.len()) {
                self.keys.next_within(terminal, KEYSEQ_TIMEOUT)?
            } else {
                self.keys.next(terminal)?
            };
            let Some(next) = next else {
                break;
            };
            held.push(next);
        }

        // Keys held past the bound sequence (or past the first, if none is
        // bound) are acted on next.
        let used = bound.as_ref().map_or(1, |(len, _)| *len);
        let rest = held.split_off(used);
        self.keys.push_front(rest);
        let first = held.swap_remove(0);

        let action = match bound.map(|(_, binding)| binding) {
            Some(Binding::Command(command)) => Action::Command(command),
            Some(Binding::Function(InputFunction::SelfInsert)) | None => {
                first.typed_char().map_or_else(
                    || Action::Unbound {
                        escape: first.is_escape(),
                    },
                    Action::Insert,
                )
            }
            Some(Binding::Function(function)) => Action::Function(function),
            Some(Binding::Macro(bytes)) => {
                if self.macro_expansions < MAX_MACRO_EXPANSIONS {
                    self.macro_expansions += 1;
                    self.keys.push_front(keys::decode_all(&bytes));
                }
                return Ok(None);
            }
        };
        Ok(Some(action))
    }
}

/// Returns `terminal`'s width, or a usual width if it doesn't report one.
fn columns(terminal: &impl Terminal) -> usize {
    terminal
        .columns()
        .filter(|&c| c > 0)
        .unwrap_or(DEFAULT_COLUMNS)
}

#[cfg(test)]
mod tests;
