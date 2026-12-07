//! Expanding the pieces of a word: tildes, double quotes, braces and pathnames.

use std::borrow::Cow;
use std::io::Write as _;
use std::mem;

use itertools::Itertools;
use shrub_parser::ast::UnexpandedArithmeticExpr;
use shrub_parser::word;
use shrub_parser::word::{TildeExpr, WordPiece, WordPieceWithSource};

use super::pieces::{Expansion, ExpansionPiece, ExpansionShape, WordField};
use super::transform::coalesce_expansions;
use super::{DOUBLE_QUOTED_ESCAPE_CHARS, UnquotedBackslashHandling, WordExpander};
use crate::arithmetic::ExpandAndEvaluate;
use crate::expand::braceexpansion;
use crate::{commands, error, escape, extensions, patterns, sys, trace_categories};

impl<SE: extensions::ShellExtensions> WordExpander<'_, SE> {
    /// Apply tilde-expansion, parameter expansion, command substitution and
    /// arithmetic expansion to a word that contains no brace expression (or
    /// is one result of one).
    pub(super) async fn expand_unbraced_word(
        &mut self,
        word: &str,
    ) -> Result<Expansion, error::Error> {
        // Heredoc mode only affects top-level parsing (literal quotes);
        // recursive expansion of parameter words (e.g.,
        // ${var:-"default"}) uses normal semantics.
        let pieces = if self.heredoc_mode {
            self.heredoc_mode = false;
            word::parse_heredoc(word, &self.parser_options)?
        } else {
            word::parse(word, &self.parser_options)?
        };

        let mut expansions = Vec::with_capacity(pieces.len());
        for piece in pieces {
            expansions.push(self.expand_word_piece(piece.piece).await?);
        }

        Ok(coalesce_expansions(expansions))
    }

    /// Expand a word used inside a parameter expansion (like the word in
    /// ${param:+word}). When we're already inside double-quotes, we
    /// preserve literal backslashes and quotes (except those escaped in
    /// ways valid in double-quotes) but still expand parameters,
    /// command substitutions, and arithmetic.
    pub(super) async fn expand_parameter_word(
        &mut self,
        word: &str,
    ) -> Result<Expansion, error::Error> {
        let mut expansion = if self.in_double_quotes {
            // When inside double-quotes, we need to parse the word with
            // double-quote semantics. If the word already starts
            // with a double-quote, we need to remove those quotes
            // and expand what's inside with normal (non-double-quote)
            // semantics.
            if let Some(stripped) = word.strip_prefix('"')
                && let Some(inner) = stripped.strip_suffix('"')
            {
                // Remove the surrounding double-quotes and expand the content
                // normally This requires us to temporarily
                // clear in_double_quotes so the inner
                // content gets normal processing.
                let previously_in_double_quotes = self.in_double_quotes;
                self.in_double_quotes = false;

                // Now perform the expansion and make sure to restore the
                // previous state, even if the expansion fails.
                let result = self.basic_expand(inner).await;
                self.in_double_quotes = previously_in_double_quotes;

                result?
            } else {
                // Not double-quoted - wrap in double-quotes to get double-quote
                // parsing semantics
                let wrapped = std::format!(r#""{word}""#);
                self.basic_expand(&wrapped).await?
            }
        } else {
            // When not inside double-quotes, perform normal expansion with
            // quote removal
            self.basic_expand(word).await?
        };

        // The word becomes part of the parameter expansion's result, which bash
        // field-splits as a whole: `${x:-a:b}` under `IFS=:` is two fields.
        for field in &mut expansion.fields {
            for piece in &mut field.0 {
                if let ExpansionPiece::UnquotedLiteral(s) = piece {
                    *piece = ExpansionPiece::Splittable(mem::take(s));
                }
            }
        }

        Ok(expansion)
    }

    /// Performs brace expansion on the word, yielding the resulting words, or
    /// `None` if the word contains no brace expression.
    pub(super) fn brace_expand_if_needed(&self, word: &str) -> Option<Vec<String>> {
        // We perform a non-authoritative check to see if the string *may*
        // contain braces to expand. There may be false positives, but
        // must be no false negatives.
        if !self.options.brace_expand
            || !self.shell.options().perform_brace_expansion
            || !may_contain_braces_to_expand(word)
        {
            return None;
        }

        let brace_expansion_pieces = match word::parse_brace_expansions(word, &self.parser_options)
        {
            Ok(Some(pieces)) => pieces,
            Ok(None) => return None,
            Err(err) => {
                tracing::error!("failed to parse for brace expansion: {err:?}");
                return None;
            }
        };

        tracing::debug!(target: trace_categories::EXPANSION, "Brace expansion pieces: {brace_expansion_pieces:?}");

        // An alternative that expands to nothing yields no word at all (like
        // any other unquoted empty expansion); `{a,}` is just `a`.
        let words = braceexpansion::generate_and_combine_brace_expansions(brace_expansion_pieces)
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();

        Some(words)
    }

    pub(super) fn expand_pathnames_in_field(
        &self,
        field: WordField,
    ) -> Result<Vec<String>, error::Error> {
        let pattern = patterns::Pattern::from(field.clone())
            .set_extended_globbing(self.parser_options.enable_extended_globbing)
            .set_case_insensitive(self.shell.options().case_insensitive_pathname_expansion);

        let options = patterns::FilenameExpansionOptions {
            require_dot_in_pattern_to_match_dot_files: !self.shell.options().glob_matches_dotfiles,
        };

        // On error (e.g. malformed pattern), default to NoGlob so the field
        // passes through as a literal rather than triggering failglob.
        let expansion = pattern
            .expand(
                self.shell.working_dir(),
                Some(&patterns::Pattern::accept_all_expand_filter),
                &options,
            )
            .unwrap_or_default();

        if expansion.is_unmatched_glob()
            && self.shell.options().fail_expansion_on_globs_without_match
        {
            let field_str = String::from(field);
            return Err(error::Failure::NoMatch(field_str).into());
        }

        let paths = expansion.into_paths();
        if paths.is_empty() {
            if self.shell.options().expand_non_matching_patterns_to_null {
                Ok(vec![])
            } else {
                Ok(vec![String::from(field)])
            }
        } else {
            Ok(paths)
        }
    }

    #[async_recursion::async_recursion]
    async fn expand_word_piece(
        &mut self,
        word_piece: WordPiece,
    ) -> Result<Expansion, error::Error> {
        let expansion: Expansion = match word_piece {
            WordPiece::Text(s) => Expansion::from(ExpansionPiece::UnquotedLiteral(s)),
            WordPiece::SingleQuotedText(s) => Expansion::from(ExpansionPiece::Unsplittable(s)),
            WordPiece::AnsiCQuotedText(s) => {
                let (expanded, _) = escape::expand_backslash_escapes(
                    s.as_str(),
                    escape::EscapeExpansionMode::AnsiCQuotes,
                )?;
                Expansion::from(ExpansionPiece::Unsplittable(
                    String::from_utf8_lossy(expanded.as_slice()).into_owned(),
                ))
            }
            WordPiece::DoubleQuotedSequence(pieces)
            | WordPiece::GettextDoubleQuotedSequence(pieces) => {
                let pieces_is_empty = pieces.is_empty();

                // Save the previous state and set the flag
                let previously_in_double_quotes = self.in_double_quotes;
                self.in_double_quotes = true;

                // Process pieces; don't inspect the result yet, so we can make
                // sure we restore the previous value of the 'in_double_quotes'
                // flag.
                let result = self.process_double_quoted_pieces(pieces).await;

                // Restore the previous state
                self.in_double_quotes = previously_in_double_quotes;

                // Now we can inspect the result.
                let mut fields = result?;

                // If there were no pieces, then make sure we yield a single
                // field containing an empty, unsplittable
                // string.
                if pieces_is_empty {
                    fields.push(WordField::from(ExpansionPiece::Unsplittable(String::new())));
                }

                Expansion {
                    fields,
                    concatenate: false,
                    undefined: false,
                    shape: ExpansionShape::String,
                }
            }
            WordPiece::TildeExpansion(tilde_expr) => Expansion::from(ExpansionPiece::Unsplittable(
                self.expand_tilde_expression(&tilde_expr)?.to_string(),
            )),
            WordPiece::ParameterExpansion(p) => self.expand_parameter_expr(p).await?,
            WordPiece::BackquotedCommandSubstitution(s) | WordPiece::CommandSubstitution(s) => {
                let mut cmd_output = if self.options.execute_command_substitutions {
                    commands::invoke_command_in_subshell_and_get_output(self.shell, self.params, s)
                        .await?
                } else {
                    String::new()
                };

                // Strips null bytes from command substitution output for
                // compatibility.
                if cmd_output.contains('\0') {
                    writeln!(
                        self.params.stderr(self.shell),
                        "warning: command substitution: ignored null byte in input",
                    )?;
                    cmd_output.retain(|c| c != '\0');
                }

                // We trim trailing newlines, per spec.
                let trimmed_len = cmd_output.trim_end_matches('\n').len();
                cmd_output.truncate(trimmed_len);

                Expansion::from(ExpansionPiece::Splittable(cmd_output))
            }
            WordPiece::EscapeSequence(s) => {
                let Some(escaped) = s.strip_prefix('\\') else {
                    // We don't ever expect this case, as it breaks our
                    // invariant--but we handle it to avoid
                    // panicking.
                    return Ok(Expansion::from(ExpansionPiece::Unsplittable(s)));
                };

                // Inside actual double-quoted text, the parser only emits an
                // EscapeSequence for `\X` where X is double-quote-escapable;
                // we always strip the backslash there.
                if self.in_double_quotes {
                    return Ok(Expansion::from(ExpansionPiece::Unsplittable(
                        escaped.to_owned(),
                    )));
                }

                match self.options.unquoted_backslash_handling {
                    UnquotedBackslashHandling::Strip => {
                        // Default unquoted semantics: consume the backslash.
                        Expansion::from(ExpansionPiece::Unsplittable(escaped.to_owned()))
                    }
                    UnquotedBackslashHandling::Preserve => {
                        // Preserve `\X` verbatim (e.g., for pattern syntax).
                        Expansion::from(ExpansionPiece::Splittable(s))
                    }
                    UnquotedBackslashHandling::DoubleQuoted => {
                        // `\<newline>` is a line continuation: both characters
                        // are consumed.
                        if escaped.starts_with('\n') {
                            Expansion::from(ExpansionPiece::Unsplittable(String::new()))
                        } else if escaped.starts_with(DOUBLE_QUOTED_ESCAPE_CHARS) {
                            // Consume the backslash; preserve the next char.
                            Expansion::from(ExpansionPiece::Unsplittable(escaped.to_owned()))
                        } else {
                            // Preserve both characters.
                            Expansion::from(ExpansionPiece::Unsplittable(s))
                        }
                    }
                }
            }
            WordPiece::ArithmeticExpression(e) => Expansion::from(ExpansionPiece::Splittable(
                self.expand_arithmetic_expr(e).await?,
            )),
        };

        Ok(expansion)
    }

    fn expand_tilde_expression(
        &self,
        tilde_expr: &TildeExpr,
    ) -> Result<Cow<'_, str>, error::Error> {
        match tilde_expr {
            TildeExpr::Home => self.shell.home_dir().map_or_else(
                || Err(error::Failure::TildeWithoutValidHome.into()),
                |home_dir| Ok(Cow::Owned(home_dir.to_string_lossy().to_string())),
            ),
            TildeExpr::UserHome(username) => Ok(sys::users::get_user_home_dir(username)
                .map_or_else(
                    || Cow::Owned(std::format!("~{username}")),
                    |p| Cow::Owned(p.to_string_lossy().to_string()),
                )),
            TildeExpr::WorkingDir => Ok(self.shell.working_dir().to_string_lossy()),
            TildeExpr::OldWorkingDir => {
                Ok(self.shell.env_str("OLDPWD").unwrap_or(Cow::Borrowed("~-")))
            }
            TildeExpr::NthDirFromBottomOfDirStack { n } => {
                let dir_stack_count = self.shell.directory_stack().len();

                Ok(self.shell.directory_stack().get(*n).map_or_else(
                    || {
                        if *n == dir_stack_count {
                            self.shell.working_dir().to_string_lossy()
                        } else {
                            Cow::Owned(std::format!("~-{n}"))
                        }
                    },
                    |dir| dir.to_string_lossy(),
                ))
            }
            TildeExpr::NthDirFromTopOfDirStack { n, plus_used } => {
                if *n == 0 {
                    return Ok(self.shell.working_dir().to_string_lossy());
                }

                let dir_stack_count = self.shell.directory_stack().len();
                if dir_stack_count >= *n
                    && let Some(dir) = self.shell.directory_stack().get(dir_stack_count - *n)
                {
                    return Ok(dir.to_string_lossy());
                }

                let plus_or_nothing = if *plus_used { "+" } else { "" };
                Ok(Cow::Owned(std::format!("~{plus_or_nothing}{n}")))
            }
        }
    }

    /// Helper function to process pieces within a double-quoted sequence.
    /// This ensures proper handling of concatenation and field building.
    async fn process_double_quoted_pieces(
        &mut self,
        pieces: Vec<WordPieceWithSource>,
    ) -> Result<Vec<WordField>, error::Error> {
        let mut fields: Vec<WordField> = vec![];
        let concatenation_joiner = self.shell.ifs_joiner();

        for piece in pieces {
            let Expansion {
                fields: this_fields,
                concatenate,
                shape: _,
                undefined: _,
            } = self.expand_word_piece(piece.piece).await?;

            let fields_to_append = if concatenate {
                #[expect(
                    unstable_name_collisions,
                    reason = "itertools' intersperse shares its name with an unstable std method"
                )]
                let mut concatenated: Vec<ExpansionPiece> = this_fields
                    .into_iter()
                    .map(|WordField(pieces)| {
                        pieces
                            .into_iter()
                            .map(ExpansionPiece::make_unsplittable)
                            .collect()
                    })
                    .intersperse(vec![ExpansionPiece::Unsplittable(
                        concatenation_joiner.clone(),
                    )])
                    .flatten()
                    .collect();

                // If there were no pieces, make sure there's an empty string
                // after concatenation.
                if concatenated.is_empty() {
                    concatenated.push(ExpansionPiece::Splittable(String::new()));
                }

                vec![WordField(concatenated)]
            } else {
                this_fields
            };

            for (i, WordField(next_pieces)) in fields_to_append.into_iter().enumerate() {
                // Flip to unsplittable.
                let mut next_pieces: Vec<_> = next_pieces
                    .into_iter()
                    .map(ExpansionPiece::make_unsplittable)
                    .collect();

                if i == 0
                    && let Some(WordField(last_pieces)) = fields.last_mut()
                {
                    last_pieces.append(&mut next_pieces);
                    continue;
                }

                fields.push(WordField(next_pieces));
            }
        }

        Ok(fields)
    }

    async fn expand_arithmetic_expr(
        &mut self,
        expr: UnexpandedArithmeticExpr,
    ) -> Result<String, error::Error> {
        let value = expr.eval(self.shell, self.params).await?;
        Ok(value.to_string())
    }
}

fn may_contain_braces_to_expand(s: &str) -> bool {
    // This is a completely inaccurate but quick heuristic used to see if
    // it's even worth properly parsing the string to find brace expressions.
    // It's mostly used to avoid more expensive parsing just because we've
    // encountered a brace used in a parameter expansion.
    let mut last_was_unescaped_dollar_sign = false;
    let mut last_was_escape = false;
    let mut saw_opening_brace = false;
    let mut saw_closing_brace = false;
    for c in s.chars() {
        if !last_was_unescaped_dollar_sign {
            if c == '{' {
                saw_opening_brace = true;
            } else if c == '}' {
                saw_closing_brace = true;
                if saw_opening_brace {
                    return true;
                }
            }
        }

        last_was_unescaped_dollar_sign = !last_was_escape && c == '$';
        last_was_escape = c == '\\';
    }

    saw_opening_brace && saw_closing_brace
}
