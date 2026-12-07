//! Builtins that read input, write output and test conditions.

#[cfg(feature = "builtin.caller")]
pub(crate) mod caller;
#[cfg(feature = "builtin.echo")]
pub(crate) mod echo;
#[cfg(feature = "builtin.mapfile")]
pub(crate) mod mapfile;
#[cfg(all(feature = "builtin.printf", any(unix, windows)))]
pub(crate) mod printf;
#[cfg(feature = "builtin.read")]
pub(crate) mod read;
#[cfg(feature = "builtin.test")]
pub(crate) mod test;
