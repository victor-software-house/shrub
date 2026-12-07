//! Terminal utilities.

use std::io;
use std::io::IsTerminal;
use std::path::PathBuf;

use nix::sys::termios;
use nix::sys::termios::{LocalFlags, OutputFlags, SetArg, Termios};
use nix::unistd;
use nix::unistd::Pid;

use crate::{error, openfiles, sys, terminal};

/// Terminal configuration.
#[derive(Clone, Debug)]
pub struct Config {
    termios: Termios,
}

impl Config {
    /// Creates a new `Config` from the actual terminal attributes of the
    /// terminal associated with the given file descriptor.
    ///
    /// # Arguments
    ///
    /// * `file` - A reference to the open terminal.
    ///
    /// # Errors
    ///
    /// Returns an error if the file's descriptor cannot be borrowed, or
    /// [`crate::error::Failure::PlatformError`] wrapping the OS error if
    /// `tcgetattr` fails, for example because the file is not a terminal.
    pub fn from_term(file: &openfiles::OpenFile) -> Result<Self, error::Error> {
        let fd = file.try_borrow_as_fd()?;
        let termios = termios::tcgetattr(fd)?;
        Ok(Self { termios })
    }

    /// Applies the terminal settings to the terminal associated with the given
    /// file descriptor.
    ///
    /// # Arguments
    ///
    /// * `file` - A reference to the open terminal.
    ///
    /// # Errors
    ///
    /// Returns an error if the file's descriptor cannot be borrowed, or
    /// [`crate::error::Failure::PlatformError`] wrapping the OS error if
    /// `tcsetattr` fails.
    pub fn apply_to_term(&self, file: &openfiles::OpenFile) -> Result<(), error::Error> {
        let fd = file.try_borrow_as_fd()?;
        termios::tcsetattr(fd, SetArg::TCSANOW, &self.termios)?;
        Ok(())
    }

    /// Applies the given high-level terminal settings to this configuration.
    /// Does not modify any terminal itself.
    ///
    /// # Arguments
    ///
    /// * `settings` - The high-level terminal settings to apply to this
    ///   configuration.
    pub fn update(&mut self, settings: &terminal::Settings) {
        if settings.raw_input {
            termios::cfmakeraw(&mut self.termios);
        }

        if let Some(echo_input) = &settings.echo_input {
            if *echo_input {
                self.termios.local_flags |= LocalFlags::ECHO;
            } else {
                self.termios.local_flags -= LocalFlags::ECHO;
            }
        }

        if let Some(line_input) = &settings.line_input {
            if *line_input {
                self.termios.local_flags |= LocalFlags::ICANON;
            } else {
                self.termios.local_flags -= LocalFlags::ICANON;
            }
        }

        if let Some(interrupt_signals) = &settings.interrupt_signals {
            if *interrupt_signals {
                self.termios.local_flags |= LocalFlags::ISIG;
            } else {
                self.termios.local_flags -= LocalFlags::ISIG;
            }
        }

        if let Some(output_nl_as_nlcr) = &settings.output_nl_as_nlcr {
            if *output_nl_as_nlcr {
                self.termios.output_flags |= OutputFlags::OPOST | OutputFlags::ONLCR;
            } else {
                self.termios.output_flags -= OutputFlags::ONLCR;
            }
        }
    }
}

/// Get the process ID of this process's parent.
#[must_use]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the twin in `io/sys/stubs/host/terminal.rs`, used on Windows and WebAssembly, returns `None`"
)]
pub fn get_parent_process_id() -> Option<sys::process::ProcessId> {
    Some(unistd::getppid().as_raw())
}

/// Get the process group ID for this process's process group.
#[must_use]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the twin in `io/sys/stubs/host/terminal.rs`, used on Windows and WebAssembly, returns `None`"
)]
pub fn get_process_group_id() -> Option<sys::process::ProcessId> {
    Some(unistd::getpgrp().as_raw())
}

/// Get the foreground process ID of the attached terminal.
#[must_use]
pub fn get_foreground_pid() -> Option<sys::process::ProcessId> {
    unistd::tcgetpgrp(io::stdin()).ok().map(Pid::as_raw)
}

/// Move the specified process to the foreground of the attached terminal.
///
/// # Errors
///
/// Returns [`crate::error::Failure::PlatformError`] wrapping the OS error if
/// `tcsetpgrp` fails, for example when standard input is not a terminal.
pub fn move_to_foreground(pid: sys::process::ProcessId) -> Result<(), error::Error> {
    unistd::tcsetpgrp(io::stdin(), Pid::from_raw(pid))?;
    Ok(())
}

/// Moves the current process to the foreground of the attached terminal.
///
/// # Errors
///
/// Returns the OS error if the current process group cannot be determined. A
/// failure to move the group to the foreground is ignored.
// This function needs to return `std::io::Error` so that the OS error code can
// be recovered.
pub fn move_self_to_foreground() -> Result<(), io::Error> {
    if io::stdin().is_terminal() {
        let pgid = unistd::getpgid(None)?;

        // TODO(jobs): This sometimes fails with ENOTTY even though we checked
        // that stdin is a terminal. We should investigate why this is
        // happening.
        let _ = unistd::tcsetpgrp(io::stdin(), pgid);
    }

    Ok(())
}

/// Tries to get the path of the terminal device associated with the attached
/// terminal. Returns `None` if there is no terminal attached or the lookup
/// failed.
#[must_use]
pub fn try_get_terminal_device_path() -> Option<PathBuf> {
    unistd::ttyname(io::stdin()).ok()
}

/// Returns the width, in columns, of the terminal associated with the given
/// file. Returns `None` if it isn't a terminal or doesn't report a width.
///
/// # Arguments
///
/// * `file` - A reference to the open terminal.
#[must_use]
pub fn get_columns(file: &openfiles::OpenFile) -> Option<usize> {
    let fd = file.try_borrow_as_fd().ok()?;
    let (terminal_size::Width(columns), _) = terminal_size::terminal_size_of(fd)?;
    Some(usize::from(columns))
}
