//! The run as a Markdown summary, with the details under each adapter.

use std::array;
use std::time::Duration;

use indoc::{indoc, writedoc};

use super::junit::JunitSummary;
use super::report::{AdapterReport, format_duration};

/// The run as a Markdown dashboard: a one-line verdict, a table with one row
/// per adapter, then a collapsible list of names for each thing worth acting
/// on. A clean run is the verdict and the table alone.
pub(super) fn render_markdown(reports: &[AdapterReport], elapsed: Duration) -> String {
    use std::fmt::Write as _;

    /// Blank for zero, so the eye lands on the counts that matter.
    fn cell(n: usize) -> String {
        if n == 0 { String::new() } else { n.to_string() }
    }

    let failed = reports.iter().filter(|report| report.failed).count();
    let mut totals = JunitSummary::default();
    for summary in reports.iter().filter_map(|report| report.summary.as_ref()) {
        totals.tests += summary.tests;
        totals.xfailed += summary.xfailed;
        totals.failures.extend_from_slice(&summary.failures);
        totals.skips.extend_from_slice(&summary.skips);
    }

    // Known gaps keep a pass from reading as all clear, as the terminal's
    // yellow does.
    let verdict = |failed: bool, gaps: bool| {
        if failed {
            "❌"
        } else if gaps {
            "🟡"
        } else {
            "✅"
        }
    };
    let excused = reports.iter().any(AdapterReport::has_excused_failures);
    let mut md = String::from(indoc! {"
        ## 🧪 End-to-end suites

    "});
    let _ = write!(
        md,
        "**{} {}/{} adapters passed** · {} tests · {} ✅ ({})",
        verdict(failed > 0, totals.xfailed > 0 || excused),
        reports.len() - failed,
        reports.len(),
        totals.tests,
        totals.passed(),
        totals.pass_rate(),
    );
    for (n, emoji) in [
        (totals.failures.len(), "❌"),
        (totals.xfailed, "❎"),
        (totals.skips.len(), "⏩"),
    ] {
        if n > 0 {
            let _ = write!(md, " · {n} {emoji}");
        }
    }
    let _ = writeln!(md, " · ⏱ {}\n", format_duration(elapsed));

    md.push_str(indoc! {"
        |    | adapter | % pass | ✅ pass | ❌ fail | ❎ xfail | ⏩ skip | ⏱ time |
        |:--:|---------|-------:|--------:|--------:|---------:|--------:|--------:|
    "});
    for report in reports {
        let (status, cells) = report.summary.as_ref().map_or_else(
            || ("💥", array::from_fn(|_| "—".to_owned())),
            |summary| {
                (
                    if report.has_excused_failures() {
                        "📊"
                    } else {
                        verdict(report.failed, summary.xfailed > 0)
                    },
                    [
                        summary.pass_rate(),
                        cell(summary.passed()),
                        cell(summary.failures.len()),
                        cell(summary.xfailed),
                        cell(summary.skips.len()),
                    ],
                )
            },
        );
        let _ = writeln!(
            md,
            "| {status} | {} | {} | {} | {} | {} | {} | {} |",
            report.app,
            cells[0],
            cells[1],
            cells[2],
            cells[3],
            cells[4],
            format_duration(report.elapsed)
        );
    }

    for report in reports {
        render_markdown_details(&mut md, report);
    }
    md
}

/// The first lines of a runner's failure message, indented for a code block
/// inside a list item. pytest and minitest put the assertion here; the
/// traceback stays in the log.
fn excerpt(message: &str) -> String {
    const LINES: usize = 6;
    const WIDTH: usize = 200;
    let lines: Vec<&str> = message.lines().map(str::trim_end).collect();
    let mut shown: Vec<String> = lines
        .iter()
        .take(LINES)
        .map(|line| {
            let mut line = (*line).to_owned();
            if line.chars().count() > WIDTH {
                line = line.chars().take(WIDTH).chain("…".chars()).collect();
            }
            format!("  {line}")
        })
        .collect();
    if lines.len() > LINES {
        shown.push("  …".to_owned());
    }
    shown.join("\n")
}

/// The collapsible lists under the table for one adapter: the test names
/// grouped by what to do about them, and the run error when no test failure
/// explains a failed adapter.
fn render_markdown_details(md: &mut String, report: &AdapterReport) {
    use std::fmt::Write as _;

    let app = &report.app;
    let names = |md: &mut String, open: bool, heading: &str, names: &[String]| {
        let open = if open { " open" } else { "" };
        let _ = writedoc!(
            md,
            "

                <details{open}><summary>{heading}</summary>

            "
        );
        for name in names {
            let _ = writeln!(md, "- `{name}`");
            // Only failures carry a message; for them, what the runner said and
            // how to see it again, without opening any archive.
            if let Some(message) = report
                .summary
                .as_ref()
                .and_then(|summary| summary.failure_messages.get(name))
            {
                let message = excerpt(message);
                if !message.is_empty() {
                    let _ = writedoc!(
                        md,
                        "
                              ```
                            {message}
                              ```
                        "
                    );
                }
                let _ = writeln!(md, "  Reproduce: `{}`", report.reproduce(name));
            }
        }
        md.push_str("</details>\n");
    };
    if let Some(summary) = &report.summary {
        let list = format!("e2e/{app}/xfail-list.txt");
        for (open, heading, entries) in [
            // A report-only suite's failures are its expected state, and can
            // run to hundreds.
            (
                !report.report_only,
                format!("❌ {app} · {} failed", summary.failures.len()),
                &summary.failures,
            ),
            (
                true,
                format!(
                    "🎉 {app} · {} passed unexpectedly: remove from {list}",
                    summary.unexpected_passes.len()
                ),
                &summary.unexpected_passes,
            ),
            (
                true,
                format!(
                    "🧹 {app} · {} stale in {list}: did not run, so remove or fix the name",
                    summary.stale_expectations.len()
                ),
                &summary.stale_expectations,
            ),
            (
                false,
                format!("⏩ {app} · {} did not run", summary.skips.len()),
                &summary.skips,
            ),
        ] {
            if !entries.is_empty() {
                names(md, open, &heading, entries);
            }
        }
    }
    // The run error explains a failure only when no test failure does, as in
    // the terminal report; with no results at all it is the whole story.
    if report.failed && report.summary.as_ref().is_none_or(|s| !s.is_failure()) {
        let error = report
            .error
            .as_deref()
            .unwrap_or("failed with no reported test failures");
        let _ = writedoc!(
            md,
            "

                <details open><summary>💥 {app} · run error</summary>

                ```
                {}
                ```
                </details>
            ",
            error.trim()
        );
    }
}
