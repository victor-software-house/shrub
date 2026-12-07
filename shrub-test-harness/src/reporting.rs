//! Reporting utilities for test results.

use std::io;
use std::io::Write;
use std::time::Duration;

use anyhow::Result;
use colored::Colorize;

use self::junit::report_results_junit;
use crate::comparison::TestComparison;
use crate::config::{OutputFormat, TestOptions};

/// Result of running a single test case.
pub(crate) struct TestCaseResult {
    /// Name of the test case.
    pub name: Option<String>,
    /// Whether the test succeeded.
    pub success: bool,
    /// Whether the test was skipped.
    pub skip: bool,
    /// Whether this is a known failure.
    pub known_failure: bool,
    /// The comparison result.
    pub comparison: TestComparison,
}

impl TestCaseResult {
    /// Reports this result in pretty format.
    ///
    /// # Errors
    ///
    /// Returns an error when writing to standard error fails.
    pub(crate) fn report_pretty(&self, options: &TestOptions) -> Result<()> {
        self.write_details(io::stderr(), options)
    }

    /// Writes the details of this result to a writer.
    ///
    /// # Errors
    ///
    /// Returns an error when writing to `writer` fails.
    pub(crate) fn write_details<W: Write>(
        &self,
        mut writer: W,
        options: &TestOptions,
    ) -> Result<()> {
        if self.skip {
            return Ok(());
        }

        if !options.verbose
            && ((!self.comparison.is_failure() && !self.known_failure)
                || (self.comparison.is_failure() && self.known_failure))
        {
            return Ok(());
        }

        write!(
            writer,
            "* {}: [{}]... ",
            "Test case".bright_yellow(),
            self.name
                .as_ref()
                .map_or_else(|| "(unnamed)", |n| n.as_str())
                .italic()
        )?;

        if !self.comparison.is_failure() {
            if self.known_failure {
                writeln!(writer, "{}", "unexpected success.".bright_red())?;
            } else {
                writeln!(writer, "{}", "ok.".bright_green())?;
                return Ok(());
            }
        } else if self.known_failure {
            writeln!(writer, "{}", "known failure.".bright_magenta())?;
            if !options.display_known_failure_details {
                return Ok(());
            }
        }

        writeln!(writer)?;

        // Report oracle comparison if present
        if let Some(oracle) = &self.comparison.oracle {
            Self::write_oracle_details(&mut writer, oracle, options)?;
        }

        // Report expectation comparison
        if self.comparison.expectation.has_any_checks() {
            Self::write_expectation_details(&mut writer, &self.comparison.expectation)?;
        }

        if !self.success {
            writeln!(writer, "    {}", "FAILED.".bright_red())?;
        }

        Ok(())
    }
}

/// Results from running a set of test cases.
pub(crate) struct TestCaseSetResults {
    /// Name of the test case set.
    pub name: Option<String>,
    /// Name of the configuration used.
    pub config_name: String,
    /// Number of successful tests.
    pub success_count: u32,
    /// Number of skipped tests.
    pub skip_count: u32,
    /// Number of known failures.
    pub known_failure_count: u32,
    /// Number of failed tests.
    pub fail_count: u32,
    /// Individual test case results.
    pub test_case_results: Vec<TestCaseResult>,
    /// Total duration comparison for successful tests.
    pub success_duration: Duration,
}

impl TestCaseSetResults {
    /// Reports these results in pretty format.
    ///
    /// # Errors
    ///
    /// Returns an error when writing to standard error fails.
    pub(crate) fn report_pretty(&self, options: &TestOptions) -> Result<()> {
        self.write_details(io::stderr(), options)
    }

    fn write_details<W: Write>(&self, mut writer: W, options: &TestOptions) -> Result<()> {
        if options.verbose {
            writeln!(
                writer,
                "=================== {}: [{}/{}] ===================",
                "Running test case set".blue(),
                self.name
                    .as_ref()
                    .map_or_else(|| "(unnamed)", |n| n.as_str())
                    .italic(),
                self.config_name.magenta(),
            )?;
        }

        for test_case_result in &self.test_case_results {
            test_case_result.report_pretty(options)?;
        }

        if options.verbose {
            writeln!(
                writer,
                "    successful cases ran in {:?}",
                self.success_duration
            )?;
        }

        Ok(())
    }
}

/// Reports test results based on the configured output format.
///
/// # Errors
///
/// Returns an error when writing the report fails, or, for `JUnit` output, when
/// a duration or the captured details cannot be converted.
pub(crate) fn report_results(
    results: Vec<TestCaseSetResults>,
    options: &TestOptions,
) -> Result<()> {
    match options.format {
        OutputFormat::Pretty => report_results_pretty(results, options),
        OutputFormat::Junit => report_results_junit(results, options),
        OutputFormat::Terse => Ok(()),
    }
}

fn report_results_pretty(results: Vec<TestCaseSetResults>, options: &TestOptions) -> Result<()> {
    for result in results {
        result.report_pretty(options)?;
    }
    Ok(())
}

mod details;
mod junit;
