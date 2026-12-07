//! Word expansion utilities.

use itertools::Itertools;
use shrub_parser::word::{ParameterExpr, ParameterTransformOp};

use crate::shell::Shell;
use crate::{ExecutionParameters, error, extensions, patterns, trace_categories};

mod entry;
mod fieldsplit;
mod lookup;
mod parameter;
mod parameter_expr;
mod pieces;
mod transform;
mod word;

pub use entry::assign_to_named_parameter;
pub(crate) use entry::{
    basic_expand_assignment_word, basic_expand_heredoc_word, basic_expand_pattern,
    basic_expand_regex, basic_expand_word, basic_expand_word_with_options,
    full_expand_and_split_word, full_expand_and_split_word_with_options,
};
use parameter::{ElementJoin, Indirection};
use pieces::{Expansion, ExpansionPiece, WordField};

/// Controls how the expander handles a backslash-escape sequence (`\X`)
/// when it appears outside any explicit quoting (single, double, ANSI-C).
/// Inside actual double-quoted text, the parser's own escape rules apply
/// and this setting is ignored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum UnquotedBackslashHandling {
    /// Default unquoted shell semantics: the backslash is consumed and `X`
    /// is preserved literally.
    #[default]
    Strip,
    /// The backslash and `X` are both preserved verbatim. Useful in pattern
    /// contexts where the matcher will interpret the backslash itself.
    Preserve,
    /// Treat `\X` as if it were inside a double-quoted string: the backslash
    /// is consumed only when `X` is one of the characters that double-quote
    /// syntax treats as escapable; otherwise both characters are preserved.
    /// A backslash followed by a literal newline is a line continuation
    /// (both characters are consumed). Used by prompt-string expansion.
    DoubleQuoted,
}

/// Options to customize the behavior of the word expander.
#[derive(Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one field per expansion step that a caller can turn off"
)]
pub(crate) struct ExpanderOptions {
    /// Whether to perform tilde-expansion.
    pub tilde_expand: bool,
    /// Whether to perform brace-expansion.
    pub brace_expand: bool,
    /// Whether to perform command substitutions. If disabled, command
    /// substitutions are replaced with an empty string.
    pub execute_command_substitutions: bool,
    /// Whether to perform pathname expansion (globbing). If disabled, glob
    /// patterns are returned as literal strings.
    pub pathname_expand: bool,
    /// How to handle backslash-escape sequences encountered outside of any
    /// explicit quoting. See [`UnquotedBackslashHandling`] for details.
    pub unquoted_backslash_handling: UnquotedBackslashHandling,
}

impl Default for ExpanderOptions {
    fn default() -> Self {
        Self {
            tilde_expand: true,
            brace_expand: true,
            execute_command_substitutions: true,
            pathname_expand: true,
            unquoted_backslash_handling: UnquotedBackslashHandling::default(),
        }
    }
}

/// The set of characters that, when preceded by a backslash inside a
/// double-quoted string, form a valid escape sequence (the backslash is
/// consumed). Any other character's backslash is preserved literally.
/// Newline is a special case: `\<newline>` is a line continuation and
/// consumes both characters, leaving nothing.
pub(crate) const DOUBLE_QUOTED_ESCAPE_CHARS: &[char] = &['\\', '$', '`', '"', '\n'];

struct WordExpander<'a, SE: extensions::ShellExtensions> {
    /// The shell in which to perform expansion.
    shell: &'a mut Shell<SE>,
    /// The execution parameters to use during expansion.
    params: &'a ExecutionParameters,
    /// The parser options to use during expansion.
    parser_options: shrub_parser::ParserOptions,
    /// The expansion steps to perform, and how to handle unquoted backslashes.
    /// Tilde expansion is applied through `parser_options` instead.
    options: ExpanderOptions,
    /// Whether we are currently expanding inside a double-quoted context.
    in_double_quotes: bool,
    /// Whether to use heredoc expansion semantics (literal quotes, no brace
    /// expansion).
    heredoc_mode: bool,
}

impl<'a, SE: extensions::ShellExtensions> WordExpander<'a, SE> {
    pub(crate) const fn new(shell: &'a mut Shell<SE>, params: &'a ExecutionParameters) -> Self {
        let parser_options = shell.parser_options();
        Self {
            shell,
            params,
            parser_options,
            options: ExpanderOptions {
                tilde_expand: true,
                brace_expand: true,
                execute_command_substitutions: true,
                pathname_expand: true,
                unquoted_backslash_handling: UnquotedBackslashHandling::Strip,
            },
            in_double_quotes: false,
            heredoc_mode: false,
        }
    }

    pub(crate) const fn new_from_options(
        shell: &'a mut Shell<SE>,
        params: &'a ExecutionParameters,
        options: ExpanderOptions,
    ) -> Self {
        let mut parser_options = shell.parser_options();

        if !options.tilde_expand {
            parser_options.tilde_expansion_at_word_start = false;
            parser_options.tilde_expansion_after_colon = false;
        }

        Self {
            shell,
            params,
            parser_options,
            options,
            in_double_quotes: false,
            heredoc_mode: false,
        }
    }

