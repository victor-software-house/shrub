//! Key bindings: readline's Emacs-mode defaults, and those made with `bind`.

use std::collections::HashMap;
use std::io;

use indexmap::IndexMap;
use shrub_core::interfaces::{self, InputFunction, Key, KeyAction, KeySequence, KeyStroke};

use super::keys::{self, Keypress};

/// The key bindings of a [`super::VtInputBackend`]: keys (or sequences of keys)
/// bound to readline functions, to shell commands (`bind -x`), and to macros
/// (keys to process as if typed). They start as readline's Emacs-mode defaults,
/// which `bind` can change like any others.
pub(crate) struct VtKeyBindings {
    /// What each sequence is bound to, in the order bound. Where more than one
    /// matches the keys pressed (e.g., Tab, and Ctrl-I, which sends the same
    /// byte), the latest wins.
    targets: IndexMap<KeySequence, Target>,
}

/// What a sequence is bound to, as `bind` has it.
enum Target {
    Action(KeyAction),
    Macro(KeySequence),
}

/// What a sequence of keys does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Binding {
    /// A readline function to perform.
    Function(InputFunction),
    /// A shell command to run.
    Command(String),
    /// Keys to process as if typed, as the bytes the terminal would send.
    Macro(Vec<u8>),
}

/// What the keys pressed so far amount to.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Lookup {
    /// What they're bound to, if anything.
    pub bound: Option<Binding>,
    /// Whether a longer bound sequence starts with them.
    pub prefix: bool,
}

impl Default for VtKeyBindings {
    fn default() -> Self {
        let mut bindings = Self {
            targets: IndexMap::new(),
        };
        for (stroke, function) in default_bindings() {
            bindings.set(
                KeySequence::Strokes(vec![stroke]),
                Target::Action(KeyAction::DoInputFunction(function)),
            );
        }
        bindings
    }
}

impl VtKeyBindings {
    /// Looks up what `keys` are bound to.
    pub(super) fn lookup(&self, keys: &[Keypress]) -> Lookup {
        let mut lookup = Lookup::default();
        for (seq, target) in &self.targets {
            // Sequences of actions aren't supported.
            if matches!(target, Target::Action(KeyAction::Sequence(_))) {
                continue;
            }
            match compare(seq, keys) {
                Comparison::Equal => lookup.bound = binding_of(target),
                Comparison::Prefix => lookup.prefix = true,
                Comparison::Different => {}
            }
        }
        lookup
    }

    /// Binds `seq` to `target`, replacing what it was bound to; it's then the
    /// latest binding.
    fn set(&mut self, seq: KeySequence, target: Target) {
        self.remove(&seq);
        self.targets.insert(seq, target);
    }

    /// Removes the binding of `seq`, and of any other way of writing it (e.g.,
    /// `\C-m` for Enter); returns whether there was one.
    fn remove(&mut self, seq: &KeySequence) -> bool {
        let bytes = only_bytes(seq);
        let count = self.targets.len();
        self.targets
            .retain(|other, _| other != seq && (bytes.is_none() || only_bytes(other) != bytes));
        self.targets.len() != count
    }
}

fn binding_of(target: &Target) -> Option<Binding> {
    match target {
        Target::Action(KeyAction::DoInputFunction(function)) => {
            Some(Binding::Function(function.clone()))
        }
        Target::Action(KeyAction::ShellCommand(command)) => Some(Binding::Command(command.clone())),
        Target::Action(KeyAction::Sequence(_)) => None,
        Target::Macro(keys) => Some(Binding::Macro(sequence_bytes(keys))),
    }
}

/// Readline's Emacs-mode bindings, of the functions this backend performs.
fn default_bindings() -> Vec<(KeyStroke, InputFunction)> {
    use InputFunction as F;

    let plain = KeyStroke::from;
    let ctrl = |c| KeyStroke {
        control: true,
        ..Key::Character(c).into()
    };
    let alt = |c| KeyStroke {
        alt: true,
        ..Key::Character(c).into()
    };
    let ctrl_key = |key| KeyStroke {
        control: true,
        ..KeyStroke::from(key)
    };
    let alt_key = |key| KeyStroke {
        alt: true,
        ..KeyStroke::from(key)
    };

    vec![
        (plain(Key::Enter), F::AcceptLine),
        (ctrl('j'), F::AcceptLine),
        (ctrl('a'), F::BeginningOfLine),
        (plain(Key::Home), F::BeginningOfLine),
        (ctrl('e'), F::EndOfLine),
        (plain(Key::End), F::EndOfLine),
        (ctrl('b'), F::BackwardChar),
        (plain(Key::Left), F::BackwardChar),
        (ctrl('f'), F::ForwardChar),
        (plain(Key::Right), F::ForwardChar),
        (alt('b'), F::BackwardWord),
        (ctrl_key(Key::Left), F::BackwardWord),
        (alt_key(Key::Left), F::BackwardWord),
        (alt('f'), F::ForwardWord),
        (ctrl_key(Key::Right), F::ForwardWord),
        (alt_key(Key::Right), F::ForwardWord),
        (plain(Key::Backspace), F::BackwardDeleteChar),
        (ctrl('h'), F::BackwardDeleteChar),
        (ctrl('d'), F::DeleteChar),
        (plain(Key::Delete), F::DeleteChar),
        (alt_key(Key::Backspace), F::BackwardKillWord),
        (
            KeyStroke {
                alt: true,
                ..ctrl('h')
            },
            F::BackwardKillWord,
        ),
        (alt('d'), F::KillWord),
        (ctrl('k'), F::KillLine),
        (ctrl('u'), F::UnixLineDiscard),
        (ctrl('w'), F::UnixWordRubout),
        (ctrl('y'), F::Yank),
        (ctrl('t'), F::TransposeChars),
        (ctrl('p'), F::PreviousHistory),
        (plain(Key::Up), F::PreviousHistory),
        (ctrl('n'), F::NextHistory),
        (plain(Key::Down), F::NextHistory),
        (alt('<'), F::BeginningOfHistory),
        (alt('>'), F::EndOfHistory),
        (ctrl('r'), F::ReverseSearchHistory),
        (ctrl('l'), F::ClearScreen),
        (plain(Key::Tab), F::Complete),
        (ctrl('g'), F::Abort),
    ]
}

