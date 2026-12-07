//! Special specs, spec names, and storing and finding specs in a config.

use std::path::Path;

use strum::IntoEnumIterator;

use super::{Config, LineContext, Spec};

/// A completion spec used in place of a command's.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, strum_macros::EnumIter)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SpecialSpec {
    /// The spec used when no command's spec applies (`complete -D`).
    Default,
    /// The spec used when the command line is empty (`complete -E`).
    EmptyLine,
    /// The spec used for the initial word of a command line (`complete -I`).
    InitialWord,
}

impl SpecialSpec {
    /// Returns the name that stands in for a command's with this spec, as
    /// bash's does: the `complete` and `compopt` builtins accept it in
    /// place of a command name, and a completion function for the
    /// empty-line or initial-word spec gets it as `$1`.
    #[must_use]
    pub const fn command_name(self) -> &'static str {
        match self {
            Self::Default => "_DefaultCmD_",
            Self::EmptyLine => "_EmptycmD_",
            Self::InitialWord => "_InitialWorD_",
        }
    }

    /// Returns the special spec that `name`, bash's name for it, names, if any.
    #[must_use]
    pub fn from_command_name(name: &str) -> Option<Self> {
        Self::iter().find(|special| special.command_name() == name)
    }
}

/// Names a completion spec in a [`Config`].
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum SpecName<'a> {
    /// The spec for completing the named command's arguments.
    Command(&'a str),
    /// One of the special specs.
    Special(SpecialSpec),
}

impl<'a> SpecName<'a> {
    /// Returns the spec named `name`: a command's, or the special spec that
    /// bash's name for it (see [`SpecialSpec::command_name`]) names.
    pub fn parse(name: &'a str) -> Self {
        SpecialSpec::from_command_name(name).map_or(Self::Command(name), Self::Special)
    }

    /// Returns the name: a command's, or for a special spec, bash's name for
    /// it.
    #[must_use]
    pub const fn as_str(self) -> &'a str {
        match self {
            Self::Command(command) => command,
            Self::Special(special) => special.command_name(),
        }
    }
}

impl Config {
    /// Removes all registered completion specs.
    pub fn clear(&mut self) {
        self.commands.clear();
        self.specials.clear();
    }

    /// Ensures the named completion spec is no longer registered; returns
    /// whether a removal operation was required.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the completion spec to remove.
    pub fn remove(&mut self, name: SpecName<'_>) -> bool {
        match name {
            SpecName::Command(command) => self.commands.remove(command).is_some(),
            SpecName::Special(special) => self.specials.remove(&special).is_some(),
        }
    }

    /// Returns an iterator over the completion specs and their names, in no
    /// particular order.
    pub fn iter(&self) -> impl Iterator<Item = (SpecName<'_>, &Spec)> {
        let commands = self
            .commands
            .iter()
            .map(|(command, spec)| (SpecName::Command(command), spec));
        let specials = self
            .specials
            .iter()
            .map(|(special, spec)| (SpecName::Special(*special), spec));
        commands.chain(specials)
    }

    /// If present, returns the named completion spec.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the completion spec.
    #[must_use]
    pub fn get(&self, name: SpecName<'_>) -> Option<&Spec> {
        match name {
            SpecName::Command(command) => self.commands.get(command),
            SpecName::Special(special) => self.specials.get(&special),
        }
    }

    /// If present, returns a mutable reference to the named completion spec.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the completion spec.
    pub fn get_mut(&mut self, name: SpecName<'_>) -> Option<&mut Spec> {
        match name {
            SpecName::Command(command) => self.commands.get_mut(command),
            SpecName::Special(special) => self.specials.get_mut(&special),
        }
    }

    /// Registers the provided completion spec under the given name, replacing
    /// any already registered there.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the completion spec.
    /// * `spec` - The completion spec.
    pub fn set(&mut self, name: SpecName<'_>, spec: Spec) {
        match name {
            SpecName::Command(command) => {
                self.commands.insert(command.to_owned(), spec);
            }
            SpecName::Special(special) => {
                self.specials.insert(special, spec);
            }
        }
    }

    /// Returns the completion spec to use for completing `line`, and the name
    /// of the command it completes for (a completion function's `$1`): the
    /// empty-line spec (`complete -E`) if there's nothing before the cursor
    /// and it isn't at the start of a word, else the spec for the initial
    /// word (`complete -I`) if completing that, else its command's spec (by
    /// name, or by file name if the command is a path), else the default spec
    /// (`complete -D`). Like bash, the empty-line and initial-word specs
    /// complete for commands named after them.
    pub(super) fn find_spec<'l>(&self, line: &LineContext<'l>) -> Option<(&Spec, Option<&'l str>)> {
        let special = |special: SpecialSpec| {
            let spec = self.specials.get(&special)?;
            Some((spec, Some(special.command_name())))
        };

        // Like bash, it's the empty line only if the cursor is at its very
        // start, and not at the start of a word there: with whitespace
        // before the cursor, or a word just after it, the initial word
        // is completed.
        if line.cursor == 0 && line.input.chars().next().is_none_or(char::is_whitespace) {
            return special(SpecialSpec::EmptyLine);
        }

        if matches!(line.words.cword, None | Some(0)) {
            return special(SpecialSpec::InitialWord);
        }

        let command_name = line.command_name?;
        let spec = self
            .commands
            .get(command_name)
            .or_else(|| {
                let file_name = Path::new(command_name).file_name()?;
                self.commands.get(file_name.to_string_lossy().as_ref())
            })
            .or_else(|| self.specials.get(&SpecialSpec::Default))?;
        Some((spec, Some(command_name)))
    }
}
