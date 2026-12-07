//! What each adapter did, and the names and durations the reports print.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use clap::builder::styling::AnsiColor;

use super::coloring::{Coloring, e2e_style};
use super::junit::{JunitSummary, PYTEST_SELECT_ARGS, TEST_PLACEHOLDER};

/// Prints the closing summary, then the failing test names and where to read
/// the rest.
pub(super) fn report_e2e_results(
    reports: &[AdapterReport],
    elapsed: Duration,
    color: Coloring,
) -> Result<()> {
    eprintln!("{}", "-".repeat(12));
    let failed: Vec<&AdapterReport> = reports.iter().filter(|report| report.failed).collect();
    let style = e2e_style(
        color,
        if failed.is_empty() { AnsiColor::Green } else { AnsiColor::Red },
    );
    eprintln!(
        "     {style}Summary{style:#} [{:>8}] {} adapter(s): {} passed, {} failed",
        format_duration(elapsed),
        reports.len(),
        reports.len() - failed.len(),
        failed.len()
    );

    let noted: Vec<(&AdapterReport, Vec<String>)> = reports
        .iter()
        .map(|report| (report, report.detail()))
        .filter(|(_, detail)| !detail.is_empty())
        .collect();
    if !noted.is_empty() {
        eprintln!();
    }
    for (report, detail) in &noted {
        for (index, line) in detail.iter().enumerate() {
            let app = if index == 0 { report.app.as_str() } else { "" };
            eprintln!("  {app:<9} {line}");
        }
        eprintln!(
            "  {:<9} -> {}",
            "",
            report.results.join("log.txt").display()
        );
    }
    if failed.is_empty() {
        return Ok(());
    }
    anyhow::bail!(
        "{} e2e adapter(s) failed: {}",
        failed.len(),
        failed
            .iter()
            .map(|report| report.app.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// What one adapter did, for the run report.
pub(super) struct AdapterReport {
    pub(super) app: String,
    pub(super) failed: bool,
    /// Test failures are reported but excused (see [`REPORT_ONLY`]).
    pub(super) report_only: bool,
    /// The adapter never ran to completion: its image did not build, docker
    /// would not start, or it timed out. Nothing excuses that.
    pub(super) fatal: bool,
    /// Why the run itself went wrong: the adapter could not be run (image build
    /// failed, docker missing), its container exited non-zero, or its
    /// report could not be read.
    pub(super) error: Option<String>,
    pub(super) elapsed: Duration,
    pub(super) summary: Option<JunitSummary>,
    pub(super) results: PathBuf,
    /// Adapter arguments that select one test, with `{test}` for its name; for
    /// the reproduce hint in the dashboard. Read from `select-args.txt`,
    /// defaulting to pytest's `-k`.
    pub(super) select_args: String,
}

impl AdapterReport {
    pub(super) fn new(
        app: String,
        results: PathBuf,
        elapsed: Duration,
        outcome: Result<Option<String>>,
        summary: Result<JunitSummary>,
    ) -> Self {
        // A build that failed, or a docker that would not start, means the
        // adapter never ran, so nothing in its JUnit can excuse it.
        // Only a container that did run gets that benefit, since every
        // adapter exits non-zero when a test expected to fail does.
        let (mut error, fatal) = match outcome {
            Ok(exit_error) => (exit_error, false),
            Err(error) => (Some(format!("{error:#}")), true),
        };
        let summary = match summary {
            Ok(summary) => Some(summary),
            Err(report_error) => {
                error = Some(match error {
                    // When the adapter never ran, its missing report is a
                    // consequence, not news.
                    Some(error) if fatal => error,
                    Some(error) => format!("{error}; {report_error:#}"),
                    None => format!("{report_error:#}"),
                });
                None
            }
        };
        // A missing or invalid report cannot establish a passing run either,
        // even when the container exits successfully.
        let failed = summary.as_ref().is_none_or(|summary| {
            fatal || summary.is_failure() || error.is_some() && !summary.has_expectations()
        });
        Self {
            app,
            failed,
            report_only: false,
            fatal,
            error,
            elapsed,
            summary,
            results,
            select_args: PYTEST_SELECT_ARGS.to_owned(),
        }
    }

    /// Applies the [`REPORT_ONLY`] policy: failing tests, and the non-zero exit
    /// they cause, no longer fail the adapter. A run that left no results
    /// still does.
    pub(super) const fn make_report_only(&mut self) {
        self.report_only = true;
        self.failed = self.fatal || self.summary.is_none();
    }

    /// Whether this report-only adapter had test failures that were excused.
    pub(super) fn has_excused_failures(&self) -> bool {
        self.report_only && self.summary.as_ref().is_some_and(JunitSummary::is_failure)
    }

    /// The command that runs one of this adapter's tests on its own.
    pub(super) fn reproduce(&self, test: &str) -> String {
        // A name kept qualified is ambiguous alone; pytest's `-k` takes the
        // class alongside it.
        let test = match test.rsplit_once("::") {
            Some((class, name)) => {
                let class = class.rsplit_once('.').map_or(class, |(_, class)| class);
                format!("{class} and {name}")
            }
            None => test.to_owned(),
        };
        let args = self
            .select_args
            .replace(TEST_PLACEHOLDER, &shell_quote(&test));
        format!("cargo xtask test e2e {} -- {args}", self.app)
    }

    pub(super) fn line(&self, color: Coloring) -> String {
        let status = if self.failed { "FAIL" } else { "PASS" };
        let style = e2e_style(
            color,
            if self.failed {
                AnsiColor::Red
            } else if self.has_excused_failures()
                || self
                    .summary
                    .as_ref()
                    .is_some_and(JunitSummary::has_expectations)
            {
                AnsiColor::Yellow
            } else {
                AnsiColor::Green
            },
        );
        let counts = self
            .summary
            .as_ref()
            .map_or_else(|| "no results".to_owned(), JunitSummary::counts);
        format!(
            "        {style}{status}{style:#} [{:>8}] {:<9} {counts}",
            format_duration(self.elapsed),
            self.app
        )
    }

    /// What is worth reading about this adapter: the offending test names
    /// grouped by what went wrong, the tests that did not run, or the run
    /// error when there are no results at all. Empty when a clean pass
    /// leaves nothing to say.
    pub(super) fn detail(&self) -> Vec<String> {
        let Some(summary) = &self.summary else {
            return vec![
                self.error
                    .clone()
                    .unwrap_or_else(|| "failed with no results".to_owned()),
            ];
        };
        let mut lines = Vec::new();
        for (names, label) in [
            (&summary.failures, "failed"),
            // Both of these mean the xfail list no longer matches reality, so
            // say what to do.
            (
                &summary.unexpected_passes,
                "passed unexpectedly; remove from xfail-list.txt",
            ),
            (
                &summary.stale_expectations,
                "in xfail-list.txt but did not run; remove or fix the name",
            ),
        ] {
            if !names.is_empty() {
                lines.push(format!("{label}: {}", summarize_names(names)));
            }
        }
        if !summary.skips.is_empty() {
            lines.push(format!("did not run: {}", summarize_names(&summary.skips)));
        }
        if self.failed && lines.is_empty() {
            lines.push(
                self.error
                    .clone()
                    .unwrap_or_else(|| "failed with no reported test failures".to_owned()),
            );
        }
        lines
    }
}

/// A few names, with a count for the rest.
fn summarize_names(names: &[String]) -> String {
    use std::fmt::Write;
    let shown = names.len().min(3);
    let mut text = names[..shown].join(", ");
    if names.len() > shown {
        let _ = write!(text, " (+{} more)", names.len() - shown);
    }
    text
}

/// Seconds for short runs, minutes and seconds once a suite runs long (blesh
/// takes ~9 minutes).
pub(super) fn format_duration(elapsed: Duration) -> String {
    // Round to tenths first, in integers: rounding the seconds and the
    // remainder separately would print 119.97s as `1m60.0s`, and integers
    // need no lossy cast.
    let tenths = (elapsed.as_millis() + 50) / 100;
    let (secs, tenth) = (tenths / 10, tenths % 10);
    if secs >= 60 {
        format!("{}m{:02}.{tenth}s", secs / 60, secs % 60)
    } else {
        format!("{secs}.{tenth}s")
    }
}

/// Single-quotes `word` unless it is safe to paste into a shell as is.
fn shell_quote(word: &str) -> String {
    if !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-./:[]=".contains(c))
    {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

/// Marks an adapter whose test failures are reported (with a pass rate) but do
/// not fail the run; only a run that could not produce results does. For suites
/// tracked by pass rate rather than an `xfail-list.txt`.
pub(super) const REPORT_ONLY: &str = "report-only";
