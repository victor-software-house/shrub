use anyhow::Result;
use ctl_fixture::suite;

use super::*;

fn pattern_to_exact_regex_str<P>(pattern: P) -> Result<String, error::Error>
where
    P: Into<Pattern>,
{
    let pattern: Pattern = pattern
        .into()
        .set_extended_globbing(true)
        .set_multiline(false);

    pattern.to_regex_str(MatchSpan::WholeString)
}

#[test]
fn test_pattern_translation() -> Result<()> {
    assert_eq!(pattern_to_exact_regex_str("a")?.as_str(), "^a$");
    assert_eq!(pattern_to_exact_regex_str("a*")?.as_str(), "^a.*$");
    assert_eq!(pattern_to_exact_regex_str("a?")?.as_str(), "^a.$");
    assert_eq!(pattern_to_exact_regex_str("a@(b|c)")?.as_str(), "^a(b|c)$");
    assert_eq!(pattern_to_exact_regex_str("a?(b|c)")?.as_str(), "^a(b|c)?$");
    assert_eq!(
        pattern_to_exact_regex_str("a*(ab|ac)")?.as_str(),
        "^a(ab|ac)*$"
    );
    assert_eq!(
        pattern_to_exact_regex_str("a+(ab|ac)")?.as_str(),
        "^a(ab|ac)+$"
    );
    assert_eq!(pattern_to_exact_regex_str("[ab]")?.as_str(), "^[ab]$");
    assert_eq!(pattern_to_exact_regex_str("[ab]*")?.as_str(), "^[ab].*$");
    assert_eq!(
        pattern_to_exact_regex_str("[<{().[]*")?.as_str(),
        r"^[<{().\[].*$"
    );
    assert_eq!(pattern_to_exact_regex_str("[a-d]")?.as_str(), "^[a-d]$");
    assert_eq!(pattern_to_exact_regex_str(r"\*")?.as_str(), r"^\*$");

    Ok(())
}

#[test]
fn test_pattern_word_translation() -> Result<()> {
    assert_eq!(
        pattern_to_exact_regex_str(vec![PatternPiece::Pattern("a*".to_owned())])?.as_str(),
        "^a.*$"
    );
    assert_eq!(
        pattern_to_exact_regex_str(vec![
            PatternPiece::Pattern("a*".to_owned()),
            PatternPiece::Literal("b".to_owned()),
        ])?
        .as_str(),
        "^a.*b$"
    );
    assert_eq!(
        pattern_to_exact_regex_str(vec![
            PatternPiece::Literal("a*".to_owned()),
            PatternPiece::Pattern("b".to_owned()),
        ])?
        .as_str(),
        r"^a\*b$"
    );

    Ok(())
}

#[test]
fn test_remove_largest_matching_prefix() -> Result<()> {
    assert_eq!(
        remove_largest_matching_prefix("ooof", Some(&Pattern::from("")))?,
        "ooof"
    );
    assert_eq!(
        remove_largest_matching_prefix("ooof", Some(&Pattern::from("x")))?,
        "ooof"
    );
    assert_eq!(
        remove_largest_matching_prefix("ooof", Some(&Pattern::from("o")))?,
        "oof"
    );
    assert_eq!(
        remove_largest_matching_prefix("ooof", Some(&Pattern::from("o*o")))?,
        "f"
    );
    assert_eq!(
        remove_largest_matching_prefix("ooof", Some(&Pattern::from("o*")))?,
        ""
    );
    assert_eq!(
        remove_largest_matching_prefix("🚀🚀🚀rocket", Some(&Pattern::from("🚀")))?,
        "🚀🚀rocket"
    );
    Ok(())
}

