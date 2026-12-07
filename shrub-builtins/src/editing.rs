//! Interactive builtins: aliases, key bindings, completion, history and help.

#[cfg(feature = "builtin.alias")]
pub(crate) mod alias;
#[cfg(feature = "builtin.bind")]
pub(crate) mod bind;
#[cfg(any(
    feature = "builtin.complete",
    feature = "builtin.compgen",
    feature = "builtin.compopt"
))]
pub(crate) mod complete;
#[cfg(feature = "builtin.fc")]
pub(crate) mod fc;
#[cfg(feature = "builtin.help")]
pub(crate) mod help;
#[cfg(feature = "builtin.history")]
pub(crate) mod history;
#[cfg(feature = "builtin.unalias")]
pub(crate) mod unalias;
