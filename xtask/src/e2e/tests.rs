use std::collections::BTreeMap;

use ctl_fixture::{fixture, fixtures, suite};

use super::junit::{JunitSummary, PYTEST_SELECT_ARGS};
use super::*;

#[test]
fn discovers_adapter_directories() -> Result<()> {
    let suite = suite!();
    let root = suite.seed("e2e", fixtures!("adapters"));
    root.dir("lib");

    anyhow::ensure!(discover_default_e2e_apps(root.path())? == ["fzf"]);
    anyhow::ensure!(discover_e2e_apps(root.path())? == ["bash-tests", "blesh", "fzf"]);
    Ok(())
}

/// A report-only adapter passes despite failing tests, but not when it
/// never ran.
#[test]
fn a_report_only_adapter_excuses_test_failures_only() -> Result<()> {
    let results = fixtures!("report");
    let report = |outcome| -> Result<bool> {
        let mut report = AdapterReport::new(
            "example".to_owned(),
            results.path().to_path_buf(),
            Duration::ZERO,
            outcome,
            read_junit_summary(results.path(), &BTreeSet::new(), TestSelection::WholeSuite),
        );
        anyhow::ensure!(report.failed);
        report.make_report_only();
        Ok(report.failed)
    };

    anyhow::ensure!(!report(Ok(Some("container exited non-zero".to_owned())))?);
    anyhow::ensure!(report(Err(anyhow::anyhow!("container timed out")))?);
    Ok(())
}

#[test]
fn renders_markdown_dashboard() {
    let report = |app: &str, secs: u64, outcome: Result<Option<String>>, summary| {
        AdapterReport::new(
            app.to_owned(),
            PathBuf::from(app),
            Duration::from_secs(secs),
            outcome,
            summary,
        )
    };
    let mut reports = [
        report(
            "atuin",
            7,
            Ok(None),
            Ok(JunitSummary {
                tests: 5,
                xfailed: 1,
                listed_failures: 1,
                ..Default::default()
            }),
        ),
        report(
            "fzf",
            95,
            Ok(Some("container exited non-zero".to_owned())),
            Ok(JunitSummary {
                tests: 34,
                xfailed: 3,
                listed_failures: 3,
                failures: vec!["test_ctrl_r_delete".to_owned()],
                failure_messages: BTreeMap::from([(
                    "test_ctrl_r_delete".to_owned(),
                    "Expected: \"foo\"\r\n  Actual: \"\"".to_owned(),
                )]),
                unexpected_passes: vec!["test_alt_c".to_owned()],
                skips: vec!["test_ctrl_r_abort".to_owned()],
                ..Default::default()
            }),
        ),
        report(
            "nvm",
            1,
            Err(anyhow::anyhow!("container build failed")),
            Err(anyhow::anyhow!("no JUnit reports")),
        ),
        report(
            "bash-completion",
            300,
            Ok(Some("container exited non-zero".to_owned())),
            Ok(JunitSummary {
                tests: 10,
                xfailed: 1,
                failures: vec!["test_1".to_owned()],
                ..Default::default()
            }),
        ),
    ];
    reports[1].select_args = "-n /{test}/".to_owned();
    reports[3].make_report_only();
    let expected = fixture!("dashboard.md").text();
    let actual = render_markdown(&reports, Duration::from_secs(103));
    assert_eq!(actual, expected);
}

/// One case of each shape the adapters' runners actually emit: a
/// self-closing pass (minitest-ci), a pass with an end tag, a failure,
/// a bats skip, and a pytest xfail -- which is a `<skipped>` and must
/// not be counted as an ordinary skip. A second file must add to the
/// totals, the way nvm writes upstream and interactive `JUnit`.
#[test]
fn summarizes_junit_from_every_runner_shape() -> Result<()> {
    let summary = read_junit_summary(
        fixtures!("runner-shapes").path(),
        &BTreeSet::new(),
        TestSelection::WholeSuite,
    )?;
    anyhow::ensure!(summary.tests == 6, "tests: {}", summary.tests);
    // Unique names are reported bare, even with a class name.
    anyhow::ensure!(summary.skips == ["left out"], "{}", summary.counts());
    anyhow::ensure!(summary.xfailed == 1, "xfailed: {}", summary.xfailed);
    anyhow::ensure!(summary.failures == ["broken", "also broken"]);
    anyhow::ensure!(summary.failure_messages["broken"] == "m");
    anyhow::ensure!(
        summary.counts() == "6 tests, 2 failed, 1 xfailed, 1 skipped",
        "{}",
        summary.counts()
    );
    Ok(())
}

