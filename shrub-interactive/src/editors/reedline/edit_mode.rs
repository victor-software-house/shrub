use std::collections::HashMap;
use std::io;
use std::sync::Arc;

use radix_trie::Trie;
use shrub_core::interfaces::{self, KeyAction, KeyBindings as _, KeySequence, KeyStroke};
use shrub_core::trace_categories;
use tokio::runtime::Handle;
use tokio::sync::Mutex;
use tokio::task;

use self::translate::{
    translate_action_to_reedline_event, translate_key_sequence_to_reedline,
    translate_reedline_event_to_action, translate_reedline_keycode,
};

mod translate;

#[derive(thiserror::Error, Debug)]
pub(super) enum KeyError {
    /// Unsupported key sequence
    #[error("unsupported key sequence: {0}")]
    UnsupportedKeySequence(KeySequence),

    /// Unsupported key action
    #[error("unsupported key action: {0}")]
    UnsupportedKeyAction(KeyAction),
}

pub(crate) struct MutableEditMode {
    inner: Arc<Mutex<UpdatableBindings>>,
}

impl MutableEditMode {
    pub(super) fn new(bindings: reedline::Keybindings) -> Self {
        Self {
            inner: Arc::new(Mutex::new(UpdatableBindings::new(bindings))),
        }
    }

    pub(super) fn bindings(&self) -> Arc<Mutex<UpdatableBindings>> {
        Arc::clone(&self.inner)
    }
}

impl reedline::EditMode for MutableEditMode {
    fn parse_event(&mut self, event: reedline::ReedlineRawEvent) -> reedline::ReedlineEvent {
        let mut inner = task::block_in_place(|| Handle::current().block_on(self.inner.lock()));

        inner.parse_event(event)
    }

    fn edit_mode(&self) -> reedline::PromptEditMode {
        let inner = task::block_in_place(|| Handle::current().block_on(self.inner.lock()));

        inner.edit_mode()
    }
}

/// When a new key binding takes effect in the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rebuild {
    /// Rebuild the editor's bindings, and those of every macro, at once.
    Now,
    /// Leave the rebuild to the caller: [`UpdatableBindings::update`] is
    /// already updating the bindings for macros, and rebuilds the editor's
    /// bindings once it has.
    ByCaller,
}

pub(crate) struct UpdatableBindings {
    bindings: reedline::Keybindings,
    edit_mode: Box<dyn reedline::EditMode>,
    /// Trie for raw byte sequences. Supports both exact lookups and prefix
    /// matching during macro resolution.
    raw_mappings: Trie<Vec<u8>, KeyAction>,
    /// Tracks defined macros.
    macros: HashMap<KeySequence, KeySequence>,
}

impl UpdatableBindings {
    pub(super) fn new(bindings: reedline::Keybindings) -> Self {
        // Clone the bindings so we can keep a copy for later updates.
        let edit_mode = Self::rebuild_edit_mode(&bindings);

        Self {
            bindings,
            edit_mode,
            raw_mappings: Trie::new(),
            macros: HashMap::new(),
        }
    }

    pub(super) fn update(&mut self, f: impl Fn(&mut reedline::Keybindings)) {
        f(&mut self.bindings);
        self.try_update_bindings_for_all_macros();
        self.edit_mode = Self::rebuild_edit_mode(&self.bindings);
    }

    fn rebuild_edit_mode(bindings: &reedline::Keybindings) -> Box<dyn reedline::EditMode> {
        Box::new(reedline::Emacs::new(bindings.clone()))
    }
}

impl reedline::EditMode for UpdatableBindings {
    fn parse_event(&mut self, event: reedline::ReedlineRawEvent) -> reedline::ReedlineEvent {
        self.edit_mode.parse_event(event)
    }

    fn edit_mode(&self) -> reedline::PromptEditMode {
        self.edit_mode.edit_mode()
    }
}

