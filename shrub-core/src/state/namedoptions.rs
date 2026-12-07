//! Defines shell options.

use std::collections::HashMap;

pub use self::definition::ShellOptionDef;
use self::set::{SET_O_OPTIONS, SET_OPTIONS};
use self::shopt::SHOPT_OPTIONS;

mod definition;
mod set;
mod shopt;

/// Describes a shell option.
#[derive(Debug)]
pub struct ShellOption {
    /// The name of the option.
    pub name: &'static str,
    /// The definition of the option.
    pub definition: &'static ShellOptionDef,
}

/// Describes a set of shell options.
#[derive(Debug)]
pub struct ShellOptionSet {
    inner: &'static HashMap<&'static str, ShellOptionDef>,
}

/// Kind of shell option.
#[derive(Clone, Copy, Debug)]
pub enum OptionNamespace {
    /// `set` option.
    Set,
    /// `set -o` option.
    SetO,
    /// `shopt` option.
    Shopt,
}

/// Returns the options for the given shell option kind.
///
/// # Arguments
///
/// * `kind` - The kind of shell options to retrieve.
#[must_use]
pub fn options(kind: OptionNamespace) -> ShellOptionSet {
    match kind {
        OptionNamespace::Set => ShellOptionSet {
            inner: &SET_OPTIONS,
        },
        OptionNamespace::SetO => ShellOptionSet {
            inner: &SET_O_OPTIONS,
        },
        OptionNamespace::Shopt => ShellOptionSet {
            inner: &SHOPT_OPTIONS,
        },
    }
}

impl ShellOptionSet {
    /// Returns an iterator over the options defined in this set.
    pub fn iter(&self) -> impl Iterator<Item = ShellOption> {
        self.inner
            .iter()
            .map(|(&name, definition)| ShellOption { name, definition })
    }

    /// Returns the option with the given name, if it exists.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the option to retrieve.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&'static ShellOptionDef> {
        self.inner.get(name)
    }
}
