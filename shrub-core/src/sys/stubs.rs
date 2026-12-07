#[cfg(windows)]
pub mod async_pipe;
pub mod commands;
pub mod fd;
pub(crate) mod fs;
pub mod input;
#[cfg(target_family = "wasm")]
pub(crate) mod network;
pub mod poll;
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
pub mod terminal;
#[cfg(target_family = "wasm")]
pub(crate) mod users;
