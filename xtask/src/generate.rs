//! Generation commands for documentation, completions, and schemas.
//!
//! This module provides commands for generating various artifacts:
//! - **Documentation**: Man pages and markdown help text from clap definitions
//! - **Completions**: Shell completion scripts for bash, zsh, fish, etc.
//! - **Schemas**: JSON schemas for configuration files
//! - **Distribution archives**: Reproducible documentation bundles with
//!   checksums
//!
//! Everything derived from shrub's command-line interface is produced by the
//! `gen` example in `shrub-shell`, which this module shells out to. That keeps
//! xtask free of any dependency on the shell it's used to build.

use std::ffi::OsStr;
use std::path::PathBuf;
use std::{env, fs};

use anyhow::{Context, Result};
use clap::Parser;
use xshell::{Shell, cmd};

use crate::common::Verbosity;

/// Run the `gen` example in `shrub-shell` with the given arguments.
///
/// The example is built with shrub-shell's default features plus `schema`; the
/// artifacts it generates describe the command-line interface as it appears
/// with that feature set.
fn run_gen_example(sh: &Shell, args: &[&OsStr]) -> Result<()> {
    cmd!(
        sh,
        "cargo run --package shrub-shell --features schema --example gen -- {args...}"
    )
    .run()
    .context("Failed to run the gen example in shrub-shell")?;
    Ok(())
}

/// Generate various artifacts.
#[derive(Parser)]
pub(crate) enum GenCommand {
    /// Generate completion scripts.
    #[clap(subcommand)]
    Completion(CompletionCommand),
    /// Generate documentation.
    #[clap(subcommand)]
    Docs(DocsCommand),
    /// Generate JSON schemas.
    #[clap(subcommand)]
    Schema(SchemaCommand),
}

/// Documentation generation commands.
#[derive(Parser)]
pub(crate) enum DocsCommand {
    /// Generate man content.
    Man(GenerateManArgs),
    /// Generate help content in markdown format.
    Markdown(GenerateMarkdownArgs),
    /// Generate a reproducible documentation distribution archive with
    /// checksums.
    Dist(GenerateDistArgs),
}

/// Completion script generation commands.
#[derive(Parser)]
pub(crate) enum CompletionCommand {
    /// Generate completion script for `bash`.
    Bash,
    /// Generate completion script for `elvish`.
    Elvish,
    /// Generate completion script for `fish`.
    Fish,
    /// Generate completion script for `PowerShell`.
    PowerShell,
    /// Generate completion script for `zsh`.
    Zsh,
}

/// Arguments for man page generation.
#[derive(Parser)]
pub(crate) struct GenerateManArgs {
    /// Output directory.
    #[clap(long = "output-dir", short = 'o')]
    output_dir: PathBuf,
}

/// Arguments for markdown documentation generation.
#[derive(Parser)]
pub(crate) struct GenerateMarkdownArgs {
    /// Output file path.
    #[clap(long = "out", short = 'o')]
    output_path: PathBuf,
}

/// Arguments for documentation distribution generation.
#[derive(Parser)]
pub(crate) struct GenerateDistArgs {
    /// Output file path for the distribution archive (defaults to
    /// shrub-docs.tar.gz).
    #[clap(long = "out", short = 'o', default_value = "shrub-docs.tar.gz")]
    output_path: PathBuf,

    /// Generate SHA-256 checksum file alongside the distribution archive.
    #[clap(long, default_value_t = true)]
    sha256: bool,

    /// Generate SHA-512 checksum file alongside the distribution archive.
    #[clap(long, default_value_t = true)]
    sha512: bool,
}

/// Schema generation commands.
#[derive(Parser)]
pub(crate) enum SchemaCommand {
    /// Generate JSON schema for the configuration file.
    Config(GenerateSchemaArgs),
}

/// Arguments for schema generation.
#[derive(Parser)]
pub(crate) struct GenerateSchemaArgs {
    /// Output file path.
    #[clap(long = "out", short = 'o')]
    output_path: PathBuf,
}

/// Run a generation command.
pub(crate) fn run(cmd: &GenCommand, verbosity: Verbosity) -> Result<()> {
    let sh = Shell::new()?;
    match cmd {
        GenCommand::Docs(docs_cmd) => match docs_cmd {
            DocsCommand::Man(args) => gen_man(&sh, args, verbosity),
            DocsCommand::Markdown(args) => gen_markdown_docs(&sh, args, verbosity),
            DocsCommand::Dist(args) => gen_docs_dist(&sh, args, verbosity),
        },
        GenCommand::Completion(completion_cmd) => {
            // These names are the ones understood by clap_complete's `Shell`.
            let shell = match completion_cmd {
                CompletionCommand::Bash => "bash",
                CompletionCommand::Elvish => "elvish",
                CompletionCommand::Fish => "fish",
                CompletionCommand::PowerShell => "powershell",
                CompletionCommand::Zsh => "zsh",
            };
            gen_completion_script(&sh, shell, verbosity)
        }
        GenCommand::Schema(schema_cmd) => match schema_cmd {
            SchemaCommand::Config(args) => gen_config_schema(&sh, args, verbosity),
        },
    }
}

