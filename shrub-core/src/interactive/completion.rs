//! Implements programmable command completion support.
//!
//! There are two ways in:
//!
//! - [`Shell::complete`] completes a line at a cursor, as interactive
//!   completion does.
//! - [`Spec::generate`] generates a spec's candidates for a word on its own, as
//!   the `compgen` builtin does.
//!
//! Completing a line follows bash and readline:
//!
//! 1. The word to complete (the text candidates replace, and a completion
//!    function's `$2`) and the words of `COMP_WORDS` are found separately, and
//!    needn't agree: after `--opt=`, the word to complete is empty, while
//!    `COMP_WORDS` ends with `=`.
//! 2. The spec to use is looked up: `complete -E` if there's nothing before the
//!    cursor (and it isn't at the start of a word), `-I` for the initial word,
//!    else the command's, else `-D`. It's looked up again each time a
//!    completion function asks for completion to restart, so specs it
//!    registered are used.
//! 3. The spec generates candidates with a completion in progress on the shell,
//!    so `compopt` can change its options. With no spec, basic completion
//!    completes variables, file names, and commands.

use std::collections::HashMap;

use crate::variables::ShellValue;
use crate::{Shell, error, extensions, trace_categories};

mod actions;
mod files;
mod invoke;
mod lookup;
mod quoting;
mod registry;
mod spec;
mod words;

pub use actions::CompleteAction;
use lookup::get_completions_using_basic_lookup;
pub use registry::{SpecName, SpecialSpec};
pub use spec::{CompleteOption, GenerationOptions, Spec};
use words::{LineWords, find_completion_word, find_line_words};

/// Encapsulates the shell's programmable command completion configuration.
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Config {
    /// The specs for completing commands' arguments, by command name.
    commands: HashMap<String, Spec>,
    /// The specs used in place of a command's.
    specials: HashMap<SpecialSpec, Spec>,

    /// Fallback options to use when 'default' completions are requested (not to
    /// be confused with the 'default' completion spec, nor 'bashdefault'
    /// completions).
    pub fallback_options: FallbackOptions,
}

/// Options for fallback completions.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FallbackOptions {
    /// If true, mark directory completions with a trailing slash.
    pub mark_directories: bool,
    /// If true, mark symlinked directory completions with a trailing slash.
    pub mark_symlinked_directories: bool,
}

impl Default for FallbackOptions {
    fn default() -> Self {
        Self {
            mark_directories: true,
            mark_symlinked_directories: false,
        }
    }
}

/// A shell's programmable completion state.
#[derive(Clone, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct State {
    /// The completion specs and settings.
    pub(crate) config: Config,
    /// The programmable completion in progress, if any.
    pub(crate) in_progress: Option<InProgressCompletion>,
}

/// A programmable completion whose spec is generating candidates.
///
/// That includes while its completion function runs. Like bash, the `compopt`
/// builtin changes its options.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct InProgressCompletion {
    /// The options in effect, which start as the spec's.
    pub(crate) options: GenerationOptions,
}

/// Keeps a completion in progress on a shell until dropped, then restores the
/// one (if any) it replaced -- even if the completion is cancelled partway
/// through, e.g. by Ctrl-C.
struct InProgressScope<'a, SE: extensions::ShellExtensions> {
    shell: &'a mut Shell<SE>,
    prev: Option<InProgressCompletion>,
}

impl<'a, SE: extensions::ShellExtensions> InProgressScope<'a, SE> {
    const fn start(shell: &'a mut Shell<SE>, in_progress: InProgressCompletion) -> Self {
        let prev = shell.in_progress_completion_mut().replace(in_progress);
        Self { shell, prev }
    }

    /// Ends the completion in progress early, returning its options as
    /// `compopt` left them, if it's still in progress.
    fn take_options(&mut self) -> Option<GenerationOptions> {
        self.shell
            .in_progress_completion_mut()
            .take()
            .map(|in_progress| in_progress.options)
    }
}

