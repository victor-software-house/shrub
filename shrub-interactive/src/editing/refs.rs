use std::sync::Arc;

use shrub_core::extensions::DefaultShellExtensions;
use tokio::sync::Mutex;

/// A reference-counted, thread-safe reference to a `shrub_core::Shell`.
#[expect(
    type_alias_bounds,
    reason = "the bound documents what `Shell` requires of `SE`, which `Shell` enforces itself"
)]
pub type ShellRef<SE: shrub_core::ShellExtensions = DefaultShellExtensions> =
    Arc<Mutex<shrub_core::Shell<SE>>>;
