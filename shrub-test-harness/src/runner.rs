//! Test runner implementation.

use std::fs::File;
#[cfg(feature = "insta")]
use std::panic;
use std::time::Duration;

use anyhow::{Context, Result};
use colored::Colorize;

use self::case::run_single_test;
#[cfg(feature = "insta")]
use self::snapshot::{collect_temp_dir_files, format_snapshot_yaml};
use crate::comparison::{SnapshotResult, TestComparison};
use crate::config::{OutputFormat, RunnerConfig, TestOptions};
use crate::execution::RunResult;
use crate::reporting;
use crate::reporting::{TestCaseResult, TestCaseSetResults};
use crate::testcase::{TestCase, TestCaseSet};

/// The main test runner.
#[derive(Debug)]
pub struct TestRunner {
    config: RunnerConfig,
    options: TestOptions,
}

impl TestRunner {
    /// Creates a new test runner with the given configuration and options.
    #[must_use]
    pub const fn new(config: RunnerConfig, options: TestOptions) -> Self {
        Self { config, options }
    }

    /// Runs all tests and returns success/failure.
    ///
    /// Returns `Ok(true)` when no test case failed.
    ///
    /// # Errors
    ///
    /// Returns an error when a test case file cannot be opened or parsed as
    /// YAML, when a version constraint cannot be parsed, when a test case set
    /// fails to run or its task fails to join, or when reporting results fails.
    ///
    /// # Panics
    ///
    /// Panics when the test case directory forms an invalid glob pattern, when
    /// a matched path cannot be read, or when called outside a Tokio runtime.
    #[expect(
        clippy::unwrap_used,
        reason = "an unreadable test case directory leaves nothing to run, as documented under Panics"
    )]
    pub async fn run(&self) -> Result<bool> {
        let mut success_count = 0;
        let mut skip_count = 0;
        let mut known_failure_count = 0;
        let mut fail_count = 0;
        let mut join_handles = vec![];
        let mut success_duration = Duration::default();

        // Generate a glob pattern to find all the YAML test case files.
        let glob_pattern = self
            .config
            .test_cases_dir
            .join("**/*.yaml")
            .to_string_lossy()
            .to_string();

        if self.options.verbose {
            eprintln!("Running test cases: {glob_pattern}");
        }

        // Spawn each test case set separately.
        for entry in glob::glob(glob_pattern.as_ref()).unwrap() {
            let entry = entry.unwrap();

            let yaml_file = File::open(entry.as_path())?;
            let mut test_case_set: TestCaseSet = yaml_serde::from_reader(yaml_file)
                .context(format!("parsing {}", entry.to_string_lossy()))?;

            test_case_set.source_dir = entry.parent().unwrap().to_path_buf();
            test_case_set.source_file.clone_from(&entry);

            if self.options.list_tests_only {
                for test_case in &test_case_set.cases {
                    let case_is_skipped = self.should_skip_test(&test_case_set, test_case)?;
                    if case_is_skipped == self.options.skipped_tests_only {
                        println!(
                            "{}::{}: test",
                            test_case_set.name.as_deref().unwrap_or("unnamed"),
                            test_case.name.as_deref().unwrap_or("unnamed"),
                        );
                    }
                }
            } else {
                let config = self.config.clone();
                let options = self.options.clone();

                join_handles.push(tokio::spawn(async move {
                    run_test_case_set(&test_case_set, config, &options)
                }));
            }
        }

        if self.options.list_tests_only {
            return Ok(true);
        }

        // Await all results.
        let mut all_results = vec![];
        for join_handle in join_handles {
            let results = join_handle.await??;

            success_count += results.success_count;
            skip_count += results.skip_count;
            known_failure_count += results.known_failure_count;
            fail_count += results.fail_count;
            success_duration += results.success_duration;

            all_results.push(results);
        }

        reporting::report_results(all_results, &self.options)?;

        if matches!(self.options.format, OutputFormat::Pretty) {
            let formatted_fail_count = if fail_count > 0 {
                fail_count.to_string().red()
            } else {
                fail_count.to_string().green()
            };

            let formatted_known_failure_count = if known_failure_count > 0 {
                known_failure_count.to_string().magenta()
            } else {
                known_failure_count.to_string().green()
            };

            let formatted_skip_count = if skip_count > 0 {
                skip_count.to_string().cyan()
            } else {
                skip_count.to_string().green()
            };

            eprintln!(
                "================================================================================"
            );
            eprintln!(
                "{} test case(s) ran: {} succeeded, {} failed, {} known to fail, {} skipped.",
                success_count + fail_count + known_failure_count,
                success_count.to_string().green(),
                formatted_fail_count,
                formatted_known_failure_count,
                formatted_skip_count,
            );
            eprintln!("duration of successful tests: {success_duration:?}");
            eprintln!(
                "================================================================================"
            );
        }

        Ok(fail_count == 0)
    }

    fn should_skip_test(&self, test_case_set: &TestCaseSet, test_case: &TestCase) -> Result<bool> {
        // Check incompatible configs (set-level and per-case).
        if let Some(oracle) = &self.config.oracle
            && (test_case_set.incompatible_configs.contains(&oracle.name)
                || test_case.incompatible_configs.contains(&oracle.name))
        {
            return Ok(true);
        }

        // Check incompatible OS
        if let Some(host_os_id) = &self.config.host_os_id
            && test_case.incompatible_os.contains(host_os_id)
        {
            return Ok(true);
        }

        // Check incompatible runtime platforms (set-level and per-case).
        if test_case_set
            .incompatible_platforms
            .iter()
            .chain(test_case.incompatible_platforms.iter())
            .any(|p| self.config.platform_tags.contains(p))
        {
            return Ok(true);
        }

        // Check oracle version constraints
        if let Some(oracle) = &self.config.oracle
            && (test_case.min_oracle_version.is_some() || test_case.max_oracle_version.is_some())
            && let Some(actual_oracle_version_str) = &oracle.version_str
        {
            let actual_oracle_version =
                version_compare::Version::from(actual_oracle_version_str.as_str())
                    .ok_or_else(|| anyhow::anyhow!("failed to parse oracle version"))?;

            if let Some(min_oracle_version_str) = &test_case.min_oracle_version {
                let min_oracle_version = version_compare::Version::from(min_oracle_version_str)
                    .ok_or_else(|| anyhow::anyhow!("failed to parse min oracle version"))?;

                if matches!(
                    actual_oracle_version.compare(min_oracle_version),
                    version_compare::Cmp::Lt
                ) {
                    return Ok(true);
                }
            }

            if let Some(max_oracle_version_str) = &test_case.max_oracle_version {
                let max_oracle_version = version_compare::Version::from(max_oracle_version_str)
                    .ok_or_else(|| anyhow::anyhow!("failed to parse max oracle version"))?;

                if matches!(
                    actual_oracle_version.compare(max_oracle_version),
                    version_compare::Cmp::Gt
                ) {
                    return Ok(true);
                }
            }
        }

        // Check filters
        let test_case_set_name = test_case_set.name.as_deref().unwrap_or("");
        let test_case_name = test_case.name.as_deref().unwrap_or("");

        if test_case_set_name.is_empty() || test_case_name.is_empty() {
            return Ok(false);
        }

        let qualified_name = format!("{test_case_set_name}::{test_case_name}");
        if !self.options.should_run_test(&qualified_name) {
            return Ok(true);
        }

        Ok(test_case.skip)
    }
}

