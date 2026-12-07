//! The variables that follow the shell's running state, most computed on read.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::time;
use std::time::SystemTime;

use rand::RngExt as _;

use crate::callstack::{Frame, FrameOrigin, ScriptInvocation};
use crate::shell::ShellState;
use crate::{Shell, ShellValue, ShellVariable, error, extensions, sys, variables};

const DEFAULT_LINENO: usize = 1;

/// Sets the variables that follow the shell's running state.
#[expect(
    clippy::too_many_lines,
    reason = "a flat list of the well-known variables"
)]
pub(super) fn init_dynamic_vars(
    shell: &mut Shell<impl extensions::ShellExtensions>,
) -> Result<(), error::Error> {
    // BASHPID
    if let Some(pid) = sys::process::current_process_id() {
        let mut bashpid_var = ShellVariable::new(ShellValue::String(pid.to_string()));
        bashpid_var.treat_as_integer();
        shell.env_mut().set_global("BASHPID", bashpid_var)?;
    }

    // BASH_ALIASES
    shell.env_mut().set_global(
        "BASH_ALIASES",
        ShellVariable::new(ShellValue::Dynamic {
            getter: |shell| {
                let values = variables::ArrayLiteral(
                    shell
                        .aliases()
                        .iter()
                        .map(|(k, v)| (Some(k.to_owned()), v.to_owned()))
                        .collect::<Vec<_>>(),
                );

                ShellValue::associative_array_from_literals(values)
                    .unwrap_or_else(|_error| ShellValue::AssociativeArray(BTreeMap::new()))
            },
            setter: |_| (),
        }),
    )?;

    // BASH_ARGC
    shell.env_mut().set_global(
        "BASH_ARGC",
        ShellVariable::new(ShellValue::Dynamic {
            getter: |shell| bash_argc(shell),
            setter: |_| (),
        }),
    )?;

    // BASH_ARGV
    shell.env_mut().set_global(
        "BASH_ARGV",
        ShellVariable::new(ShellValue::Dynamic {
            getter: |shell| bash_argv(shell),
            setter: |_| (),
        }),
    )?;

    // BASH_ARGV0
    shell.env_mut().set_global(
        "BASH_ARGV0",
        ShellVariable::new(ShellValue::Dynamic {
            getter: |shell| {
                let argv0 = shell.current_shell_name().unwrap_or_default();
                argv0.to_string().into()
            },
            // TODO(vars): implement updating BASH_ARGV0
            setter: |_| (),
        }),
    )?;

    // TODO(vars): implement mutation of BASH_CMDS
    shell.env_mut().set_global(
        "BASH_CMDS",
        ShellVariable::new(ShellValue::Dynamic {
            getter: |shell| {
                shell
                    .program_location_cache()
                    .to_associative_array()
                    .unwrap_or_else(|_error| ShellValue::AssociativeArray(BTreeMap::new()))
            },
            setter: |_| (),
        }),
    )?;

    // TODO(vars): implement BASH_COMMAND
    // TODO(vars): implement BASH_EXECUTION_STRING

    // BASH_LINENO
    shell.env_mut().set_global(
        "BASH_LINENO",
        ShellVariable::new(ShellValue::Dynamic {
            getter: |shell| bash_lineno(shell),
            setter: |_| (),
        }),
    )?;

    // BASH_SOURCE
    shell.env_mut().set_global(
        "BASH_SOURCE",
        ShellVariable::new(ShellValue::Dynamic {
            getter: |shell| bash_source(shell),
            setter: |_| (),
        }),
    )?;

    // BASH_SUBSHELL
    shell.env_mut().set_global(
        "BASH_SUBSHELL",
        ShellVariable::new(ShellValue::Dynamic {
            getter: |shell| shell.depth().to_string().into(),
            setter: |_| (),
        }),
    )?;

    // DIRSTACK
    shell.env_mut().set_global(
        "DIRSTACK",
        ShellVariable::new(ShellValue::Dynamic {
            getter: |shell| {
                shell
                    .directory_stack()
                    .iter()
                    .map(|p| p.to_string_lossy().to_string())
                    .collect::<Vec<_>>()
                    .into()
            },
            setter: |_| (),
        }),
    )?;

    // EPOCHREALTIME
    shell.env_mut().set_global(
        "EPOCHREALTIME",
        ShellVariable::new(ShellValue::Dynamic {
            getter: |_shell| {
                let now = SystemTime::now();
                let since_epoch = now.duration_since(time::UNIX_EPOCH).unwrap_or_default();
                // Match bash: seconds with exactly six fractional (microsecond)
                // digits, zero-padded. Tools strip the dot and
                // do integer math on the result (atuin computes
                // command durations this way), so the width must be fixed.
                std::format!(
                    "{}.{:06}",
                    since_epoch.as_secs(),
                    since_epoch.subsec_micros()
                )
                .into()
            },
            setter: |_| (),
        }),
    )?;

    // EPOCHSECONDS
    shell.env_mut().set_global(
        "EPOCHSECONDS",
        ShellVariable::new(ShellValue::Dynamic {
            getter: |_shell| {
                let now = SystemTime::now();
                let since_epoch = now.duration_since(time::UNIX_EPOCH).unwrap_or_default();
                since_epoch.as_secs().to_string().into()
            },
            setter: |_| (),
        }),
    )?;

    // FUNCNAME
    shell.env_mut().set_global(
        "FUNCNAME",
        ShellVariable::new(ShellValue::Dynamic {
            getter: |shell| funcname(shell),
            setter: |_| (),
        }),
    )?;

    // GROUPS
    // N.B. We could compute this up front, but we choose to make it dynamic so
    // that we don't have to make costly system calls if the user never
    // accesses it.
    shell.env_mut().set_global(
        "GROUPS",
        ShellVariable::new(ShellValue::Dynamic {
            getter: |_shell| {
                let groups = get_current_user_gids();
                ShellValue::indexed_array_from_strings(
                    groups.into_iter().map(|gid| gid.to_string()),
                )
            },
            setter: |_| (),
        }),
    )?;

    // LINENO
    shell.env_mut().set_global(
        "LINENO",
        ShellVariable::new(ShellValue::Dynamic {
            getter: |shell| get_lineno(shell).to_string().into(),
            setter: |_| (),
        }),
    )?;

    // PIPESTATUS
    // TODO(well-known-vars): Investigate what happens if this gets unset.
    // TODO(well-known-vars): Investigate if this needs to be saved/preserved
    // across prompt display.
    shell.env_mut().set_global(
        "PIPESTATUS",
        ShellVariable::new(ShellValue::Dynamic {
            getter: |shell| {
                ShellValue::indexed_array_from_strings(
                    shell
                        .last_pipeline_statuses()
                        .iter()
                        .map(ToString::to_string),
                )
            },
            setter: |_| (),
        }),
    )?;

    // RANDOM
    let mut random_var = ShellVariable::new(ShellValue::Dynamic {
        getter: random,
        setter: |_| (),
    });
    random_var.treat_as_integer();
    shell.env_mut().set_global("RANDOM", random_var)?;

    // SECONDS
    shell.env_mut().set_global(
        "SECONDS",
        ShellVariable::new(ShellValue::Dynamic {
            getter: |shell| {
                let now = SystemTime::now();
                let since_last = now
                    .duration_since(shell.last_stopwatch_time())
                    .unwrap_or_default();
                let total_seconds = since_last.as_secs() + u64::from(shell.last_stopwatch_offset());
                total_seconds.to_string().into()
            },
            // TODO(vars): implement updating SECONDS
            setter: |_| (),
        }),
    )?;

    // SRANDOM
    let mut random_var = ShellVariable::new(ShellValue::Dynamic {
        getter: srandom,
        setter: |_| (),
    });
    random_var.treat_as_integer();
    shell.env_mut().set_global("SRANDOM", random_var)?;

    Ok(())
}

