//! Translation between shrub's key bindings and reedline's events.

use shrub_core::interfaces::{InputFunction, Key, KeyAction, KeySequence};
use shrub_core::trace_categories;

pub(super) fn translate_key_sequence_to_reedline(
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

pub(super) fn translate_action_to_reedline_event(
    action: &KeyAction,
) -> Option<reedline::ReedlineEvent> {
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

pub(super) const fn translate_reedline_keycode(keycode: reedline::KeyCode) -> Option<Key> {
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
pub(super) fn translate_reedline_event_to_action(
    event: &reedline::ReedlineEvent,
) -> Option<KeyAction> {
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
