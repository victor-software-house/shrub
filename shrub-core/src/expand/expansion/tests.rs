use anyhow::Result;

use super::transform::to_initial_capitals;
use super::*;

#[tokio::test]
async fn test_full_expansion() -> Result<()> {
    let mut shell = Shell::builder().build().await?;
    let params = shell.default_exec_params();

    assert_eq!(
        full_expand_and_split_word(&mut shell, &params, r#""""#).await?,
        vec![""]
    );
    // Literal text is never field-split (the parser would not produce such
    // a word).
    assert_eq!(
        full_expand_and_split_word(&mut shell, &params, "a b").await?,
        vec!["a b"]
    );
    assert_eq!(
        full_expand_and_split_word(&mut shell, &params, "ab").await?,
        vec!["ab"]
    );
    assert_eq!(
        full_expand_and_split_word(&mut shell, &params, r#""a b""#).await?,
        vec!["a b"]
    );
    assert_eq!(
        full_expand_and_split_word(&mut shell, &params, "").await?,
        Vec::<String>::new()
    );
    assert_eq!(
        full_expand_and_split_word(&mut shell, &params, "$@").await?,
        Vec::<String>::new()
    );
    assert_eq!(
        full_expand_and_split_word(&mut shell, &params, "$*").await?,
        Vec::<String>::new()
    );

    Ok(())
}

/// Regression test: a quoted empty string `""` must survive word expansion
/// even when `nullglob` is enabled.  Previously, `Pattern::expand()` would
/// return `NoGlob` for an all-empty pattern, which with nullglob set caused
/// `expand_pathnames_in_field` to silently discard the empty-string field.
#[tokio::test]
async fn test_quoted_empty_string_with_nullglob() -> Result<()> {
    let mut shell = Shell::builder().build().await?;
    shell.options_mut().expand_non_matching_patterns_to_null = true; // shopt -s nullglob
    let params = shell.default_exec_params();

    // Quoted empty string must always produce exactly one empty-string
    // field.
    assert_eq!(
        full_expand_and_split_word(&mut shell, &params, r#""""#).await?,
        vec![""]
    );
    // Unquoted empty string (no characters at all) should still produce no
    // fields.
    assert_eq!(
        full_expand_and_split_word(&mut shell, &params, "").await?,
        Vec::<String>::new()
    );

    Ok(())
}

#[tokio::test]
async fn test_brace_expansion() -> Result<()> {
    let mut shell = Shell::builder().build().await?;
    let params = shell.default_exec_params();
    let expander = WordExpander::new(&mut shell, &params);

    let expand = |w| expander.brace_expand_if_needed(w);
    assert_eq!(expand("abc"), None);
    assert_eq!(expand("a{,b}d"), Some(vec!["ad".into(), "abd".into()]));
    assert_eq!(expand("a{b,c}d"), Some(vec!["abd".into(), "acd".into()]));
    assert_eq!(
        expand("a{1..3}d"),
        Some(vec!["a1d".into(), "a2d".into(), "a3d".into()])
    );
    assert_eq!(expand(r#""{a,b}""#), Some(vec![r#""{a,b}""#.into()]));
    assert_eq!(expand("a{}b"), Some(vec!["a{}b".into()]));
    assert_eq!(expand("a{ }b"), Some(vec!["a{ }b".into()]));
    assert_eq!(
        expand("{a,b{1,2}}"),
        Some(vec!["a".into(), "b1".into(), "b2".into()])
    );

    Ok(())
}

#[test]
fn test_to_initial_capitals() {
    assert_eq!(to_initial_capitals("ab bc cd"), String::from("Ab Bc Cd"));
    assert_eq!(to_initial_capitals(" a "), String::from(" A "));
    assert_eq!(to_initial_capitals(""), String::new());
}