#[test]
fn test_remove_smallest_matching_prefix() -> Result<()> {
    assert_eq!(
        remove_smallest_matching_prefix("ooof", Some(&Pattern::from("")))?,
        "ooof"
    );
    assert_eq!(
        remove_smallest_matching_prefix("ooof", Some(&Pattern::from("x")))?,
        "ooof"
    );
    assert_eq!(
        remove_smallest_matching_prefix("ooof", Some(&Pattern::from("o")))?,
        "oof"
    );
    assert_eq!(
        remove_smallest_matching_prefix("ooof", Some(&Pattern::from("o*o")))?,
        "of"
    );
    assert_eq!(
        remove_smallest_matching_prefix("ooof", Some(&Pattern::from("o*")))?,
        "oof"
    );
    assert_eq!(
        remove_smallest_matching_prefix("ooof", Some(&Pattern::from("ooof")))?,
        ""
    );
    assert_eq!(
        remove_smallest_matching_prefix("🚀🚀🚀rocket", Some(&Pattern::from("🚀")))?,
        "🚀🚀rocket"
    );
    Ok(())
}

#[test]
fn test_remove_largest_matching_suffix() -> Result<()> {
    assert_eq!(
        remove_largest_matching_suffix("foo", Some(&Pattern::from("")))?,
        "foo"
    );
    assert_eq!(
        remove_largest_matching_suffix("foo", Some(&Pattern::from("x")))?,
        "foo"
    );
    assert_eq!(
        remove_largest_matching_suffix("foo", Some(&Pattern::from("o")))?,
        "fo"
    );
    assert_eq!(
        remove_largest_matching_suffix("foo", Some(&Pattern::from("o*")))?,
        "f"
    );
    assert_eq!(
        remove_largest_matching_suffix("foo", Some(&Pattern::from("foo")))?,
        ""
    );
    assert_eq!(
        remove_largest_matching_suffix("rocket🚀🚀🚀", Some(&Pattern::from("🚀")))?,
        "rocket🚀🚀"
    );
    Ok(())
}

#[test]
fn test_remove_smallest_matching_suffix() -> Result<()> {
    assert_eq!(
        remove_smallest_matching_suffix("fooo", Some(&Pattern::from("")))?,
        "fooo"
    );
    assert_eq!(
        remove_smallest_matching_suffix("fooo", Some(&Pattern::from("x")))?,
        "fooo"
    );
    assert_eq!(
        remove_smallest_matching_suffix("fooo", Some(&Pattern::from("o")))?,
        "foo"
    );
    assert_eq!(
        remove_smallest_matching_suffix("fooo", Some(&Pattern::from("o*o")))?,
        "fo"
    );
    assert_eq!(
        remove_smallest_matching_suffix("fooo", Some(&Pattern::from("o*")))?,
        "foo"
    );
    assert_eq!(
        remove_smallest_matching_suffix("fooo", Some(&Pattern::from("fooo")))?,
        ""
    );
    assert_eq!(
        remove_smallest_matching_suffix("rocket🚀🚀🚀", Some(&Pattern::from("🚀")))?,
        "rocket🚀🚀"
    );
    Ok(())
}

#[test]
#[expect(clippy::cognitive_complexity, reason = "a flat list of assertions")]
fn test_matching() -> Result<()> {
    assert!(Pattern::from("abc").exactly_matches("abc")?);

    assert!(!Pattern::from("abc").exactly_matches("ABC")?);
    assert!(!Pattern::from("abc").exactly_matches("xabcx")?);
    assert!(!Pattern::from("abc").exactly_matches("")?);
    assert!(!Pattern::from("abc").exactly_matches("abcd")?);
    assert!(!Pattern::from("abc").exactly_matches("def")?);

    assert!(Pattern::from("*").exactly_matches("")?);
    assert!(Pattern::from("*").exactly_matches("abc")?);
    assert!(Pattern::from("*").exactly_matches(" ")?);

    assert!(Pattern::from("a*").exactly_matches("a")?);
    assert!(Pattern::from("a*").exactly_matches("ab")?);
    assert!(Pattern::from("a*").exactly_matches("a ")?);

    assert!(!Pattern::from("a*").exactly_matches("A")?);
    assert!(!Pattern::from("a*").exactly_matches("")?);
    assert!(!Pattern::from("a*").exactly_matches("bc")?);
    assert!(!Pattern::from("a*").exactly_matches("xax")?);
    assert!(!Pattern::from("a*").exactly_matches(" a")?);

    assert!(Pattern::from("*a").exactly_matches("a")?);
    assert!(Pattern::from("*a").exactly_matches("ba")?);
    assert!(Pattern::from("*a").exactly_matches("aa")?);
    assert!(Pattern::from("*a").exactly_matches(" a")?);

    assert!(!Pattern::from("*a").exactly_matches("BA")?);
    assert!(!Pattern::from("*a").exactly_matches("")?);
    assert!(!Pattern::from("*a").exactly_matches("ab")?);
    assert!(!Pattern::from("*a").exactly_matches("xax")?);

    Ok(())
}

