use anyhow::Result;
use pretty_assertions::assert_eq;

use super::*;

#[test]
fn basic_prompt() -> Result<()> {
    assert_eq!(
        parse(r"\u@\h:\w$ ")?,
        &[
            PromptPiece::CurrentUser,
            PromptPiece::Literal("@".to_owned()),
            PromptPiece::Hostname {
                only_up_to_first_dot: true
            },
            PromptPiece::Literal(":".to_owned()),
            PromptPiece::CurrentWorkingDirectory {
                tilde_replaced: true,
                basename: false
            },
            PromptPiece::Literal("$ ".to_owned()),
        ]
    );

    Ok(())
}

#[test]
fn brackets_and_vars() -> Result<()> {
    assert_eq!(
        parse(r"\[$foo\]\u > ")?,
        &[
            PromptPiece::StartNonPrintingSequence,
            PromptPiece::Literal("$foo".to_owned()),
            PromptPiece::EndNonPrintingSequence,
            PromptPiece::CurrentUser,
            PromptPiece::Literal(" > ".to_owned()),
        ]
    );

    Ok(())
}
