//! The state a shell keeps between commands: call stack, environment,
//! functions, history, and snapshots.

mod callstack;
mod env;
mod funcs;
mod history;
mod snapshot;
pub(super) mod state;