fn make_extglob(s: &str) -> Pattern {
    let pattern = Pattern::from(s).set_extended_globbing(true);
    let regex_str = pattern.to_regex_str(MatchSpan::WholeString).unwrap();
    eprintln!("pattern: '{s}' => regex: '{regex_str}'");

    pattern
}

#[test]
fn test_extglob_or_matching() -> Result<()> {
    assert!(make_extglob("@(a|b)").exactly_matches("a")?);
    assert!(make_extglob("@(a|b)").exactly_matches("b")?);

    assert!(!make_extglob("@(a|b)").exactly_matches("")?);
    assert!(!make_extglob("@(a|b)").exactly_matches("c")?);
    assert!(!make_extglob("@(a|b)").exactly_matches("ab")?);

    assert!(!make_extglob("@(a|b)").exactly_matches("")?);
    assert!(make_extglob("@(a*b|b)").exactly_matches("ab")?);
    assert!(make_extglob("@(a*b|b)").exactly_matches("axb")?);
    assert!(make_extglob("@(a*b|b)").exactly_matches("b")?);

    assert!(!make_extglob("@(a*b|b)").exactly_matches("a")?);

    Ok(())
}

#[test]
fn test_extglob_not_matching() -> Result<()> {
    // Basic cases.
    assert!(make_extglob("!(a)").exactly_matches("")?);
    assert!(make_extglob("!(a)").exactly_matches(" ")?);
    assert!(make_extglob("!(a)").exactly_matches("x")?);
    assert!(make_extglob("!(a)").exactly_matches(" a ")?);
    assert!(make_extglob("!(a)").exactly_matches("a ")?);
    assert!(make_extglob("!(a)").exactly_matches("aa")?);
    assert!(!make_extglob("!(a)").exactly_matches("a")?);

    assert!(make_extglob("a!(a)a").exactly_matches("aa")?);
    assert!(make_extglob("a!(a)a").exactly_matches("aaaa")?);
    assert!(make_extglob("a!(a)a").exactly_matches("aba")?);
    assert!(!make_extglob("a!(a)a").exactly_matches("a")?);
    assert!(!make_extglob("a!(a)a").exactly_matches("aaa")?);
    assert!(!make_extglob("a!(a)a").exactly_matches("baaa")?);

    // Alternates.
    assert!(make_extglob("!(a|b)").exactly_matches("c")?);
    assert!(make_extglob("!(a|b)").exactly_matches("ab")?);
    assert!(make_extglob("!(a|b)").exactly_matches("aa")?);
    assert!(make_extglob("!(a|b)").exactly_matches("bb")?);
    assert!(!make_extglob("!(a|b)").exactly_matches("a")?);
    assert!(!make_extglob("!(a|b)").exactly_matches("b")?);

    Ok(())
}

#[test]
fn test_extglob_advanced_not_matching() -> Result<()> {
    assert!(make_extglob("!(a*)").exactly_matches("b")?);
    assert!(make_extglob("!(a*)").exactly_matches("")?);
    assert!(!make_extglob("!(a*)").exactly_matches("a")?);
    assert!(!make_extglob("!(a*)").exactly_matches("abc")?);
    assert!(!make_extglob("!(a*)").exactly_matches("aabc")?);

    Ok(())
}

