//! Choosing the input backend when none is requested.

use std::io;
use std::io::IsTerminal;

use crate::args::{CommandLineArgs, InputBackendName};

// The default input backend must be one this build offers.
#[cfg(not(any(reedline_backend, vt_backend, basic_backend, minimal_backend)))]
compile_error!("no input backend is enabled that works on this target; enable `minimal`");

/// Whether this build offers the given input backend; see `build.rs`.
pub(super) const fn is_input_backend_available(backend: InputBackendName) -> bool {
    match backend {
        InputBackendName::Reedline => cfg!(reedline_backend),
        InputBackendName::Basic => cfg!(basic_backend),
        InputBackendName::Minimal => cfg!(minimal_backend),
        InputBackendName::Vt => cfg!(vt_backend),
    }
}

pub(super) fn default_input_backend_for(args: &CommandLineArgs) -> InputBackendName {
    let input = if io::stdin().is_terminal() && args.will_read_commands_from_stdin() {
        CommandInput::Typed
    } else {
        CommandInput::Scripted
    };
    default_input_backend(input)
}

/// Where the shell's commands come from, as far as choosing an input backend
/// goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CommandInput {
    /// Commands are typed at a terminal.
    Typed,
    /// Commands come from a script, a `-c` string, or input that isn't a
    /// terminal.
    Scripted,
}

/// Returns the input backend to use if none is requested: the first this build
/// offers, of the richest for commands typed at a terminal, or else the
/// simplest.
///
/// # Arguments
///
/// * `input` - Where the shell's commands come from.
pub(super) fn default_input_backend(input: CommandInput) -> InputBackendName {
    use InputBackendName as B;

    // If stdin isn't a terminal, then `reedline` doesn't do the right thing
    // (reference: https://github.com/nushell/reedline/issues/509), so it comes last.
    let preferred = match input {
        CommandInput::Typed => [B::Reedline, B::Vt, B::Basic, B::Minimal],
        CommandInput::Scripted => [B::Minimal, B::Vt, B::Basic, B::Reedline],
    };

    // Some backend is always offered (see the `compile_error!` above).
    preferred
        .into_iter()
        .find(|backend| is_input_backend_available(*backend))
        .unwrap_or(B::Minimal)
}
