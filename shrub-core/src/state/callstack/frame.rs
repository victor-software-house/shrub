//! Call stack frames and the calls that enter them.

use std::borrow::Cow;
use std::fmt;
use std::fmt::{Display, Formatter};
use std::sync::Arc;

use crate::{functions, traps};

/// Encapsulates info regarding a script call.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ScriptCall {
    /// How the script was called.
    pub invocation: ScriptInvocation,
    /// The source origin for the script called.
    pub source_origin: crate::SourceOrigin,
}

impl ScriptCall {
    /// Returns the name of the script that was called.
    #[must_use]
    pub fn name(&self) -> Cow<'_, str> {
        self.source_origin.source.as_str().into()
    }
}

/// The type of script call.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ScriptInvocation {
    /// A script was sourced.
    Source,
    /// A script was executed.
    Run,
}

impl Display for ScriptCall {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.invocation {
            ScriptInvocation::Source => write!(f, "source({})", self.source_origin),
            ScriptInvocation::Run => write!(f, "script({})", self.source_origin),
        }
    }
}

/// Represents the type of a frame, indicating how it was invoked from
/// a different source context.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum FrameOrigin {
    /// A script was called (sourced or executed).
    Script(ScriptCall),
    /// A function was called.
    Function(FunctionCall),
    /// A trap handler was invoked.
    TrapHandler(traps::TrapSignal),
    /// A string was eval'd.
    Eval,
    /// A command-line string (i.e., -c) was executed.
    CommandString,
    /// An interactive command session was started.
    InteractiveSession,
}

impl FrameOrigin {
    /// Returns a name for the frame (i.e., script path or function name).
    #[must_use]
    pub fn name(&self) -> Cow<'_, str> {
        match self {
            Self::Script(call) => call.name(),
            Self::Function(call) => call.name(),
            Self::TrapHandler(_) => "trap".into(),
            Self::Eval => "eval".into(),
            Self::CommandString => "-c".into(),
            Self::InteractiveSession => "interactive".into(),
        }
    }

    /// Returns `true` if the frame is for a function call.
    #[must_use]
    pub const fn is_function(&self) -> bool {
        matches!(self, Self::Function(..))
    }

    /// Returns `true` if the frame is for a script call.
    #[must_use]
    pub const fn is_script(&self) -> bool {
        matches!(self, Self::Script(..))
    }

    /// Returns `true` if the frame is for a trap handler.
    #[must_use]
    pub const fn is_trap_handler(&self) -> bool {
        matches!(self, Self::TrapHandler(_))
    }

    /// Returns `true` if the frame is for an interactive session.
    #[must_use]
    pub const fn is_interactive_session(&self) -> bool {
        matches!(self, Self::InteractiveSession)
    }

    /// Returns `true` if the frame is for a command string being executed.
    #[must_use]
    pub const fn is_command_string(&self) -> bool {
        matches!(self, Self::CommandString)
    }

    /// Returns `true` if the frame is for a sourced script.
    #[must_use]
    pub const fn is_sourced_script(&self) -> bool {
        matches!(self, Self::Script(call) if matches!(call.invocation, ScriptInvocation::Source))
    }

    /// Returns `true` if the frame is for a run script.
    #[must_use]
    pub const fn is_run_script(&self) -> bool {
        matches!(self, Self::Script(call) if matches!(call.invocation, ScriptInvocation::Run))
    }
}

impl Display for FrameOrigin {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Script(call) => call.fmt(f),
            Self::Function(call) => call.fmt(f),
            Self::TrapHandler(_) => write!(f, "trap"),
            Self::Eval => write!(f, "eval"),
            Self::CommandString => write!(f, "-c"),
            Self::InteractiveSession => write!(f, "interactive"),
        }
    }
}

/// Describes the target of a function call.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FunctionCall {
    /// The name of the function invoked.
    pub function_name: String,
    /// The invoked function.
    pub function: functions::Registration,
}