#[test]
fn test_extglob_not_degenerate_matching() -> Result<()> {
    // Degenerate case.
    assert!(make_extglob("!()").exactly_matches("a")?);
    assert!(!make_extglob("!()").exactly_matches("")?);

    Ok(())
}

#[test]
fn test_extglob_zero_or_more_matching() -> Result<()> {
    assert!(make_extglob("x*(a)x").exactly_matches("xx")?);
    assert!(make_extglob("x*(a)x").exactly_matches("xax")?);
    assert!(make_extglob("x*(a)x").exactly_matches("xaax")?);

    assert!(!make_extglob("x*(a)x").exactly_matches("x")?);
    assert!(!make_extglob("x*(a)x").exactly_matches("xa")?);
    assert!(!make_extglob("x*(a)x").exactly_matches("xxx")?);

    assert!(make_extglob("*(a|b)").exactly_matches("")?);
    assert!(make_extglob("*(a|b)").exactly_matches("a")?);
    assert!(make_extglob("*(a|b)").exactly_matches("b")?);
    assert!(make_extglob("*(a|b)").exactly_matches("aba")?);
    assert!(make_extglob("*(a|b)").exactly_matches("aaa")?);

    assert!(!make_extglob("*(a|b)").exactly_matches("c")?);
    assert!(!make_extglob("*(a|b)").exactly_matches("ca")?);

    Ok(())
}

#[test]
fn test_extglob_one_or_more_matching() -> Result<()> {
    fn make_extglob(s: &str) -> Pattern {
        Pattern::from(s).set_extended_globbing(true)
    }

    assert!(make_extglob("x+(a)x").exactly_matches("xax")?);
    assert!(make_extglob("x+(a)x").exactly_matches("xaax")?);

    assert!(!make_extglob("x+(a)x").exactly_matches("xx")?);
    assert!(!make_extglob("x+(a)x").exactly_matches("x")?);
    assert!(!make_extglob("x+(a)x").exactly_matches("xa")?);
    assert!(!make_extglob("x+(a)x").exactly_matches("xxx")?);

    assert!(make_extglob("+(a|b)").exactly_matches("a")?);
    assert!(make_extglob("+(a|b)").exactly_matches("b")?);
    assert!(make_extglob("+(a|b)").exactly_matches("aba")?);
    assert!(make_extglob("+(a|b)").exactly_matches("aaa")?);

    assert!(!make_extglob("+(a|b)").exactly_matches("")?);
    assert!(!make_extglob("+(a|b)").exactly_matches("c")?);
    assert!(!make_extglob("+(a|b)").exactly_matches("ca")?);

    assert!(make_extglob("+(x+(ab)y)").exactly_matches("xaby")?);
    assert!(make_extglob("+(x+(ab)y)").exactly_matches("xababy")?);
    assert!(make_extglob("+(x+(ab)y)").exactly_matches("xabababy")?);
    assert!(make_extglob("+(x+(ab)y)").exactly_matches("xabababyxabababyxabababy")?);

    assert!(!make_extglob("+(x+(ab)y)").exactly_matches("xy")?);
    assert!(!make_extglob("+(x+(ab)y)").exactly_matches("xay")?);
    assert!(!make_extglob("+(x+(ab)y)").exactly_matches("xyxy")?);

    Ok(())
}

#[test]
fn test_requires_expansion() {
    // Delegates to the PEG grammar; thorough coverage is in shrub-parser.
    // Here we just verify the integration works.
    assert!(requires_expansion("*", GlobSyntax::Basic));
    assert!(requires_expansion("[abc]", GlobSyntax::Basic));
    assert!(!requires_expansion("]", GlobSyntax::Basic));
    assert!(!requires_expansion("hello", GlobSyntax::Basic));
    assert!(!requires_expansion("@(a)", GlobSyntax::Basic));
    assert!(requires_expansion("@(a)", GlobSyntax::Extended));
}

