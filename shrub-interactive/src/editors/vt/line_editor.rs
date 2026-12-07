//! Editing a line: readline's functions, history, and incremental search.

use std::io;
use std::io::Write;

use shrub_core::interfaces::InputFunction;

use super::display::render::Renderer;
use super::display::style::Style;
use super::line_buffer::LineBuffer;

mod history;
mod search;

pub(crate) use history::History;
use search::Search;
pub(crate) use search::SearchStep;

/// What a key does, once key bindings are taken into account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    /// Perform a readline function.
    Function(InputFunction),
    /// Insert a char (e.g., for an unbound key that types one).
    Insert(char),
    /// Run a shell command (bound with `bind -x`).
    Command(String),
    /// Nothing: an unbound key that doesn't type a char. Whether it's the
    /// Escape key matters while searching, which it ends.
    Unbound {
        /// Whether it's the Escape key on its own.
        escape: bool,
    },
}

/// What a kill command most recently deleted, to be yanked back.
#[derive(Default)]
pub(crate) struct KillBuffer {
    text: String,
    /// Whether the last action killed text, so that a kill now adds to what it
    /// killed, as consecutive kills do in readline.
    pub chained: bool,
}

/// Which way from the cursor a kill command deleted text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KillDirection {
    /// The text was before the cursor, so it goes in front of what was killed
    /// before.
    Backward,
    /// The text was after the cursor, so it goes after what was killed before.
    Forward,
}

impl KillBuffer {
    /// Keeps `killed`, which was deleted from the cursor in `direction`.
    fn kill(&mut self, killed: &str, direction: KillDirection) {
        // Killing nothing keeps what was killed before.
        if killed.is_empty() {
            return;
        }
        if !self.chained {
            self.text.clear();
        }
        match direction {
            KillDirection::Backward => self.text.insert_str(0, killed),
            KillDirection::Forward => self.text.push_str(killed),
        }
    }
}

/// Whether `function` kills text (so that another kill straight after it adds
/// to what it killed).
pub(crate) const fn is_kill(function: &InputFunction) -> bool {
    matches!(
        function,
        InputFunction::KillLine
            | InputFunction::UnixLineDiscard
            | InputFunction::UnixWordRubout
            | InputFunction::BackwardKillWord
            | InputFunction::KillWord
    )
}

/// The state of editing one line.
pub(crate) struct LineEditor<'a> {
    /// The prompt's last line, drawn with the line being edited.
    prompt: &'a str,
    /// The prompt's lines before its last, if any, as written to the terminal.
    prompt_above: String,
    pub buffer: LineBuffer,
    /// Which history entry is shown; `None` for the line being entered.
    history_index: Option<usize>,
    /// The line being entered, set aside while a history entry is shown.
    draft: Option<LineBuffer>,
    search: Option<Search>,
    renderer: Renderer,
    style: Style,
    /// Whether the last action was completion (so another lists the
    /// candidates).
    pub completed_last: bool,
}

impl<'a> LineEditor<'a> {
    /// Returns an editor for a new line.
    ///
    /// # Arguments
    ///
    /// * `prompt` - The prompt's last line, drawn with the line.
    /// * `prompt_above` - The prompt's earlier lines, as written to the
    ///   terminal (shown again when the screen is cleared or candidates
    ///   listed).
    /// * `style` - How to draw.
    pub(super) fn new(prompt: &'a str, prompt_above: String, style: Style) -> Self {
        Self {
            prompt,
            prompt_above,
            buffer: LineBuffer::default(),
            history_index: None,
            draft: None,
            search: None,
            renderer: Renderer::new(style),
            style,
            completed_last: false,
        }
    }

    /// Rings the bell, if the style rings it.
    pub(super) fn bell(&self, out: &mut impl Write) -> io::Result<()> {
        if self.style == Style::Vt {
            out.write_all(b"\x07")?;
        }
        Ok(())
    }

    /// Draws the line, replacing what was drawn before.
    pub(super) fn draw(&mut self, out: &mut impl Write, columns: usize) -> io::Result<()> {
        let prompt = self.search_prompt();
        let prompt = prompt.as_deref().unwrap_or(self.prompt);
        self.renderer.draw(
            out,
            prompt,
            self.buffer.text(),
            self.buffer.cursor(),
            columns,
        )
    }

    /// Draws the line a last time, and moves to the next.
    pub(super) fn finish(&mut self, out: &mut impl Write, columns: usize) -> io::Result<()> {
        let prompt = self.search_prompt();
        let prompt = prompt.as_deref().unwrap_or(self.prompt);
        self.renderer
            .finish(out, prompt, self.buffer.text(), columns)
    }

