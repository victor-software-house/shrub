//! The shell itself: the [`Shell`] type and everything that runs a script, for
//! programs that embed shrub or build a front end on it.
//!
//! `shrub-core` sits between [`shrub_parser`], which turns text into a syntax
//! tree, and the crates that add builtins or a line editor on top. It owns
//! variables, expansion, redirection, jobs, traps, and programmable
//! completion. It has no line editor or prompt drawing of its own.
//!
//! ## Quick start
//!
//! Build a [`Shell`] with [`Shell::builder`], then run text with
//! [`Shell::run_string`]. The shell keeps its variables, functions, and working
//! directory between calls.
//!
//! ```
//! use shrub_core::{Error, Shell, SourceOrigin};
//!
//! # #[tokio::main(flavor = "current_thread")]
//! # async fn main() -> Result<(), Error> {
//! let mut shell = Shell::builder().build().await?;
//!
//! let result = shell
//!     .run_string(
//!         "name=world; greet() { echo \"Hello, $1!\"; }; greet \"$name\"",
//!         &SourceOrigin::default(),
//!         &shell.default_exec_params(),
//!     )
//!     .await?;
//!
//! assert!(result.is_success());
//! assert_eq!(shell.env_str("name").as_deref(), Some("world"));
//! # Ok::<(), Error>(())
//! # }
//! ```
//!
//! A failed parse or an error the shell cannot continue past comes back as
//! [`Error`]. A command that exits non-zero is not an error: it is an
//! [`ExecutionResult`] whose exit code you inspect.
//!
//! ## Builtins
//!
//! A new shell has no builtins registered. Add them while building, with
//! [`ShellBuilder::builtin`], or later with [`Shell::register_builtin`]. Use
//! [`builtins::builtin`] to register a type that implements
//! [`builtins::Command`], or [`builtins::simple_builtin`] for a
//! [`builtins::SimpleCommand`]. The `shrub-builtins` crate registers the
//! standard set this way.
//!
//! ## Customizing a shell
//!
//! [`Shell`] is generic over [`ShellExtensions`], which swaps in parts of the
//! shell's behavior at compile time; today that is how errors are formatted.
//! Create such a shell with [`Shell::builder_with_extensions`].
//!
//! ## Parsing
//!
//! The syntax tree types are re-exported in [`parser`]. [`Shell::parse_string`]
//! parses with the options the shell currently has set.
//!
//! ## Snapshots
//!
//! [`Shell::snapshot`] copies the state a command can change, between
//! commands, into a [`snapshot::ShellSnapshot`], and
//! [`Shell::restore_snapshot`] applies one to a fresh shell, so an embedder
//! can carry a shell across a process restart.
//!
//! ## Cargo features
//!
//! | Feature | Effect |
//! |---|---|
//! | `serde` | Implements `Serialize` and `Deserialize` for the syntax tree and other data types, through the same feature of `shrub-parser`. |

#![cfg_attr(docsrs, feature(doc_cfg))]

mod api;
mod exec;
mod expand;
mod interactive;
mod io;
mod shell;
mod state;

/// Re-export parser types used in core definitions.
pub mod parser {
    pub use shrub_parser::{
        BindingParseError, ParseError, SourcePosition, SourcePositionOffset, SourceSpan,
        TestCommandParseError, WordParseError, ast,
    };
}

pub use api::error::{BuiltinError, Error, Failure};
pub use api::extensions::ShellExtensions;
pub use api::sourceorigin::SourceOrigin;
pub use api::{
    builtins, error, extensions, interfaces, sourceorigin, tests, time_format, trace_categories,
};
pub use exec::commands::{CommandArg, ExecutionContext};
pub use exec::interp::{ExecutionParameters, ProcessGroupPolicy};
pub use exec::results::{
    ExecutionControlFlow, ExecutionExitCode, ExecutionResult, ExecutionSpawnResult,
};
pub use exec::{commands, jobs, processes, results, tasks, timing, traps};
pub use expand::{arithmetic, escape, expansion, patterns, radix};
pub use interactive::{completion, history, listing};
pub use io::{openfiles, pathcache, pathsearch, sys, terminal, window};
pub use parser::{SourcePosition, SourcePositionOffset, SourceSpan};
pub use shell::{
    CreateOptions, ProfileLoadBehavior, RcLoadBehavior, SavedCommandStatus, Shell, ShellBuilder,
    ShellBuilderState, ShellFd, ShellState,
};
pub use state::variables::{ShellValue, ShellVariable};
pub use state::{callstack, env, functions, namedoptions, options, snapshot, variables};