/// Extracts the `Expanded` payload from a `PatternExpansionResult`,
/// failing the test via `anyhow::bail!` otherwise. Avoids `panic!` which
/// is forbidden by the workspace clippy config.
fn expect_expanded(result: PatternExpansionResult) -> Result<Vec<String>> {
    let PatternExpansionResult::Expanded(paths) = result else {
        anyhow::bail!("expected Expanded, got {result:?}");
    };
    Ok(paths)
}

/// Regression test for the Windows prefix-strip mismatch fix.
///
/// On Windows (pre-fix), `expand` would build the `prefix_to_remove`
/// using the platform `MAIN_SEPARATOR` (`\`) while `push_path_for_pattern`
/// appended components with `/`. The resulting mismatch made the
/// `strip_prefix` call a no-op, so relative globs produced absolute
/// paths. This test exercises the expansion path and verifies results
/// are returned relative to the working directory.
///
/// On Unix, the same code path is exercised (both builds go through the
/// shared `normalize_path_separators` helpers), so this test serves as a
/// regression guard on both platforms.
#[test]
fn test_relative_glob_returns_relative_paths() -> Result<()> {
    let suite = suite!();
    let scratch = suite.scenario("glob");
    scratch.file("sub/a.txt", "");
    scratch.file("sub/b.txt", "");

    let pattern = Pattern::from("sub/*.txt").set_extended_globbing(false);
    let result = pattern.expand::<fn(&Path) -> bool>(
        scratch.path(),
        None,
        &FilenameExpansionOptions::default(),
    )?;

    let paths = expect_expanded(result)?;

    let mut sorted = paths.clone();
    sorted.sort();
    assert_eq!(
        sorted,
        vec!["sub/a.txt".to_string(), "sub/b.txt".to_string()]
    );

    // None of the results should contain the absolute scratch path.
    let scratch_str: String = scratch.path().to_string_lossy().into_owned();
    for p in &paths {
        assert!(
            !p.contains(scratch_str.as_str()),
            "result {p:?} still contains absolute working-dir prefix {scratch_str:?}"
        );
    }

    Ok(())
}

/// Verifies absolute-pattern expansion still works after the prefix
/// handling changes.
#[test]
fn test_absolute_glob_returns_absolute_paths() -> Result<()> {
    let suite = suite!();
    let scratch = suite.scenario("glob");
    scratch.file("one.log", "");
    scratch.file("two.log", "");

    let abs_pattern = format!("{}/*.log", scratch.path().to_string_lossy());
    // Normalize to forward slashes so the test works consistently across
    // platforms; the expander's `pattern_path_root` handles both.
    let abs_pattern = abs_pattern.replace('\\', "/");

    let pattern = Pattern::from(abs_pattern.as_str()).set_extended_globbing(false);
    let result = pattern.expand::<fn(&Path) -> bool>(
        Path::new("/"),
        None,
        &FilenameExpansionOptions::default(),
    )?;

    let paths = expect_expanded(result)?;

    assert_eq!(paths.len(), 2, "unexpected results: {paths:?}");
    let scratch_normalized: String = scratch.path().to_string_lossy().replace('\\', "/");
    for p in &paths {
        // Use a plain byte-level suffix check rather than `Path::extension`
        // since the results are strings and clippy flags
        // `ends_with(".log")` as potentially case-sensitive. We
        // explicitly wrote lowercase files.
        assert!(p.as_bytes().ends_with(b".log"), "unexpected result {p:?}");
        // Should still reference the scratch directory (i.e., absolute).
        assert!(
            p.contains(scratch_normalized.as_str()),
            "absolute result {p:?} should contain {scratch_normalized:?}"
        );
    }

    Ok(())
}