/// A name repeated across classes keeps its class, and reproduces through
/// it.
#[test]
fn repeated_failure_names_stay_qualified() -> Result<()> {
    let results = fixtures!("repeated-names");
    let summary = read_junit_summary(results.path(), &BTreeSet::new(), TestSelection::WholeSuite)?;
    anyhow::ensure!(summary.failures == ["t.test_ls.TestLs::test_1"]);
    anyhow::ensure!(summary.failure_messages["t.test_ls.TestLs::test_1"] == "m");
    let report = AdapterReport::new(
        "example".to_owned(),
        results.path().to_path_buf(),
        Duration::ZERO,
        Ok(None),
        Ok(summary),
    );
    anyhow::ensure!(
        report.reproduce("t.test_ls.TestLs::test_1")
            == "cargo xtask test e2e example -- -k 'TestLs and test_1'"
    );
    Ok(())
}

/// Neither missing results nor malformed or empty XML can establish a
/// passing run.
#[test]
fn rejects_missing_malformed_and_empty_reports() -> Result<()> {
    let suite = suite!();
    let root = suite.scenario("results");
    anyhow::ensure!(
        read_junit_summary(root.path(), &BTreeSet::new(), TestSelection::WholeSuite).is_err()
    );
    root.dir("junit");
    anyhow::ensure!(
        read_junit_summary(root.path(), &BTreeSet::new(), TestSelection::WholeSuite).is_err()
    );
    root.file("junit/broken.xml", fixture!("malformed/broken.xml").bytes());
    let error = read_junit_summary(root.path(), &BTreeSet::new(), TestSelection::WholeSuite)
        .err()
        .context("malformed XML must fail")?;
    anyhow::ensure!(error.to_string().contains("failed to parse"));
    let report_error = AdapterReport::new(
        "example".to_owned(),
        root.path().to_path_buf(),
        Duration::ZERO,
        Ok(None),
        Err(error),
    );
    anyhow::ensure!(report_error.failed);
    anyhow::ensure!(report_error.detail()[0].contains("failed to parse"));
    root.file(
        "junit/broken.xml",
        fixture!("malformed/empty-suite.xml").bytes(),
    );
    anyhow::ensure!(
        read_junit_summary(root.path(), &BTreeSet::new(), TestSelection::WholeSuite).is_err()
    );
    Ok(())
}

/// A listed failure is expected, so the run is green and the failure is not
/// reported.
#[test]
fn expected_failures_do_not_fail_the_run() -> Result<()> {
    let expected = BTreeSet::from(["known gap".to_owned()]);

    let summary = read_junit_summary(
        fixtures!("report").path(),
        &expected,
        TestSelection::WholeSuite,
    )?;
    anyhow::ensure!(summary.xfailed == 1);
    anyhow::ensure!(summary.failures.is_empty());
    anyhow::ensure!(!summary.is_failure(), "{}", summary.counts());
    Ok(())
}

/// The point of tracking them: a gap that closes has to be noticed, not
/// silently absorbed.
#[test]
fn an_expected_failure_that_passes_fails_the_run() -> Result<()> {
    let expected = BTreeSet::from(["known gap".to_owned(), "works".to_owned()]);

    let summary = read_junit_summary(
        fixtures!("report").path(),
        &expected,
        TestSelection::WholeSuite,
    )?;
    anyhow::ensure!(summary.unexpected_passes == ["works"]);
    anyhow::ensure!(summary.is_failure());
    Ok(())
}

