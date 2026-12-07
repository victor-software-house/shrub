//! The host the shell runs on: network, terminal, and users.

#[cfg(target_family = "wasm")]
pub(crate) mod network;
pub mod terminal;
#[cfg(target_family = "wasm")]
pub(crate) mod users;
