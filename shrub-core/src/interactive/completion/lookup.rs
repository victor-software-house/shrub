//! Word, variable and command candidates, the basic lookup, and filters.

use std::borrow::Cow;
use std::mem;

use itertools::Itertools;
use shrub_parser::word;
use shrub_parser::word::WordPiece;

use super::files::{FileFilter, get_file_completions};
use super::{Context, ProcessingOptions, quoting};
use crate::pathsearch::CaseSensitivity;
use crate::{Shell, error, extensions, patterns, sys};

// `compgen -W` splits unquoted literal IFS characters before expanding each
// resulting word.
pub(super) fn split_completion_word_list(
    word_list: &str,
    ifs: &str,
    parser_options: &shrub_parser::ParserOptions,
) -> Result<Vec<String>, error::Error> {
    // Like bash, quoting left open at the end runs to the end of the list.
    let mut word_list = word_list.to_owned();
    quoting::close(&mut word_list);
    let word_list = word_list.as_str();

    let pieces = word::parse(word_list, parser_options)?;
    let mut words = vec![];
    let mut current_word = String::new();

    for piece in pieces {
        let source = word_list
            .get(piece.start_index..piece.end_index)
            .ok_or_else(|| {
                error::Failure::InternalError(String::from(
                    "word parser returned an invalid source span",
                ))
            })?;

        if matches!(piece.piece, WordPiece::Text(_)) {
            for c in source.chars() {
                if ifs.contains(c) {
                    if !current_word.is_empty() {
                        words.push(mem::take(&mut current_word));
                    }
                } else {
                    current_word.push(c);
                }
            }
        } else {
            current_word.push_str(source);
        }
    }

    if !current_word.is_empty() {
        words.push(current_word);
    }

    Ok(words)
}

/// Attempts to complete a variable name from the given token.
/// Returns the candidates and how to process them if the token looks like a
/// variable reference being typed, or `None` if file/command completion should
/// be used instead.
///
/// # Arguments
///
/// * `shell` - The shell instance to use for variable lookup.
/// * `token` - The token being completed. May be empty.
fn try_get_variable_completions(
    shell: &Shell<impl extensions::ShellExtensions>,
    token: &str,
) -> Option<(Vec<String>, ProcessingOptions)> {
    // Determine if this is a braced or unbraced variable reference
    let (var_prefix, use_braces) = if let Some(prefix) = token.strip_prefix("${") {
        // For braced: only complete if brace isn't closed yet
        if prefix.contains('}') {
            return None;
        }
        (prefix, true)
    } else {
        let prefix = token.strip_prefix('$')?;
        (prefix, false)
    };

    // If there's a path separator, this is a path like $HOME/foo, not a
    // variable to complete
    if sys::fs::contains_path_separator(var_prefix) {
        return None;
    }

    // Find matching variables
    let mut candidates: Vec<String> = shell
        .env()
        .iter()
        .filter(|(key, _)| key.starts_with(var_prefix))
        .map(
            |(key, _)| {
                if use_braces { format!("${{{key}}}") } else { format!("${key}") }
            },
        )
        .collect();
    candidates.sort();

    // Variable completions should not be treated as filenames (no escaping
    // needed)
    let options = ProcessingOptions {
        treat_as_filenames: false,
        ..ProcessingOptions::default()
    };

    Some((candidates, options))
}

/// Returns the names of the commands that start with `prefix`, in the order
/// bash lists them: aliases, keywords, functions, enabled builtins, then
/// executables in the path.
pub(super) fn command_completions(
    shell: &Shell<impl extensions::ShellExtensions>,
    prefix: &str,
) -> Vec<String> {
    let mut names = Vec::new();

    // Aliases, functions, and builtins are stored unordered; bash enumerates
    // each sorted by name.
    extend_matching(&mut names, shell.aliases().keys().sorted(), prefix);
    extend_matching(&mut names, shell.get_keywords(), prefix);
    extend_matching(
        &mut names,
        shell.funcs().iter().map(|(name, _)| name).sorted(),
        prefix,
    );
    extend_matching(
        &mut names,
        shell
            .builtins()
            .iter()
            .filter(|(_, registration)| !registration.disabled)
            .map(|(name, _)| name)
            .sorted(),
        prefix,
    );
    names.extend(
        shell
            .find_executables_in_path_with_prefix(
                prefix,
                if shell.options().case_insensitive_pathname_expansion {
                    CaseSensitivity::Insensitive
                } else {
                    CaseSensitivity::Sensitive
                },
            )
            .filter_map(|path| Some(path.file_name()?.to_string_lossy().into_owned())),
    );

    names
}

/// Adds the `names` that start with `prefix` to `candidates`.
pub(super) fn extend_matching<S: AsRef<str>>(
    candidates: &mut Vec<String>,
    names: impl IntoIterator<Item = S>,
    prefix: &str,
) {
    candidates.extend(
        names
            .into_iter()
            .filter(|name| name.as_ref().starts_with(prefix))
            .map(|name| name.as_ref().to_owned()),
    );
}

pub(super) async fn get_completions_using_basic_lookup(
    shell: &Shell<impl extensions::ShellExtensions>,
    context: &Context<'_>,
) -> (Vec<String>, ProcessingOptions) {
    let token = context.word;

    // Try variable completion first (e.g., $HO -> $HOME, ${HO -> ${HOME})
    if let Some(answer) = try_get_variable_completions(shell, token) {
        return answer;
    }

    // File completions
    let mut candidates = get_file_completions(shell, token, FileFilter::All).await;

    // If this appears to be the command token (and if there's *some* prefix
    // without a path separator) then also consider whether we should search
    // the path for completions too.
    // TODO(completions): Do a better job than just checking if index == 0.
    let is_command_position = context.line.words.cword == Some(0)
        && !token.is_empty()
        && !sys::fs::contains_path_separator(token);

    if is_command_position {
        candidates.extend(command_completions(shell, token));
        candidates.sort();
    }

    (candidates, ProcessingOptions::default())
}

pub(super) fn completion_filter_pattern_matches(
    pattern: &str,
    candidate: &str,
    token_being_completed: &str,
    shell: &Shell<impl extensions::ShellExtensions>,
) -> Result<bool, error::Error> {
    let pattern = replace_unescaped_ampersands(pattern, token_being_completed);

    //
    // TODO(completions): Replace unescaped '&' with the word being completed.
    //

    let pattern = shell_pattern(shell, pattern.as_ref());

    let matches = pattern.exactly_matches(candidate)?;

    Ok(matches)
}

fn replace_unescaped_ampersands<'a>(pattern: &'a str, replacement: &str) -> Cow<'a, str> {
    let mut in_escape = false;
    let mut insertion_points = vec![];

    for (i, c) in pattern.char_indices() {
        if !in_escape && c == '&' {
            insertion_points.push(i);
        }
        in_escape = !in_escape && c == '\\';
    }

    if insertion_points.is_empty() {
        return pattern.into();
    }

    let mut result = pattern.to_owned();
    for i in insertion_points.iter().rev() {
        result.replace_range(*i..=*i, replacement);
    }

    result.into()
}

/// Returns `pattern`, set to match as the shell's options say.
pub(super) fn shell_pattern(
    shell: &Shell<impl extensions::ShellExtensions>,
    pattern: impl Into<patterns::Pattern>,
) -> patterns::Pattern {
    pattern
        .into()
        .set_extended_globbing(shell.options().extended_globbing)
        .set_case_insensitive(shell.options().case_insensitive_pathname_expansion)
}
