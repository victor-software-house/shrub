use super::*;

#[test]
fn test_add_missing_escape_chars_to_regex() {
    // Negative cases -- where we don't need to escape.
    assert_eq!(add_missing_escape_chars_to_regex("a[b]"), "a[b]");
    assert_eq!(add_missing_escape_chars_to_regex(r"a\[b\]"), r"a\[b\]");
    assert_eq!(add_missing_escape_chars_to_regex(r"a[b\[]"), r"a[b\[]");

    // Positive case -- where we need to escape.
    assert_eq!(add_missing_escape_chars_to_regex(r"a[b[]"), r"a[b\[]");
    assert_eq!(add_missing_escape_chars_to_regex(r"a[[]"), r"a[\[]");
}

#[test]
fn test_leading_close_bracket_in_bracket_expression() {
    // A ']' in the first member position (after any '^') is a member of the
    // bracket expression, not its terminator, so the expression is
    // still open after it. It's escaped as well, since
    // `fancy_regex` doesn't implement that rule; that also makes it
    // the low end of a range in `[]-a]`, as it is in a shell pattern.
    assert_eq!(add_missing_escape_chars_to_regex("[]]"), r"[\]]");
    assert_eq!(add_missing_escape_chars_to_regex("[^]]"), r"[^\]]");
    assert_eq!(add_missing_escape_chars_to_regex("[][]"), r"[\]\[]");
    assert_eq!(add_missing_escape_chars_to_regex("[^][]"), r"[^\]\[]");
    assert_eq!(add_missing_escape_chars_to_regex("[]a[]"), r"[\]a\[]");
    assert_eq!(add_missing_escape_chars_to_regex("[]-a]"), r"[\]-a]");

    // The rule only applies in the first member position: the ']' in `[a]`
    // and the already-escaped one in `[\]]` both close their
    // expressions.
    assert_eq!(add_missing_escape_chars_to_regex("[a][]x]"), r"[a][\]x]");
    assert_eq!(add_missing_escape_chars_to_regex(r"[\]][]x]"), r"[\]][\]x]");

    // Only the '^' that negates the expression is skipped over; a later one
    // is an ordinary member, so the ']' after it terminates the
    // expression.
    assert_eq!(add_missing_escape_chars_to_regex("[^^][ab]"), "[^^][ab]");
    assert_eq!(add_missing_escape_chars_to_regex("[^^][b[]"), r"[^^][b\[]");

    // A '^' outside a bracket expression doesn't open one.
    assert_eq!(add_missing_escape_chars_to_regex("^[a[]"), r"^[a\[]");
}