impl interfaces::KeyBindings for UpdatableBindings {
    fn get_current(&self) -> HashMap<KeySequence, KeyAction> {
        let mut results = HashMap::new();

        for (key_combo, event) in self.bindings.get_keybindings() {
            let action = translate_reedline_event_to_action(event);
            if let Some(action) = action
                && let Some(key) = translate_reedline_keycode(key_combo.key_code)
            {
                let mut stroke = KeyStroke::from(key);

                if key_combo.modifier.contains(reedline::KeyModifiers::CONTROL) {
                    stroke.control = true;
                }
                if key_combo.modifier.contains(reedline::KeyModifiers::ALT) {
                    stroke.alt = true;
                }
                if key_combo.modifier.contains(reedline::KeyModifiers::SHIFT) {
                    stroke.shift = true;
                }
                if key_combo.modifier.contains(reedline::KeyModifiers::HYPER) {
                    // TODO
                }
                if key_combo.modifier.contains(reedline::KeyModifiers::META) {
                    // TODO
                }
                if key_combo.modifier.contains(reedline::KeyModifiers::SUPER) {
                    // TODO
                }

                let seq = KeySequence::from(stroke);
                results.insert(seq, action);
            }
        }

        results
    }

    fn get_untranslated(&self, bytes: &[u8]) -> Option<&KeyAction> {
        self.raw_mappings.get(bytes)
    }

    fn bind(&mut self, seq: KeySequence, action: KeyAction) -> Result<(), io::Error> {
        self.do_bind(seq, action, Rebuild::Now)
    }

    fn try_unbind(&mut self, seq: KeySequence) -> bool {
        let removed_macro = self.macros.remove(&seq).is_some();
        let removed_binding = self.try_unbind_keys(&seq);

        removed_binding || removed_macro
    }

    fn define_macro(&mut self, seq: KeySequence, target: KeySequence) -> Result<(), io::Error> {
        self.macros.insert(seq, target);
        self.update(|_| {});

        Ok(())
    }

    fn get_macros(&self) -> HashMap<KeySequence, KeySequence> {
        self.macros.clone()
    }
}

impl UpdatableBindings {
    /// Removes the key binding of `seq`, but not a macro defined for it: when
    /// updating bindings for macros, the macro definition itself stays.
    /// Returns whether a binding was removed.
    fn try_unbind_keys(&mut self, seq: &KeySequence) -> bool {
        match seq {
            KeySequence::Strokes(_) => {
                if let Some((modifiers, key_code)) = translate_key_sequence_to_reedline(seq) {
                    let found = self.bindings.find_binding(modifiers, key_code).is_some();

                    if found {
                        self.update(|bindings| {
                            let _ = bindings.remove_binding(modifiers, key_code);
                        });
                    }

                    found
                } else {
                    false
                }
            }
            KeySequence::Bytes(bytes) => {
                let flat_bytes: Vec<u8> = bytes.iter().flatten().copied().collect();
                self.raw_mappings.remove(&flat_bytes).is_some()
            }
        }
    }

    fn do_bind(
        &mut self,
        seq: KeySequence,
        action: KeyAction,
        rebuild: Rebuild,
    ) -> Result<(), io::Error> {
        let Some(event) = translate_action_to_reedline_event(&action) else {
            return Err(io::Error::other(KeyError::UnsupportedKeyAction(action)));
        };

        match seq {
            KeySequence::Strokes(_) => {
                if let Some((modifiers, key_code)) = translate_key_sequence_to_reedline(&seq) {
                    match rebuild {
                        Rebuild::Now => self.update(|bindings| {
                            bindings.add_binding(modifiers, key_code, event.clone());
                        }),
                        Rebuild::ByCaller => {
                            self.bindings
                                .add_binding(modifiers, key_code, event.clone());
                        }
                    }

                    Ok(())
                } else {
                    Err(io::Error::other(KeyError::UnsupportedKeySequence(seq)))
                }
            }
            KeySequence::Bytes(ref bytes) => {
                let flat_bytes: Vec<u8> = bytes.iter().flatten().copied().collect();
                self.raw_mappings.insert(flat_bytes, action);

                Ok(())
            }
        }
    }

