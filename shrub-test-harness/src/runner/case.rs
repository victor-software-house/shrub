//! Running one test case against the oracle, its expectations, or both.

use std::time::Instant;

use anyhow::Result;

use super::check_snapshot;
use crate::comparison::{
    DirComparison, DurationComparison, ExitStatusComparison, ExpectationComparison,
    OracleComparison, SingleExpectationComparison, StringComparison, TestComparison, diff_dirs,
    output_matches,
};
use crate::config::{OracleConfig, RunnerConfig, TestMode};
use crate::execution::RunResult;
use crate::reporting::TestCaseResult;
use crate::testcase::{TestCase, TestCaseSet};

pub(super) fn run_single_test(
    test_case_set: &TestCaseSet,
    test_case: &TestCase,
    config: &RunnerConfig,
) -> Result<TestCaseResult> {
    let start_time = Instant::now();

    // Determine what comparisons to perform
    let should_run_oracle = config.oracle.is_some()
        && !test_case.skip_oracle
        && matches!(config.mode, TestMode::Oracle | TestMode::Hybrid);

    let should_check_expectations = test_case.has_expectations()
        || matches!(config.mode, TestMode::Expectation | TestMode::Hybrid);

    // Run oracle comparison if needed
    let (oracle_comparison, test_result, test_temp_dir) = if should_run_oracle {
        #[expect(
            clippy::unwrap_used,
            reason = "`should_run_oracle` holds only when an oracle is configured"
        )]
        let oracle_config = config.oracle.as_ref().unwrap();
        let (oracle_comp, test_res) =
            run_oracle_comparison(test_case_set, test_case, config, oracle_config)?;
        (Some(oracle_comp), Some(test_res), None)
    } else {
        // Run test shell only
        let test_temp_dir = assert_fs::TempDir::new()?;
        test_case.create_test_files_in(&test_temp_dir, test_case_set)?;
        let test_res = test_case.run_shell(&config.test_shell, &test_temp_dir)?;
        (None, Some(test_res), Some(test_temp_dir))
    };

    // Check expectations
    let expectation_comparison = if should_check_expectations {
        test_result
            .as_ref()
            .map_or_else(ExpectationComparison::not_specified, |test_res| {
                check_expectations(
                    test_case_set,
                    test_case,
                    test_res,
                    test_temp_dir.as_ref(),
                    config,
                )
            })
    } else {
        ExpectationComparison::not_specified()
    };

    let duration = start_time.elapsed();

    let comparison = TestComparison {
        oracle: oracle_comparison,
        expectation: expectation_comparison,
        duration,
    };

    let success = !comparison.is_failure();

    Ok(TestCaseResult {
        success,
        comparison,
        name: test_case.name.clone(),
        skip: false,
        known_failure: test_case.is_known_failure(&config.platform_tags),
    })
}

