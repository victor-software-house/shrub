use super::*;

#[test]
fn osc_633_escape_basic() {
    // Test simple alphanumeric string
    assert_eq!(osc_633_escape("echo hello"), "echo hello");
    assert_eq!(osc_633_escape("ls -la"), "ls -la");
}

#[test]
fn osc_633_escape_semicolon() {
    // Semicolons should be escaped
    assert_eq!(osc_633_escape("cmd1; cmd2"), r"cmd1\x3b cmd2");
    assert_eq!(osc_633_escape(";"), r"\x3b");
    assert_eq!(osc_633_escape("a;b;c"), r"a\x3bb\x3bc");
}

#[test]
fn osc_633_escape_backslash() {
    // Backslashes should be escaped
    assert_eq!(osc_633_escape(r"echo \n"), r"echo \\n");
    assert_eq!(osc_633_escape(r"\"), r"\\");
    assert_eq!(osc_633_escape(r"C:\path\to\file"), r"C:\\path\\to\\file");
}

#[test]
fn osc_633_escape_control_chars() {
    // ASCII control characters (0x00-0x1e, i.e., 0-30) should be escaped
    assert_eq!(osc_633_escape("\x00"), r"\x00");
    assert_eq!(osc_633_escape("\x01"), r"\x01");
    assert_eq!(osc_633_escape("\t"), r"\x09"); // tab
    assert_eq!(osc_633_escape("\n"), r"\x0a"); // newline
    assert_eq!(osc_633_escape("\r"), r"\x0d"); // carriage return
    assert_eq!(osc_633_escape("\x1e"), r"\x1e"); // last control char (30)

    // 0x1f (31) should NOT be escaped as a control char (not < 31)
    assert_eq!(osc_633_escape("\x1f"), "\x1f");

    // Space (0x20, 32) should NOT be escaped
    assert_eq!(osc_633_escape(" "), " ");
}

#[test]
fn osc_633_escape_mixed() {
    // Test combinations of different escape scenarios
    assert_eq!(
        // ast-grep-ignore: no-escaped-newline -- a newline character to escape
        osc_633_escape("echo\nhello; world\\n"),
        r"echo\x0ahello\x3b world\\n"
    );

    assert_eq!(osc_633_escape("cmd\t\t; \\path"), r"cmd\x09\x09\x3b \\path");

    // Test with null bytes
    assert_eq!(osc_633_escape("a\x00b\x01c"), r"a\x00b\x01c");

    // Test all three special cases together
    assert_eq!(osc_633_escape("\\;\n"), r"\\\x3b\x0a");
}

#[test]
fn osc_633_escape_empty() {
    assert_eq!(osc_633_escape(""), "");
}

#[test]
fn osc_633_escape_unicode() {
    // Unicode characters should pass through unchanged
    assert_eq!(osc_633_escape("echo 你好"), "echo 你好");
    assert_eq!(osc_633_escape("café"), "café");
    assert_eq!(osc_633_escape("🦀"), "🦀");

    // But should still escape special chars
    assert_eq!(osc_633_escape("你好;世界"), r"你好\x3b世界");
}
