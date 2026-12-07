//! Completion specs and their options: generating and completing candidates.

use std::collections::BTreeSet;

use shrub_parser::unquote_str;

use super::files::{FileFilter, get_file_completions};
use super::invoke::{call_completion_command, call_completion_function};
use super::lookup::{completion_filter_pattern_matches, shell_pattern, split_completion_word_list};
use super::{
    CompleteAction, Context, Generated, InProgressCompletion, InProgressScope, LineContext,
    ProcessingOptions, SpecCandidates, words,
};
use crate::expansion::ExpanderOptions;
use crate::{Shell, error, expansion, extensions, patterns, trace_categories};

/// Options influencing how command completions are generated. Each one's name
/// (e.g. `nospace`) is what `complete -o` takes; they're declared in the order
/// bash lists them.
#[derive(
    Clone,
    Copy,
    Debug,
    Eq,
    Hash,
    Ord,
    PartialEq,
    PartialOrd,
    strum_macros::EnumIter,
    strum_macros::EnumMessage,
    strum_macros::EnumString,
    strum_macros::IntoStaticStr,
)]
#[strum(serialize_all = "lowercase")]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CompleteOption {
    /// Perform rest of default completions if no completions are generated.
    BashDefault,
    /// Use default filename completion if no completions are generated.
    Default,
    /// Treat completions as directory names.
    DirNames,
    /// Treat completions as filenames.
    FileNames,
    /// Suppress default auto-quotation of completions.
    NoQuote,
    /// Do not sort completions.
    NoSort,
    /// Do not append a trailing space to completions at the end of the input
    /// line.
    NoSpace,
    /// Also generate directory completions.
    PlusDirs,
}

/// Options for generating completions: which [`CompleteOption`]s are enabled.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GenerationOptions {
    enabled: BTreeSet<CompleteOption>,
}

impl FromIterator<CompleteOption> for GenerationOptions {
    /// Returns options with just the given ones enabled.
    fn from_iter<I: IntoIterator<Item = CompleteOption>>(iter: I) -> Self {
        Self {
            enabled: iter.into_iter().collect(),
        }
    }
}

impl GenerationOptions {
    /// Returns whether `option` is enabled.
    #[must_use]
    pub fn get(&self, option: CompleteOption) -> bool {
        self.enabled.contains(&option)
    }

    /// Enables or disables `option`.
    #[expect(
        clippy::fn_params_excessive_bools,
        reason = "the parameter is the value of the completion option"
    )]
    pub fn set(&mut self, option: CompleteOption, enabled: bool) {
        if enabled {
            self.enabled.insert(option);
        } else {
            self.enabled.remove(&option);
        }
    }
}

/// Encapsulates a command completion specification; provides policy for how to
/// generate completions for a given input.
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Spec {
    //
    // Options
    /// Options to use for completion.
    pub options: GenerationOptions,

    //
    // Generators
    /// Actions to take to generate completions.
    pub actions: Vec<CompleteAction>,
    /// Optionally, a glob pattern whose expansion will be used as completions.
    pub glob_pattern: Option<String>,
    /// Optionally, a list of words to use as completions.
    pub word_list: Option<String>,
    /// Optionally, the name of a shell function to invoke to generate
    /// completions.
    pub function_name: Option<String>,
    /// Optionally, the name of a command to execute to generate completions.
    pub command: Option<String>,

    //
    // Filters
    /// Optionally, a pattern to filter completions (`complete -X`), as given:
    /// candidates it matches are removed, or, if it starts with a `!` (that
    /// doesn't start an extglob pattern), those it doesn't match.
    pub filter_pattern: Option<String>,

    //
    // Transformers
    /// Optionally, provides a prefix to be prepended to all completion
    /// candidates.
    pub prefix: Option<String>,
    /// Optionally, provides a suffix to be appended to all completion
    /// candidates.
    pub suffix: Option<String>,
}

