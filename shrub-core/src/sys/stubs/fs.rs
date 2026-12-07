//! Filesystem utilities (stubs).

use std::fs::Metadata;

pub(crate) trait MetadataExt {
    fn gid(&self) -> u32 {
        0
    }

    fn uid(&self) -> u32 {
        0
    }
}

impl MetadataExt for Metadata {}