    /// Apply tilde-expansion, parameter expansion, command substitution, and
    /// arithmetic expansion.
    ///
    /// # Errors
    ///
    /// Returns an error if the word cannot be parsed or an expansion fails, for
    /// example [`error::Failure::BadSubstitution`],
    /// [`error::Failure::TildeWithoutValidHome`],
    /// [`error::Failure::ExpandingUnsetVariable`] under `set -u`, or an
    /// arithmetic or command substitution failure.
    pub(crate) async fn basic_expand_to_str(&mut self, word: &str) -> Result<String, error::Error> {
        let expansion = self.basic_expand(word).await?;
        Ok(self.fields_to_string(expansion))
    }

    /// Join an [`Expansion`]'s fields into a single string for scalar
    /// (non-field-splitting) contexts, following bash rules: `$*`/`${a[*]}`
    /// (`concatenate=true`) join with the first character of IFS, while
    /// `$@`/`${a[@]}` join with a space. A single field (the common case) is
    /// unaffected. Without this, e.g. `x=${arr[*]}` under `IFS=:` would yield
    /// `a b c` instead of bash's `a:b:c`.
    fn fields_to_string(&self, expansion: Expansion) -> String {
        let joiner =
            if expansion.concatenate { self.shell.ifs_joiner() } else { String::from(' ') };
        expansion
            .fields
            .into_iter()
            .map(String::from)
            .join(joiner.as_str())
    }

    /// Apply tilde-expansion, parameter expansion, command substitution, and
    /// arithmetic expansion; yield pieces that could be further processed.
    async fn basic_expand(&mut self, word: &str) -> Result<Expansion, error::Error> {
        tracing::debug!(target: trace_categories::EXPANSION, "Basic expanding: '{word}'");

        // Quick short circuit to avoid more expensive parsing. The characters
        // below are understood to be the *only* ones indicative of
        // *possible* expansion. There's still a possibility no
        // expansion needs to be done, but that's okay; we'll still
        // yield a correct result.
        let expansion_chars: &[char] = if self.heredoc_mode {
            // Heredoc bodies treat quotes as literal; only $, `, and \ trigger
            // expansion.
            &['$', '`', '\\']
        } else {
            &['$', '`', '\\', '\'', '\"', '~', '{']
        };
        if !word.contains(expansion_chars) {
            return Ok(Expansion::from(ExpansionPiece::UnquotedLiteral(
                word.to_owned(),
            )));
        }

        // Apply brace expansion first, before anything else (not applicable to
        // heredoc bodies). Bash performs it before every other
        // expansion and each result is a word of its own; that is what
        // keeps the results separate when IFS lacks a space.
        let Some(brace_words) = self.brace_expand_if_needed(word) else {
            return self.expand_unbraced_word(word).await;
        };

        tracing::debug!(target: trace_categories::EXPANSION, "  => brace expanded to {brace_words:?}");

        // A single result (e.g. `{2..2}`) keeps the inner expansion's
        // properties, such as the `concatenate` flag of "${arr[@]}".
        // With several results each one contributes its fields and
        // array semantics don't propagate.
        if let [only] = brace_words.as_slice() {
            return self.expand_unbraced_word(only).await;
        }

        let mut fields = vec![];
        for brace_word in &brace_words {
            fields.extend(self.expand_unbraced_word(brace_word).await?.fields);
        }

        Ok(Expansion {
            fields,
            ..Expansion::default()
        })
    }

