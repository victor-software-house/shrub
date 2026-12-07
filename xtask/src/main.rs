//! xtask-style command-line tool for building this project.

mod analyze;
mod common;
#[cfg(unix)]
mod e2e;
mod generate;
mod test;

use anyhow::Result;
use clap::Parser;

use crate::common::Verbosity;

/// Global options shared across all commands.
#[derive(Parser, Debug, Clone, Copy)]
pub struct GlobalArgs {
    /// Enable verbose output.
    #[clap(long, short = 'v', global = true)]
    pub verbose: bool,
}

#[derive(Parser)]
#[clap(name = "xtask", about = "Build automation tasks for shrub")]
struct CommandLineArgs {
    #[clap(flatten)]
    global: GlobalArgs,

    #[clap(subcommand)]
    command: Command,
}

#[derive(Parser)]
enum Command {
    /// Run analysis tasks (benchmarks, public API diffing).
    #[clap(subcommand)]
    Analyze(analyze::AnalyzeCommand),
    /// Generate documentation, completions, and schemas.
    #[clap(subcommand)]
    Gen(generate::GenCommand),
    /// Run tests.
    Test(Box<test::TestCommand>),
}

fn main() -> Result<()> {
    let args = CommandLineArgs::parse();
    let verbosity = if args.global.verbose { Verbosity::Verbose } else { Verbosity::Quiet };

    match &args.command {
        Command::Analyze(cmd) => analyze::run(cmd, verbosity),
        Command::Gen(cmd) => generate::run(cmd, verbosity),
        Command::Test(cmd) => test::run(cmd, verbosity),
    }
}
