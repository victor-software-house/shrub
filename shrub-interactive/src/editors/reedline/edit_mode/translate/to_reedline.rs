//! Translation of shrub's key sequences and actions to reedline's events.

use shrub_core::interfaces::{InputFunction, Key, KeyAction, KeySequence};

pub(in crate::editors::reedline::edit_mode) fn translate_key_sequence_to_reedline(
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

pub(in crate::editors::reedline::edit_mode) fn translate_action_to_reedline_event(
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
