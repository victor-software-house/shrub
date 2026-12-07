use super::*;

#[tokio::test]
async fn test_highlight_simple_command() {
    let shell = shrub_core::Shell::builder().build().await.unwrap();
    let line = "somecommand hello";
    // Use cursor position at the end so we get final highlighting
    let highlighted = highlight_command(&shell, line, line.len());

    // Should have at least 2 spans
    assert_ne!(highlighted.spans(), []);

    // Verify highlighting produces spans that cover the input
    let total_covered: usize = highlighted.spans().iter().map(|s| s.range.len()).sum();
    assert_eq!(total_covered, line.len(), "Spans should cover entire input");

    // The command should be classified as something (NotFound, External,
    // etc.)
    let cmd_span = highlighted
        .spans()
        .iter()
        .find(|s| highlighted.text(s) == "somecommand");
    assert!(cmd_span.is_some(), "Should have a span for the command");
}

#[tokio::test]
async fn test_highlight_quoted_string() {
    let shell = shrub_core::Shell::builder().build().await.unwrap();
    let line = r#"echo "hello world""#;
    let highlighted = highlight_command(&shell, line, 0);

    // Should have spans for: echo, space, "hello world"
    assert_ne!(highlighted.spans(), []);

    // Check that quoted parts are marked as Quoted
    assert!(
        highlighted
            .spans()
            .iter()
            .any(|s| s.role == SyntaxRole::Quoted)
    );
}

#[tokio::test]
async fn test_highlight_parameter_expansion() {
    let shell = shrub_core::Shell::builder().build().await.unwrap();
    let line = "echo $HOME";
    let highlighted = highlight_command(&shell, line, 0);

    // Should have spans including a parameter expansion
    assert!(
        highlighted
            .spans()
            .iter()
            .any(|s| s.role == SyntaxRole::Parameter)
    );
}

#[tokio::test]
async fn test_highlight_covers_entire_input() {
    let shell = shrub_core::Shell::builder().build().await.unwrap();
    let line = "echo hello world";
    let highlighted = highlight_command(&shell, line, 0);

    // Verify that spans cover the entire input (no gaps)
    let mut covered = vec![false; line.len()];
    for span in highlighted.spans() {
        for item in covered
            .iter_mut()
            .take(span.range.end)
            .skip(span.range.start)
        {
            *item = true;
        }
    }

    assert!(covered.iter().all(|&c| c), "Not all characters are covered");
}

/// Asserts the invariants every highlighter output must satisfy (mirrors
/// `fuzz/fuzz_targets/fuzz_highlight.rs`).
fn assert_spans_are_valid(highlighted: &Highlighted<'_>) {
    let line = highlighted.line();

    // 1. Each span is in-range and lands on UTF-8 char boundaries.
    for span in highlighted.spans() {
        assert!(
            span.range.start <= span.range.end,
            "span has start > end: {span:?} (line={line:?})",
        );
        assert!(
            span.range.end <= line.len(),
            "span end exceeds line length: {span:?} (line.len()={})",
            line.len(),
        );
        assert!(
            line.is_char_boundary(span.range.start),
            "span start not on char boundary: {span:?} (line={line:?}, bytes={:?})",
            line.as_bytes(),
        );
        assert!(
            line.is_char_boundary(span.range.end),
            "span end not on char boundary: {span:?} (line={line:?}, bytes={:?})",
            line.as_bytes(),
        );
    }

    // 2. Spans are ordered and contiguous, covering the entire input.
    let mut next_expected_start = 0usize;
    for span in highlighted.spans() {
        assert_eq!(
            span.range.start, next_expected_start,
            "spans are not contiguous: {span:?} (expected start={next_expected_start}, line={line:?})",
        );
        next_expected_start = span.range.end;
    }
    assert_eq!(
        next_expected_start,
        line.len(),
        "spans do not cover entire input (covered {next_expected_start} of {}, line={line:?})",
        line.len(),
    );

    // 3. Resolving each span's text must not panic.
    for (_, _) in highlighted.iter() {}
}

#[tokio::test]
async fn test_highlight_multibyte_chars_in_word_does_not_panic() {
    // Regression: a multibyte word followed by another token used to panic
    // from mixing char indices (tokenizer) with byte indices (word
    // parser).
    let shell = shrub_core::Shell::builder().build().await.unwrap();
    let line = ": 爸爸 /";
    let highlighted = highlight_command(&shell, line, line.len());

    assert_spans_are_valid(&highlighted);
}

#[tokio::test]
async fn test_highlight_multibyte_chars_partial_input_does_not_panic() {
    // Simulate intermediate keystrokes while a user is typing the line.
    let shell = shrub_core::Shell::builder().build().await.unwrap();
    let full = ": 爸爸 /";
    // Every char-boundary prefix must highlight without panicking.
    for (boundary, _) in full.char_indices().chain(iter::once((full.len(), ' '))) {
        #[expect(clippy::string_slice, reason = "char_indices yields char boundaries")]
        let line = &full[..boundary];
        let highlighted = highlight_command(&shell, line, line.len());
        assert_spans_are_valid(&highlighted);
    }
}

#[tokio::test]
async fn test_highlight_multibyte_in_various_positions() {
    let shell = shrub_core::Shell::builder().build().await.unwrap();
    let cases = [
        "爸",
        "爸 x",
        "x 爸",
        "echo 爸爸",
        "爸爸=value",
        r#""爸爸" /"#,
        "$爸",
        "$(爸爸) /",
        "`爸爸` /",
        "# 爸爸 comment",
    ];
    for line in cases {
        let highlighted = highlight_command(&shell, line, line.len());
        assert_spans_are_valid(&highlighted);
    }
}

#[tokio::test]
async fn test_highlight_issue_1128_multibyte_then_paren() {
    // Regression for #1128: a 2-byte char immediately followed by `(`
    // panicked because the operator's char index was sliced as a
    // byte offset, landing mid-character. Exercise the reported
    // chars, including the keystroke-by- keystroke sequence (the
    // char alone, then the char + `(`).
    let shell = shrub_core::Shell::builder().build().await.unwrap();
    for prefix in ["£", "€", "é", "½", "§", "²", "ï", "¤", "…"] {
        for line in [prefix.to_string(), format!("{prefix}(")] {
            let highlighted = highlight_command(&shell, &line, line.len());
            assert_spans_are_valid(&highlighted);
        }
    }
}
