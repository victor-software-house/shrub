//! Builtins that change control flow or set the exit status.

#[cfg(feature = "builtin.break")]
pub(crate) mod break_;
#[cfg(feature = "builtin.colon")]
pub(crate) mod colon;
#[cfg(feature = "builtin.continue")]
pub(crate) mod continue_;
#[cfg(feature = "builtin.eval")]
pub(crate) mod eval;
#[cfg(feature = "builtin.exit")]
pub(crate) mod exit;
#[cfg(feature = "builtin.false")]
pub(crate) mod false_;
#[cfg(feature = "builtin.return")]
pub(crate) mod return_;
#[cfg(feature = "builtin.true")]
pub(crate) mod true_;
