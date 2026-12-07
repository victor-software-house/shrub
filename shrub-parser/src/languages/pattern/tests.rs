use anyhow::Result;

use super::*;

fn extended_regex(pattern: &str) -> Result<String, error::WordParseError> {
    pattern_to_regex_str(pattern, GlobSyntax::Extended)
}

#[test]
fn test_bracket_exprs() -> Result<()> {
    assert_eq!(extended_regex("[a-z]")?, "[a-z]");
    assert_eq!(extended_regex("[z-a]")?, "(?!)");
    assert_eq!(extended_regex("[+-/]")?, "[+-/]");
    assert_eq!(extended_regex(r"[\*-/]")?, r"[\*-/]");
    assert_eq!(extended_regex("[abc]")?, "[abc]");
    assert_eq!(extended_regex(r"[\(]")?, r"[\(]");
    assert_eq!(extended_regex(r"[(]")?, "[(]");
    assert_eq!(extended_regex("[[:digit:]]")?, "[[:digit:]]");
    assert_eq!(extended_regex(r"[-(),!]*")?, r"[\-(),!].*");
    assert_eq!(extended_regex(r"[-\(\),\!]*")?, r"[\-\(\),\!].*");
    assert_eq!(extended_regex(r"[a\-b]")?, r"[a\-b]");
    assert_eq!(extended_regex(r"[a\-\*]")?, r"[a\-\*]");

    // A ']' in the first member position (after any '!' or '^') is a member
    // of the bracket expression, not its terminator.
    assert_eq!(extended_regex("[]]")?, r"[\]]");
    assert_eq!(extended_regex("[][]")?, r"[\]\[]");
    assert_eq!(extended_regex("[]abc[]")?, r"[\]abc\[]");
    assert_eq!(extended_regex("[]]]")?, r"[\]]\]");
    assert_eq!(extended_regex("[!]]")?, r"[^\]]");
    assert_eq!(extended_regex("[^][]")?, r"[^\]\[]");

    // A range starting at that ']' is validated like any other range.
    assert_eq!(extended_regex("[]-a]")?, r"[\]-a]");
    assert_eq!(extended_regex("[]-a[]")?, r"[\]-a\[]");
    assert_eq!(extended_regex("[]-A]")?, "(?!)");
    assert_eq!(extended_regex("[!]-A]")?, ".");

    // '^' and '-' are escaped as members, so a '^' left first by a dropped
    // range can't negate the class and a '-' endpoint can't be read as a
    // range separator.
    assert_eq!(extended_regex("[9-0^a]")?, r"[\^a]");
    assert_eq!(extended_regex("[z-a^]")?, r"[\^]");
    assert_eq!(extended_regex("[+--]")?, r"[+-\-]");
    assert_eq!(extended_regex("[--/]")?, r"[\--/]");

    // An unterminated bracket expression is still just literal text.
    assert_eq!(extended_regex("[]")?, r"\[\]");
    assert_eq!(extended_regex("[!]")?, r"\[!\]");

    Ok(())
}

#[test]
fn test_extended_glob() -> Result<()> {
    assert_eq!(
        pattern_to_regex_translator::extended_glob_pattern("@(a|b)", GlobSyntax::Extended)?,
        "(a|b)"
    );

    assert_eq!(
        pattern_to_regex_translator::extended_glob_pattern("@(|a)", GlobSyntax::Extended)?,
        "(|a)"
    );

    assert_eq!(
        pattern_to_regex_translator::extended_glob_pattern("@(|)", GlobSyntax::Extended)?,
        "(|)"
    );

    assert_eq!(
        pattern_to_regex_translator::extended_glob_body("ab|ac", GlobSyntax::Extended)?,
        vec!["ab", "ac"],
    );

    assert_eq!(
        pattern_to_regex_translator::extended_glob_pattern("*(ab|ac)", GlobSyntax::Extended)?,
        "(ab|ac)*"
    );

    assert_eq!(
        pattern_to_regex_translator::extended_glob_body("", GlobSyntax::Extended)?,
        Vec::<String>::new(),
    );

    Ok(())
}

#[test]
fn test_has_glob_metacharacters() {
    // Basic metacharacters.
    assert!(pattern_has_glob_metacharacters("*", GlobSyntax::Basic));
    assert!(pattern_has_glob_metacharacters("?", GlobSyntax::Basic));
    assert!(pattern_has_glob_metacharacters("a*b", GlobSyntax::Basic));
    assert!(pattern_has_glob_metacharacters("a?b", GlobSyntax::Basic));

    // Valid bracket expressions.
    assert!(pattern_has_glob_metacharacters("[abc]", GlobSyntax::Basic));
    assert!(pattern_has_glob_metacharacters("[a-z]", GlobSyntax::Basic));
    assert!(pattern_has_glob_metacharacters("[!a]", GlobSyntax::Basic));

    // A leading ']' is a member, so these are bracket expressions too.
    assert!(pattern_has_glob_metacharacters("[]]", GlobSyntax::Basic));
    assert!(pattern_has_glob_metacharacters("[][]", GlobSyntax::Basic));
    assert!(pattern_has_glob_metacharacters("[!]]", GlobSyntax::Basic));

    // Lone `]` is NOT a glob metacharacter.
    assert!(!pattern_has_glob_metacharacters("]", GlobSyntax::Basic));
    assert!(!pattern_has_glob_metacharacters("foo]", GlobSyntax::Basic));
    assert!(!pattern_has_glob_metacharacters("a]b", GlobSyntax::Basic));

    // Lone `[` without matching `]` is NOT a glob metacharacter.
    assert!(!pattern_has_glob_metacharacters("[", GlobSyntax::Basic));
    assert!(!pattern_has_glob_metacharacters("[]", GlobSyntax::Basic));
    assert!(!pattern_has_glob_metacharacters("[!]", GlobSyntax::Basic));
    assert!(!pattern_has_glob_metacharacters("[abc", GlobSyntax::Basic));
    assert!(!pattern_has_glob_metacharacters("a[b", GlobSyntax::Basic));

    // Plain text — no glob chars.
    assert!(!pattern_has_glob_metacharacters("hello", GlobSyntax::Basic));
    assert!(!pattern_has_glob_metacharacters("", GlobSyntax::Basic));

    // Backslash-escaped metacharacters are not globs.
    assert!(!pattern_has_glob_metacharacters(r"\*", GlobSyntax::Basic));
    assert!(!pattern_has_glob_metacharacters(r"\?", GlobSyntax::Basic));
    assert!(!pattern_has_glob_metacharacters(
        r"\[abc]",
        GlobSyntax::Basic
    ));

    // Extglob patterns — not detected without extended globbing.
    assert!(!pattern_has_glob_metacharacters("@(a)", GlobSyntax::Basic));
    assert!(!pattern_has_glob_metacharacters("!(a)", GlobSyntax::Basic));
    assert!(!pattern_has_glob_metacharacters("+(a)", GlobSyntax::Basic));

    // Extglob patterns — detected with extended globbing.
    assert!(pattern_has_glob_metacharacters(
        "@(a)",
        GlobSyntax::Extended
    ));
    assert!(pattern_has_glob_metacharacters(
        "!(a)",
        GlobSyntax::Extended
    ));
    assert!(pattern_has_glob_metacharacters(
        "+(a)",
        GlobSyntax::Extended
    ));

    // *( and ?( are already caught by * and ? checks.
    assert!(pattern_has_glob_metacharacters("*(a)", GlobSyntax::Basic));
    assert!(pattern_has_glob_metacharacters("?(a)", GlobSyntax::Basic));
}
