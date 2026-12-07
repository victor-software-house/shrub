//! Builtins that control jobs, processes, signals and resource use.

#[cfg(feature = "builtin.bg")]
pub(crate) mod bg;
#[cfg(feature = "builtin.fg")]
pub(crate) mod fg;
#[cfg(feature = "builtin.jobs")]
pub(crate) mod jobs;
#[cfg(all(feature = "builtin.kill", unix))]
pub(crate) mod kill;
#[cfg(all(feature = "builtin.suspend", unix))]
pub(crate) mod suspend;
#[cfg(feature = "builtin.times")]
pub(crate) mod times;
#[cfg(feature = "builtin.trap")]
pub(crate) mod trap;
#[cfg(feature = "builtin.wait")]
pub(crate) mod wait;