/// An entry that names nothing that ran means the list has rotted.
#[test]
fn a_stale_expectation_fails_the_run() -> Result<()> {
    let expected = BTreeSet::from(["renamed away".to_owned()]);

    let summary = read_junit_summary(
        fixtures!("report").path(),
        &expected,
        TestSelection::WholeSuite,
    )?;
    anyhow::ensure!(summary.stale_expectations == ["renamed away"]);
    anyhow::ensure!(summary.is_failure());
    Ok(())
}

/// ...but not when the caller ran a subset, where an unmatched entry just
/// names a test that was not selected.
#[test]
fn a_subset_run_does_not_report_stale_expectations() -> Result<()> {
    let expected = BTreeSet::from(["known gap".to_owned(), "not in this subset".to_owned()]);

    let summary = read_junit_summary(fixtures!("report").path(), &expected, TestSelection::Subset)?;
    anyhow::ensure!(summary.stale_expectations.is_empty());
    anyhow::ensure!(!summary.is_failure(), "{}", summary.counts());
    Ok(())
}

/// An entry may name the bare test or the `classname::name` form a runner
/// reports.
#[test]
fn expectations_match_either_name_form() -> Result<()> {
    let expected = BTreeSet::from(["c::known gap".to_owned()]);

    let summary = read_junit_summary(
        fixtures!("report").path(),
        &expected,
        TestSelection::WholeSuite,
    )?;
    anyhow::ensure!(summary.xfailed == 1, "{}", summary.counts());
    anyhow::ensure!(summary.stale_expectations.is_empty());
    Ok(())
}

#[test]
fn reads_a_list_ignoring_comments_and_blanks() -> Result<()> {
    let lists = fixtures!("lists");
    anyhow::ensure!(
        read_test_list(&lists.path().join("xfail-list.txt"))?
            == BTreeSet::from(["a test".to_owned(), "second".to_owned()])
    );
    // A missing list is simply no expectations.
    anyhow::ensure!(read_test_list(&lists.path().join("nope.txt"))?.is_empty());
    Ok(())
}

#[test]
fn run_directories_preserve_existing_files_and_previous_results() -> Result<()> {
    let suite = suite!();
    let root = suite.seed("results", fixtures!("run-dirs"));
    let first = create_e2e_results_root(root.path())?;
    root.file(
        first.strip_prefix(root.path())?.join("junit/r.xml"),
        fixture!("report/junit/r.xml").bytes(),
    );
    let second = create_e2e_results_root(root.path())?;

    anyhow::ensure!(first != second);
    anyhow::ensure!(root.read("starship/Dockerfile") == "FROM scratch\n");
    anyhow::ensure!(
        read_junit_summary(&first, &BTreeSet::new(), TestSelection::WholeSuite)?.tests == 2
    );
    anyhow::ensure!(fs::read_dir(second)?.next().is_none());
    Ok(())
}

#[test]
fn report_colors_distinguish_clean_expected_and_failed_outcomes() {
    let mut report = AdapterReport {
        app: "example".to_owned(),
        failed: false,
        report_only: false,
        fatal: false,
        error: None,
        elapsed: Duration::from_secs(1),
        summary: Some(JunitSummary::default()),
        results: PathBuf::new(),
        select_args: PYTEST_SELECT_ARGS.to_owned(),
    };
    assert_eq!(
        report.line(Coloring::Plain),
        "        PASS [    1.0s] example   0 tests"
    );
    assert_eq!(
        report.line(Coloring::Ansi),
        "        \x1b[1m\x1b[32mPASS\x1b[0m [    1.0s] example   0 tests"
    );
    // Yellow marks a pass that a listed expectation explains.
    report.summary.as_mut().unwrap().listed_failures = 1;
    assert_eq!(
        report.line(Coloring::Ansi),
        "        \x1b[1m\x1b[33mPASS\x1b[0m [    1.0s] example   0 tests"
    );
    report.failed = true;
    assert_eq!(
        report.line(Coloring::Ansi),
        "        \x1b[1m\x1b[31mFAIL\x1b[0m [    1.0s] example   0 tests"
    );
    assert_eq!(
        report.line(Coloring::Plain),
        "        FAIL [    1.0s] example   0 tests"
    );
}

