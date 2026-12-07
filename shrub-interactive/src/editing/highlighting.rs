//! Generic syntax highlighting for shell commands.
//!
//! This module provides semantic tagging of shell command strings without
//! imposing any specific styling. Consumers can map the semantic categories
//! to their own color schemes or styles.

use std::iter;
use std::ops::Range;
use std::path::Path;

use shrub_core::sys::fs;
use shrub_parser::word;
use shrub_parser::word::{WordPiece, WordPieceWithSource};

/// Semantic category for a highlighted span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyntaxRole {
    /// Default text
    Default,
    /// Comment text
    Comment,
    /// Arithmetic expression
    Arithmetic,
    /// Parameter expansion (variables, etc.)
    Parameter,
    /// Command substitution
    CommandSubstitution,
    /// Quoted text
    Quoted,
    /// Operator (|, &&, etc.)
    Operator,
    /// Variable assignment
    Assignment,
    /// Hyphen-prefixed option
    HyphenOption,
    /// Function definition
    Function,
    /// Shell keyword
    Keyword,
    /// Builtin command
    Builtin,
    /// Alias
    Alias,
    /// External command (found in PATH)
    ExternalCommand,
    /// Command not found
    NotFoundCommand,
    /// Unknown command (cursor still in token)
    UnknownCommand,
}

/// A highlighted span of text with semantic meaning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightSpan {
    /// Byte range of this span within the input string.
    pub range: Range<usize>,
    /// Syntax role of this span.
    pub role: SyntaxRole,
}

impl HighlightSpan {
    /// Creates a new highlight span over the given byte range.
    #[must_use]
    pub const fn new(range: Range<usize>, role: SyntaxRole) -> Self {
        Self { range, role }
    }
}

/// The result of highlighting a line: the spans plus the line they index into.
///
/// Pairing the two means span text is resolved against the original input
/// rather than a separately-supplied (and possibly mismatched) string.
#[derive(Debug)]
pub struct Highlighted<'a> {
    line: &'a str,
    spans: Vec<HighlightSpan>,
}

impl<'a> Highlighted<'a> {
    /// The line that was highlighted.
    #[must_use]
    pub const fn line(&self) -> &'a str {
        self.line
    }

    /// The spans, in order, covering the entire line.
    #[must_use]
    pub fn spans(&self) -> &[HighlightSpan] {
        &self.spans
    }

    /// Returns the text of `span` within the highlighted line.
    ///
    /// `span` is expected to be one of [`Self::spans`]; a range that is out of
    /// bounds or off a UTF-8 char boundary (debug-asserted) yields `""` rather
    /// than panicking.
    #[must_use]
    pub fn text(&self, span: &HighlightSpan) -> &'a str {
        debug_assert!(
            self.line.is_char_boundary(span.range.start),
            "highlight span start {} is not a UTF-8 char boundary in {:?}",
            span.range.start,
            self.line,
        );
        debug_assert!(
            self.line.is_char_boundary(span.range.end),
            "highlight span end {} is not a UTF-8 char boundary in {:?}",
            span.range.end,
            self.line,
        );
        self.line.get(span.range.clone()).unwrap_or("")
    }

    /// Iterates `(role, text)` for each span, with text borrowed from the line.
    pub fn iter(&self) -> impl Iterator<Item = (SyntaxRole, &'a str)> + '_ {
        self.spans.iter().map(|span| (span.role, self.text(span)))
    }
}

/// Highlights a shell command string.
///
/// # Arguments
/// * `shell` - Reference to the shell for context (aliases, functions,
///   builtins, etc.)
/// * `line` - The command string to highlight
/// * `cursor` - Current cursor position (byte offset)
///
/// # Returns
/// The highlighted line: spans covering the entire input, paired with the
/// input.
#[must_use]
pub fn highlight_command<'a>(
    shell: &shrub_core::Shell<impl shrub_core::ShellExtensions>,
    line: &'a str,
    cursor: usize,
) -> Highlighted<'a> {
    let mut highlighter = Highlighter::new(shell, line, cursor);
    highlighter.highlight_program(line, 0);
    Highlighted {
        line,
        spans: highlighter.spans,
    }
}

enum CommandResolution {
    Function,
    Keyword,
    Builtin,
    Alias,
    External,
    NotFound,
    Unknown,
}

