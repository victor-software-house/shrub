//! File name completion.

use std::borrow::Cow;
use std::path::Path;

use shrub_parser::unquote_str;

use super::lookup::shell_pattern;
use crate::expansion::{self, ExpanderOptions};
use crate::{Shell, extensions, patterns, sys};

/// Which files [`get_file_completions`] offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FileFilter {
    /// Every file and directory.
    All,
    /// Only directories.
    Directories,
}

pub(super) async fn get_file_completions(
    shell: &Shell<impl extensions::ShellExtensions>,
    token_to_complete: &str,
    filter: FileFilter,
) -> Vec<String> {
    // Basic-expand the token-to-be-completed; it won't have been expanded to
    // this point.
    let mut throwaway_shell = shell.clone();
    let params = throwaway_shell.default_exec_params();
    let options = ExpanderOptions {
        execute_command_substitutions: false,
        ..Default::default()
    };
    let expanded_token = expansion::basic_expand_word_with_options(
        &mut throwaway_shell,
        &params,
        &unquote_str(token_to_complete),
        &options,
    )
    .await
    .unwrap_or_else(|_err| token_to_complete.to_owned());

    // Normalize path separators before building the glob pattern, because
    // backslash is the escape character in glob syntax and must not be
    // confused with a Windows path separator.
    let expanded_token = sys::fs::normalize_path_separators(&expanded_token).into_owned();

    let glob = std::format!("{expanded_token}*");

    let path_filter = |path: &Path| match filter {
        FileFilter::All => true,
        FileFilter::Directories => shell.absolute_path(path).is_dir(),
    };

    let pattern = shell_pattern(shell, glob);

    let mut completions: Vec<String> = pattern
        .expand(
            shell.working_dir(),
            Some(&path_filter),
            &patterns::FilenameExpansionOptions::default(),
        )
        .unwrap_or_default()
        .into_paths()
        .into_iter()
        .map(|p| match sys::fs::normalize_path_separators(&p) {
            Cow::Borrowed(_) => p,
            Cow::Owned(normalized) => normalized,
        })
        .collect();

    match expanded_token.as_str() {
        "." => {
            completions.push(".".into());
            completions.push("..".into());
        }
        ".." => {
            completions.push("..".into());
        }
        _ => {}
    }

    completions.sort();
    completions.dedup();
    completions
}
