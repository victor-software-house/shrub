use std::path::{Path, PathBuf};

use shrub_core::completion::{Completions, ProcessingOptions};
use shrub_core::escape;
use shrub_core::sys::{fs, signal};

#[cfg_attr(
    not(any(reedline_backend, feature = "vt")),
    expect(dead_code, reason = "only the reedline and vt backends complete input")
)]
pub(crate) async fn complete_async(
    shell: &mut shrub_core::Shell<impl shrub_core::ShellExtensions>,
    line: &str,
    pos: usize,
) -> Completions {
    let working_dir = shell.working_dir().to_path_buf();

    // Intentionally ignore any errors that arise.
    let completion_future = shell.complete(line, pos);
    tokio::pin!(completion_future);

    // Wait for the completions to come back or interruption, whichever happens
    // first.
    let result = tokio::select! {
        result = &mut completion_future => {
            result
        }
        _ = signal::await_ctrl_c() => {
            Err(shrub_core::ErrorKind::Interrupted.into())
        },
    };

    let mut completions = result.unwrap_or_else(|_| Completions {
        insertion_index: pos,
        delete_count: 0,
        candidates: Vec::new(),
        options: ProcessingOptions::default(),
    });

    // Look at the line up to 'pos' to check if we're in an unterminated
    // single or double quote string.
    let mut quote_char: Option<char> = None;
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        if i >= pos {
            break;
        }

        if escaped {
            escaped = false;
            continue;
        }

        if let Some(q) = quote_char {
            if c == q {
                quote_char = None;
            }
        } else if c == '\\' {
            escaped = true;
        } else if c == '\'' || c == '\"' {
            quote_char = Some(c);
        }
    }

    let cursor = if pos == line.len() {
        CursorPosition::EndOfLine
    } else {
        CursorPosition::WithinLine
    };

    // Deduplicate the candidates (retaining order), then postprocess them.
    completions.candidates = completions
        .candidates
        .into_iter()
        .collect::<indexmap::IndexSet<_>>()
        .into_iter()
        .map(|candidate| {
            postprocess_completion_candidate(
                candidate,
                &completions.options,
                working_dir.as_ref(),
                cursor,
                quote_char,
            )
        })
        .collect();

    completions
}

/// Where the cursor is in the line being completed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CursorPosition {
    /// The cursor is at the end of the line, so a completed word may take a
    /// trailing space.
    EndOfLine,
    /// More text follows the cursor, so a completed word takes no trailing
    /// space.
    WithinLine,
}

#[cfg_attr(
    all(not(test), not(any(reedline_backend, feature = "vt"))),
    expect(dead_code, reason = "only the reedline and vt backends complete input")
)]
fn postprocess_completion_candidate(
    mut candidate: String,
    options: &ProcessingOptions,
    working_dir: &Path,
    cursor: CursorPosition,
    quote_char: Option<char>,
) -> String {
    if options.treat_as_filenames {
        // Check if it's a directory.
        if !fs::ends_with_path_separator(&candidate) {
            let candidate_path = Path::new(&candidate);
            let abs_candidate_path = if candidate_path.is_absolute() {
                PathBuf::from(candidate_path)
            } else {
                working_dir.join(candidate_path)
            };

            if abs_candidate_path.is_dir() {
                // Use forward slash: backslash is the shell escape character.
                candidate.push('/');
            }
        }

        if !options.no_autoquote_filenames {
            let quote_mode = match quote_char {
                Some('\'') => escape::QuoteMode::SingleQuote,
                Some('\"') => escape::QuoteMode::DoubleQuote,
                _ => escape::QuoteMode::BackslashEscape,
            };

            // Like bash, leave a `~` unquoted, so a `~user` completion still
            // expands.
            let options = escape::QuoteOptions::builder()
                .preferred_mode(quote_mode)
                .leave_tilde(true)
                .build();
            candidate = escape::quote(&candidate, &options).to_string();
        }
    }
    if cursor == CursorPosition::EndOfLine
        && !options.no_trailing_space_at_end_of_line
        && (!options.treat_as_filenames || !fs::ends_with_path_separator(&candidate))
    {
        candidate.push(' ');
    }

    candidate
}

#[cfg(test)]
mod tests {

    use super::*;

    /// Quotes a file-name candidate completed at the end of the line.
    fn quoted_file_name(candidate: &str) -> String {
        let options = ProcessingOptions {
            treat_as_filenames: true,
            ..Default::default()
        };
        postprocess_completion_candidate(
            candidate.to_owned(),
            &options,
            Path::new("/nonexistent"),
            CursorPosition::EndOfLine,
            None,
        )
    }

    #[test]
    fn file_names_are_quoted_like_bash() {
        // Like bash, a `~user` candidate isn't quoted, so it still expands...
        assert_eq!(quoted_file_name("~root"), "~root ");
        // ...but a leading `#` is, so it doesn't start a comment.
        assert_eq!(quoted_file_name("#hash"), r"\#hash ");
        assert_eq!(quoted_file_name("a b"), r"a\ b ");
        // Like bash, a comma isn't special on its own.
        assert_eq!(quoted_file_name("a,b"), "a,b ");
    }
}
