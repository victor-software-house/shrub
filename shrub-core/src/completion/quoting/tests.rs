use super::*;

#[test]
fn close_ends_open_quoting() {
    let closed = |text: &str| {
        let mut text = text.to_owned();
        close(&mut text);
        text
    };

    assert_eq!(closed(""), "");
    assert_eq!(closed("abc"), "abc");
    assert_eq!(closed("'a b"), "'a b'");
    assert_eq!(closed(r#""a\"b"#), r#""a\"b""#);
    // A backslash with nothing to escape is dropped, unless it's literal in
    // single quotes; an escaped one stays.
    assert_eq!(closed(r"a\"), "a");
    assert_eq!(closed(r#""a\"#), r#""a""#);
    assert_eq!(closed(r"'a\"), r"'a\'");
    assert_eq!(closed(r"a\\"), r"a\\");
    assert_eq!(closed(r#""a\\"#), r#""a\\""#);

    // In `$'...'`, a backslash escapes any char, a quote too; `$$` is no
    // `$'`.
    assert_eq!(closed(r"$'a\'b"), r"$'a\'b'");
    assert_eq!(closed(r"$'a\"), r"$'a'");
    assert_eq!(closed(r"$$'a\'b"), r"$$'a\'b");
    assert_eq!(closed(r"$$$'a"), r"$$$'a'");
    assert_eq!(closed(r#""$'a"#), r#""$'a""#);
}

#[test]
fn scan_finds_ansi_c_quotes() {
    let open_quote = |text: &str| scan(text).last().and_then(|sc| sc.open_quote);

    assert_eq!(open_quote("$'a"), Some((0, Quote::AnsiC)));
    assert_eq!(open_quote("x$'a"), Some((1, Quote::AnsiC)));
    assert_eq!(open_quote(r"\$'a"), Some((2, Quote::Single)));
    assert_eq!(open_quote("$$'a"), Some((2, Quote::Single)));
    assert_eq!(open_quote("$$$'a"), Some((2, Quote::AnsiC)));
    assert_eq!(open_quote("$$$$'a"), Some((4, Quote::Single)));
    assert_eq!(open_quote(r#"$"a"#), Some((1, Quote::Double)));
}