fn run_test_case_set(
    test_case_set: &TestCaseSet,
    config: RunnerConfig,
    options: &TestOptions,
) -> Result<TestCaseSetResults> {
    let mut success_count = 0;
    let mut skip_count = 0;
    let mut known_failure_count = 0;
    let mut fail_count = 0;
    let mut success_duration = Duration::default();
    let mut test_case_results = vec![];

    for test_case in &test_case_set.cases {
        let runner = TestRunner::new(config.clone(), options.clone());
        let case_is_skipped = runner.should_skip_test(test_case_set, test_case)?;
        let known_failure = test_case.is_known_failure(&config.platform_tags);

        let test_case_result = if case_is_skipped == options.skipped_tests_only {
            run_single_test(test_case_set, test_case, &config)?
        } else {
            TestCaseResult {
                success: true,
                comparison: TestComparison::skipped(),
                name: test_case.name.clone(),
                skip: true,
                known_failure,
            }
        };

        if test_case_result.skip {
            skip_count += 1;
        } else if test_case_result.success {
            if known_failure {
                fail_count += 1;
            } else {
                success_count += 1;
                success_duration += test_case_result.comparison.duration;
            }
        } else if known_failure {
            known_failure_count += 1;
        } else {
            fail_count += 1;
        }

        test_case_results.push(test_case_result);
    }

    let config_name = config
        .oracle
        .map_or_else(|| String::from("shrub"), |o| o.name);

    Ok(TestCaseSetResults {
        name: test_case_set.name.clone(),
        config_name,
        test_case_results,
        success_count,
        skip_count,
        known_failure_count,
        fail_count,
        success_duration,
    })
}

#[cfg(feature = "insta")]
fn check_snapshot(
    test_case_set: &TestCaseSet,
    test_case: &TestCase,
    test_result: &RunResult,
    test_temp_dir: Option<&assert_fs::TempDir>,
    config: &RunnerConfig,
) -> SnapshotResult {
    // Collect files from the temp directory
    let files = collect_temp_dir_files(test_temp_dir, test_case);

    // Build snapshot content manually with literal block style for better
    // readability
    let snapshot_content = format_snapshot_yaml(
        test_result.exit_status.code().unwrap_or(-1),
        &test_result.stdout,
        &test_result.stderr,
        &files,
    );

    // Compute snapshot path
    let snapshot_dir = test_case_set.source_dir.join(&config.snapshot_dir_name);
    let yaml_stem = test_case_set
        .source_file
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown");
    let test_name = test_case.name.as_deref().unwrap_or("unnamed");

    // Convert spaces to underscores in snapshot name for filesystem
    // compatibility
    let snapshot_name = format!("{}_{}", yaml_stem, test_name.replace(' ', "_"));

    // Use insta's settings to configure snapshot location
    let mut settings = insta::Settings::clone_current();
    settings.set_snapshot_path(&snapshot_dir);
    settings.set_prepend_module_to_snapshot(false);

    settings.bind(|| {
        // Use assert_snapshot with raw string for block-style YAML
        let result = panic::catch_unwind(|| {
            insta::assert_snapshot!(snapshot_name.clone(), snapshot_content);
        });

        match result {
            Ok(()) => SnapshotResult::Matches,
            Err(_) => SnapshotResult::Differs {
                message: format!(
                    "Snapshot '{snapshot_name}' differs or is new. Run `cargo insta review` to update."
                ),
            },
        }
    })
}

#[cfg(not(feature = "insta"))]
fn check_snapshot(
    _test_case_set: &TestCaseSet,
    _test_case: &TestCase,
    _test_result: &RunResult,
    _test_temp_dir: Option<&assert_fs::TempDir>,
    _config: &RunnerConfig,
) -> SnapshotResult {
    SnapshotResult::Differs {
        message: String::from("Snapshot testing requires the 'insta' feature to be enabled"),
    }
}

mod case;
#[cfg(feature = "insta")]
mod snapshot;
