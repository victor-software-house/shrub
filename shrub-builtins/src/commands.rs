//! Builtins that find, describe, load and run commands.

#[cfg(feature = "builtin.builtin")]
pub(crate) mod builtin_;
#[cfg(feature = "builtin.command")]
pub(crate) mod command;
#[cfg(feature = "builtin.dot")]
pub(crate) mod dot;
#[cfg(feature = "builtin.enable")]
pub(crate) mod enable;
#[cfg(all(feature = "builtin.exec", unix))]
pub(crate) mod exec;
#[cfg(feature = "builtin.hash")]
pub(crate) mod hash;
#[cfg(any(feature = "builtin.command", feature = "builtin.type"))]
mod lookup;
#[cfg(feature = "builtin.type")]
pub(crate) mod type_;
