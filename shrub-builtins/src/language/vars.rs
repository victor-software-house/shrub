//! Builtins that set and unset variables, options and positional parameters.

#[cfg(feature = "builtin.declare")]
pub(crate) mod declare;
#[cfg(feature = "builtin.export")]
pub(crate) mod export;
#[cfg(feature = "builtin.getopts")]
pub(crate) mod getopts;
#[cfg(feature = "builtin.let")]
pub(crate) mod let_;
#[cfg(feature = "builtin.set")]
pub(crate) mod set;
#[cfg(feature = "builtin.shift")]
pub(crate) mod shift;
#[cfg(feature = "builtin.shopt")]
pub(crate) mod shopt;
#[cfg(feature = "builtin.unset")]
pub(crate) mod unset;
