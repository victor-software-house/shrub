//! The code the word grammar's rule actions run to build word pieces, brace
//! expressions and assignments.

use crate::word::brace::zero_padded_width;
use crate::word::{BraceExpressionMember, ParameterTest, WordPiece, WordPieceWithSource};
use crate::{ParserOptions, SourceSpan, ast, tokenizer};

pub(super) fn word_pieces(
    tilde: Option<WordPieceWithSource>,
    pieces: Vec<WordPieceWithSource>,
) -> Vec<WordPieceWithSource> {
    let mut all_pieces = Vec::new();
    if let Some(tilde) = tilde {
        all_pieces.push(tilde);
    }
    all_pieces.extend(pieces);
    all_pieces
}

pub(super) fn number_sequence(
    start: (i64, &str),
    end: (i64, &str),
    increment: Option<i64>,
) -> BraceExpressionMember {
    BraceExpressionMember::NumberSequence {
        start: start.0,
        end: end.0,
        increment: increment.unwrap_or(1),
        zero_padded_width: zero_padded_width(start.1, end.1),
    }
}

pub(super) fn piece_with_source(
    piece: WordPiece,
    start_index: usize,
    end_index: usize,
) -> WordPieceWithSource {
    WordPieceWithSource {
        piece,
        start_index,
        end_index,
    }
}

pub(super) fn last_char_is_colon(input: &str, pos: usize) -> peg::RuleResult<()> {
    if pos == 0 {
        // No preceding character - can't be preceded by ':'
        peg::RuleResult::Failed
    } else {
        // Check the byte directly (`:` is ASCII, single byte)
        if input.as_bytes()[pos - 1] == b':' {
            peg::RuleResult::Matched(pos, ())
        } else {
            peg::RuleResult::Failed
        }
    }
}

pub(super) fn parameter_test(colon: Option<()>) -> ParameterTest {
    if colon.is_some() { ParameterTest::UnsetOrNull } else { ParameterTest::Unset }
}

pub(super) fn command_substitution_body<'a>(
    input: &'a str,
    pos: usize,
    parser_options: &ParserOptions,
) -> peg::RuleResult<&'a str> {
    let rest = input.split_at(pos).1;
    tokenizer::command_substitution_body(rest, &parser_options.tokenizer_options())
        .map_or(peg::RuleResult::Failed, |body| {
            peg::RuleResult::Matched(pos + body.len(), body)
        })
}

pub(super) fn backquoted_command(chars: Vec<&str>) -> String {
    let mut command: String = chars.into_iter().collect();
    // TODO(tokenizer): A backslash ending the input is reported as an
    // unterminated escape, where bash takes it literally; escape it so it
    // stays literal.
    if command.chars().rev().take_while(|c| *c == '\\').count() % 2 == 1 {
        command.push('\\');
    }
    command
}

pub(super) fn legacy_arithmetic_expansion_body<'a>(
    input: &'a str,
    pos: usize,
    parser_options: &ParserOptions,
) -> peg::RuleResult<&'a str> {
    let rest = input.split_at(pos).1;
    tokenizer::legacy_arithmetic_expansion_body(rest, &parser_options.tokenizer_options())
        .map_or(peg::RuleResult::Failed, |body| {
            peg::RuleResult::Matched(pos + body.len(), body)
        })
}

pub(super) fn scalar_assignment(
    name_and_append: (ast::AssignmentName, bool),
    value: ast::AssignmentValue,
) -> ast::Assignment {
    let (name, append) = name_and_append;
    ast::Assignment {
        name,
        value,
        append,
        loc: SourceSpan::default(),
    }
}

pub(super) fn array_element_assignment_name(aen: (&str, &str)) -> ast::AssignmentName {
    let (name, index) = aen;
    ast::AssignmentName::ArrayElementName(name.to_owned(), index.to_owned())
}