struct Highlighter<'a, SE: shrub_core::ShellExtensions> {
    shell: &'a shrub_core::Shell<SE>,
    /// The topmost input line; span offsets stored in `spans` index into this
    /// string.
    input_line: &'a str,
    cursor: usize,
    spans: Vec<HighlightSpan>,
    current_byte_index: usize,
    next_missing_role: Option<SyntaxRole>,
}

impl<'a, SE: shrub_core::ShellExtensions> Highlighter<'a, SE> {
    const fn new(shell: &'a shrub_core::Shell<SE>, input_line: &'a str, cursor: usize) -> Self {
        Self {
            shell,
            input_line,
            cursor,
            spans: Vec::new(),
            current_byte_index: 0,
            next_missing_role: None,
        }
    }

    fn highlight_program(&mut self, line: &str, global_offset: usize) {
        if let Ok(tokens) = shrub_parser::tokenize_str_with_options(
            line,
            &(self.shell.parser_options().tokenizer_options()),
        ) {
            let mut saw_command_token = false;

            // Tokenizer offsets are *character* indices into `line`; slicing
            // needs bytes. `char_indices()` gives the byte offset
            // of each char, plus a sentinel for the
            // end, so a lookup is O(1) and the whole line costs one pass (not
            // O(n²)).
            let char_byte_offsets: Vec<usize> = line
                .char_indices()
                .map(|(byte_idx, _)| byte_idx)
                .chain(iter::once(line.len()))
                .collect();
            let byte_offset = |char_offset: usize| {
                char_byte_offsets
                    .get(char_offset)
                    .copied()
                    .unwrap_or(line.len())
            };

            for token in tokens {
                match token {
                    shrub_parser::Token::Operator(_op, token_location) => {
                        let start = global_offset + byte_offset(token_location.start.index);
                        let end = global_offset + byte_offset(token_location.end.index);
                        self.append_span(SyntaxRole::Operator, start..end);
                    }
                    shrub_parser::Token::Word(w, token_location) => {
                        let start_byte = byte_offset(token_location.start.index);
                        let end_byte = byte_offset(token_location.end.index);

                        // Parse the raw slice from `line`, not `w.as_str()`:
                        // the tokenizer may drop chars
                        // from `w` (e.g. `\<newline>` continuations), so
                        // offsets into `w` no longer
                        // map onto `line`; offsets into the raw slice do.
                        let raw_word_text = line.get(start_byte..end_byte).unwrap_or("");
                        if let Ok(word_pieces) =
                            word::parse(raw_word_text, &self.shell.parser_options())
                        {
                            let token_range =
                                (global_offset + start_byte)..(global_offset + end_byte);

                            // Classify against the tokenized form `w` (the
                            // logical word) so
                            // command lookups ignore mid-word line
                            // continuations.
                            let default_text_role = self.role_for_word(
                                w.as_str(),
                                &token_range,
                                &mut saw_command_token,
                            );

                            for word_piece in word_pieces {
                                self.highlight_word_piece(
                                    word_piece,
                                    default_text_role,
                                    token_range.start,
                                );
                            }
                        }
                    }
                }
            }

            self.skip_ahead(global_offset + line.len());
        } else {
            self.append_span(
                SyntaxRole::Default,
                global_offset..global_offset + line.len(),
            );
        }
    }

    fn highlight_word_piece(
        &mut self,
        word_piece: WordPieceWithSource,
        default_text_role: SyntaxRole,
        global_offset: usize,
    ) {
        let piece =
            (global_offset + word_piece.start_index)..(global_offset + word_piece.end_index);
        self.skip_ahead(piece.start);

        match word_piece.piece {
            WordPiece::SingleQuotedText(_)
            | WordPiece::AnsiCQuotedText(_)
            | WordPiece::EscapeSequence(_) => {
                self.append_span(SyntaxRole::Quoted, piece.clone());
            }
            WordPiece::DoubleQuotedSequence(subpieces)
            | WordPiece::GettextDoubleQuotedSequence(subpieces) => {
                self.set_next_missing_role(SyntaxRole::Quoted);
                for subpiece in subpieces {
                    self.highlight_word_piece(subpiece, SyntaxRole::Quoted, global_offset);
                }
                self.set_next_missing_role(SyntaxRole::Quoted);
            }
            WordPiece::ParameterExpansion(_) | WordPiece::TildeExpansion(_) => {
                self.append_span(SyntaxRole::Parameter, piece.clone());
            }
            WordPiece::BackquotedCommandSubstitution(command) => {
                self.set_next_missing_role(SyntaxRole::CommandSubstitution);
                self.highlight_program(
                    command.as_str(),
                    piece.start + 1, /* opening backtick */
                );
                self.set_next_missing_role(SyntaxRole::CommandSubstitution);
            }
            WordPiece::CommandSubstitution(command) => {
                self.set_next_missing_role(SyntaxRole::CommandSubstitution);
                self.highlight_program(command.as_str(), piece.start + 2 /* opening $( */);
                self.set_next_missing_role(SyntaxRole::CommandSubstitution);
            }
            WordPiece::ArithmeticExpression(_) => {
                // TODO(highlighting): Consider individually highlighting pieces
                // of the expression itself.
                self.append_span(SyntaxRole::Arithmetic, piece.clone());
            }
            WordPiece::Text(_text) => {
                self.append_span(default_text_role, piece.clone());
            }
        }

        self.skip_ahead(piece.end);
    }