impl Spec {
    /// Generates this spec's completion candidates for `word`, a word on its
    /// own (not part of a line being completed), as the `compgen` builtin
    /// does: with any fallbacks its options ask for added, and like bash,
    /// in the order generated (sorting is for showing them to a user). A
    /// completion function or command run for `word` is told, like bash's,
    /// about an empty line being completed for `compgen`.
    ///
    /// This doesn't start a completion in progress, so the `compopt` builtin
    /// can't change the options applied to the candidates. Like bash, a
    /// completion function that asks for completion to restart generates no
    /// candidates.
    ///
    /// # Arguments
    ///
    /// * `shell` - The shell instance to use for completion generation.
    /// * `word` - The word to generate candidates for, as typed (with any
    ///   quoting).
    ///
    /// # Errors
    ///
    /// Returns an error if running the completion generator fails, for example
    /// when a completion function or command cannot be executed, or when
    /// globbing or word expansion fails.
    pub async fn generate(
        &self,
        shell: &mut Shell<impl extensions::ShellExtensions>,
        word: &str,
    ) -> Result<Vec<String>, error::Error> {
        let word = unquote_str(word);
        let context = Context {
            word: &word,
            line: LineContext {
                input: "",
                cursor: 0,
                words: &words::NO_WORDS,
                command_name: Some("compgen"),
                comp_type: 0,
                comp_key: 0,
            },
        };

        let Generated::Candidates(SpecCandidates {
            candidates,
            file_names: _,
        }) = self.generate_candidates(shell, &context).await?
        else {
            return Ok(Vec::new());
        };

        let (candidates, _options) = self
            .apply_options(shell, &context, candidates, self.options.clone())
            .await;
        Ok(candidates)
    }

    /// Completes the word being completed in `context`'s line, with a
    /// completion in progress for it (see [`InProgressCompletion`]) while
    /// its candidates are generated, so the `compopt` builtin can change
    /// the options applied to them. Returns the candidates, sorted unless
    /// `nosort`, and how to process them.
    pub(super) async fn complete(
        &self,
        shell: &mut Shell<impl extensions::ShellExtensions>,
        context: &Context<'_>,
    ) -> Result<Generated<(Vec<String>, ProcessingOptions)>, error::Error> {
        let mut scope = InProgressScope::start(
            shell,
            InProgressCompletion {
                options: self.options.clone(),
            },
        );

        let Generated::Candidates(SpecCandidates {
            candidates,
            file_names,
        }) = self.generate_candidates(scope.shell, context).await?
        else {
            return Ok(Generated::Restart);
        };

        // Apply the options as `compopt` left them, and as generating the
        // candidates did.
        let mut options = scope.take_options().unwrap_or_else(|| self.options.clone());
        if file_names {
            options.set(CompleteOption::FileNames, true);
        }
        let sort = !options.get(CompleteOption::NoSort);
        let (mut candidates, processing_options) = self
            .apply_options(scope.shell, context, candidates, options)
            .await;
        if sort {
            candidates.sort();
        }
        Ok(Generated::Candidates((candidates, processing_options)))
    }