    fn try_update_bindings_for_all_macros(&mut self) {
        let macros = self.macros.clone();
        for (seq, target) in macros {
            let _ = self.update_bindings_for_macro(seq, target);
        }
    }

    fn update_bindings_for_macro(
        &mut self,
        seq: KeySequence,
        target: KeySequence,
    ) -> Result<(), io::Error> {
        match target {
            // TODO(input): We acknowledge that this implementation eagerly
            // resolves the macro and what it will do. Subsequent changes to
            // other key binding might invalidate this. We also are *extremely*
            // limited in what we support here.
            KeySequence::Strokes(key_strokes) if key_strokes.is_empty() => {
                // Empty macro target - unbind any existing binding for this
                // sequence.
                self.try_unbind(seq);
            }
            KeySequence::Strokes(_) => {
                return Err(io::Error::other(
                    "binding key sequence to readline macro with strokes",
                ));
            }
            KeySequence::Bytes(items) => {
                // Flatten all byte sequences into one contiguous buffer for
                // prefix matching.
                let flat_bytes: Vec<u8> = items.iter().flatten().copied().collect();
                let actions = self.resolve_macro_body(&flat_bytes);

                if actions.is_empty() {
                    // No actions resolved - unbind any existing key binding for
                    // this sequence, but keep the macro
                    // definition so it shows up in `bind -s/-S`.
                    self.try_unbind_keys(&seq);
                    return Ok(());
                }

                // Create a single action: either the action itself (if just
                // one), or a Sequence.
                let action = if let [single] = actions.as_slice() {
                    single.clone()
                } else {
                    KeyAction::Sequence(actions)
                };

                self.do_bind(seq, action, Rebuild::ByCaller)?;
            }
        }

        Ok(())
    }

    /// Resolve a macro body (byte sequence) into a sequence of actions using
    /// prefix matching. Returns a flattened vector of actions (any nested
    /// Sequences are expanded).
    fn resolve_macro_body(&self, bytes: &[u8]) -> Vec<KeyAction> {
        let mut actions = Vec::new();
        let mut remaining = bytes;

        while !remaining.is_empty() {
            // Find the longest prefix match in the trie.
            if let Some((matched_key, action)) = self.find_longest_prefix_match(remaining) {
                // Flatten any nested Sequence actions.
                Self::flatten_action_into(&mut actions, action.clone());
                remaining = &remaining[matched_key.len()..];
            } else {
                // No match found - skip one byte and continue.
                // This handles unbound byte sequences gracefully.
                tracing::debug!(
                    target: trace_categories::INPUT,
                    "skipping unbound byte in macro resolution: 0x{:02x}",
                    remaining[0]
                );
                remaining = &remaining[1..];
            }
        }

        actions
    }

    /// Find the longest prefix match in the trie for the given bytes.
    /// Uses the trie's native `get_ancestor` method which efficiently finds
    /// the longest matching prefix.
    fn find_longest_prefix_match(&self, bytes: &[u8]) -> Option<(Vec<u8>, &KeyAction)> {
        use radix_trie::TrieCommon;

        self.raw_mappings.get_ancestor(bytes).and_then(|subtrie| {
            let key = subtrie.key()?.clone();
            let value = subtrie.value()?;
            Some((key, value))
        })
    }

    /// Flatten an action into the actions vector, expanding any Sequence
    /// variants.
    fn flatten_action_into(actions: &mut Vec<KeyAction>, action: KeyAction) {
        match action {
            KeyAction::Sequence(inner_actions) => {
                for inner in inner_actions {
                    Self::flatten_action_into(actions, inner);
                }
            }
            other @ (KeyAction::ShellCommand(_) | KeyAction::DoInputFunction(_)) => {
                actions.push(other);
            }
        }
    }
}