    fn append_span(&mut self, role: SyntaxRole, range: Range<usize>) {
        debug_assert!(
            self.input_line.is_char_boundary(range.start),
            "span start {} is not a UTF-8 char boundary in {:?}",
            range.start,
            self.input_line,
        );
        debug_assert!(
            self.input_line.is_char_boundary(range.end),
            "span end {} is not a UTF-8 char boundary in {:?}",
            range.end,
            self.input_line,
        );

        // See if we need to cover a gap between this substring and the one that
        // preceded it.
        if range.start > self.current_byte_index {
            let missing_role = self.next_missing_role.unwrap_or(SyntaxRole::Comment);
            self.spans.push(HighlightSpan::new(
                self.current_byte_index..range.start,
                missing_role,
            ));
            self.current_byte_index = range.start;
        }

        let end = range.end;
        if !range.is_empty() {
            self.spans.push(HighlightSpan::new(range, role));
        }

        self.current_byte_index = end;
    }

    fn skip_ahead(&mut self, dest: usize) {
        // Append a no-op span to make sure we cover any trailing gaps in the
        // input line not otherwise styled.
        self.append_span(SyntaxRole::Default, dest..dest);
    }

    const fn set_next_missing_role(&mut self, role: SyntaxRole) {
        self.next_missing_role = Some(role);
    }

    fn role_for_word(
        &self,
        w: &str,
        token_range: &Range<usize>,
        saw_command_token: &mut bool,
    ) -> SyntaxRole {
        if *saw_command_token {
            if self.shell.is_keyword(w) {
                SyntaxRole::Keyword
            } else if w.starts_with('-') {
                SyntaxRole::HyphenOption
            } else {
                SyntaxRole::Default
            }
        } else {
            if w.contains('=') {
                SyntaxRole::Assignment
            } else {
                *saw_command_token = true;
                match self.classify_possible_command(w, token_range) {
                    CommandResolution::Function => SyntaxRole::Function,
                    CommandResolution::Keyword => SyntaxRole::Keyword,
                    CommandResolution::Builtin => SyntaxRole::Builtin,
                    CommandResolution::Alias => SyntaxRole::Alias,
                    CommandResolution::External => SyntaxRole::ExternalCommand,
                    CommandResolution::NotFound => SyntaxRole::NotFoundCommand,
                    CommandResolution::Unknown => SyntaxRole::UnknownCommand,
                }
            }
        }
    }

    fn classify_possible_command(
        &self,
        name: &str,
        token_range: &Range<usize>,
    ) -> CommandResolution {
        if self.shell.is_keyword(name) {
            return CommandResolution::Keyword;
        } else if self.shell.aliases().contains_key(name) {
            return CommandResolution::Alias;
        } else if self.shell.funcs().get(name).is_some() {
            return CommandResolution::Function;
        } else if self.shell.builtins().contains_key(name) {
            return CommandResolution::Builtin;
        }

        // Short-circuit if the cursor is still in this token (inclusive of its
        // end, so a command still being typed isn't prematurely flagged
        // as not-found).
        if self.cursor >= token_range.start && self.cursor <= token_range.end {
            return CommandResolution::Unknown;
        }

        if fs::contains_path_separator(name) {
            // TODO(highlighting): Should check for executable-ness.
            let candidate_path = self.shell.absolute_path(Path::new(name));
            if candidate_path.exists() {
                CommandResolution::External
            } else {
                CommandResolution::NotFound
            }
        } else if self.shell.find_first_executable_in_path(name).is_some() {
            CommandResolution::External
        } else {
            CommandResolution::NotFound
        }
    }
}

#[cfg(test)]
mod tests;