    /// Takes the line off the terminal while a bound command runs. As bash
    /// does, it's erased, to be drawn again where it was; returns `true`.
    /// Without cursor addressing, there's no erasing it, so it's left in
    /// place and the next line is drawn afresh below; returns `false`.
    pub(super) fn set_aside(&mut self, out: &mut impl Write, columns: usize) -> io::Result<bool> {
        if let Renderer::Vt(renderer) = &mut self.renderer {
            renderer.erase(out)?;
            Ok(true)
        } else {
            self.finish(out, columns)?;
            Ok(false)
        }
    }

    /// Moves to the start of a row of its own to start drawing, so the line
    /// doesn't overwrite output that didn't end with a newline.
    pub(super) fn start_on_own_row(&self, out: &mut impl Write, columns: usize) -> io::Result<()> {
        self.renderer.start_on_own_row(out, columns)
    }

    /// Writes the prompt's lines before its last, to start drawing it afresh.
    pub(super) fn show_prompt_above(&self, out: &mut impl Write) -> io::Result<()> {
        if !self.prompt_above.is_empty() {
            out.write_all(self.prompt_above.as_bytes())?;
            out.write_all(b"\n")?;
        }
        Ok(())
    }

    /// Inserts `c` at the cursor.
    pub(super) fn insert(&mut self, c: char) {
        self.buffer.insert(c.encode_utf8(&mut [0; 4]));
    }