/// Returns a list of the current user's group IDs, with the effective GID at
/// the front.
fn get_current_user_gids() -> Vec<u32> {
    let mut groups = sys::users::get_user_group_ids().unwrap_or_default();

    // If the effective GID is present but not in the first position in the
    // list, then move it there.
    if let Ok(gid) = sys::users::get_effective_gid()
        && let Some(index) = groups.iter().position(|&g| g == gid)
        && index > 0
    {
        // Move it to the front.
        groups.remove(index);
        groups.insert(0, gid);
    }

    groups
}

fn random(_shell: &dyn ShellState) -> ShellValue {
    let mut rng = rand::rng();
    let num = rng.random_range(0..32768);
    let str = num.to_string();
    str.into()
}

fn srandom(_shell: &dyn ShellState) -> ShellValue {
    let mut rng = rand::rng();
    let num: u32 = rng.random();
    let str = num.to_string();
    str.into()
}

fn funcname(shell: &dyn ShellState) -> ShellValue {
    let stack = shell.call_stack();

    if stack.iter_function_calls().next().is_none() {
        ShellValue::Unset(variables::DeclaredShape::IndexedArray)
    } else {
        // When in a function, include both functions and sourced scripts in the
        // stack
        stack
            .iter()
            .filter_map(|frame| match &frame.origin {
                FrameOrigin::Function(func) => Some(func.function_name.as_str()),
                FrameOrigin::Script(script) => {
                    // Only include sourced scripts, not run scripts
                    matches!(script.invocation, ScriptInvocation::Source).then_some("source")
                }
                FrameOrigin::TrapHandler(_)
                | FrameOrigin::Eval
                | FrameOrigin::CommandString
                | FrameOrigin::InteractiveSession => None,
            })
            .collect::<Vec<_>>()
            .into()
    }
}

