use std::collections::VecDeque;
#[cfg(unix)]
use std::io;

use itertools::assert_equal;

use super::assign::{build_array_fields, build_variable_fields, split_line_by_ifs};
use super::*;

// ==================== UTF-8 decoding tests ====================

// Decoding is otherwise covered end-to-end by the compat suite; what can't
// be expressed there is a partial sequence that never completes, since
// it needs a writer held open while `read` gives up on it.
//
// `-t` needs `poll_for_input`, which only the unix backend implements;
// elsewhere it reports `Unsupported`, so there's no timeout to observe.
#[cfg(unix)]
#[test]
fn test_read_times_out_mid_sequence_without_losing_the_partial_bytes() {
    let (rx, mut tx) = io::pipe().unwrap();
    tx.write_all(b"\xc3").unwrap();

    let mut reader = InputReader::new(rx.into(), Some(Duration::from_millis(100)), None);
    let config = LineReaderConfig {
        delimiter: Some(DEFAULT_DELIMITER),
        char_limit: None,
        process_escapes: false,
    };

    // Holding `tx` means the continuation byte never arrives, so the
    // deadline has to be enforced on it and not just on the byte
    // that started the sequence.
    let result = read_line_with_reader(&mut reader, &config).unwrap();
    drop(tx);

    assert!(matches!(result, ReadResult::TimedOut(Some(line)) if line == "\u{c3}"));
}

// ==================== split_line_by_ifs tests ====================

#[test]
fn test_split_line_by_ifs_basic() {
    let result = split_line_by_ifs(",", "a,b,c", None);
    assert_equal(result, VecDeque::from(vec!["a", "b", "c"]));
}

#[test]
fn test_split_line_by_ifs_leading_or_trailing_space() {
    let result = split_line_by_ifs(" ", "  a b c ", None);
    assert_equal(result, VecDeque::from(vec!["a", "b", "c"]));
}

#[test]
fn test_split_line_by_ifs_extra_interior_space() {
    let result = split_line_by_ifs(" ", "a  b c", None);
    assert_equal(result, VecDeque::from(vec!["a", "b", "c"]));
}

#[test]
fn test_split_line_by_ifs_leading_non_space_delimiter() {
    let result = split_line_by_ifs(",", ",a,b,c", None);
    assert_equal(result, VecDeque::from(vec!["", "a", "b", "c"]));
}

#[test]
fn test_split_line_by_ifs_trailing_non_space_delimiter() {
    // Bash does NOT include empty trailing field when input ends with
    // non-ws delimiter.
    let result = split_line_by_ifs(",", "a,b,c,", None);
    assert_equal(result, VecDeque::from(vec!["a", "b", "c"]));
}

#[test]
fn test_split_line_by_ifs_max_fields() {
    // With max_fields=2, remainder goes into second field.
    let result = split_line_by_ifs(" ", "a b c d", Some(2));
    assert_equal(result, VecDeque::from(vec!["a", "b c d"]));
}

#[test]
fn test_split_line_by_ifs_max_fields_with_non_ws_delimiter() {
    // With max_fields and non-whitespace delimiter.
    let result = split_line_by_ifs(",", "a,b,c,d", Some(2));
    assert_equal(result, VecDeque::from(vec!["a", "b,c,d"]));
}

#[test]
fn test_split_line_by_ifs_consecutive_delimiters_at_boundary() {
    // Consecutive non-whitespace delimiters at field boundary should be
    // preserved. e.g., "x::y" with IFS=":" and 2 vars gives ["x",
    // ":y"]
    let result = split_line_by_ifs(":", "x::y", Some(2));
    assert_equal(result, VecDeque::from(vec!["x", ":y"]));

    // Triple delimiter at boundary.
    let result = split_line_by_ifs(":", "x:::y", Some(2));
    assert_equal(result, VecDeque::from(vec!["x", "::y"]));

    // Delimiter in middle of remainder is also preserved.
    let result = split_line_by_ifs(":", "x:y:z:w", Some(2));
    assert_equal(result, VecDeque::from(vec!["x", "y:z:w"]));
}

#[test]
fn test_split_line_by_ifs_mixed_delimiters() {
    // Mixed whitespace and non-whitespace in IFS.
    let result = split_line_by_ifs(": ", "a:b  c:d", None);
    assert_equal(result, VecDeque::from(vec!["a", "b", "c", "d"]));
}

#[test]
fn test_split_line_by_ifs_empty_input() {
    let result = split_line_by_ifs(" ", "", None);
    assert_equal(result, VecDeque::<String>::new());
}

#[test]
fn test_split_line_by_ifs_whitespace_only() {
    let result = split_line_by_ifs(" ", "   ", None);
    assert_equal(result, VecDeque::<String>::new());
}

#[test]
fn test_split_line_by_ifs_consecutive_non_ws_delimiters() {
    // Consecutive non-whitespace delimiters create empty fields.
    let result = split_line_by_ifs(",", "a,,b", None);
    assert_equal(result, VecDeque::from(vec!["a", "", "b"]));
}

// ==================== build_array_fields tests ====================

#[test]
fn test_build_array_fields_basic() {
    let result = build_array_fields(Some("a b c"), " ", FieldSplitting::Ifs);
    assert_eq!(
        result,
        vec![
            (None, "a".to_string()),
            (None, "b".to_string()),
            (None, "c".to_string())
        ]
    );
}

#[test]
fn test_build_array_fields_skip_splitting() {
    // With -N option, entire input goes as single element.
    let result = build_array_fields(Some("a b c"), " ", FieldSplitting::Whole);
    assert_eq!(result, vec![(None, "a b c".to_string())]);
}

#[test]
fn test_build_array_fields_none_input() {
    let result = build_array_fields(None, " ", FieldSplitting::Ifs);
    assert_eq!(result, Vec::<(Option<String>, String)>::new());
}

// ==================== build_variable_fields tests ====================

#[test]
fn test_build_variable_fields_basic() {
    let result = build_variable_fields(Some("a b c"), " ", FieldSplitting::Ifs, 3);
    assert_equal(result, VecDeque::from(vec!["a", "b", "c"]));
}

#[test]
fn test_build_variable_fields_fewer_vars_than_fields() {
    // Last variable gets remainder.
    let result = build_variable_fields(Some("a b c d"), " ", FieldSplitting::Ifs, 2);
    assert_equal(result, VecDeque::from(vec!["a", "b c d"]));
}

#[test]
fn test_build_variable_fields_skip_splitting() {
    // With -N option, entire input goes to first variable.
    let result = build_variable_fields(Some("a b c"), " ", FieldSplitting::Whole, 3);
    assert_equal(result, VecDeque::from(vec!["a b c"]));
}

#[test]
fn test_build_variable_fields_none_input() {
    let result = build_variable_fields(None, " ", FieldSplitting::Ifs, 3);
    assert_eq!(result, VecDeque::<String>::new());
}