    /// Performs a readline function. Returns the line, if the function accepts
    /// it. Functions this editor doesn't perform do nothing.
    ///
    /// # Arguments
    ///
    /// * `function` - The function to perform.
    /// * `kills` - What's been killed, to add to or yank.
    /// * `history` - The history to browse and search.
    /// * `out` - The terminal.
    /// * `columns` - The terminal's width.
    #[expect(
        clippy::too_many_lines,
        reason = "one arm per input function, naming those this editor does not perform"
    )]
    pub(super) fn perform(
        &mut self,
        function: &InputFunction,
        kills: &mut KillBuffer,
        history: &(impl History + ?Sized),
        out: &mut impl Write,
        columns: usize,
    ) -> io::Result<Option<String>> {
        use InputFunction as F;

        let b = &mut self.buffer;
        match function {
            F::AcceptLine => return Ok(Some(b.text().to_owned())),
            F::BeginningOfLine => b.home(),
            F::EndOfLine => b.end(),
            F::BackwardChar => b.left(),
            F::ForwardChar => b.right(),
            F::BackwardWord => b.word_left(),
            F::ForwardWord => b.word_right(),
            F::BackwardDeleteChar => b.backspace(),
            F::DeleteChar => b.delete(),
            F::KillLine => kills.kill(&b.kill_to_end(), KillDirection::Forward),
            F::UnixLineDiscard => kills.kill(&b.kill_to_start(), KillDirection::Backward),
            F::UnixWordRubout => kills.kill(&b.kill_big_word_before(), KillDirection::Backward),
            F::BackwardKillWord => kills.kill(&b.kill_word_before(), KillDirection::Backward),
            F::KillWord => kills.kill(&b.kill_word_after(), KillDirection::Forward),
            F::Yank => b.insert(&kills.text),
            F::TransposeChars => b.transpose(),
            F::PreviousHistory => self.history_previous(history, out)?,
            F::NextHistory => self.history_next(history, out)?,
            F::BeginningOfHistory => {
                let oldest = (history.len() > 0).then_some(0);
                self.show_history_entry(oldest, history);
            }
            F::EndOfHistory => self.show_history_entry(None, history),
            F::ReverseSearchHistory => self.start_search(),
            F::ClearScreen => self.clear_screen(out, columns)?,
            F::Abort => self.bell(out)?,
            F::AliasExpandLine
            | F::ArrowKeyPrefix
            | F::BackwardByte
            | F::BackwardKillLine
            | F::BashViComplete
            | F::BracketedPasteBegin
            | F::ShrubAcceptHint
            | F::ShrubAcceptHintWord
            | F::CallLastKbdMacro
            | F::CapitalizeWord
            | F::CharacterSearch
            | F::CharacterSearchBackward
            | F::ClearDisplay
            | F::Complete
            | F::CompleteCommand
            | F::CompleteFilename
            | F::CompleteHostname
            | F::CompleteIntoBraces
            | F::CompleteUsername
            | F::CompleteVariable
            | F::CopyBackwardWord
            | F::CopyForwardWord
            | F::CopyRegionAsKill
            | F::DabbrevExpand
            | F::DeleteCharOrList
            | F::DeleteHorizontalSpace
            | F::DigitArgument
            | F::DisplayShellVersion
            | F::DoLowercaseVersion
            | F::DowncaseWord
            | F::DumpFunctions
            | F::DumpMacros
            | F::DumpVariables
            | F::DynamicCompleteHistory
            | F::EditAndExecuteCommand
            | F::EmacsEditingMode
            | F::EndKbdMacro
            | F::ExchangePointAndMark
            | F::ExecuteNamedCommand
            | F::ExportCompletions
            | F::FetchHistory
            | F::ForwardBackwardDeleteChar
            | F::ForwardByte
            | F::ForwardSearchHistory
            | F::GlobCompleteWord
            | F::GlobExpandWord
            | F::GlobListExpansions
            | F::HistoryAndAliasExpandLine
            | F::HistoryExpandLine
            | F::HistorySearchBackward
            | F::HistorySearchForward
            | F::HistorySubstringSearchBackward
            | F::HistorySubstringSearchForward
            | F::InsertComment
            | F::InsertCompletions
            | F::InsertLastArgument
            | F::KillRegion
            | F::KillWholeLine
            | F::MagicSpace
            | F::MenuComplete
            | F::MenuCompleteBackward
            | F::NextScreenLine
            | F::NonIncrementalForwardSearchHistory
            | F::NonIncrementalForwardSearchHistoryAgain
            | F::NonIncrementalReverseSearchHistory
            | F::NonIncrementalReverseSearchHistoryAgain
            | F::OldMenuComplete
            | F::OperateAndGetNext
            | F::OverwriteMode
            | F::PossibleCommandCompletions
            | F::PossibleCompletions
            | F::PossibleFilenameCompletions
            | F::PossibleHostnameCompletions
            | F::PossibleUsernameCompletions
            | F::PossibleVariableCompletions
            | F::PreviousScreenLine
            | F::PrintLastKbdMacro
            | F::QuotedInsert
            | F::ReReadInitFile
            | F::RedrawCurrentLine
            | F::RevertLine
            | F::SelfInsert
            | F::SetMark
            | F::ShellBackwardKillWord
            | F::ShellBackwardWord
            | F::ShellExpandLine
            | F::ShellForwardWord
            | F::ShellKillWord
            | F::ShellTransposeWords
            | F::SkipCsiSequence
            | F::SpellCorrectWord
            | F::StartKbdMacro
            | F::TabInsert
            | F::TildeExpand
            | F::TransposeWords
            | F::TtyStatus
            | F::Undo
            | F::UniversalArgument
            | F::UnixFilenameRubout
            | F::UpcaseWord
            | F::ViAppendEol
            | F::ViAppendMode
            | F::ViArgDigit
            | F::ViBWord
            | F::ViBackToIndent
            | F::ViBackwardBigword
            | F::ViBackwardWord
            | F::ViBword
            | F::ViChangeCase
            | F::ViChangeChar
            | F::ViChangeTo
            | F::ViCharSearch
            | F::ViColumn
            | F::ViComplete
            | F::ViDelete
            | F::ViDeleteTo
            | F::ViEWord
            | F::ViEditAndExecuteCommand
            | F::ViEditingMode
            | F::ViEndBigword
            | F::ViEndWord
            | F::ViEofMaybe
            | F::ViEword
            | F::ViFWord
            | F::ViFetchHistory
            | F::ViFirstPrint
            | F::ViForwardBigword
            | F::ViForwardWord
            | F::ViFword
            | F::ViGotoMark
            | F::ViInsertBeg
            | F::ViInsertionMode
            | F::ViMatch
            | F::ViMovementMode
            | F::ViNextWord
            | F::ViOverstrike
            | F::ViOverstrikeDelete
            | F::ViPrevWord
            | F::ViPut
            | F::ViRedo
            | F::ViReplace
            | F::ViRubout
            | F::ViSearch
            | F::ViSearchAgain
            | F::ViSetMark
            | F::ViSubst
            | F::ViTildeExpand
            | F::ViUndo
            | F::ViUnixWordRubout
            | F::ViYankArg
            | F::ViYankPop
            | F::ViYankTo
            | F::YankLastArg
            | F::YankNthArg
            | F::YankPop => {}
        }
        Ok(None)
    }

    /// Clears the screen, leaving the line to be drawn at the top. Without
    /// cursor addressing there's no clearing it, so, as readline does, the
    /// line is drawn afresh on the next.
    fn clear_screen(&mut self, out: &mut impl Write, columns: usize) -> io::Result<()> {
        match self.style {
            Style::Vt => {
                out.write_all(b"\x1b[H\x1b[2J")?;
                self.renderer.reset();
            }
            Style::Basic => self.finish(out, columns)?,
        }
        self.show_prompt_above(out)
    }
}

#[cfg(test)]
#[expect(clippy::panic_in_result_fn, reason = "assertions in tests")]
mod tests;