fn gen_man(sh: &Shell, args: &GenerateManArgs, verbosity: Verbosity) -> Result<()> {
    if verbosity == Verbosity::Verbose {
        eprintln!("Generating man pages to: {}", args.output_dir.display());
    }

    run_gen_example(sh, &[OsStr::new("man"), args.output_dir.as_os_str()])
}

fn gen_markdown_docs(sh: &Shell, args: &GenerateMarkdownArgs, verbosity: Verbosity) -> Result<()> {
    if verbosity == Verbosity::Verbose {
        eprintln!(
            "Generating markdown docs to: {}",
            args.output_path.display()
        );
    }

    run_gen_example(sh, &[OsStr::new("markdown"), args.output_path.as_os_str()])
}

/// Generate a shell completion script to stdout.
///
/// The completion script is written directly to stdout so it can be piped
/// to a file or sourced directly by the shell.
fn gen_completion_script(sh: &Shell, shell: &str, verbosity: Verbosity) -> Result<()> {
    if verbosity == Verbosity::Verbose {
        eprintln!("Generating {shell} completion script...");
    }
    run_gen_example(sh, &[OsStr::new("completion"), OsStr::new(shell)])
}

fn gen_config_schema(sh: &Shell, args: &GenerateSchemaArgs, verbosity: Verbosity) -> Result<()> {
    if verbosity == Verbosity::Verbose {
        eprintln!(
            "Generating config schema to: {}",
            args.output_path.display()
        );
    }

    run_gen_example(sh, &[OsStr::new("schema"), args.output_path.as_os_str()])
}

fn gen_docs_dist(sh: &Shell, args: &GenerateDistArgs, verbosity: Verbosity) -> Result<()> {
    // Create a temporary directory for staging the documentation
    let temp_dir = tempfile::tempdir().context("Failed to create temporary directory")?;
    let staging_dir = temp_dir.path();
    let md_dir = staging_dir.join("md");
    let man_dir = staging_dir.join("man");

    fs::create_dir_all(&md_dir)?;
    fs::create_dir_all(&man_dir)?;

    if verbosity == Verbosity::Verbose {
        eprintln!("Staging documentation in: {}", staging_dir.display());
    }

    // Generate markdown documentation
    let md_args = GenerateMarkdownArgs {
        output_path: md_dir.join("shrub.md"),
    };
    gen_markdown_docs(sh, &md_args, verbosity)?;

    // Generate man pages
    let man_args = GenerateManArgs {
        output_dir: man_dir,
    };
    gen_man(sh, &man_args, verbosity)?;

    // Get absolute path for output
    let output_path = if args.output_path.is_absolute() {
        args.output_path.clone()
    } else {
        env::current_dir()?.join(&args.output_path)
    };

    if verbosity == Verbosity::Verbose {
        eprintln!(
            "Creating reproducible distribution archive: {}",
            output_path.display()
        );
    }

    // Create reproducible distribution archive using tar with options for
    // reproducibility:
    // - --sort=name: Sort files by name for consistent ordering
    // - --mtime: Set modification time to epoch for reproducibility
    // - --owner=0 --group=0: Remove user/group ownership info
    // - --numeric-owner: Use numeric IDs
    // - --pax-option: Remove atime/ctime from PAX headers
    let output_path_str = output_path.display().to_string();

    // Change to staging directory and create archive
    let dir_guard = sh.push_dir(staging_dir);

    cmd!(
        sh,
        "tar --sort=name --mtime=1970-01-01T00:00:00Z --owner=0 --group=0 --numeric-owner --pax-option=exthdr.name=%d/PaxHeaders/%f,delete=atime,delete=ctime -czf {output_path_str} ."
    )
    .run()
    .context("Failed to create distribution archive")?;

    eprintln!("Created: {}", output_path.display());

    // Generate checksums
    drop(dir_guard);

    if args.sha256 {
        let checksum_path = format!("{}.sha256", output_path.display());
        let checksum = cmd!(sh, "sha256sum {output_path_str}")
            .read()
            .context("Failed to generate SHA-256 checksum")?;
        fs::write(&checksum_path, format!("{checksum}\n"))?;
        if verbosity == Verbosity::Verbose {
            eprintln!("Created: {checksum_path}");
        }
    }

    if args.sha512 {
        let checksum_path = format!("{}.sha512", output_path.display());
        let checksum = cmd!(sh, "sha512sum {output_path_str}")
            .read()
            .context("Failed to generate SHA-512 checksum")?;
        fs::write(&checksum_path, format!("{checksum}\n"))?;
        if verbosity == Verbosity::Verbose {
            eprintln!("Created: {checksum_path}");
        }
    }

    Ok(())
}
