use std::collections::HashMap;
use std::io;
use std::sync::Arc;

use radix_trie::Trie;
use shrub_core::interfaces::{
    self, InputFunction, Key, KeyAction, KeyBindings as _, KeySequence, KeyStroke,
};
use shrub_core::trace_categories;
use tokio::runtime::Handle;
use tokio::sync::Mutex;
use tokio::task;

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
        self.do_bind(seq, action, true)
    }

    fn try_unbind(&mut self, seq: KeySequence) -> bool {
        self.try_unbind_impl(&seq, true)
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
    /// Internal implementation that optionally removes from the macros map.
    /// When updating bindings for macros, we don't want to remove the macro
    /// definition itself.
    fn try_unbind_impl(&mut self, seq: &KeySequence, remove_from_macros: bool) -> bool {
        // Optionally remove from macros.
        let removed_macro = if remove_from_macros {
            self.macros.remove(seq).is_some()
        } else {
            false
        };

        match seq {
            KeySequence::Strokes(_) => {
                if let Some((modifiers, key_code)) = translate_key_sequence_to_reedline(seq) {
                    let found = self.bindings.find_binding(modifiers, key_code).is_some();

                    if found {
                        self.update(|bindings| {
                            let _ = bindings.remove_binding(modifiers, key_code);
                        });
                    }

                    found || removed_macro
                } else {
                    removed_macro
                }
            }
            KeySequence::Bytes(bytes) => {
                let flat_bytes: Vec<u8> = bytes.iter().flatten().copied().collect();
                let removed_raw = self.raw_mappings.remove(&flat_bytes).is_some();

                removed_raw || removed_macro
            }
        }
    }

    fn do_bind(
        &mut self,
        seq: KeySequence,
        action: KeyAction,
        rebuild_for_reedline: bool,
    ) -> Result<(), io::Error> {
        let Some(event) = translate_action_to_reedline_event(&action) else {
            return Err(io::Error::other(KeyError::UnsupportedKeyAction(action)));
        };

        match seq {
            KeySequence::Strokes(_) => {
                if let Some((modifiers, key_code)) = translate_key_sequence_to_reedline(&seq) {
                    if rebuild_for_reedline {
                        self.update(|bindings| {
                            bindings.add_binding(modifiers, key_code, event.clone());
                        });
                    } else {
                        self.bindings
                            .add_binding(modifiers, key_code, event.clone());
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
            KeySequence::Strokes(key_strokes) => {
                if key_strokes.is_empty() {
                    // Empty macro target - unbind any existing binding for this
                    // sequence.
                    self.try_unbind(seq);
                } else {
                    return Err(io::Error::other(
                        "binding key sequence to readline macro with strokes",
                    ));
                }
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
                    self.try_unbind_impl(&seq, false);
                    return Ok(());
                }

                // Create a single action: either the action itself (if just
                // one), or a Sequence.
                let action = if let [single] = actions.as_slice() {
                    single.clone()
                } else {
                    KeyAction::Sequence(actions)
                };

                self.do_bind(seq, action, false)?;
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

fn translate_key_sequence_to_reedline(
    seq: &KeySequence,
) -> Option<(reedline::KeyModifiers, reedline::KeyCode)> {
    let KeySequence::Strokes(strokes) = seq else {
        // TODO(input): handle other kinds of key sequences
        return None;
    };

    let [stroke] = &strokes.as_slice() else {
        // TODO(input): handle multiple strokes
        return None;
    };

    let mut modifiers = reedline::KeyModifiers::empty();
    modifiers.set(reedline::KeyModifiers::ALT, stroke.alt);
    modifiers.set(reedline::KeyModifiers::CONTROL, stroke.control);
    modifiers.set(reedline::KeyModifiers::SHIFT, stroke.shift);

    let key_code = match stroke.key {
        Key::Character(c) => reedline::KeyCode::Char(c),
        Key::Backspace => reedline::KeyCode::Backspace,
        Key::Enter => reedline::KeyCode::Enter,
        Key::Left => reedline::KeyCode::Left,
        Key::Right => reedline::KeyCode::Right,
        Key::Up => reedline::KeyCode::Up,
        Key::Down => reedline::KeyCode::Down,
        Key::Home => reedline::KeyCode::Home,
        Key::End => reedline::KeyCode::End,
        Key::PageUp => reedline::KeyCode::PageUp,
        Key::PageDown => reedline::KeyCode::PageDown,
        Key::Tab => reedline::KeyCode::Tab,
        Key::BackTab => reedline::KeyCode::BackTab,
        Key::Delete => reedline::KeyCode::Delete,
        Key::Insert => reedline::KeyCode::Insert,
        Key::F(n) => reedline::KeyCode::F(n),
        Key::Escape => reedline::KeyCode::Esc,
    };

    Some((modifiers, key_code))
}

fn translate_action_to_reedline_event(action: &KeyAction) -> Option<reedline::ReedlineEvent> {
    match action {
        KeyAction::ShellCommand(cmd) => {
            Some(reedline::ReedlineEvent::ExecuteHostCommand(cmd.to_owned()))
        }
        KeyAction::DoInputFunction(func) => translate_input_function_to_reedline_event(func),
        KeyAction::Sequence(actions) => {
            // Convert each action in the sequence to a reedline event.
            let events: Vec<_> = actions
                .iter()
                .filter_map(translate_action_to_reedline_event)
                .collect();

            if events.is_empty() {
                None
            } else if events.len() == 1 {
                events.into_iter().next()
            } else {
                Some(reedline::ReedlineEvent::Multiple(events))
            }
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one arm per input function, naming those reedline cannot perform"
)]
fn translate_input_function_to_reedline_event(
    func: &InputFunction,
) -> Option<reedline::ReedlineEvent> {
    use reedline::{EditCommand, ReedlineEvent};

    match func {
        InputFunction::BackwardDeleteChar => {
            Some(ReedlineEvent::Edit(vec![EditCommand::Backspace]))
        }
        InputFunction::BackwardKillWord => {
            Some(ReedlineEvent::Edit(vec![EditCommand::CutWordLeft]))
        }
        InputFunction::KillLine => Some(ReedlineEvent::Edit(vec![EditCommand::KillLine])),
        InputFunction::KillWholeLine => Some(ReedlineEvent::Edit(vec![EditCommand::CutFromStart])),
        InputFunction::KillWord => Some(ReedlineEvent::Edit(vec![EditCommand::CutWordRight])),
        InputFunction::DeleteChar => Some(ReedlineEvent::Edit(vec![EditCommand::Delete])),
        InputFunction::DowncaseWord => Some(ReedlineEvent::Edit(vec![EditCommand::LowercaseWord])),
        InputFunction::BackwardChar => Some(ReedlineEvent::Edit(vec![EditCommand::MoveLeft {
            select: false,
        }])),
        InputFunction::ForwardChar => Some(ReedlineEvent::Edit(vec![EditCommand::MoveRight {
            select: false,
        }])),
        InputFunction::EndOfLine => Some(ReedlineEvent::Edit(vec![EditCommand::MoveToLineEnd {
            select: false,
        }])),
        InputFunction::BeginningOfLine => {
            Some(ReedlineEvent::Edit(vec![EditCommand::MoveToLineStart {
                select: false,
            }]))
        }
        InputFunction::BackwardWord => Some(ReedlineEvent::Edit(vec![EditCommand::MoveWordLeft {
            select: false,
        }])),
        InputFunction::ForwardWord => Some(ReedlineEvent::Edit(vec![EditCommand::MoveWordRight {
            select: false,
        }])),
        InputFunction::Yank => Some(ReedlineEvent::Edit(vec![EditCommand::PasteCutBufferAfter])),
        InputFunction::ViRedo => Some(ReedlineEvent::Edit(vec![EditCommand::Redo])),
        InputFunction::TransposeChars => {
            Some(ReedlineEvent::Edit(vec![EditCommand::SwapGraphemes]))
        }
        InputFunction::UpcaseWord => Some(ReedlineEvent::Edit(vec![EditCommand::UppercaseWord])),
        InputFunction::Undo => Some(ReedlineEvent::Edit(vec![EditCommand::Undo])),
        InputFunction::ClearScreen => Some(ReedlineEvent::ClearScreen),
        InputFunction::AcceptLine => Some(ReedlineEvent::Enter),
        InputFunction::HistorySearchBackward => Some(ReedlineEvent::SearchHistory),
        InputFunction::RedrawCurrentLine => Some(ReedlineEvent::Repaint),
        InputFunction::Complete => Some(ReedlineEvent::Edit(vec![EditCommand::Complete])),
        InputFunction::ShrubAcceptHint => Some(ReedlineEvent::HistoryHintComplete),
        InputFunction::ShrubAcceptHintWord => Some(ReedlineEvent::HistoryHintWordComplete),
        InputFunction::Abort
        | InputFunction::AliasExpandLine
        | InputFunction::ArrowKeyPrefix
        | InputFunction::BackwardByte
        | InputFunction::BackwardKillLine
        | InputFunction::BashViComplete
        | InputFunction::BeginningOfHistory
        | InputFunction::BracketedPasteBegin
        | InputFunction::CallLastKbdMacro
        | InputFunction::CapitalizeWord
        | InputFunction::CharacterSearch
        | InputFunction::CharacterSearchBackward
        | InputFunction::ClearDisplay
        | InputFunction::CompleteCommand
        | InputFunction::CompleteFilename
        | InputFunction::CompleteHostname
        | InputFunction::CompleteIntoBraces
        | InputFunction::CompleteUsername
        | InputFunction::CompleteVariable
        | InputFunction::CopyBackwardWord
        | InputFunction::CopyForwardWord
        | InputFunction::CopyRegionAsKill
        | InputFunction::DabbrevExpand
        | InputFunction::DeleteCharOrList
        | InputFunction::DeleteHorizontalSpace
        | InputFunction::DigitArgument
        | InputFunction::DisplayShellVersion
        | InputFunction::DoLowercaseVersion
        | InputFunction::DumpFunctions
        | InputFunction::DumpMacros
        | InputFunction::DumpVariables
        | InputFunction::DynamicCompleteHistory
        | InputFunction::EditAndExecuteCommand
        | InputFunction::EmacsEditingMode
        | InputFunction::EndKbdMacro
        | InputFunction::EndOfHistory
        | InputFunction::ExchangePointAndMark
        | InputFunction::ExecuteNamedCommand
        | InputFunction::ExportCompletions
        | InputFunction::FetchHistory
        | InputFunction::ForwardBackwardDeleteChar
        | InputFunction::ForwardByte
        | InputFunction::ForwardSearchHistory
        | InputFunction::GlobCompleteWord
        | InputFunction::GlobExpandWord
        | InputFunction::GlobListExpansions
        | InputFunction::HistoryAndAliasExpandLine
        | InputFunction::HistoryExpandLine
        | InputFunction::HistorySearchForward
        | InputFunction::HistorySubstringSearchBackward
        | InputFunction::HistorySubstringSearchForward
        | InputFunction::InsertComment
        | InputFunction::InsertCompletions
        | InputFunction::InsertLastArgument
        | InputFunction::KillRegion
        | InputFunction::MagicSpace
        | InputFunction::MenuComplete
        | InputFunction::MenuCompleteBackward
        | InputFunction::NextHistory
        | InputFunction::NextScreenLine
        | InputFunction::NonIncrementalForwardSearchHistory
        | InputFunction::NonIncrementalForwardSearchHistoryAgain
        | InputFunction::NonIncrementalReverseSearchHistory
        | InputFunction::NonIncrementalReverseSearchHistoryAgain
        | InputFunction::OldMenuComplete
        | InputFunction::OperateAndGetNext
        | InputFunction::OverwriteMode
        | InputFunction::PossibleCommandCompletions
        | InputFunction::PossibleCompletions
        | InputFunction::PossibleFilenameCompletions
        | InputFunction::PossibleHostnameCompletions
        | InputFunction::PossibleUsernameCompletions
        | InputFunction::PossibleVariableCompletions
        | InputFunction::PreviousHistory
        | InputFunction::PreviousScreenLine
        | InputFunction::PrintLastKbdMacro
        | InputFunction::QuotedInsert
        | InputFunction::ReReadInitFile
        | InputFunction::ReverseSearchHistory
        | InputFunction::RevertLine
        | InputFunction::SelfInsert
        | InputFunction::SetMark
        | InputFunction::ShellBackwardKillWord
        | InputFunction::ShellBackwardWord
        | InputFunction::ShellExpandLine
        | InputFunction::ShellForwardWord
        | InputFunction::ShellKillWord
        | InputFunction::ShellTransposeWords
        | InputFunction::SkipCsiSequence
        | InputFunction::SpellCorrectWord
        | InputFunction::StartKbdMacro
        | InputFunction::TabInsert
        | InputFunction::TildeExpand
        | InputFunction::TransposeWords
        | InputFunction::TtyStatus
        | InputFunction::UniversalArgument
        | InputFunction::UnixFilenameRubout
        | InputFunction::UnixLineDiscard
        | InputFunction::UnixWordRubout
        | InputFunction::ViAppendEol
        | InputFunction::ViAppendMode
        | InputFunction::ViArgDigit
        | InputFunction::ViBWord
        | InputFunction::ViBackToIndent
        | InputFunction::ViBackwardBigword
        | InputFunction::ViBackwardWord
        | InputFunction::ViBword
        | InputFunction::ViChangeCase
        | InputFunction::ViChangeChar
        | InputFunction::ViChangeTo
        | InputFunction::ViCharSearch
        | InputFunction::ViColumn
        | InputFunction::ViComplete
        | InputFunction::ViDelete
        | InputFunction::ViDeleteTo
        | InputFunction::ViEWord
        | InputFunction::ViEditAndExecuteCommand
        | InputFunction::ViEditingMode
        | InputFunction::ViEndBigword
        | InputFunction::ViEndWord
        | InputFunction::ViEofMaybe
        | InputFunction::ViEword
        | InputFunction::ViFWord
        | InputFunction::ViFetchHistory
        | InputFunction::ViFirstPrint
        | InputFunction::ViForwardBigword
        | InputFunction::ViForwardWord
        | InputFunction::ViFword
        | InputFunction::ViGotoMark
        | InputFunction::ViInsertBeg
        | InputFunction::ViInsertionMode
        | InputFunction::ViMatch
        | InputFunction::ViMovementMode
        | InputFunction::ViNextWord
        | InputFunction::ViOverstrike
        | InputFunction::ViOverstrikeDelete
        | InputFunction::ViPrevWord
        | InputFunction::ViPut
        | InputFunction::ViReplace
        | InputFunction::ViRubout
        | InputFunction::ViSearch
        | InputFunction::ViSearchAgain
        | InputFunction::ViSetMark
        | InputFunction::ViSubst
        | InputFunction::ViTildeExpand
        | InputFunction::ViUndo
        | InputFunction::ViUnixWordRubout
        | InputFunction::ViYankArg
        | InputFunction::ViYankPop
        | InputFunction::ViYankTo
        | InputFunction::YankLastArg
        | InputFunction::YankNthArg
        | InputFunction::YankPop => None,
    }
}

const fn translate_reedline_keycode(keycode: reedline::KeyCode) -> Option<Key> {
    match keycode {
        reedline::KeyCode::Backspace => Some(Key::Backspace),
        reedline::KeyCode::Enter => Some(Key::Enter),
        reedline::KeyCode::Left => Some(Key::Left),
        reedline::KeyCode::Right => Some(Key::Right),
        reedline::KeyCode::Up => Some(Key::Up),
        reedline::KeyCode::Down => Some(Key::Down),
        reedline::KeyCode::Home => Some(Key::Home),
        reedline::KeyCode::End => Some(Key::End),
        reedline::KeyCode::PageUp => Some(Key::PageUp),
        reedline::KeyCode::PageDown => Some(Key::PageDown),
        reedline::KeyCode::Tab => Some(Key::Tab),
        reedline::KeyCode::BackTab => Some(Key::BackTab),
        reedline::KeyCode::Delete => Some(Key::Delete),
        reedline::KeyCode::Insert => Some(Key::Insert),
        reedline::KeyCode::F(n) => Some(Key::F(n)),
        reedline::KeyCode::Char(c) => Some(Key::Character(c)),
        reedline::KeyCode::Esc => Some(Key::Escape),
        reedline::KeyCode::Null
        | reedline::KeyCode::CapsLock
        | reedline::KeyCode::ScrollLock
        | reedline::KeyCode::NumLock
        | reedline::KeyCode::PrintScreen
        | reedline::KeyCode::Pause
        | reedline::KeyCode::Menu
        | reedline::KeyCode::KeypadBegin
        | reedline::KeyCode::Media(_)
        | reedline::KeyCode::Modifier(_) => None,
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one arm per reedline event and edit command that maps to an input function"
)]
fn translate_reedline_event_to_action(event: &reedline::ReedlineEvent) -> Option<KeyAction> {
    match event {
        reedline::ReedlineEvent::Edit(cmds) => {
            match cmds.as_slice() {
                [reedline::EditCommand::Backspace] => Some(KeyAction::DoInputFunction(
                    InputFunction::BackwardDeleteChar,
                )),
                [reedline::EditCommand::BackspaceWord | reedline::EditCommand::CutWordLeft] => {
                    // Not quite accurate for BackspaceWord, because it doesn't
                    // save the deleted text.
                    Some(KeyAction::DoInputFunction(InputFunction::BackwardKillWord))
                }
                [reedline::EditCommand::ClearToLineEnd | reedline::EditCommand::KillLine] => {
                    // Not quite accurate for ClearToLineEnd, because it doesn't
                    // save the deleted text.
                    Some(KeyAction::DoInputFunction(InputFunction::KillLine))
                }
                [reedline::EditCommand::Complete] => {
                    Some(KeyAction::DoInputFunction(InputFunction::Complete))
                }
                [reedline::EditCommand::CutFromStart] => {
                    Some(KeyAction::DoInputFunction(InputFunction::KillWholeLine))
                }
                [reedline::EditCommand::CutWordRight | reedline::EditCommand::DeleteWord] => {
                    Some(KeyAction::DoInputFunction(InputFunction::KillWord))
                }
                [reedline::EditCommand::Delete] => {
                    Some(KeyAction::DoInputFunction(InputFunction::DeleteChar))
                }
                [reedline::EditCommand::LowercaseWord] => {
                    Some(KeyAction::DoInputFunction(InputFunction::DowncaseWord))
                }
                [reedline::EditCommand::MoveLeft { select: false }] => {
                    Some(KeyAction::DoInputFunction(InputFunction::BackwardChar))
                }
                [reedline::EditCommand::MoveRight { select: false }] => {
                    Some(KeyAction::DoInputFunction(InputFunction::ForwardChar))
                }
                [
                    reedline::EditCommand::MoveToEnd { select: false }
                    | reedline::EditCommand::MoveToLineEnd { select: false },
                ] => {
                    // TODO(input): Not quite accurate for MoveToEnd, because it
                    // doesn't just go to end of line.
                    Some(KeyAction::DoInputFunction(InputFunction::EndOfLine))
                }
                [
                    reedline::EditCommand::MoveToLineStart { select: false }
                    | reedline::EditCommand::MoveToStart { select: false },
                ] => {
                    // TODO(input): Not quite accurate for MoveToStart, because
                    // it doesn't just go to beginning of line.
                    Some(KeyAction::DoInputFunction(InputFunction::BeginningOfLine))
                }
                [reedline::EditCommand::MoveWordLeft { select: false }] => {
                    Some(KeyAction::DoInputFunction(InputFunction::BackwardWord))
                }
                [reedline::EditCommand::MoveWordRight { select: false }] => {
                    Some(KeyAction::DoInputFunction(InputFunction::ForwardWord))
                }
                [reedline::EditCommand::PasteCutBufferAfter] => {
                    Some(KeyAction::DoInputFunction(InputFunction::Yank))
                }
                [reedline::EditCommand::Redo] => {
                    Some(KeyAction::DoInputFunction(InputFunction::ViRedo))
                }
                [reedline::EditCommand::SwapGraphemes] => {
                    Some(KeyAction::DoInputFunction(InputFunction::TransposeChars))
                }
                [reedline::EditCommand::UppercaseWord] => {
                    Some(KeyAction::DoInputFunction(InputFunction::UpcaseWord))
                }
                [reedline::EditCommand::Undo] => {
                    Some(KeyAction::DoInputFunction(InputFunction::Undo))
                }
                [
                    reedline::EditCommand::CapitalizeChar
                    | reedline::EditCommand::InsertNewline
                    | reedline::EditCommand::MoveLeft { select: true }
                    | reedline::EditCommand::MoveRight { select: true }
                    | reedline::EditCommand::MoveToEnd { select: true }
                    | reedline::EditCommand::MoveToLineEnd { select: true }
                    | reedline::EditCommand::MoveToLineStart { select: true }
                    | reedline::EditCommand::MoveToStart { select: true }
                    | reedline::EditCommand::MoveWordLeft { select: true }
                    | reedline::EditCommand::MoveWordRight { select: true }
                    | reedline::EditCommand::PasteCutBufferBefore
                    | reedline::EditCommand::SelectAll,
                ] => None,
                _ => {
                    // TODO(input): Handle more?
                    tracing::debug!(target: trace_categories::INPUT, "unhandled edit commands: {cmds:?}");
                    None
                }
            }
        }
        reedline::ReedlineEvent::ClearScreen => {
            Some(KeyAction::DoInputFunction(InputFunction::ClearScreen))
        }
        reedline::ReedlineEvent::CtrlC
        | reedline::ReedlineEvent::CtrlD
        | reedline::ReedlineEvent::Esc
        | reedline::ReedlineEvent::MenuPrevious
        | reedline::ReedlineEvent::OpenEditor => None,
        reedline::ReedlineEvent::Enter => {
            Some(KeyAction::DoInputFunction(InputFunction::AcceptLine))
        }
        reedline::ReedlineEvent::Left => {
            Some(KeyAction::DoInputFunction(InputFunction::BackwardChar))
        }
        reedline::ReedlineEvent::Right => {
            Some(KeyAction::DoInputFunction(InputFunction::ForwardChar))
        }
        reedline::ReedlineEvent::Up => Some(KeyAction::DoInputFunction(
            InputFunction::PreviousScreenLine,
        )),
        reedline::ReedlineEvent::Down => {
            Some(KeyAction::DoInputFunction(InputFunction::NextScreenLine))
        }
        reedline::ReedlineEvent::SearchHistory => Some(KeyAction::DoInputFunction(
            InputFunction::HistorySearchBackward,
        )),
        reedline::ReedlineEvent::Repaint => {
            Some(KeyAction::DoInputFunction(InputFunction::RedrawCurrentLine))
        }
        reedline::ReedlineEvent::HistoryHintComplete => {
            Some(KeyAction::DoInputFunction(InputFunction::ShrubAcceptHint))
        }
        reedline::ReedlineEvent::HistoryHintWordComplete => Some(KeyAction::DoInputFunction(
            InputFunction::ShrubAcceptHintWord,
        )),
        reedline::ReedlineEvent::Multiple(evts) => {
            if let &[
                reedline::ReedlineEvent::Edit(ref edit_cmds),
                reedline::ReedlineEvent::Enter,
            ] = evts.as_slice()
                && let &[
                    reedline::EditCommand::MoveToStart { select: false },
                    reedline::EditCommand::InsertChar('#'),
                ] = edit_cmds.as_slice()
            {
                return Some(KeyAction::DoInputFunction(InputFunction::InsertComment));
            }

            // TODO(input): Try to extract something from these?
            tracing::debug!(target: trace_categories::INPUT, "unhandled composite event: {evts:?}");
            None
        }
        reedline::ReedlineEvent::UntilFound(uf_events) => {
            let mut i = 0;

            if uf_events.is_empty() {
                return None;
            }

            while i < uf_events.len() {
                match &uf_events[i] {
                    reedline::ReedlineEvent::HistoryHintComplete
                    | reedline::ReedlineEvent::HistoryHintWordComplete
                    | reedline::ReedlineEvent::Menu(_)
                    | reedline::ReedlineEvent::MenuDown
                    | reedline::ReedlineEvent::MenuUp
                    | reedline::ReedlineEvent::MenuLeft
                    | reedline::ReedlineEvent::MenuRight
                    | reedline::ReedlineEvent::MenuNext
                    | reedline::ReedlineEvent::MenuPrevious
                    | reedline::ReedlineEvent::MenuPageNext
                    | reedline::ReedlineEvent::MenuPagePrevious => {
                        i += 1;
                    }
                    reedline::ReedlineEvent::None
                    | reedline::ReedlineEvent::CtrlD
                    | reedline::ReedlineEvent::CtrlC
                    | reedline::ReedlineEvent::ClearScreen
                    | reedline::ReedlineEvent::ClearScrollback
                    | reedline::ReedlineEvent::Enter
                    | reedline::ReedlineEvent::Submit
                    | reedline::ReedlineEvent::SubmitOrNewline
                    | reedline::ReedlineEvent::Esc
                    | reedline::ReedlineEvent::Mouse {
                        column: _,
                        row: _,
                        button: _,
                    }
                    | reedline::ReedlineEvent::Resize(_, _)
                    | reedline::ReedlineEvent::Edit(_)
                    | reedline::ReedlineEvent::Repaint
                    | reedline::ReedlineEvent::PreviousHistory
                    | reedline::ReedlineEvent::Up
                    | reedline::ReedlineEvent::Down
                    | reedline::ReedlineEvent::Right
                    | reedline::ReedlineEvent::Left
                    | reedline::ReedlineEvent::ToStart
                    | reedline::ReedlineEvent::ToEnd
                    | reedline::ReedlineEvent::NextHistory
                    | reedline::ReedlineEvent::FirstHistory
                    | reedline::ReedlineEvent::LeaveHistory
                    | reedline::ReedlineEvent::SearchHistory
                    | reedline::ReedlineEvent::Multiple(_)
                    | reedline::ReedlineEvent::UntilFound(_)
                    | reedline::ReedlineEvent::MenuAccept
                    | reedline::ReedlineEvent::ExecuteHostCommand(_)
                    | reedline::ReedlineEvent::OpenEditor
                    | reedline::ReedlineEvent::SwitchMode(_) => {
                        break;
                    }
                }
            }

            if i == uf_events.len() - 1 {
                translate_reedline_event_to_action(&uf_events[i])
            } else {
                // TODO(input): Try to extract something from these?
                tracing::debug!(target: trace_categories::INPUT, "unhandled until-found event: {uf_events:?}");
                None
            }
        }
        reedline::ReedlineEvent::ExecuteHostCommand(cmd) => {
            Some(KeyAction::ShellCommand(cmd.to_owned()))
        }
        evt @ (reedline::ReedlineEvent::None
        | reedline::ReedlineEvent::ClearScrollback
        | reedline::ReedlineEvent::Submit
        | reedline::ReedlineEvent::SubmitOrNewline
        | reedline::ReedlineEvent::Mouse {
            column: _,
            row: _,
            button: _,
        }
        | reedline::ReedlineEvent::Resize(_, _)
        | reedline::ReedlineEvent::PreviousHistory
        | reedline::ReedlineEvent::ToStart
        | reedline::ReedlineEvent::ToEnd
        | reedline::ReedlineEvent::NextHistory
        | reedline::ReedlineEvent::FirstHistory
        | reedline::ReedlineEvent::LeaveHistory
        | reedline::ReedlineEvent::Menu(_)
        | reedline::ReedlineEvent::MenuAccept
        | reedline::ReedlineEvent::MenuNext
        | reedline::ReedlineEvent::MenuUp
        | reedline::ReedlineEvent::MenuDown
        | reedline::ReedlineEvent::MenuLeft
        | reedline::ReedlineEvent::MenuRight
        | reedline::ReedlineEvent::MenuPageNext
        | reedline::ReedlineEvent::MenuPagePrevious
        | reedline::ReedlineEvent::SwitchMode(_)) => {
            // TODO(input): Handle more?
            tracing::debug!(target: trace_categories::INPUT, "unhandled event: {evt:?}");
            None
        }
    }
}
