//! Tests of quote removal.

use indoc::indoc;
use pretty_assertions::assert_eq;

use crate::tokenizer::unquote_str;

#[test]
fn test_quote_removal() {
    assert_eq!(unquote_str(r#""hello""#), "hello");
    assert_eq!(unquote_str(r"'hello'"), "hello");
    assert_eq!(unquote_str(r#""hel\"lo""#), r#"hel"lo"#);
    assert_eq!(unquote_str(r"hel\'lo"), r"hel'lo");
    assert_eq!(unquote_str(r"a\ b\\c"), r"a b\c");

    // Quotes open and close anywhere, and each kind is literal in the
    // other.
    assert_eq!(unquote_str(r#"a'b c'd"e f"g"#), "ab cde fg");
    assert_eq!(unquote_str(r#"'a"b'"c'd""#), r#"a"bc'd"#);

    // A backslash is literal in single quotes, so it can't escape the
    // closing quote.
    assert_eq!(unquote_str(r"'a\b'"), r"a\b");
    assert_eq!(unquote_str(r"'a\'b"), r"a\b");

    // In double quotes, a backslash escapes only chars that are special
    // there.
    assert_eq!(unquote_str(r#""a\$b\`c\"d\\e""#), r#"a$b`c"d\e"#);
    assert_eq!(unquote_str(r#""a\b\'c""#), r"a\b\'c");
    assert_eq!(
        unquote_str(indoc! {r#"
        "a\
        b""#}),
        indoc! {"
            a
            b"}
    );
    assert_eq!(
        unquote_str(indoc! {r"
        a\
        b"}),
        indoc! {"
            a
            b"}
    );

    // A trailing backslash is removed, unless it's literal (in quotes).
    assert_eq!(unquote_str(r"a\"), "a");
    assert_eq!(unquote_str(r#""a\"#), r"a\");
    assert_eq!(unquote_str(r"'a\"), r"a\");

    // An unclosed quote is removed; nothing is expanded.
    assert_eq!(unquote_str(r#""a b"#), "a b");
    assert_eq!(unquote_str(r#"$HOME'~'"$x""#), "$HOME~$x");
    assert_eq!(unquote_str(""), "");
}
