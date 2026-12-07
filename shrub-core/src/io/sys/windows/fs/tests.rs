use super::*;

#[test]
fn path_separator_helpers_both_slashes() {
    assert!(contains_path_separator("foo/bar"));
    assert!(contains_path_separator(r"foo\bar"));
    assert!(contains_path_separator(r"mixed/and\back"));
    assert!(!contains_path_separator("foobar"));

    assert!(ends_with_path_separator("foo/"));
    assert!(ends_with_path_separator(r"foo\"));
    assert!(!ends_with_path_separator("foo"));

    assert_eq!(strip_path_separator_suffix("foo/"), "foo");
    assert_eq!(strip_path_separator_suffix(r"foo\"), "foo");
    assert_eq!(strip_path_separator_suffix("foo"), "foo");

    assert_eq!(rfind_path_separator("a/b/c"), Some(3));
    assert_eq!(rfind_path_separator(r"a\b\c"), Some(3));
    assert_eq!(rfind_path_separator(r"a/b\c"), Some(3));
    assert_eq!(rfind_path_separator("abc"), None);
}

#[test]
fn split_path_for_pattern_both_slashes() {
    let parts: Vec<_> = split_path_for_pattern("a/b/c").collect();
    assert_eq!(parts, vec!["a", "b", "c"]);

    let parts: Vec<_> = split_path_for_pattern(r"a\b\c").collect();
    assert_eq!(parts, vec!["a", "b", "c"]);

    let parts: Vec<_> = split_path_for_pattern(r"a/b\c").collect();
    assert_eq!(parts, vec!["a", "b", "c"]);

    let parts: Vec<_> = split_path_for_pattern("/a/b").collect();
    assert_eq!(parts, vec!["", "a", "b"]);
}

#[test]
fn pattern_path_root_leading_separator() {
    assert_eq!(pattern_path_root(""), Some(PathBuf::from("/")));
}

#[test]
fn pattern_path_root_drive_letters() {
    assert_eq!(pattern_path_root("c:"), Some(PathBuf::from("c:/")));
    assert_eq!(pattern_path_root("C:"), Some(PathBuf::from("C:/")));
    assert_eq!(pattern_path_root("Z:"), Some(PathBuf::from("Z:/")));
}

#[test]
fn pattern_path_root_rejects_non_drive_two_char_prefix() {
    // "1:" is not a valid drive letter — must be alphabetic.
    assert_eq!(pattern_path_root("1:"), None);
    // Longer drive-like strings are not treated as roots.
    assert_eq!(pattern_path_root("cd"), None);
    assert_eq!(pattern_path_root("c:\\"), None);
    assert_eq!(pattern_path_root("foo"), None);
}

#[test]
fn push_path_for_pattern_appends_with_forward_slash() {
    let mut p = PathBuf::from(r"C:\Users\reuben");
    push_path_for_pattern(&mut p, "foo");
    // Forward slash is used as the appended separator, yielding mixed
    // separators — acceptable because `normalize_path_separators` is
    // applied downstream before display.
    assert_eq!(p, PathBuf::from(r"C:\Users\reuben/foo"));
}

#[test]
fn push_path_for_pattern_no_double_separator() {
    let mut p = PathBuf::from("C:/Users/reuben/");
    push_path_for_pattern(&mut p, "foo");
    assert_eq!(p, PathBuf::from("C:/Users/reuben/foo"));

    let mut p = PathBuf::from(r"C:\Users\reuben\");
    push_path_for_pattern(&mut p, "foo");
    assert_eq!(p, PathBuf::from(r"C:\Users\reuben\foo"));
}

#[test]
fn push_path_for_pattern_onto_drive_root() {
    let mut p = PathBuf::from("c:/");
    push_path_for_pattern(&mut p, "foo");
    assert_eq!(p, PathBuf::from("c:/foo"));
}

#[test]
fn push_path_for_pattern_onto_empty() {
    let mut p = PathBuf::new();
    push_path_for_pattern(&mut p, "foo");
    // Empty path stays un-prefixed — we only add a separator between
    // existing content and the new component.
    assert_eq!(p, PathBuf::from("foo"));
}

#[test]
fn normalize_path_separators_converts_backslashes() {
    use std::borrow::Cow;
    // Already-forward-slashed input is borrowed (no allocation).
    assert!(matches!(
        normalize_path_separators("c:/foo/bar"),
        Cow::Borrowed("c:/foo/bar")
    ));
    // Mixed or backslashed input becomes owned and fully forward-slashed.
    let normalized = normalize_path_separators(r"c:\foo\bar");
    assert_eq!(normalized.as_ref(), "c:/foo/bar");
    let normalized = normalize_path_separators(r"c:\foo/bar");
    assert_eq!(normalized.as_ref(), "c:/foo/bar");
}

#[test]
fn default_case_insensitive_is_true() {
    assert!(default_case_insensitive_path_expansion());
}

#[test]
fn has_executable_extension_is_case_insensitive() {
    // Force the PATHEXT cache for this test's defaults.
    assert!(has_executable_extension(Path::new("foo.exe")));
    assert!(has_executable_extension(Path::new("foo.EXE")));
    assert!(has_executable_extension(Path::new("foo.Cmd")));
    assert!(!has_executable_extension(Path::new("foo.txt")));
    assert!(!has_executable_extension(Path::new("foo")));
}

#[test]
fn pathext_entry_stem_strips_dot() {
    assert_eq!(pathext_entry_stem(".exe"), "exe");
    assert_eq!(pathext_entry_stem(".cmd"), "cmd");
    // Tolerant: entries without a leading dot are returned as-is.
    assert_eq!(pathext_entry_stem("exe"), "exe");
    assert_eq!(pathext_entry_stem(""), "");
}

#[test]
fn resolve_executable_for_nonexistent_returns_none() {
    // A path that cannot exist on any test host.
    let path = PathBuf::from(r"C:\__shrub_test_definitely_missing__");
    assert!(resolve_executable(path).is_none());
}