impl<SE: extensions::ShellExtensions> Drop for InProgressScope<'_, SE> {
    fn drop(&mut self) {
        *self.shell.in_progress_completion_mut() = self.prev.take();
    }
}

/// What a spec generates candidates for.
#[derive(Clone, Copy, Debug)]
struct Context<'a> {
    /// The word to generate candidates for. When completing a line, this is the
    /// word being completed; for [`Spec::generate`], it's the word given,
    /// dequoted.
    word: &'a str,
    /// The line a completion function or command is told about: the one being
    /// completed, or for [`Spec::generate`], like bash, an empty one being
    /// completed for `compgen`.
    line: LineContext<'a>,
}

/// A line being completed, which a completion function or command is told about
/// in its arguments and the `COMP_*` variables.
#[derive(Clone, Copy, Debug)]
struct LineContext<'a> {
    /// The line (`COMP_LINE`).
    input: &'a str,
    /// The cursor's byte offset in the line (`COMP_POINT`).
    cursor: usize,
    /// The words of `COMP_WORDS`, and which the cursor is in (`COMP_CWORD`).
    words: &'a LineWords<'a>,
    /// The name of the command being completed for (`$1`): the first word or,
    /// for the empty-line and initial-word specs, bash's names for them.
    command_name: Option<&'a str>,
    /// The kind of completion (`COMP_TYPE`), as bash's char code for it (e.g.
    /// Tab for normal completion), or 0 for `compgen`.
    comp_type: u8,
    /// The key that triggered completion (`COMP_KEY`), or 0 for `compgen`.
    comp_key: u8,
}

impl<'a> LineContext<'a> {
    /// Returns the line `input`, being completed at `cursor`, whose words are
    /// `words`.
    fn new(input: &'a str, cursor: usize, words: &'a LineWords<'a>) -> Self {
        Self {
            input,
            cursor,
            words,
            command_name: words.command_name(),
            comp_type: b'\t',
            comp_key: b'\t',
        }
    }

    /// Returns the arguments a completion function or command gets for
    /// completing `word`: like bash, the command name, the word, and the
    /// word before it, each empty if there's none.
    fn args(&self, word: &'a str) -> [&'a str; 3] {
        [
            self.command_name.unwrap_or(""),
            word,
            self.words.preceding_word().unwrap_or(""),
        ]
    }

    /// Returns the `COMP_*` variables that describe the line to a completion
    /// function or command, except for `COMP_WORDS` and `COMP_CWORD` (see
    /// [`Self::comp_words_vars`]).
    fn comp_vars(&self) -> Vec<(&'static str, ShellValue)> {
        vec![
            ("COMP_LINE", self.input.into()),
            ("COMP_POINT", self.cursor.to_string().into()),
            ("COMP_KEY", self.comp_key.to_string().into()),
            ("COMP_TYPE", self.comp_type.to_string().into()),
        ]
    }