    /// Generates this spec's candidates, before its options are applied.
    async fn generate_candidates(
        &self,
        shell: &mut Shell<impl extensions::ShellExtensions>,
        context: &Context<'_>,
    ) -> Result<Generated<SpecCandidates>, error::Error> {
        // Generate completions based on any provided actions (and on words).
        let SpecCandidates {
            mut candidates,
            file_names,
        } = self.generate_action_completions(shell, context).await?;
        if let Some(word_list) = &self.word_list {
            let params = shell.default_exec_params();
            let unexpanded_words =
                split_completion_word_list(word_list, &shell.ifs(), &shell.parser_options())?;
            let options = ExpanderOptions {
                pathname_expand: false,
                ..Default::default()
            };
            let mut words = vec![];
            for word in unexpanded_words {
                words.extend(
                    expansion::full_expand_and_split_word_with_options(
                        shell, &params, word, &options,
                    )
                    .await?,
                );
            }
            candidates.extend(
                words
                    .into_iter()
                    .filter(|word| word.starts_with(context.word)),
            );
        }

        if let Some(glob_pattern) = &self.glob_pattern {
            let pattern = shell_pattern(shell, glob_pattern.as_str());

            let expansions = pattern
                .expand(
                    shell.working_dir(),
                    Some(&patterns::Pattern::accept_all_expand_filter),
                    &patterns::FilenameExpansionOptions::default(),
                )?
                .into_paths();

            candidates.extend(expansions);
        }
        if let Some(function_name) = &self.function_name {
            match call_completion_function(shell, function_name, context).await? {
                Generated::Candidates(new_candidates) => candidates.extend(new_candidates),
                Generated::Restart => return Ok(Generated::Restart),
            }
        }
        if let Some(command) = &self.command {
            candidates.extend(call_completion_command(shell, command, context).await?);
        }

        // Apply filter pattern, if present. Anything the filter selects gets
        // removed.
        if let Some(filter_pattern) = &self.filter_pattern
            && !filter_pattern.is_empty()
        {
            let mut updated = Vec::new();

            // Like bash, a leading `!` (unless extglob is on and it starts a
            // `!(...)` pattern) inverts the filter, which then
            // keeps what it matches.
            let (pattern, keep_matches) = match filter_pattern.strip_prefix('!') {
                Some(rest) if !(shell.options().extended_globbing && rest.starts_with('(')) => {
                    (rest, true)
                }
                _ => (filter_pattern.as_str(), false),
            };

            for candidate in candidates {
                let matches = completion_filter_pattern_matches(
                    pattern,
                    candidate.as_str(),
                    context.word,
                    shell,
                )?;

                if matches == keep_matches {
                    updated.push(candidate);
                }
            }

            candidates = updated;
        }

        // Add prefix and/or suffix, if present.
        if self.prefix.is_some() || self.suffix.is_some() {
            let empty = String::new();
            let prefix = self.prefix.as_ref().unwrap_or(&empty);
            let suffix = self.suffix.as_ref().unwrap_or(&empty);

            let mut updated = Vec::with_capacity(candidates.len() * (prefix.len() + suffix.len()));
            for candidate in candidates {
                updated.push(std::format!("{prefix}{candidate}{suffix}"));
            }

            candidates = updated;
        }

        Ok(Generated::Candidates(SpecCandidates {
            candidates,
            file_names,
        }))
    }

    /// Applies `options` to the candidates this spec generated, adding any
    /// fallbacks they ask for; returns them and how to process them.
    async fn apply_options(
        &self,
        shell: &Shell<impl extensions::ShellExtensions>,
        context: &Context<'_>,
        mut candidates: Vec<String>,
        options: GenerationOptions,
    ) -> (Vec<String>, ProcessingOptions) {
        let mut processing_options = ProcessingOptions {
            treat_as_filenames: options.get(CompleteOption::FileNames),
            no_autoquote_filenames: options.get(CompleteOption::NoQuote),
            no_trailing_space_at_end_of_line: options.get(CompleteOption::NoSpace),
        };

        // plusdirs always adds directory names; dirnames only does so when
        // nothing else matched.
        if options.get(CompleteOption::PlusDirs)
            || (options.get(CompleteOption::DirNames) && candidates.is_empty())
        {
            let mut dir_candidates =
                get_file_completions(shell, context.word, FileFilter::Directories).await;

            // If directories are all we have, let them be marked as such.
            if candidates.is_empty() && shell.completion_config().fallback_options.mark_directories
            {
                processing_options.treat_as_filenames = true;
            }

            candidates.append(&mut dir_candidates);
        }

        // If we still have no candidates, and bashdefault completions were
        // requested, then generate those.
        if candidates.is_empty() && options.get(CompleteOption::BashDefault) {
            // TODO(completions): it's not clear what default "bash" completions
            // means. From basic testing, this doesn't seem to
            // include basic file and directory name completion.
            tracing::debug!(target: trace_categories::COMPLETION, "unimplemented: complete -o bashdefault");
        }

        // If we still have no candidates, and default completions were
        // requested, then generate those.
        if candidates.is_empty() && options.get(CompleteOption::Default) {
            // N.B. We approximate "default" readline completion behavior by
            // getting file and dir completions.
            let filter = if options.get(CompleteOption::DirNames) {
                FileFilter::Directories
            } else {
                FileFilter::All
            };
            let mut default_candidates = get_file_completions(shell, context.word, filter).await;
            candidates.append(&mut default_candidates);

            if shell.completion_config().fallback_options.mark_directories {
                processing_options.treat_as_filenames = true;
            }
        }

        (candidates, processing_options)
    }
}