fn run_oracle_comparison(
    test_case_set: &TestCaseSet,
    test_case: &TestCase,
    config: &RunnerConfig,
    oracle_config: &OracleConfig,
) -> Result<(OracleComparison, RunResult)> {
    // Run oracle
    let oracle_temp_dir = assert_fs::TempDir::new()?;
    test_case.create_test_files_in(&oracle_temp_dir, test_case_set)?;
    let oracle_result = test_case.run_shell(&oracle_config.shell, &oracle_temp_dir)?;

    // Run test shell
    let test_temp_dir = assert_fs::TempDir::new()?;
    test_case.create_test_files_in(&test_temp_dir, test_case_set)?;
    let test_result = test_case.run_shell(&config.test_shell, &test_temp_dir)?;

    // Build comparison
    let mut comparison = OracleComparison {
        exit_status: ExitStatusComparison::Ignored,
        stdout: StringComparison::Ignored {
            test_string: String::new(),
            oracle_string: String::new(),
        },
        stderr: StringComparison::Ignored {
            test_string: String::new(),
            oracle_string: String::new(),
        },
        temp_dir: DirComparison::Ignored,
        duration: DurationComparison {
            oracle: oracle_result.duration,
            test: test_result.duration,
        },
    };

    // Compare exit status
    if test_case.ignore_exit_status {
        comparison.exit_status = ExitStatusComparison::Ignored;
    } else if oracle_result.exit_status == test_result.exit_status {
        comparison.exit_status = ExitStatusComparison::Same(oracle_result.exit_status);
    } else {
        comparison.exit_status = ExitStatusComparison::TestDiffers {
            test_exit_status: test_result.exit_status,
            oracle_exit_status: oracle_result.exit_status,
        };
    }

    // Compare stdout
    if test_case.ignore_stdout {
        comparison.stdout = StringComparison::Ignored {
            test_string: test_result.stdout.clone(),
            oracle_string: oracle_result.stdout,
        };
    } else if output_matches(
        &oracle_result.stdout,
        &test_result.stdout,
        test_case.whitespace_comparison(),
    ) {
        comparison.stdout = StringComparison::Same(oracle_result.stdout);
    } else {
        comparison.stdout = StringComparison::TestDiffers {
            test_string: test_result.stdout.clone(),
            oracle_string: oracle_result.stdout,
        };
    }

    // Compare stderr
    if test_case.ignore_stderr {
        comparison.stderr = StringComparison::Ignored {
            test_string: test_result.stderr.clone(),
            oracle_string: oracle_result.stderr,
        };
    } else if output_matches(
        &oracle_result.stderr,
        &test_result.stderr,
        test_case.whitespace_comparison(),
    ) {
        comparison.stderr = StringComparison::Same(oracle_result.stderr);
    } else {
        comparison.stderr = StringComparison::TestDiffers {
            test_string: test_result.stderr.clone(),
            oracle_string: oracle_result.stderr,
        };
    }

    // Compare temporary directory contents
    comparison.temp_dir = diff_dirs(oracle_temp_dir.path(), test_temp_dir.path())?;

    Ok((comparison, test_result))
}

fn check_expectations(
    test_case_set: &TestCaseSet,
    test_case: &TestCase,
    test_result: &RunResult,
    test_temp_dir: Option<&assert_fs::TempDir>,
    config: &RunnerConfig,
) -> ExpectationComparison {
    let mut comparison = ExpectationComparison::not_specified();

    // Check inline expectations
    if let Some(expected_exit_code) = test_case.expected_exit_code {
        let actual_code = test_result.exit_status.code().unwrap_or(-1);
        if actual_code == expected_exit_code {
            comparison.exit_code = SingleExpectationComparison::Matches;
        } else {
            comparison.exit_code = SingleExpectationComparison::Differs {
                expected: expected_exit_code.to_string(),
                actual: actual_code.to_string(),
            };
        }
    }

    if let Some(expected_stdout) = &test_case.expected_stdout {
        if output_matches(
            expected_stdout,
            &test_result.stdout,
            test_case.whitespace_comparison(),
        ) {
            comparison.stdout = SingleExpectationComparison::Matches;
        } else {
            comparison.stdout = SingleExpectationComparison::Differs {
                expected: expected_stdout.clone(),
                actual: test_result.stdout.clone(),
            };
        }
    }

    if let Some(expected_stderr) = &test_case.expected_stderr {
        if output_matches(
            expected_stderr,
            &test_result.stderr,
            test_case.whitespace_comparison(),
        ) {
            comparison.stderr = SingleExpectationComparison::Matches;
        } else {
            comparison.stderr = SingleExpectationComparison::Differs {
                expected: expected_stderr.clone(),
                actual: test_result.stderr.clone(),
            };
        }
    }

    // Check snapshot if enabled
    if test_case.snapshot {
        comparison.snapshot_used = true;
        comparison.snapshot_result = Some(check_snapshot(
            test_case_set,
            test_case,
            test_result,
            test_temp_dir,
            config,
        ));
    }

    comparison
}
