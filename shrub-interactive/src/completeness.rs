//! Deciding whether accumulated input forms a complete shell program.
//!
//! Input backends read a line at a time and need to know when they have enough
//! to hand over for execution.

use shrub_core::Shell;

/// Returns whether the given accumulated input is an incomplete shell program,
/// i.e. whether more input must be read before it can be executed.
///
/// Acquires the shell lock without blocking. Input is read between commands,
/// with no other task holding the lock, so acquisition is expected to succeed;
/// blocking instead isn't an option because backends also run on
/// single-threaded runtimes.
///
/// # Arguments
///
/// * `shell_ref` - The shell whose parsing options should be used.
/// * `input` - The input accumulated so far.
#[cfg_attr(
    not(any(reedline_backend, feature = "minimal")),
    expect(
        dead_code,
        reason = "only the reedline and minimal backends check for incomplete input"
    )
)]
pub(crate) fn needs_more_input(
    shell_ref: &crate::ShellRef<impl shrub_core::ShellExtensions>,
    input: &str,
) -> bool {
    let Ok(shell) = shell_ref.try_lock() else {
        tracing::warn!("shell was unexpectedly busy; treating input as complete");
        return false;
    };

    needs_more_input_locked(&shell, input)
}

/// Returns whether more input is needed, given an already-acquired shell.
#[cfg_attr(
    all(not(test), not(any(reedline_backend, feature = "minimal"))),
    expect(
        dead_code,
        reason = "only the reedline and minimal backends check for incomplete input"
    )
)]
fn needs_more_input_locked(shell: &Shell<impl shrub_core::ShellExtensions>, input: &str) -> bool {
    match shell.parse_string(input) {
        // Mid-token: unclosed quotes, unterminated here documents, and the
        // like.
        Err(shrub_parser::ParseError::Tokenizing { inner, position: _ })
            if inner.is_incomplete() =>
        {
            true
        }
        // Ran out of tokens partway through a construct; more input may
        // complete it.
        Err(shrub_parser::ParseError::ParsingAtEndOfInput) => true,
        // A bad token at a specific position stays bad no matter what follows
        // it.
        Err(_) => false,
        // Parsed cleanly. One catch: a trailing backslash-newline is a line
        // continuation, which the tokenizer drops silently at end of input. Ask
        // again with the newline removed; that leaves the input incomplete
        // (e.g., an unterminated escape, or a here-document body not yet ended)
        // only if that backslash was really escaping the newline.
        Ok(_) => ends_with_line_continuation(shell, input),
    }
}

/// Returns whether the given input ends with a backslash-newline acting as a
/// line continuation.
fn ends_with_line_continuation(
    shell: &Shell<impl shrub_core::ShellExtensions>,
    input: &str,
) -> bool {
    let Some(truncated) = input.strip_suffix('\n') else {
        return false;
    };

    // Keeps the extra parse off the common path.
    if !truncated.ends_with('\\') {
        return false;
    }

    matches!(
        shell.parse_string(truncated),
        Err(shrub_parser::ParseError::Tokenizing { inner, position: _ }) if inner.is_incomplete()
    )
}

#[cfg(test)]
mod tests;