fn bash_lineno(shell: &dyn ShellState) -> ShellValue {
    let stack = shell.call_stack();

    // BASH_LINENO[$i] contains the line number where FUNCNAME[$i] was called
    // This is extracted from the call_site of each frame
    if stack.iter_function_calls().next().is_none() {
        ShellValue::Unset(variables::DeclaredShape::IndexedArray)
    } else {
        stack
            .iter()
            .enumerate()
            .filter_map(|(frame_idx, frame)| match &frame.origin {
                FrameOrigin::Function(..) | FrameOrigin::Script(..) => {
                    let caller_idx = frame_idx + 1;
                    (caller_idx < stack.depth()).then(|| {
                        let caller_frame = &stack[caller_idx];
                        caller_frame
                            .current_line()
                            .unwrap_or(DEFAULT_LINENO)
                            .to_string()
                    })
                }
                FrameOrigin::TrapHandler(_)
                | FrameOrigin::Eval
                | FrameOrigin::CommandString
                | FrameOrigin::InteractiveSession => None,
            })
            .collect::<Vec<_>>()
            .into()
    }
}

fn bash_source(shell: &dyn ShellState) -> ShellValue {
    let stack = shell.call_stack();

    if stack.iter_function_calls().next().is_none() {
        stack
            .iter_script_calls()
            .map(|frame| frame.source_origin.source.clone())
            .collect::<Vec<_>>()
            .into()
    } else {
        // When in a function, include both functions and sourced scripts in the
        // stack This mirrors the FUNCNAME array structure
        stack
            .iter()
            .filter_map(|frame| match &frame.origin {
                FrameOrigin::Function(func) => Some(func.function.source().source.clone()),
                FrameOrigin::Script(script) => {
                    // Only include sourced scripts (matching the "source" in
                    // FUNCNAME)
                    matches!(script.invocation, ScriptInvocation::Source)
                        .then(|| script.source_origin.source.clone())
                }
                FrameOrigin::TrapHandler(_)
                | FrameOrigin::Eval
                | FrameOrigin::CommandString
                | FrameOrigin::InteractiveSession => None,
            })
            .collect::<Vec<_>>()
            .into()
    }
}

/// Which call-stack frames contribute to `BASH_ARGC` and `BASH_ARGV`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BashArgsFrames {
    /// Script-level frames only, as without extended debugging mode.
    Scripts,
    /// Function frames too, as in extended debugging mode (`extdebug`).
    ScriptsAndFunctions,
}

/// Returns the positional arguments that the given call-stack frame contributes
/// to `BASH_ARGC`/`BASH_ARGV`, or `None` if the frame contributes nothing.
///
/// Even without extended debugging mode, bash tracks script-level frames (the
/// top-level invocation plus `source`/`.` calls); only *function* frames are
/// gated behind extended debugging mode. A sourced script invoked without
/// explicit positional arguments contributes its own name (the path passed to
/// `.`/`source`) as a single argument, matching bash.
fn frame_bash_args(frame: &Frame, frames: BashArgsFrames) -> Option<Cow<'_, [String]>> {
    match &frame.origin {
        FrameOrigin::Script(call)
            if matches!(call.invocation, ScriptInvocation::Source) && frame.args.is_empty() =>
        {
            Some(Cow::Owned(vec![call.name().into_owned()]))
        }
        FrameOrigin::Script(_) | FrameOrigin::CommandString | FrameOrigin::InteractiveSession => {
            Some(Cow::Borrowed(frame.args.as_slice()))
        }
        FrameOrigin::Function(..) => match frames {
            BashArgsFrames::Scripts => None,
            BashArgsFrames::ScriptsAndFunctions => Some(Cow::Borrowed(frame.args.as_slice())),
        },
        FrameOrigin::TrapHandler(_) | FrameOrigin::Eval => None,
    }
}

/// Returns `true` if `BASH_ARGC`/`BASH_ARGV` should report an empty stack.
///
/// Without extended debugging mode, bash leaves these arrays empty whenever a
/// function is active on the call stack.
fn bash_args_suppressed(shell: &dyn ShellState) -> bool {
    !shell.options().enable_debugger && shell.call_stack().in_function()
}

fn bash_argc(shell: &dyn ShellState) -> ShellValue {
    if bash_args_suppressed(shell) {
        return ShellValue::indexed_array_from_strs(&[]);
    }

    let frames = if shell.options().enable_debugger {
        BashArgsFrames::ScriptsAndFunctions
    } else {
        BashArgsFrames::Scripts
    };
    shell
        .call_stack()
        .iter()
        .filter_map(|frame| frame_bash_args(frame, frames).map(|args| args.len().to_string()))
        .collect::<Vec<_>>()
        .into()
}

fn bash_argv(shell: &dyn ShellState) -> ShellValue {
    if bash_args_suppressed(shell) {
        return ShellValue::indexed_array_from_strs(&[]);
    }

    let frames = if shell.options().enable_debugger {
        BashArgsFrames::ScriptsAndFunctions
    } else {
        BashArgsFrames::Scripts
    };
    let mut argv = Vec::new();

    for frame in shell.call_stack().iter() {
        if let Some(args) = frame_bash_args(frame, frames) {
            // Push args in reverse order per frame (last arg at lowest index =
            // top of stack)
            argv.extend(args.iter().cloned().rev());
        }
    }

    argv.into()
}

fn get_lineno(shell: &dyn ShellState) -> usize {
    shell
        .call_stack()
        .current_frame()
        .and_then(Frame::current_line)
        .unwrap_or(DEFAULT_LINENO)
}