    /// Returns the `COMP_WORDS` and `COMP_CWORD` variables, which only
    /// completion functions get.
    fn comp_words_vars(&self) -> [(&'static str, ShellValue); 2] {
        let cword = self
            .words
            .cword
            .map_or_else(|| "-1".to_owned(), |i| i.to_string());
        [
            ("COMP_WORDS", self.words.comp_words.clone().into()),
            ("COMP_CWORD", cword.into()),
        ]
    }
}

/// Candidates a spec generated (`T`), or else a completion function's request,
/// by returning 124, that completion restart.
enum Generated<T> {
    /// The candidates generated.
    Candidates(T),
    /// A request that completion restart.
    Restart,
}

/// The candidates a spec's generators produced.
struct SpecCandidates {
    /// The candidates.
    candidates: Vec<String>,
    /// Whether generating them makes them file names: like bash, if the spec's
    /// `file` action ran, or its `directory` action found any (see
    /// [`CompleteOption::FileNames`]).
    file_names: bool,
}

/// Represents a set of generated command completions.
#[derive(Debug, Default)]
pub struct Completions {
    /// The index in the input line where the completions should be inserted.
    /// Represented as a byte offset into the input line; must be at a clean
    /// character boundary.
    pub insertion_index: usize,
    /// The number of elements in the input line that should be removed before
    /// insertion. Represented as a byte count; must capture an exact
    /// character boundary.
    pub delete_count: usize,
    /// The ordered set of completions.
    pub candidates: Vec<String>,
    /// Options for processing the candidates.
    pub options: ProcessingOptions,
}

/// Options governing how command completion candidates are processed after
/// being generated.
#[derive(Debug)]
pub struct ProcessingOptions {
    /// Treat completions as file names.
    pub treat_as_filenames: bool,
    /// Don't auto-quote completions that are file names.
    pub no_autoquote_filenames: bool,
    /// Don't append a trailing space to completions at the end of the input
    /// line.
    pub no_trailing_space_at_end_of_line: bool,
}

impl Default for ProcessingOptions {
    fn default() -> Self {
        Self {
            treat_as_filenames: true,
            no_autoquote_filenames: false,
            no_trailing_space_at_end_of_line: false,
        }
    }
}

/// Completes `input` at `cursor`: see [`Shell::complete`].
pub(crate) async fn complete(
    shell: &mut Shell<impl extensions::ShellExtensions>,
    input: &str,
    cursor: usize,
) -> Result<Completions, error::Error> {
    /// How many times a completion function may ask for completion to restart.
    const MAX_RESTARTS: u32 = 10;

    if !input.is_char_boundary(cursor) {
        return Err(error::Failure::InvalidCompletionPosition(cursor).into());
    }

    let word_breaks = word_break_chars(shell);
    let word = find_completion_word(input, &word_breaks, cursor);
    let line_words = find_line_words(input, &word_breaks, cursor);
    let context = Context {
        word: &word.text,
        line: LineContext::new(input, cursor, &line_words),
    };

    // Complete, restarting as often as completion functions ask to. If they
    // never stop asking, there's nothing to complete with.
    let mut completed = None;
    for _ in 0..=MAX_RESTARTS {
        if let Generated::Candidates(candidates_and_options) = complete_word(shell, context).await {
            completed = Some(candidates_and_options);
            break;
        }
    }
    let (candidates, options) = completed.unwrap_or_else(|| {
        tracing::warn!(target: trace_categories::COMPLETION, "completion kept restarting; giving up");
        (Vec::new(), ProcessingOptions::default())
    });

    Ok(Completions {
        insertion_index: word.range.start,
        delete_count: word.range.len(),
        candidates,
        options,
    })
}

fn word_break_chars(shell: &Shell<impl extensions::ShellExtensions>) -> Vec<char> {
    // ast-grep-ignore: no-escaped-newline -- a set of characters
    const FALLBACK: &str = " \t\n\"\'@><=;|&(:";

    shell
        .env_str("COMP_WORDBREAKS")
        .unwrap_or_else(|| FALLBACK.into())
        .chars()
        .collect()
}

/// Completes the word being completed in `context`'s line, with the completion
/// spec that applies to it if there is one, or else with basic completion.
/// Returns the candidates and how to process them.
async fn complete_word(
    shell: &mut Shell<impl extensions::ShellExtensions>,
    mut context: Context<'_>,
) -> Generated<(Vec<String>, ProcessingOptions)> {
    // Look the spec up afresh each time: a completion function that asks for
    // completion to restart may have registered a new one.
    let Some((spec, command_name)) = shell.completion_config().find_spec(&context.line) else {
        return Generated::Candidates(get_completions_using_basic_lookup(shell, &context).await);
    };
    let spec = spec.clone();
    context.line.command_name = command_name;

    spec.complete(shell, &context).await.unwrap_or_else(|err| {
        tracing::debug!(target: trace_categories::COMPLETION, "completion spec failed: {err}");
        Generated::Candidates((Vec::new(), ProcessingOptions::default()))
    })
}

#[cfg(test)]
mod tests;
