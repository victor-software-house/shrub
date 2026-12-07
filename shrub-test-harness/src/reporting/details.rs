//! The details of a test case's oracle and expectation comparisons, as text.

use std::io::Write;

use anyhow::Result;
use colored::Colorize;

use super::TestCaseResult;
use crate::comparison::{
    DirComparison, DirComparisonEntry, ExitStatusComparison, ExpectationComparison,
    OracleComparison, SingleExpectationComparison, SnapshotResult, StringComparison,
};
use crate::config::TestOptions;
use crate::execution::make_expectrl_output_readable;

impl TestCaseResult {
    #[expect(
        clippy::too_many_lines,
        reason = "one section per part of the oracle comparison"
    )]
    pub(super) fn write_oracle_details<W: Write>(
        writer: &mut W,
        oracle: &OracleComparison,
        options: &TestOptions,
    ) -> Result<()> {
        writeln!(writer, "    {} comparison:", "Oracle".cyan())?;

        match oracle.exit_status {
            ExitStatusComparison::Ignored => writeln!(writer, "      status {}", "ignored".cyan())?,
            ExitStatusComparison::Same(status) => {
                writeln!(
                    writer,
                    "      status matches ({}) {}",
                    format!("{status}").green(),
                    "✔️".green()
                )?;
            }
            ExitStatusComparison::TestDiffers {
                test_exit_status,
                oracle_exit_status,
            } => {
                writeln!(
                    writer,
                    "      status mismatch: {} from oracle vs. {} from test",
                    format!("{oracle_exit_status}").cyan(),
                    format!("{test_exit_status}").bright_red()
                )?;
            }
        }

        match &oracle.stdout {
            StringComparison::Ignored {
                test_string,
                oracle_string,
            } => {
                writeln!(writer, "      stdout {}", "ignored".cyan())?;

                writeln!(
                    writer,
                    "          {}",
                    "------ Oracle: stdout ---------------------------------".cyan()
                )?;
                writeln!(writer, "{}", indent::indent_all_by(10, oracle_string))?;

                writeln!(
                    writer,
                    "          {}",
                    "------ Oracle: stdout [cleaned]------------------------".cyan()
                )?;
                writeln!(
                    writer,
                    "{}",
                    indent::indent_all_by(10, make_expectrl_output_readable(oracle_string))
                )?;

                writeln!(
                    writer,
                    "          {}",
                    "------ Test: stdout ---------------------------------".cyan()
                )?;
                writeln!(writer, "{}", indent::indent_all_by(10, test_string))?;

                writeln!(
                    writer,
                    "          {}",
                    "------ Test: stdout [cleaned]------------------------".cyan()
                )?;

                writeln!(
                    writer,
                    "{}",
                    indent::indent_all_by(10, make_expectrl_output_readable(test_string))
                )?;
            }
            StringComparison::Same(s) => {
                writeln!(writer, "      stdout matches {}", "✔️".green())?;

                if options.verbose {
                    writeln!(
                        writer,
                        "          {}",
                        "------ Oracle <> Test: stdout ---------------------------------".cyan()
                    )?;

                    writeln!(writer, "{}", indent::indent_all_by(10, s))?;
                }
            }
            StringComparison::TestDiffers {
                test_string: t,
                oracle_string: o,
            } => {
                writeln!(writer, "      stdout {}", "DIFFERS:".bright_red())?;

                writeln!(
                    writer,
                    "          {}",
                    "------ Oracle <> Test: stdout ---------------------------------".cyan()
                )?;

                write_diff(writer, 10, o.as_str(), t.as_str())?;

                writeln!(
                    writer,
                    "          {}",
                    "---------------------------------------------------------------".cyan()
                )?;
            }
        }

        match &oracle.stderr {
            StringComparison::Ignored {
                test_string: _,
                oracle_string: _,
            } => {
                writeln!(writer, "      stderr {}", "ignored".cyan())?;
            }
            StringComparison::Same(s) => {
                writeln!(writer, "      stderr matches {}", "✔️".green())?;

                if options.verbose {
                    writeln!(
                        writer,
                        "          {}",
                        "------ Oracle <> Test: stderr ---------------------------------".cyan()
                    )?;

                    writeln!(writer, "{}", indent::indent_all_by(10, s))?;
                }
            }
            StringComparison::TestDiffers {
                test_string: t,
                oracle_string: o,
            } => {
                writeln!(writer, "      stderr {}", "DIFFERS:".bright_red())?;

                writeln!(
                    writer,
                    "          {}",
                    "------ Oracle <> Test: stderr ---------------------------------".cyan()
                )?;

                write_diff(writer, 10, o.as_str(), t.as_str())?;

                writeln!(
                    writer,
                    "          {}",
                    "---------------------------------------------------------------".cyan()
                )?;
            }
        }

        match &oracle.temp_dir {
            DirComparison::Ignored => writeln!(writer, "      temp dir {}", "ignored".cyan())?,
            DirComparison::Same => writeln!(writer, "      temp dir matches {}", "✔️".green())?,
            DirComparison::TestDiffers(entries) => {
                writeln!(writer, "      temp dir {}", "DIFFERS".bright_red())?;

                for entry in entries {
                    const INDENT: &str = "          ";
                    match entry {
                        DirComparisonEntry::Different(
                            left_path,
                            left_contents,
                            right_path,
                            right_contents,
                        ) => {
                            writeln!(
                                writer,
                                "{INDENT}oracle file {} differs from test file {}",
                                left_path.to_string_lossy(),
                                right_path.to_string_lossy()
                            )?;

                            writeln!(
                                writer,
                                "{INDENT}{}",
                                "------ Oracle <> Test: file ---------------------------------"
                                    .cyan()
                            )?;

                            write_diff(
                                writer,
                                10,
                                left_contents.as_str(),
                                right_contents.as_str(),
                            )?;

                            writeln!(
                                writer,
                                "          {}",
                                "---------------------------------------------------------------"
                                    .cyan()
                            )?;
                        }
                        DirComparisonEntry::LeftOnly(p) => {
                            writeln!(
                                writer,
                                "{INDENT}file missing from test dir: {}",
                                p.to_string_lossy()
                            )?;
                        }
                        DirComparisonEntry::RightOnly(p) => {
                            writeln!(
                                writer,
                                "{INDENT}unexpected file in test dir: {}",
                                p.to_string_lossy()
                            )?;
                        }
                    }
                }
            }
        }

        Ok(())
    }

    pub(super) fn write_expectation_details<W: Write>(
        writer: &mut W,
        expectation: &ExpectationComparison,
    ) -> Result<()> {
        writeln!(writer, "    {} check:", "Expectation".cyan())?;

        // Exit code
        match &expectation.exit_code {
            SingleExpectationComparison::NotSpecified => {}
            SingleExpectationComparison::Matches => {
                writeln!(writer, "      exit code matches {}", "✔️".green())?;
            }
            SingleExpectationComparison::Differs { expected, actual } => {
                writeln!(
                    writer,
                    "      exit code {}: expected {}, got {}",
                    "DIFFERS".bright_red(),
                    expected.cyan(),
                    actual.bright_red()
                )?;
            }
        }

        // Stdout
        match &expectation.stdout {
            SingleExpectationComparison::NotSpecified => {}
            SingleExpectationComparison::Matches => {
                writeln!(writer, "      stdout matches {}", "✔️".green())?;
            }
            SingleExpectationComparison::Differs { expected, actual } => {
                writeln!(writer, "      stdout {}", "DIFFERS:".bright_red())?;
                write_diff(writer, 8, expected.as_str(), actual.as_str())?;
            }
        }

        // Stderr
        match &expectation.stderr {
            SingleExpectationComparison::NotSpecified => {}
            SingleExpectationComparison::Matches => {
                writeln!(writer, "      stderr matches {}", "✔️".green())?;
            }
            SingleExpectationComparison::Differs { expected, actual } => {
                writeln!(writer, "      stderr {}", "DIFFERS:".bright_red())?;
                write_diff(writer, 8, expected.as_str(), actual.as_str())?;
            }
        }

        // Snapshot
        if expectation.snapshot_used
            && let Some(result) = &expectation.snapshot_result
        {
            match result {
                SnapshotResult::Matches => {
                    writeln!(writer, "      snapshot matches {}", "✔️".green())?;
                }
                SnapshotResult::Differs { message } => {
                    writeln!(
                        writer,
                        "      snapshot {}: {}",
                        "DIFFERS".bright_red(),
                        message
                    )?;
                }
            }
        }

        Ok(())
    }
}

/// Writes a diff between two strings to a writer.
///
/// # Errors
///
/// Returns an error when writing to `writer` fails.
fn write_diff(writer: &mut impl Write, indent: usize, left: &str, right: &str) -> Result<()> {
    let indent_str = " ".repeat(indent);

    let diff = diff::lines(left, right);
    for d in diff {
        let formatted = match d {
            diff::Result::Left(l) => std::format!("{indent_str}- {l}").red(),
            diff::Result::Both(l, _) => std::format!("{indent_str}  {l}").bright_black(),
            diff::Result::Right(r) => std::format!("{indent_str}+ {r}").green(),
        };

        writeln!(writer, "{formatted}")?;
    }

    Ok(())
}
