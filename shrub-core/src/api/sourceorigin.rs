//! Source origins.

use std::fmt;
use std::fmt::{Display, Formatter};
use std::path::PathBuf;
use std::sync::Arc;

/// Where source text comes from: the name of its source and, optionally,
/// the position in that source where the text starts.
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SourceOrigin {
    /// The name of the source.
    pub source: String,
    /// Optionally indicates a starting location after the beginning of the
    /// source. If `None`, the start is the beginning of the source.
    pub start: Option<Arc<crate::SourcePosition>>,
}

impl From<&str> for SourceOrigin {
    fn from(source: &str) -> Self {
        Self {
            source: source.to_owned(),
            start: None,
        }
    }
}

impl From<PathBuf> for SourceOrigin {
    fn from(path: PathBuf) -> Self {
        Self {
            source: path.to_string_lossy().to_string(),
            start: None,
        }
    }
}

impl Display for SourceOrigin {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.source)?;

        if let Some(pos) = &self.start {
            write!(f, ":{},{}", pos.line, pos.column)?;
        }

        Ok(())
    }
}