#[test]
fn formats_durations_for_short_and_long_runs() {
    assert_eq!(format_duration(Duration::from_millis(1200)), "1.2s");
    assert_eq!(format_duration(Duration::from_secs_f64(542.18)), "9m02.2s");
    // Rounding must carry into the minutes rather than printing 60 seconds.
    assert_eq!(format_duration(Duration::from_secs_f64(119.97)), "2m00.0s");
    assert_eq!(format_duration(Duration::from_secs_f64(59.97)), "1m00.0s");
}

/// Cases in a nested `<testsuite>` count like any other; dropping them
/// would hide failures.
#[test]
fn nested_suites_are_counted() -> Result<()> {
    let summary = read_junit_summary(
        fixtures!("nested-suites").path(),
        &BTreeSet::new(),
        TestSelection::WholeSuite,
    )?;
    anyhow::ensure!(summary.tests == 2, "{}", summary.counts());
    anyhow::ensure!(summary.failures == ["nested"]);
    Ok(())
}

/// A test that only skips never runs, so an expectation naming it has gone
/// stale -- otherwise moving a test to `skip-list.txt` would silence
/// its `xfail-list.txt` entry forever.
#[test]
fn an_expectation_for_a_skipped_test_is_stale() -> Result<()> {
    let expected = BTreeSet::from(["not run".to_owned(), "self declared".to_owned()]);

    let summary = read_junit_summary(
        fixtures!("skipped-expectation").path(),
        &expected,
        TestSelection::WholeSuite,
    )?;
    // The runner's own xfail did run, so only the plain skip is stale.
    anyhow::ensure!(
        summary.stale_expectations == ["not run"],
        "{}",
        summary.counts()
    );
    Ok(())
}

/// A runner that declares its own expected failure still exits zero, so
/// such a case cannot explain a non-zero exit the way a listed
/// expectation does.
#[test]
fn a_runner_declared_xfail_does_not_excuse_a_non_zero_exit() -> Result<()> {
    let results = fixtures!("runner-xfail");
    let summary = read_junit_summary(results.path(), &BTreeSet::new(), TestSelection::WholeSuite)?;
    anyhow::ensure!(summary.xfailed == 1 && !summary.has_expectations());
    anyhow::ensure!(
        AdapterReport::new(
            "example".to_owned(),
            results.path().to_path_buf(),
            Duration::ZERO,
            Ok(Some("container exited non-zero".to_owned())),
            Ok(summary),
        )
        .failed
    );
    Ok(())
}

/// A report file with no cases in it means that phase of the suite never
/// ran.
#[test]
fn an_empty_report_file_fails_a_whole_suite_run() -> Result<()> {
    let suite = suite!();
    let root = suite
        .seed("results", fixtures!("report"))
        .overlay(fixtures!("empty-report"));

    anyhow::ensure!(
        read_junit_summary(root.path(), &BTreeSet::new(), TestSelection::WholeSuite).is_err()
    );
    // A subset run may legitimately select nothing for one phase.
    anyhow::ensure!(
        read_junit_summary(root.path(), &BTreeSet::new(), TestSelection::Subset)?.tests == 2
    );
    Ok(())
}

/// Expected failures explain a non-zero exit, but not a failure to run the
/// adapter at all.
#[test]
fn only_a_container_that_ran_has_its_exit_excused() -> Result<()> {
    let results = fixtures!("report");
    let expected = BTreeSet::from(["known gap".to_owned()]);
    let report = |outcome| -> Result<bool> {
        Ok(AdapterReport::new(
            "example".to_owned(),
            results.path().to_path_buf(),
            Duration::ZERO,
            outcome,
            read_junit_summary(results.path(), &expected, TestSelection::WholeSuite),
        )
        .failed)
    };

    anyhow::ensure!(!report(Ok(Some("container exited non-zero".to_owned())))?);
    anyhow::ensure!(report(Err(anyhow::anyhow!("container build failed")))?);
    Ok(())
}
