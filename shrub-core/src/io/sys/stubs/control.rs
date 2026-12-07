//! Running commands and processes, resource limits, and signals.

pub mod commands;
#[cfg(target_family = "wasm")]
pub mod process;
pub mod resource;
#[cfg_attr(
    windows,
    expect(
        unreachable_pub,
        reason = "the windows signal module re-exports these stubs to the crate only"
    )
)]
pub mod signal;
