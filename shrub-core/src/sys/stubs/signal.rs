//! Signal processing utilities

#[cfg(target_family = "wasm")]
use std::io;
use std::iter;

use futures::future;

use crate::{error, sys, traps};

/// A stub enum representing system signals on unsupported platforms.
#[cfg_attr(
    windows,
    expect(
        unnameable_types,
        reason = "the windows signal module re-exports these stubs to the crate only"
    )
)]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Signal {}

impl Signal {
    /// Returns an iterator over all possible signals.
    pub fn iterator() -> impl Iterator<Item = Self> {
        iter::empty()
    }

    /// Converts the signal into its corresponding name as a `&'static str`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {}
    }

    /// Creates a `Signal` from a string representation.
    ///
    /// # Errors
    ///
    /// Always returns [`crate::error::ErrorKind::InvalidSignal`], because this
    /// platform has no signals.
    #[cfg_attr(
        target_family = "wasm",
        expect(
            clippy::should_implement_trait,
            reason = "public wasm API; a FromStr impl would make callers import the trait"
        )
    )]
    pub fn from_str(s: &str) -> Result<Self, error::Error> {
        Err(error::ErrorKind::InvalidSignal(s.into()).into())
    }
}

impl TryFrom<i32> for Signal {
    type Error = error::Error;

    fn try_from(value: i32) -> Result<Self, Self::Error> {
        Err(error::ErrorKind::InvalidSignal(std::format!("{value}")).into())
    }
}

pub(crate) fn continue_process(_pid: sys::process::ProcessId) -> Result<(), error::Error> {
    Err(error::ErrorKind::NotSupportedOnThisPlatform("continuing process").into())
}

pub(crate) fn continue_process_group(_pgid: sys::process::ProcessId) -> Result<(), error::Error> {
    Err(error::ErrorKind::NotSupportedOnThisPlatform("continuing process group").into())
}

/// Checks whether a specific process exists and can be signaled.
///
/// This is a stub implementation that returns an error.
///
/// # Errors
///
/// Always returns [`crate::error::ErrorKind::NotSupportedOnThisPlatform`] on
/// this platform (checking process).
#[cfg_attr(
    windows,
    expect(
        unreachable_pub,
        reason = "the windows signal module re-exports these stubs to the crate only"
    )
)]
pub fn check_signalable(_pid: sys::process::ProcessId) -> Result<(), error::Error> {
    Err(error::ErrorKind::NotSupportedOnThisPlatform("checking process").into())
}

/// Sends a signal to a specific process.
///
/// This is a stub implementation that returns an error.
///
/// # Errors
///
/// Always returns [`crate::error::ErrorKind::NotSupportedOnThisPlatform`] on
/// this platform (killing process).
#[cfg_attr(
    windows,
    expect(
        unreachable_pub,
        reason = "the windows signal module re-exports these stubs to the crate only"
    )
)]
pub fn kill_process(
    _pid: sys::process::ProcessId,
    _signal: traps::TrapSignal,
) -> Result<(), error::Error> {
    Err(error::ErrorKind::NotSupportedOnThisPlatform("killing process").into())
}

pub(crate) fn check_process_group_signalable(
    _pgid: sys::process::ProcessId,
) -> Result<(), error::Error> {
    Err(error::ErrorKind::NotSupportedOnThisPlatform("checking process group").into())
}

pub(crate) fn kill_process_group(
    _pgid: sys::process::ProcessId,
    _signal: traps::TrapSignal,
) -> Result<(), error::Error> {
    Err(error::ErrorKind::NotSupportedOnThisPlatform("killing process group").into())
}

pub(crate) const fn continue_stopped_on(_signal: traps::TrapSignal) -> bool {
    false
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "matches the signature of the unix implementation"
)]
pub(crate) const fn lead_new_process_group() -> Result<(), error::Error> {
    Ok(())
}

pub(crate) struct FakeSignal {}

impl FakeSignal {
    const fn new() -> Self {
        Self {}
    }

    pub(crate) async fn recv(&mut self) -> Option<()> {
        future::pending().await
    }
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "matches the signature of the unix implementation"
)]
pub(crate) const fn tstp_signal_listener() -> Result<FakeSignal, error::Error> {
    Ok(FakeSignal::new())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "matches the signature of the unix implementation"
)]
pub(crate) const fn chld_signal_listener() -> Result<FakeSignal, error::Error> {
    Ok(FakeSignal::new())
}

/// Waits for Ctrl-C; on this platform, it never arrives.
///
/// # Errors
///
/// This stub implementation never returns an error.
#[cfg(target_family = "wasm")]
pub async fn await_ctrl_c() -> io::Result<()> {
    FakeSignal::new().recv().await;
    Ok(())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "matches the signature of the unix implementation"
)]
pub(crate) const fn mask_sigttou() -> Result<(), error::Error> {
    Ok(())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "matches the signature of the unix implementation"
)]
pub(crate) const fn poll_for_stopped_children(
    _pid: sys::process::ProcessId,
) -> Result<bool, error::Error> {
    Ok(false)
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "matches the signature of the unix implementation"
)]
pub(crate) const fn poll_for_stopped_child(
    _pid: sys::process::ProcessId,
) -> Result<bool, error::Error> {
    Ok(false)
}
