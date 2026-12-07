//! Totals read from the `JUnit` files and test lists an adapter leaves.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{BufReader, ErrorKind};
use std::path::Path;

use anyhow::{Context, Result};

use super::selection::TestSelection;

/// Totals read back from the `JUnit` an adapter's runner wrote.
///
/// Every adapter emits `JUnit` -- bats, pytest, minitest-ci and the two
/// hand-rolled reporters all do -- so this is the one shape that summarizes all
/// of them.
#[derive(Default)]
pub(super) struct JunitSummary {
    pub(super) tests: usize,
    /// Names of the cases the runner did not run. Most come from
    /// `skip-list.txt`, but a suite can also skip a test itself, which
    /// nothing else would report.
    pub(super) skips: Vec<String>,
    /// Known gaps that still run, so an unexpected fix is reported. pytest
    /// writes these as `<skipped type="pytest.xfail">`; counting them apart
    /// from plain skips keeps a suite that is entirely expected-failure
    /// (blesh, today) from reading as if it passed outright.
    pub(super) xfailed: usize,
    /// The subset of `xfailed` that `xfail-list.txt` predicted. Only these make
    /// the suite exit non-zero: a runner that decides an expected failure
    /// itself still reports the run as green.
    pub(super) listed_failures: usize,
    /// Names of the failing cases that were not expected to fail.
    pub(super) failures: Vec<String>,
    /// What the runner said about each of those, by name: the `message`
    /// attribute, or the body when there is none. Kept apart from the names
    /// so the terminal report can stay one line.
    pub(super) failure_messages: BTreeMap<String, String>,
    /// Cases listed in `xfail-list.txt` that passed anyway: the gap they track
    /// is closed, and the entry has to go. Reported as a failure so a fix
    /// cannot land unnoticed.
    pub(super) unexpected_passes: Vec<String>,
    /// How many cases carry each bare name. Suites that reuse names across
    /// classes (bash-completion's `test_1` in every file) need the class to
    /// tell failures apart.
    pub(super) name_counts: BTreeMap<String, usize>,
    /// Entries in `xfail-list.txt` matching no test that actually ran, so the
    /// list has gone stale: the test was renamed, removed, or moved to
    /// `skip-list.txt`.
    pub(super) stale_expectations: Vec<String>,
}

impl JunitSummary {
    /// A count breakdown listing only the buckets with entries.
    pub(super) fn counts(&self) -> String {
        let mut parts = vec![format!("{} tests", self.tests)];
        for (n, label) in [
            (self.failures.len(), "failed"),
            (self.unexpected_passes.len(), "unexpectedly passed"),
            (
                self.stale_expectations.len(),
                if self.stale_expectations.len() == 1 {
                    "stale xfail entry"
                } else {
                    "stale xfail entries"
                },
            ),
            (self.xfailed, "xfailed"),
            (self.skips.len(), "skipped"),
        ] {
            if n > 0 {
                parts.push(format!("{n} {label}"));
            }
        }
        parts.join(", ")
    }

    /// Folds in one test case, consulting `expected` (the adapter's
    /// `xfail-list.txt`).
    ///
    /// An entry matches either the bare test name or the `classname::name`
    /// form, since what a runner puts in each field differs.
    fn record(&mut self, case: junit_parser::TestCase, expected: &BTreeSet<String>) {
        self.tests += 1;
        *self
            .name_counts
            .entry(case.original_name.clone())
            .or_default() += 1;
        // Qualified for now; `shorten_names` drops the class where the bare
        // name is unambiguous.
        let qualified = if case.classname.as_deref().is_some_and(|c| !c.is_empty()) {
            case.name.clone()
        } else {
            case.original_name.clone()
        };
        let expected_to_fail =
            expected.contains(&case.original_name) || expected.contains(&case.name);
        match case.status {
            junit_parser::TestStatus::Failure(_) | junit_parser::TestStatus::Error(_) => {
                if expected_to_fail {
                    self.xfailed += 1;
                    self.listed_failures += 1;
                } else {
                    let (message, text) = match &case.status {
                        junit_parser::TestStatus::Failure(f) => (&f.message, &f.text),
                        junit_parser::TestStatus::Error(e) => (&e.message, &e.text),
                        junit_parser::TestStatus::Success
                        | junit_parser::TestStatus::Skipped(_) => unreachable!(),
                    };
                    let message = if message.trim().is_empty() { text } else { message };
                    self.failure_messages
                        .insert(qualified.clone(), message.clone());
                    self.failures.push(qualified);
                }
            }
            junit_parser::TestStatus::Success => {
                if expected_to_fail {
                    self.unexpected_passes.push(case.original_name);
                }
            }
            _ if is_declared_xfail(&case.status) => self.xfailed += 1,
            junit_parser::TestStatus::Skipped(_) => self.skips.push(qualified),
        }
    }

    /// Cases that ran and passed, including any that `xfail-list.txt` said
    /// would not.
    pub(super) const fn passed(&self) -> usize {
        self.tests - self.failures.len() - self.xfailed - self.skips.len()
    }

    /// Names each failure and skip by its bare name where that is unique in the
    /// suite, keeping the `classname::name` form only where it is needed to
    /// tell cases apart.
    fn shorten_names(&mut self) {
        for name in self.failures.iter_mut().chain(&mut self.skips) {
            let Some((_, bare)) = name.rsplit_once("::") else {
                continue;
            };
            if self.name_counts.get(bare) == Some(&1) {
                let bare = bare.to_owned();
                if let Some(message) = self.failure_messages.remove(name) {
                    self.failure_messages.insert(bare.clone(), message);
                }
                *name = bare;
            }
        }
    }

