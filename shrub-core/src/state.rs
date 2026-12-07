//! The state a shell holds: variables, functions, options, and snapshots.

pub mod callstack;
pub mod env;
pub mod functions;
pub mod namedoptions;
pub mod options;
pub mod snapshot;
pub mod variables;
pub(crate) mod wellknownvars;
