mod control;
mod host;
mod io;

#[cfg(target_family = "wasm")]
pub use control::process;
#[cfg_attr(
    windows,
    expect(
        unreachable_pub,
        reason = "the windows signal module re-exports these stubs to the crate only"
    )
)]
pub use control::signal;
pub use control::{commands, resource};
pub use host::terminal;
#[cfg(target_family = "wasm")]
pub(crate) use host::{network, users};
#[cfg(windows)]
pub use io::async_pipe;
pub(crate) use io::fs;
pub use io::{fd, input, poll};
