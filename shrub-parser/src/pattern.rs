//! Implements parsing for shell glob and extglob patterns.

use crate::error;

/// Which pattern operators a shell pattern may use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlobSyntax {
    /// The POSIX operators: `*`, `?` and bracket expressions.
    Basic,
    /// The POSIX operators and the extended ones that `shopt -s extglob`
    /// turns on, such as `@(a|b)` and `!(a)`.
    Extended,
}

/// Represents the kind of an extended glob.
#[derive(Debug)]
pub enum ExtendedGlobKind {
    /// The `+` extended glob; matches one or more occurrences of the inner
    /// pattern.
    Plus,
    /// The `@` extended glob; allows matching an alternation of inner patterns.
    At,
    /// The `!` extended glob; matches the negation of the inner pattern.
    Exclamation,
    /// The `?` extended glob; matches zero or one occurrence of the inner
    /// pattern.
    Question,
    /// The `*` extended glob; matches zero or more occurrences of the inner
    /// pattern.
    Star,
}

/// Converts a shell pattern to a regular expression string.
///
/// # Arguments
///
/// * `pattern` - The shell pattern to convert.
/// * `syntax` - Which pattern operators the pattern may use.
///
/// # Errors
///
/// Returns [`crate::WordParseError::Pattern`] if `pattern` is not valid shell
/// pattern syntax.
pub fn pattern_to_regex_str(
    pattern: &str,
    syntax: GlobSyntax,
) -> Result<String, error::WordParseError> {
    let regex_str = pattern_to_regex_translator::pattern(pattern, syntax)
        .map_err(|e| error::WordParseError::Pattern(e.into()))?;
    Ok(regex_str)
}

/// Formats a range between two bracket expression members, returning `None` if
/// the range is reversed (and therefore matches nothing).
fn bracket_range(from: (String, char), to: (String, char)) -> Option<String> {
    let (from_str, from_c) = from;
    let (to_str, to_c) = to;

    (from_c <= to_c).then(|| std::format!("{from_str}-{to_str}"))
}