    /// Apply tilde-expansion, parameter expansion, command substitution, and
    /// arithmetic expansion; then perform field splitting and pathname
    /// expansion.
    ///
    /// # Errors
    ///
    /// Returns the errors of basic expansion, plus
    /// [`error::Failure::NoMatch`] when a pathname pattern matches no
    /// files and `failglob` is enabled.
    pub(crate) async fn full_expand_with_splitting(
        &mut self,
        word: &str,
    ) -> Result<Vec<String>, error::Error> {
        // Perform basic expansion first.
        let basic_expansion = self.basic_expand(word).await?;

        // Then split.
        let fields: Vec<WordField> = fieldsplit::split_fields(&self.shell.ifs(), basic_expansion);

        // Now expand pathnames if necessary. This also unquotes as a side
        // effect. We also know a length that the vector may be at
        // minimally.
        let mut result = Vec::with_capacity(fields.len());
        for field in fields {
            if !self.options.pathname_expand || self.shell.options().disable_filename_globbing {
                result.push(String::from(field));
            } else {
                result.extend(self.expand_pathnames_in_field(field)?);
            }
        }

        Ok(result)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one arm per form of parameter expansion"
    )]
    async fn expand_parameter_expr(
        &mut self,
        expr: ParameterExpr,
    ) -> Result<Expansion, error::Error> {
        match expr {
            ParameterExpr::Parameter {
                parameter,
                indirect,
            } => {
                let indirect = Indirection::from(indirect);
                self.expand_parameter(&parameter, indirect).await
            }
            ParameterExpr::UseDefaultValues {
                parameter,
                indirect,
                test,
                word,
            } => {
                self.expand_use_default(parameter, Indirection::from(indirect), test, word)
                    .await
            }
            ParameterExpr::AssignDefaultValues {
                parameter,
                indirect,
                test,
                word,
            } => {
                self.expand_assign_default(parameter, Indirection::from(indirect), test, word)
                    .await
            }
            ParameterExpr::IndicateErrorIfNullOrUnset {
                parameter,
                indirect,
                test,
                error_message,
            } => {
                self.expand_indicate_error_if_null_or_unset(
                    parameter,
                    Indirection::from(indirect),
                    test,
                    error_message,
                )
                .await
            }
            ParameterExpr::UseAlternativeValue {
                parameter,
                indirect,
                test,
                word,
            } => {
                self.expand_use_alternative(parameter, Indirection::from(indirect), test, word)
                    .await
            }
            ParameterExpr::ParameterLength {
                parameter,
                indirect,
            } => {
                self.expand_parameter_length(parameter, Indirection::from(indirect))
                    .await
            }
            ParameterExpr::RemoveSmallestSuffixPattern {
                parameter,
                indirect,
                pattern,
            } => {
                self.expand_pattern_removal(
                    parameter,
                    Indirection::from(indirect),
                    pattern,
                    patterns::remove_smallest_matching_suffix,
                )
                .await
            }
            ParameterExpr::RemoveLargestSuffixPattern {
                parameter,
                indirect,
                pattern,
            } => {
                self.expand_pattern_removal(
                    parameter,
                    Indirection::from(indirect),
                    pattern,
                    patterns::remove_largest_matching_suffix,
                )
                .await
            }
            ParameterExpr::RemoveSmallestPrefixPattern {
                parameter,
                indirect,
                pattern,
            } => {
                self.expand_pattern_removal(
                    parameter,
                    Indirection::from(indirect),
                    pattern,
                    patterns::remove_smallest_matching_prefix,
                )
                .await
            }
            ParameterExpr::RemoveLargestPrefixPattern {
                parameter,
                indirect,
                pattern,
            } => {
                self.expand_pattern_removal(
                    parameter,
                    Indirection::from(indirect),
                    pattern,
                    patterns::remove_largest_matching_prefix,
                )
                .await
            }
            ParameterExpr::Substring {
                parameter,
                indirect,
                offset,
                length,
            } => {
                self.expand_substring(parameter, Indirection::from(indirect), offset, length)
                    .await
            }
            ParameterExpr::Transform {
                parameter,
                indirect,
                op: ParameterTransformOp::ToAttributeFlags,
            } => {
                self.expand_attribute_flags(parameter, Indirection::from(indirect))
                    .await
            }
            ParameterExpr::Transform {
                parameter,
                indirect,
                op: ParameterTransformOp::ToAssignmentLogic,
            } => {
                self.expand_assignment_logic(parameter, Indirection::from(indirect))
                    .await
            }
            ParameterExpr::Transform {
                parameter,
                indirect,
                op,
            } => {
                self.expand_transform(parameter, Indirection::from(indirect), op)
                    .await
            }
            ParameterExpr::UppercaseFirstChar {
                parameter,
                indirect,
                pattern,
            } => {
                self.expand_uppercase_first_char(parameter, Indirection::from(indirect), pattern)
                    .await
            }
            ParameterExpr::UppercasePattern {
                parameter,
                indirect,
                pattern,
            } => {
                self.expand_uppercase_pattern(parameter, Indirection::from(indirect), pattern)
                    .await
            }
            ParameterExpr::LowercaseFirstChar {
                parameter,
                indirect,
                pattern,
            } => {
                self.expand_lowercase_first_char(parameter, Indirection::from(indirect), pattern)
                    .await
            }
            ParameterExpr::LowercasePattern {
                parameter,
                indirect,
                pattern,
            } => {
                self.expand_lowercase_pattern(parameter, Indirection::from(indirect), pattern)
                    .await
            }
            ParameterExpr::ReplaceSubstring {
                parameter,
                indirect,
                pattern,
                replacement,
                scope,
            } => {
                self.expand_replace_substring(
                    parameter,
                    Indirection::from(indirect),
                    pattern,
                    replacement,
                    scope,
                )
                .await
            }
            ParameterExpr::VariableNames {
                prefix,
                concatenate,
            } => Ok(self.expand_variable_names(&prefix, ElementJoin::from(concatenate))),
            ParameterExpr::MemberKeys {
                variable_name,
                concatenate,
            } => Ok(self.expand_member_keys(variable_name, ElementJoin::from(concatenate))),
        }
    }
}

#[expect(clippy::panic_in_result_fn, reason = "assertions in a fallible test")]
#[cfg(test)]
mod tests;
