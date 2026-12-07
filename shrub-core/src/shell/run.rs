//! Running commands: parsing, expansion, execution, jobs, and traps.

mod execution;
mod expansion;
mod job_control;
pub(super) mod parsing;
pub(super) mod status;
mod traps;