impl FunctionCall {
    /// Returns the name of the function that was called.
    #[must_use]
    pub fn name(&self) -> Cow<'_, str> {
        self.function_name.as_str().into()
    }
}

impl Display for FunctionCall {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "func({})", self.function_name)
    }
}

/// Represents a single frame in a `CallStack`.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Frame {
    /// What entered the frame: a function or script call, a trap handler,
    /// `eval`, a command string, or an interactive session.
    pub origin: FrameOrigin,
    /// The source origin for the frame. The locations associated with AST
    /// nodes executed in this frame should be interpreted as being relative
    /// to this source origin.
    pub source_origin: crate::SourceOrigin,
    /// The location of the entry point into this frame, within the frame of
    /// reference of `source_origin`. May be `None` if the entry point is not
    /// known.
    pub entry: Option<Arc<crate::SourcePosition>>,
    /// Information about the currently executing location. For the topmost
    /// frame on the stack, this represents the current execution location.
    /// For older frames, this represents the site from which a control
    /// transfer was made to the next younger frame. May be `None` if the
    /// current location is not known. When present, it is relative to the
    /// frame of reference of `source_origin`.
    pub current: Option<Arc<crate::SourcePosition>>,
    /// Positional arguments (not including $0). May not be present for all
    /// frames.
    pub args: Vec<String>,
    /// Optionally, indicates an additional line offset within the current
    /// source context.
    pub current_line_offset: usize,
}

impl Frame {
    /// Returns the adjusted source origin for this frame, combining the
    /// frame's `source_origin` and `current_line_offset`, if present.
    #[must_use]
    pub fn adjusted_source_origin(&self) -> crate::SourceOrigin {
        self.source_origin_at(None)
    }

    /// Returns the current position as a new `SourceOrigin`, combining the
    /// frame's `source_origin` and `current` position.
    #[must_use]
    pub fn current_source_origin(&self) -> crate::SourceOrigin {
        self.source_origin_at(self.current.as_ref())
    }

    pub(super) fn source_origin_at(
        &self,
        pos: Option<&Arc<crate::SourcePosition>>,
    ) -> crate::SourceOrigin {
        let mut new_start = self.source_origin.start.as_ref().map_or_else(
            || pos.cloned(),
            |existing_start| {
                Some(pos.map_or_else(
                    || Arc::clone(existing_start),
                    |current| {
                        Arc::new(crate::SourcePosition {
                            index: existing_start.index + current.index,
                            line: existing_start.line + (current.line - 1),
                            column: if current.line <= 1 {
                                existing_start.column + (current.column - 1)
                            } else {
                                current.column
                            },
                        })
                    },
                ))
            },
        );

        if self.current_line_offset > 0 {
            new_start = Some(new_start.map_or_else(
                || {
                    Arc::new(crate::SourcePosition {
                        index: 0,
                        line: self.current_line_offset + 1,
                        column: 1,
                    })
                },
                |new_start| {
                    let mut pos = (*new_start).clone();
                    pos.line += self.current_line_offset;

                    Arc::new(pos)
                },
            ));
        }

        crate::SourceOrigin {
            source: self.source_origin.source.clone(),
            start: new_start,
        }
    }

    /// Returns the current line number.
    #[must_use]
    pub fn current_line(&self) -> Option<usize> {
        let start_line = self.source_origin.start.as_ref().map_or(1, |pos| pos.line);
        let current_line = self.current.as_ref().map(|pos| pos.line)?;

        Some(start_line.saturating_sub(1) + current_line + self.current_line_offset)
    }

    /// Returns the current line number, relative to the frame's entry.
    #[must_use]
    pub fn current_frame_relative_line(&self) -> Option<usize> {
        let current_line = self.current.as_ref().map(|pos| pos.line)?;
        let entry_line = self.entry.as_ref().map_or(1, |pos| pos.line);

        Some(current_line.saturating_sub(entry_line) + self.current_line_offset + 1)
    }
}
