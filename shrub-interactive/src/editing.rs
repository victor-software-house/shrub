//! Completeness, completion, highlighting, shell refs, and trace targets.

pub(super) mod completeness;
#[cfg(feature = "completion")]
pub(super) mod completion;
#[cfg(feature = "highlighting")]
pub mod highlighting;
pub(super) mod refs;
mod trace_categories;
