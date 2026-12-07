//! Completion integration tests for shrub shell.

// For now, only compile this for Linux.
#![cfg(target_os = "linux")]
#![cfg(test)]
#![expect(clippy::panic_in_result_fn, reason = "assertions in fallible tests")]

mod common;
mod completion;