#[derive(Debug, PartialEq, Eq)]
enum Comparison {
    Equal,
    /// The keys are the start of the sequence.
    Prefix,
    Different,
}

/// Compares a bound sequence with the keys pressed.
fn compare(seq: &KeySequence, keys: &[Keypress]) -> Comparison {
    match seq {
        // A sequence of keys matches key by key.
        KeySequence::Strokes(strokes) => {
            let matches = keys.len() <= strokes.len()
                && keys
                    .iter()
                    .zip(strokes)
                    .all(|(key, stroke)| is_stroke(key, stroke));
            if !matches {
                Comparison::Different
            } else if keys.len() == strokes.len() {
                Comparison::Equal
            } else {
                Comparison::Prefix
            }
        }
        // `bind` records a sequence it can't interpret as keys as the bytes the
        // terminal sends for it (not necessarily grouped by key), so match
        // those as a whole.
        KeySequence::Bytes(bytes) => {
            let expected = bytes.concat();
            let typed: Vec<u8> = keys
                .iter()
                .flat_map(|key| key.bytes.iter().copied())
                .collect();
            if typed == expected {
                Comparison::Equal
            } else if !typed.is_empty() && expected.starts_with(&typed) {
                Comparison::Prefix
            } else {
                Comparison::Different
            }
        }
    }
}

/// Whether `key` is `stroke`: the same key, or one the terminal sends the same
/// bytes for (e.g., Tab for Ctrl-I, or Backspace for Ctrl-?).
fn is_stroke(key: &Keypress, stroke: &KeyStroke) -> bool {
    key.stroke.as_ref() == Some(stroke)
        || (!key.bytes.is_empty() && key.bytes == keys::encode(stroke))
}

/// Returns the bytes `seq` matches, if there's only one way to send it: as
/// bytes, or keys that each send a single byte (e.g., Enter, as CR). A key that
/// can be sent several ways (e.g., Up, as `\e[A` or `\eOA`) has no such bytes.
fn only_bytes(seq: &KeySequence) -> Option<Vec<u8>> {
    match seq {
        KeySequence::Bytes(bytes) => Some(bytes.concat()),
        KeySequence::Strokes(strokes) => strokes
            .iter()
            .map(|stroke| match keys::encode(stroke).as_slice() {
                [byte] => Some(*byte),
                _ => None,
            })
            .collect(),
    }
}

/// Returns the bytes a terminal would send for the keys in `seq`.
fn sequence_bytes(seq: &KeySequence) -> Vec<u8> {
    match seq {
        KeySequence::Bytes(bytes) => bytes.concat(),
        KeySequence::Strokes(strokes) => strokes.iter().flat_map(keys::encode).collect(),
    }
}

impl interfaces::KeyBindings for VtKeyBindings {
    fn get_current(&self) -> HashMap<KeySequence, KeyAction> {
        self.targets
            .iter()
            .filter_map(|(seq, target)| match target {
                Target::Action(action) => Some((seq.clone(), action.clone())),
                Target::Macro(_) => None,
            })
            .collect()
    }

    fn get_untranslated(&self, bytes: &[u8]) -> Option<&KeyAction> {
        match self.targets.get(&KeySequence::Bytes(vec![bytes.to_vec()])) {
            Some(Target::Action(action)) => Some(action),
            _ => None,
        }
    }

    fn bind(&mut self, seq: KeySequence, action: KeyAction) -> Result<(), io::Error> {
        self.set(seq, Target::Action(action));
        Ok(())
    }

    fn try_unbind(&mut self, seq: KeySequence) -> bool {
        self.remove(&seq)
    }

    fn define_macro(&mut self, seq: KeySequence, target: KeySequence) -> Result<(), io::Error> {
        self.set(seq, Target::Macro(target));
        Ok(())
    }

    fn get_macros(&self) -> HashMap<KeySequence, KeySequence> {
        self.targets
            .iter()
            .filter_map(|(seq, target)| match target {
                Target::Macro(keys) => Some((seq.clone(), keys.clone())),
                Target::Action(_) => None,
            })
            .collect()
    }
}

#[cfg(test)]
#[expect(clippy::panic_in_result_fn, reason = "assertions in tests")]
mod tests;
