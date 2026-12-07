//! Building a shell: its options, its builtins, and its startup scripts.

pub(super) mod builder;
mod builtin_registry;
pub(super) mod initscripts;
mod lifecycle;
