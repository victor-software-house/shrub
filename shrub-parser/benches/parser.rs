//! Benchmarks for the shrub-parser crate: the tokenizer, the PEG parser on
//! tokens, and the two together.

#![cfg_attr(
    unix,
    expect(
        clippy::unwrap_used,
        reason = "a benchmark reports a failure by panicking"
    )
)]

#[cfg(unix)]
mod unix {
    use std::fs;
    use std::path::{Path, PathBuf};

    use criterion::Criterion;
    use ctl_fixture::fixture;
    use indoc::indoc;
    use shrub_parser::Token;
    use shrub_parser::ast::Program;

    fn uncached_tokenize(content: &str) -> Vec<Token> {
        shrub_parser::uncached_tokenize_str(content, &shrub_parser::TokenizerOptions::default())
            .unwrap()
    }

    fn cacheable_tokenize(content: &str) -> Vec<Token> {
        shrub_parser::tokenize_str_with_options(content, &shrub_parser::TokenizerOptions::default())
            .unwrap()
    }

    fn parse_peg(tokens: &[Token]) -> Program {
        shrub_parser::parse_tokens(tokens, &shrub_parser::ParserOptions::default()).unwrap()
    }

    // Combined tokenize + parse functions for full pipeline comparison
    fn tokenize_and_parse_peg(content: &str) -> Program {
        let tokens = uncached_tokenize(content);
        parse_peg(&tokens)
    }

    const SAMPLE_SCRIPT: &str = indoc! {r#"

        for f in A B C; do
            echo "${f@L}" >&2
        done
    "#};

    const SIMPLE_SCRIPT: &str = "echo hello world";

    const PIPELINE_SCRIPT: &str = "cat file.txt | grep pattern | wc -l";

    const NESTED_EXPANSIONS_SCRIPT: &str = indoc! {r"

        # Script with deeply nested expansions (tests balanced delimiter parsing)
        result=$(echo $(echo $((1 + (2 * (3 - 4))))))
        fallback=${foo:-${bar:-${baz}}}
        arithmetic=$((1 + (2 * (3 + (4 - 5)))))
        command_subst=$(ls $(pwd))
        mixed=$(echo $((1 + 2)) | cat)
        backtick=`echo (nested parens)`
    "};

    fn benchmark_parsing_script_using_caches(c: &mut Criterion, script_path: &Path) {
        let contents = fs::read_to_string(script_path).unwrap();
        let filename = script_path.file_name().unwrap().to_string_lossy();

        c.bench_function(std::format!("parse_peg_{filename}").as_str(), |b| {
            b.iter(|| parse_peg(&cacheable_tokenize(contents.as_str())));
        });
    }

    pub(crate) fn criterion_benchmark(c: &mut Criterion) {
        const POSSIBLE_BASH_COMPLETION_SCRIPT_PATH: &str =
            "/usr/share/bash-completion/bash_completion";

        let complex_script = fixture!("benches/complex_script.sh").text();

        // Tokenization benchmark
        c.bench_function("tokenize_sample_script", |b| {
            b.iter(|| uncached_tokenize(SAMPLE_SCRIPT));
        });

        // Simple script benchmarks
        let simple_tokens = uncached_tokenize(SIMPLE_SCRIPT);
        c.bench_function("parse_peg_simple", |b| b.iter(|| parse_peg(&simple_tokens)));

        // Pipeline script benchmarks
        let pipeline_tokens = uncached_tokenize(PIPELINE_SCRIPT);
        c.bench_function("parse_peg_pipeline", |b| {
            b.iter(|| parse_peg(&pipeline_tokens));
        });

        // Sample script (for loop) benchmarks
        let for_loop_tokens = uncached_tokenize(SAMPLE_SCRIPT);
        c.bench_function("parse_peg_for_loop", |b| {
            b.iter(|| parse_peg(&for_loop_tokens));
        });

        // Complex script benchmarks
        let complex_tokens = uncached_tokenize(&complex_script);
        c.bench_function("parse_peg_complex", |b| {
            b.iter(|| parse_peg(&complex_tokens));
        });

        // Real-world bash completion script (if available)
        let well_known_complicated_script = PathBuf::from(POSSIBLE_BASH_COMPLETION_SCRIPT_PATH);

        if well_known_complicated_script.exists() {
            benchmark_parsing_script_using_caches(c, &well_known_complicated_script);
        }

        // ========================================================================
        // FULL PIPELINE BENCHMARKS (tokenize + parse)
        // ========================================================================
        // These benchmarks measure the complete parsing pipeline from string to
        // AST: the tokenizer, then the PEG parser.

        // Simple script full pipeline
        c.bench_function("full_peg_simple", |b| {
            b.iter(|| tokenize_and_parse_peg(SIMPLE_SCRIPT));
        });

        // Pipeline script full pipeline
        c.bench_function("full_peg_pipeline", |b| {
            b.iter(|| tokenize_and_parse_peg(PIPELINE_SCRIPT));
        });

        // For loop full pipeline
        c.bench_function("full_peg_for_loop", |b| {
            b.iter(|| tokenize_and_parse_peg(SAMPLE_SCRIPT));
        });

        // Complex script full pipeline
        c.bench_function("full_peg_complex", |b| {
            b.iter(|| tokenize_and_parse_peg(&complex_script));
        });

        // Nested expansions (balanced delimiter parsing stress test)
        c.bench_function("full_peg_nested_expansions", |b| {
            b.iter(|| tokenize_and_parse_peg(NESTED_EXPANSIONS_SCRIPT));
        });
    }
}

#[cfg(unix)]
criterion::criterion_group! {
    name = benches;
    config = criterion::Criterion::default();
    targets = unix::criterion_benchmark
}

#[cfg(unix)]
criterion::criterion_main!(benches);

#[cfg(not(unix))]
fn main() {}