peg::parser! {
    grammar pattern_to_regex_translator(syntax: GlobSyntax) for str {
        pub(crate) rule pattern() -> String =
            pieces:(pattern_piece()*) {
                pieces.join("")
            }

        rule pattern_piece() -> String =
            escape_sequence() /
            bracket_expression() /
            extglob_enabled() s:extended_glob_pattern() { s } /
            wildcard() /
            [c if regex_char_needs_escaping(c)] {
                let mut s = '\\'.to_string();
                s.push(c);
                s
            } /
            [c] { c.to_string() }

        rule escape_sequence() -> String =
            sequence:$(['\\'] [c if regex_char_needs_escaping(c)]) { sequence.to_owned() } /
            ['\\'] [c] { c.to_string() }

        rule bracket_expression() -> String =
            "[" invert:(invert_char()?) leading:(leading_bracket_member()?) members:bracket_member()* "]" {
                let mut members = leading
                    .into_iter()
                    .chain(members)
                    .flatten()
                    .collect::<Vec<_>>();

                // If we completed the parse but ended up with no valid members
                // of the bracket expression, then return a regex that matches nothing.
                // (Or in the inverted case, matches everything.)
                if members.is_empty() {
                    if invert.is_some() {
                        String::from(".")
                    } else {
                        String::from("(?!)")
                    }
                } else {
                    if invert.is_some() {
                        members.insert(0, String::from("^"));
                    }

                    std::format!("[{}]", members.join(""))
                }
            }

        // A ']' first in the expression (after any '!' or '^') is a member, not the end.
        // It may also be the low end of a range, so it goes through the same range
        // validation as any other member.
        rule leading_bracket_member() -> Option<String> =
            from:close_bracket_member() "-" to:single_char_bracket_member() {
                bracket_range(from, to)
            } /
            from:close_bracket_member() { Some(from.0) }

        rule close_bracket_member() -> (String, char) =
            "]" { (String::from(r"\]"), ']') }

        rule invert_char() -> bool =
            ['!' | '^'] { true }

        rule bracket_member() -> Option<String> =
            e:char_class_expression() { Some(e) } /
            r:char_range() { r } /
            m:single_char_bracket_member() {
                let (char_str, _) = m;
                Some(char_str)
            }

        rule char_class_expression() -> String =
            e:$("[:" char_class() ":]") { e.to_owned() }

        rule char_class() =
            "alnum" / "alpha" / "blank" / "cntrl" / "digit" / "graph" / "lower" / "print" / "punct" / "space" / "upper"/ "xdigit"

        rule char_range() -> Option<String> =
            from:single_char_bracket_member() "-" to:single_char_bracket_member() {
                bracket_range(from, to)
            }

        rule single_char_bracket_member() -> (String, char) =
            // Preserve escaped characters as-is.
            ['\\'] [c] { (std::format!("\\{c}"), c) } /
            // Escape the characters that are special inside a regex character class;
            // left bare, a '^' first in the class would negate it and a '-' would be
            // read as a range separator.
            [c if matches!(c, '[' | '^' | '-')] { (std::format!("\\{c}"), c) } /
            // Any other character except closing bracket gets added as-is.
            [c if c != ']'] { (c.to_string(), c) }

        rule wildcard() -> String =
            "?" { String::from(".") } /
            "*" { String::from(".*") }

        rule extglob_enabled() -> () =
            &[_] {?
                match syntax {
                    GlobSyntax::Extended => Ok(()),
                    GlobSyntax::Basic => Err("extglob disabled"),
                }
            }

        pub(crate) rule extended_glob_pattern() -> String =
            kind:extended_glob_prefix() "(" branches:extended_glob_body() ")" {
                let mut s = String::new();

                // fancy_regex uses ?! to indicate a negative lookahead.
                if matches!(kind, ExtendedGlobKind::Exclamation) {
                    if branches.is_empty() {
                        s.push_str("(?:.+)");
                    } else {
                        s.push_str("(?:(?!");
                        s.push_str(&branches.join("|"));
                        s.push_str(").*|(?>");
                        s.push_str(&branches.join("|"));
                        s.push_str(").+?|)");
                    }
                } else {
                    s.push('(');
                    s.push_str(&branches.join("|"));
                    s.push(')');

                    match kind {
                        ExtendedGlobKind::Plus => s.push('+'),
                        ExtendedGlobKind::Question => s.push('?'),
                        ExtendedGlobKind::Star => s.push('*'),
                        ExtendedGlobKind::At | ExtendedGlobKind::Exclamation => (),
                    }
                }

                s
            }

        rule extended_glob_prefix() -> ExtendedGlobKind =
            "+" { ExtendedGlobKind::Plus } /
            "@" { ExtendedGlobKind::At } /
            "!" { ExtendedGlobKind::Exclamation } /
            "?" { ExtendedGlobKind::Question } /
            "*" { ExtendedGlobKind::Star }

        pub(crate) rule extended_glob_body() -> Vec<String> =
            // Cover case with *no* branches.
            &[')'] { vec![] } /
            // Otherwise, look for branches separated by '|'.
            extended_glob_branch() ** "|"

        rule extended_glob_branch() -> String =
            // Cover case of empty branch.
            &['|' | ')'] { String::new() } /
            pieces:(!['|' | ')'] piece:pattern_piece() { piece })+ {
                pieces.join("")
            }

        // A glob metacharacter construct: wildcard, bracket expression, or extglob.
        rule glob_piece() =
            bracket_expression() /
            extglob_enabled() extended_glob_pattern() /
            wildcard()

        // A non-glob piece: an escape sequence or any character not starting a glob.
        rule non_glob_piece() =
            escape_sequence() /
            !glob_piece() [_]

        // Succeeds (returning true) if the pattern contains at least one glob
        // metacharacter. The same bracket_expression, wildcard, and
        // extended_glob_pattern rules used for regex conversion are reused here
        // via negative lookaheads, keeping a single source of truth.
        pub(crate) rule has_glob_metacharacters() -> bool =
            non_glob_piece()* glob_piece() [_]* { true }
    }
}

/// Returns whether a pattern string contains any glob metacharacters.
///
/// Uses the same PEG grammar rules that `pattern_to_regex_str` uses, keeping
/// a single source of truth for what constitutes a glob metacharacter.
///
/// # Arguments
///
/// * `pattern` - The shell pattern to check.
/// * `syntax` - Which pattern operators the pattern may use.
#[must_use]
pub fn pattern_has_glob_metacharacters(pattern: &str, syntax: GlobSyntax) -> bool {
    pattern_to_regex_translator::has_glob_metacharacters(pattern, syntax).unwrap_or(false)
}

/// Returns whether or not a given character needs to be escaped in a regular
/// expression.
///
/// # Arguments
///
/// * `c` - The character to check.
#[must_use]
pub const fn regex_char_needs_escaping(c: char) -> bool {
    matches!(
        c,
        '[' | ']' | '(' | ')' | '{' | '}' | '*' | '?' | '.' | '+' | '^' | '$' | '|' | '\\' | '-'
    )
}

#[cfg(test)]
#[expect(clippy::panic_in_result_fn, reason = "assertions in fallible tests")]
// ast-grep-ignore: inline-test-module -- TODO(#111)
mod tests {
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
}