    /// Share of the tests that ran which passed, to one decimal place; blank
    /// when none ran.
    pub(super) fn pass_rate(&self) -> String {
        let ran = self.tests - self.skips.len();
        if ran == 0 {
            return String::new();
        }
        // In integers, rounded: tenths of a percent.
        let rate = (self.passed() * 1000 + ran / 2) / ran;
        format!("{}.{}%", rate / 10, rate % 10)
    }

    /// Whether a test this adapter's `xfail-list.txt` predicted did fail, which
    /// is why the suite may have exited non-zero without that being a
    /// problem.
    pub(super) const fn has_expectations(&self) -> bool {
        self.listed_failures > 0
    }

    /// Whether this run should be reported as a failure.
    pub(super) const fn is_failure(&self) -> bool {
        !self.failures.is_empty()
            || !self.unexpected_passes.is_empty()
            || !self.stale_expectations.is_empty()
    }
}

/// A `<skipped>` a runner wrote to report an expected failure of its own;
/// pytest's is `<skipped type="pytest.xfail">`. Unlike a plain skip, the test
/// did run.
fn is_declared_xfail(status: &junit_parser::TestStatus) -> bool {
    matches!(status, junit_parser::TestStatus::Skipped(skipped)
        if skipped.skipped_type.starts_with("pytest.xfail"))
}

/// Folds one suite and any suites nested inside it into `summary`, noting in
/// `seen` every test that actually ran.
fn record_suite(
    suite: junit_parser::TestSuite,
    expected: &BTreeSet<String>,
    summary: &mut JunitSummary,
    seen: &mut BTreeSet<String>,
) {
    for case in suite.cases {
        // A plain skip did not run, so it cannot satisfy an expectation:
        // leaving it out of `seen` is what reports an `xfail-list.txt`
        // entry that has moved to `skip-list.txt`.
        if !matches!(case.status, junit_parser::TestStatus::Skipped(_))
            || is_declared_xfail(&case.status)
        {
            seen.insert(case.original_name.clone());
            seen.insert(case.name.clone());
        }
        summary.record(case, expected);
    }
    for nested in suite.suites {
        record_suite(nested, expected, summary, seen);
    }
}

/// Reads one of the adapter's `*-list.txt` files: one entry per line, `#`
/// starts a comment.
pub(super) fn read_test_list(path: &Path) -> Result<BTreeSet<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(ToOwned::to_owned)
            .collect()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(BTreeSet::new()),
        Err(error) => Err(error).with_context(|| format!("failed to read {}", path.display())),
    }
}

/// Stands for the test name in `select-args.txt`.
pub(super) const TEST_PLACEHOLDER: &str = "{test}";

/// Every adapter's own tests are pytest (see `e2e/README.md`), so this is the
/// default selection.
pub(super) const PYTEST_SELECT_ARGS: &str = "-k {test}";

/// Reads the adapter's `select-args.txt`, if it has one: adapter arguments that
/// select a single test, with `{test}` standing for the name.
pub(super) fn read_select_args(adapter_dir: &Path) -> Result<String> {
    let path = adapter_dir.join("select-args.txt");
    match fs::read_to_string(&path) {
        Ok(text) => {
            let template = text.trim();
            anyhow::ensure!(
                template.contains(TEST_PLACEHOLDER),
                "{} has no {TEST_PLACEHOLDER} placeholder",
                path.display()
            );
            Ok(template.to_owned())
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(PYTEST_SELECT_ARGS.to_owned()),
        Err(error) => Err(error).with_context(|| format!("failed to read {}", path.display())),
    }
}

/// Reads and totals every `JUnit` file the adapter left under `junit/`.
///
/// Missing, unreadable, or empty reports are errors: they cannot establish a
/// passing run.
pub(super) fn read_junit_summary(
    results: &Path,
    expected: &BTreeSet<String>,
    selection: TestSelection,
) -> Result<JunitSummary> {
    let junit = results.join("junit");
    let mut files = Vec::new();
    for entry in fs::read_dir(&junit)
        .with_context(|| format!("failed to read JUnit directory: {}", junit.display()))?
    {
        let path = entry
            .context("failed to read JUnit directory entry")?
            .path();
        if path.extension().is_some_and(|ext| ext == "xml") {
            files.push(path);
        }
    }
    anyhow::ensure!(!files.is_empty(), "no JUnit reports in {}", junit.display());
    files.sort();

    let mut summary = JunitSummary::default();
    let mut seen = BTreeSet::new();
    for file in &files {
        let reader = BufReader::new(
            fs::File::open(file).with_context(|| format!("failed to open {}", file.display()))?,
        );
        let report = junit_parser::from_reader(reader)
            .with_context(|| format!("failed to parse {}", file.display()))?;
        let before = summary.tests;
        for suite in report.suites {
            record_suite(suite, expected, &mut summary, &mut seen);
        }
        // Adapters write one report per phase, so an empty one means that phase
        // collapsed before it ran anything -- which the other phases'
        // expected failures must not paper over. A subset run is
        // exempt: there, selecting nothing for a phase is the point.
        anyhow::ensure!(
            selection == TestSelection::Subset || summary.tests > before,
            "JUnit report has no test cases: {}",
            file.display()
        );
    }
    // An entry naming nothing that ran means the test was renamed, removed, or
    // is being skipped elsewhere -- either way the list no longer describes
    // reality. Only a run of the whole suite can conclude that, though:
    // when the caller selected a subset, most entries name a test that
    // was simply not part of this run.
    if selection == TestSelection::WholeSuite {
        summary.stale_expectations = expected.difference(&seen).cloned().collect();
    }
    anyhow::ensure!(summary.tests > 0, "JUnit reports contain no test cases");
    summary.shorten_names();
    Ok(summary)
}
