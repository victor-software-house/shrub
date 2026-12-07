//! Tests of brace sequence bounds and increments.

use anyhow::Result;
use rstest::rstest;

use crate::ParserOptions;
use crate::word::{expansion_parser, parse_brace_expansions};

#[test]
fn parse_sequence_bound() {
    assert_eq!(super::parse_sequence_bound("3"), Some(3));
    assert_eq!(super::parse_sequence_bound("007"), Some(7));
    assert_eq!(super::parse_sequence_bound("+7"), Some(7));
    assert_eq!(super::parse_sequence_bound("-007"), Some(-7));
    assert_eq!(super::parse_sequence_bound("0"), Some(0));
    assert_eq!(super::parse_sequence_bound("-0"), Some(0));
    assert_eq!(super::parse_sequence_bound("99999999999999999999"), None);

    // The digits of `i64::MIN` are one past `i64::MAX`, so the sign has to
    // be parsed with them.
    assert_eq!(
        super::parse_sequence_bound("-9223372036854775808"),
        Some(i64::MIN)
    );
    assert_eq!(
        super::parse_sequence_bound("9223372036854775807"),
        Some(i64::MAX)
    );
    assert_eq!(super::parse_sequence_bound("-9223372036854775809"), None);
}

fn parse_brace_expr(input: &str) -> Result<()> {
    expansion_parser::brace_expr(input, &ParserOptions::default())
        .map(|_| ())
        .map_err(anyhow::Error::from)
}

#[rstest]
fn test_brace_sequence_increment_in_range(
    #[values(
        "{1..3..2}",
        "{1..3..-9223372036854775808}",
        "{a..e..9223372036854775807}"
    )]
    input: &str,
) -> Result<()> {
    parse_brace_expr(input)
}

// An increment that doesn't fit leaves no brace expression, so the
// word stays literal text, whichever sign or form it has.
#[rstest]
fn test_brace_sequence_increment_out_of_range(
    #[values(
        "{1..3..99999999999999999999}",
        "{1..3..-99999999999999999999}",
        "{1..3..+99999999999999999999}",
        "{1..3..9223372036854775808}",
        "{1..3..-9223372036854775809}",
        "{a..e..99999999999999999999}",
        "{a..e..-99999999999999999999}"
    )]
    input: &str,
) -> Result<()> {
    let options = ParserOptions::default();
    assert!(
        parse_brace_expr(input).is_err(),
        "{input} parsed as a brace expression"
    );
    assert_eq!(
        parse_brace_expansions(input, &options)?
            .ok_or_else(|| anyhow::anyhow!("Expected {input} to parse as text"))?
            .len(),
        1,
        "{input} should be a single text piece"
    );
    Ok(())
}

#[test]
fn zero_padded_width() {
    let width = super::zero_padded_width;

    // Neither bound was written with a leading zero.
    assert_eq!(width("1", "5"), None);
    assert_eq!(width("0", "10"), None);
    assert_eq!(width("-0", "3"), None);

    // The width is the longer bound as written, whichever one asked for
    // padding.
    assert_eq!(width("01", "5"), Some(2));
    assert_eq!(width("1", "005"), Some(3));
    assert_eq!(width("0009", "11"), Some(4));

    // A sign takes one of the columns.
    assert_eq!(width("-01", "01"), Some(3));
    assert_eq!(width("00", "-3"), Some(2));

    // A zero after a plus does not ask for padding, though the text still
    // counts toward the width once the other bound has asked.
    assert_eq!(width("+01", "3"), None);
    assert_eq!(width("+01", "05"), Some(3));
}
