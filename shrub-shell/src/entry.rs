//! Implements the command-line interface for the `shrub` shell.

#[cfg(feature = "experimental-load")]
use std::fs::File;
use std::fs::OpenOptions;
use std::io::IsTerminal;
use std::path::Path;
use std::sync::{Arc, LazyLock};
use std::{env, io, panic, process};

use clap::CommandFactory;
use clap::error::ErrorKind;
#[cfg(any(unix, windows))]
use crossterm::cursor::{MoveToNextLine, Show};
#[cfg(any(unix, windows))]
use crossterm::event::{DisableBracketedPaste, DisableMouseCapture};
#[cfg(any(unix, windows))]
use crossterm::style::ResetColor;
#[cfg(any(unix, windows))]
use crossterm::terminal;
#[cfg(any(unix, windows))]
use crossterm::terminal::{EnableLineWrap, LeaveAlternateScreen};
use shrub_builtins::ShellBuilderExt as _;
use shrub_core::builtins::try_parse_known;
use shrub_core::extensions::ShellExtensionsImpl;
use shrub_core::openfiles::OpenFile;
use shrub_core::parser::ParserImpl;
use shrub_core::sys::fd;
#[cfg(feature = "experimental-builtins")]
use shrub_experimental_builtins::ShellBuilderExt as _;
use tokio::runtime::Builder;
use tokio::sync::Mutex;

use crate::args::{CommandLineArgs, InputBackendName};
use crate::shrubctl::ShellBuilderShrubBuiltinExt as _;
use crate::{bundled, config, error_formatter, events, productinfo};

static TRACE_EVENT_CONFIG: LazyLock<Arc<Mutex<Option<events::TraceEventConfig>>>> =
    LazyLock::new(|| Arc::new(Mutex::new(None)));

type ShrubShellExtensions = ShellExtensionsImpl<error_formatter::Formatter>;
type ShrubShell = shrub_core::Shell<ShrubShellExtensions>;

// WARN: this implementation shadows `clap::Parser::parse_from` one so it must
// be defined after the `use clap::Parser`
impl CommandLineArgs {
    // This function takes precedence over [`clap::Parser::parse_from`]
    pub(crate) fn try_parse_from(
        itr: impl IntoIterator<Item = String>,
    ) -> Result<Self, clap::Error> {
        let (mut this, script_args) = try_parse_known::<Self>(itr)?;

        // Collect any args from after `--` (handled by try_parse_known) into
        // script_args, which become positional parameters ($0, $1, ...).
        if let Some(args) = script_args {
            let mut args = args.peekable();

            // Bash stops option parsing at the first non-option word: a script
            // path or the `-c` command string. A `--` seen before
            // either is the option terminator and is dropped (`bash
            // -s -- a`, `bash -- script.sh`); one seen after is an
            // ordinary positional (`bash script.sh -- a`).
            if this.script_args.is_empty() {
                args.next_if(|a| a == "--");
            }
            this.script_args.extend(args);
        }

        // With `-c`, bash takes the command string from the first operand; the
        // operands after it keep their usual meaning, so the next one sets `$0`
        // and the rest become positional parameters.
        if this.command_string_mode {
            if this.script_args.is_empty() {
                return Err(Self::command().error(
                    ErrorKind::MissingRequiredArgument,
                    "-c: option requires an argument",
                ));
            }
            this.command = Some(this.script_args.remove(0));
        }

        Ok(this)
    }
}

/// Main entry point for the `shrub` shell.
pub fn run() {
    //
    // Install the bundled-command registry so it's available both for
    // bundled dispatch (handled next) and for builtin shim registration
    // during shell construction. With no bundled-providing features enabled
    // the registry is empty and both code paths become no-ops.
    //
    bundled::install_default_providers();

    //
    // If we were invoked as `shrub <DISPATCH_FLAG> <name> [args...]`, run the
    // bundled command and exit before doing any shell setup. This is the
    // hot path for in-binary coreutils invocations.
    //
    if let Some(code) = bundled::maybe_dispatch() {
        process::exit(code);
    }

    //
    // Install panic handlers to clean up on panic.
    //
    install_panic_handlers();

    //
    // Parse args.
    //
    let mut args: Vec<_> = env::args().collect();

    // Work around clap's limitations handling +O options.
    for arg in &mut args {
        if arg.starts_with("+O") {
            arg.insert_str(0, "--");
        }
    }

    let parsed_args = match CommandLineArgs::try_parse_from(args.iter().cloned()) {
        Ok(parsed_args) => parsed_args,
        Err(e) => {
            let _ = e.print();

            // Check for whether this is something we'd truly consider fatal.
            // clap returns errors for `--help`, `--version`, etc.
            let exit_code =
                if matches!(e.kind(), ErrorKind::DisplayVersion | ErrorKind::DisplayHelp) {
                    0
                } else {
                    2
                };

            process::exit(exit_code);
        }
    };

    //
    // Run.
    //
    #[cfg(any(unix, windows))]
    let mut builder = Builder::new_multi_thread();
    #[cfg(not(any(unix, windows)))]
    let mut builder = Builder::new_current_thread();

    let Ok(runtime) = builder.enable_all().build() else {
        tracing::error!("error: failed to create Tokio runtime");
        process::exit(1);
    };

    let result = runtime.block_on(run_async(&args, parsed_args));

    let exit_code = match result {
        Ok(code) => code,
        Err(err) => {
            tracing::error!("error: {err:#}");
            1
        }
    };

    process::exit(i32::from(exit_code));
}

/// Installs panic handlers to report our panic and cleanly exit on panic.
fn install_panic_handlers() {
    //
    // Set up panic handler. On release builds, it will capture panic details to
    // a temporary .toml file and report a human-readable message to the
    // screen.
    //
    human_panic::setup_panic!(
        human_panic::Metadata::new(productinfo::PRODUCT_NAME, productinfo::PRODUCT_VERSION)
            .homepage(env!("CARGO_PKG_HOMEPAGE"))
            .support("please post a GitHub issue at https://github.com/victor-software-house/shrub/issues/new")
    );

    //
    // If stdout is connected to a terminal, then register a new panic handler
    // that resets the terminal and then invokes the previously registered
    // handler. In dev/debug builds, the previously registered handler will
    // be the default handler; in release builds, it will be the one
    // registered by `human_panic`.
    //
    if io::stdout().is_terminal() {
        let original_panic_handler = panic::take_hook();
        panic::set_hook(Box::new(move |panic_info| {
            // Best-effort attempt to reset the terminal to defaults.
            let _ = try_reset_terminal_to_defaults();

            // Invoke the original handler
            original_panic_handler(panic_info);
        }));
    }
}

#[cfg(feature = "experimental")]
pub(crate) const DEFAULT_ENABLE_HIGHLIGHTING: bool = true;
#[cfg(not(feature = "experimental"))]
pub(crate) const DEFAULT_ENABLE_HIGHLIGHTING: bool = false;

/// Run the shrub shell. Returns the exit code.
///
/// # Arguments
///
/// * `cli_args` - The command-line arguments to the shell, in string form.
/// * `args` - The already-parsed command-line arguments.
#[doc(hidden)]
async fn run_async(
    cli_args: &[String],
    args: CommandLineArgs,
) -> Result<u8, shrub_interactive::ShellError> {
    // Initializing tracing.
    {
        let mut event_config = TRACE_EVENT_CONFIG.lock().await;
        *event_config = Some(events::TraceEventConfig::init(
            &args.enabled_debug_events,
            &args.disabled_events,
        ));
    }

    // Load configuration file.
    let config_behavior = if args.no_config {
        config::ConfigLoadBehavior::Skip
    } else {
        config::ConfigLoadBehavior::Load
    };
    let file_config = config::load_config(config_behavior, args.config_file.as_deref())
        .into_config_or_log()
        .map_err(|e| shrub_interactive::ShellError::IoError(io::Error::other(e)))?;

    // Instantiate an appropriately configured shell and wrap it in an `Arc`.
    // Note that we do *not* run any code in the shell yet. We'll delay
    // loading profiles and such until after we've set up everything else
    // (in `run_in_shell`).
    let shell: ShrubShell = instantiate_shell(&args, cli_args).await?;
    let shell = Arc::new(Mutex::new(shell));

    // Run with the selected input backend. Each branch instantiates the
    // concrete backend type and calls `run_in_shell`, preserving static
    // dispatch.
    let default_backend = default_input_backend_for(&args);
    let selected_backend = args.input_backend.unwrap_or(default_backend);

    // Build UI options by merging config file with CLI args.
    #[cfg_attr(
        not(any(reedline_backend, basic_backend, minimal_backend, vt_backend)),
        expect(unused_variables, reason = "only the input backends read the options")
    )]
    let ui_options = file_config.to_ui_options(&args);

    let result = match selected_backend {
        #[cfg(reedline_backend)]
        InputBackendName::Reedline => {
            let mut input_backend =
                shrub_interactive::ReedlineInputBackend::new(&ui_options, &shell);
            run_in_shell(&shell, args, &mut input_backend, &ui_options).await
        }
        #[cfg(not(reedline_backend))]
        InputBackendName::Reedline => Err(shrub_interactive::ShellError::InputBackendNotSupported),

        #[cfg(basic_backend)]
        InputBackendName::Basic => {
            let mut input_backend = shrub_interactive::VtInputBackend::default().with_basic_style();
            input_backend.install_key_bindings(&mut *shell.lock().await);
            run_in_shell(&shell, args, &mut input_backend, &ui_options).await
        }
        #[cfg(not(basic_backend))]
        InputBackendName::Basic => Err(shrub_interactive::ShellError::InputBackendNotSupported),

        #[cfg(minimal_backend)]
        InputBackendName::Minimal => {
            let mut input_backend = shrub_interactive::MinimalInputBackend;
            run_in_shell(&shell, args, &mut input_backend, &ui_options).await
        }
        #[cfg(not(minimal_backend))]
        InputBackendName::Minimal => Err(shrub_interactive::ShellError::InputBackendNotSupported),

        #[cfg(vt_backend)]
        InputBackendName::Vt => {
            let mut input_backend = shrub_interactive::VtInputBackend::default();
            input_backend.install_key_bindings(&mut *shell.lock().await);
            run_in_shell(&shell, args, &mut input_backend, &ui_options).await
        }
        #[cfg(not(vt_backend))]
        InputBackendName::Vt => Err(shrub_interactive::ShellError::InputBackendNotSupported),
    };

    // Display any error that percolated up.
    let exit_code = match result {
        Ok(code) => code,
        Err(shrub_interactive::ShellError::Shell(e)) => {
            let shell = shell.lock().await;
            let mut stderr = shell.stderr();
            let _ = shell.display_error(&mut stderr, &e);
            drop(shell);
            1
        }
        Err(err) => {
            tracing::error!("error: {err:#}");
            1
        }
    };

    Ok(exit_code)
}

/// Runs the shell according to the provided command-line arguments.
/// Also responsible for loading profiles and rc files as appropriate.
///
/// # Arguments
///
/// * `shell_ref` - A reference to the shell to run.
/// * `args` - The parsed command-line arguments.
/// * `input_backend` - The input backend to use.
/// * `ui_options` - The user interface options to use.
#[expect(
    clippy::await_holding_invalid_type,
    reason = "the shell stays locked while it runs the `-c` command or the script, so that no other command runs in it until that ends"
)]
async fn run_in_shell(
    shell_ref: &shrub_interactive::ShellRef<impl shrub_core::ShellExtensions>,
    args: CommandLineArgs,
    input_backend: &mut impl shrub_interactive::InputBackend,
    ui_options: &shrub_interactive::UIOptions,
) -> Result<u8, shrub_interactive::ShellError> {
    let read_commands_from_stdin = args.will_read_commands_from_stdin();
    let interactive_options: shrub_interactive::InteractiveOptions = ui_options.into();

    // Before config files run, so they (and what they source) observe it -- and
    // only for a shell that goes on to read commands interactively below,
    // since only such a shell dispatches hooks.
    if read_commands_from_stdin {
        shrub_interactive::init_zsh_style_hooks(
            &mut *shell_ref.lock().await,
            &interactive_options,
        )?;
    }

    // Load profile and rc files as appropriate.
    initialize_shell(shell_ref, &args).await?;

    // If a command was specified via -c, then run that command and then exit.
    if let Some(command) = args.command {
        shell_ref.lock().await.run_dash_c_command(command).await?;

    // Otherwise read commands interactively: -s was given (positional args
    // become parameters; a script named among them is *not* run), or
    // nothing to run was specified.
    } else if read_commands_from_stdin {
        shrub_interactive::InteractiveShell::new(shell_ref, input_backend, &interactive_options)?
            .run_interactively()
            .await?;

    // Otherwise a script path was given; run it.
    } else {
        shell_ref
            .lock()
            .await
            .run_script(
                Path::new(&args.script_args[0]),
                args.script_args.iter().skip(1),
            )
            .await?;
    }

    // Make sure to return the last result observed in the shell.
    let result = shell_ref.lock().await.last_exit_status();

    Ok(result)
}

/// Initializes a shell by loading profile and rc files as appropriate.
///
/// # Arguments
///
/// * `shell_ref` - A reference to the shell to initialize.
/// * `args` - The parsed command-line arguments.
#[expect(
    clippy::await_holding_invalid_type,
    reason = "the shell stays locked while it runs the profile and rc files, so that no other command runs in it until they end"
)]
async fn initialize_shell(
    shell_ref: &shrub_interactive::ShellRef<impl shrub_core::ShellExtensions>,
    args: &CommandLineArgs,
) -> Result<(), shrub_interactive::ShellError> {
    // Compute desired profile-loading behavior.
    let profile = if args.no_profile {
        shrub_core::ProfileLoadBehavior::Skip
    } else {
        shrub_core::ProfileLoadBehavior::LoadDefault
    };

    // Compute desired rc-loading behavior.
    let rc = if args.no_rc {
        shrub_core::RcLoadBehavior::Skip
    } else if let Some(rc_file) = &args.rc_file {
        shrub_core::RcLoadBehavior::LoadCustom(rc_file.clone())
    } else {
        shrub_core::RcLoadBehavior::LoadDefault
    };

    shell_ref.lock().await.load_config(&profile, &rc).await?;

    Ok(())
}

/// Instantiates a shell from command-line arguments. Does *not* run any code in
/// the shell.
///
/// # Arguments
///
/// * `args` - The parsed command-line arguments.
/// * `cli_args` - The raw command-line arguments.
async fn instantiate_shell(
    args: &CommandLineArgs,
    cli_args: &[String],
) -> Result<ShrubShell, shrub_interactive::ShellError> {
    #[cfg(feature = "experimental-load")]
    let mut shell = if let Some(load_file) = &args.load_file {
        instantiate_shell_from_file(load_file.as_path())?
    } else {
        instantiate_shell_from_args(args, cli_args).await?
    };

    #[cfg(not(feature = "experimental-load"))]
    let mut shell = instantiate_shell_from_args(args, cli_args).await?;

    // Register shims for any bundled commands in the installed registry.
    // Done here (not inside the inner instantiators) so both paths are
    // covered from a single site.
    bundled::register_shims(&mut shell);

    Ok(shell)
}

#[cfg(feature = "experimental-load")]
fn instantiate_shell_from_file(
    file_path: &Path,
) -> Result<ShrubShell, shrub_interactive::ShellError> {
    let mut shell: ShrubShell = serde_json::from_reader(File::open(file_path)?)
        .map_err(|e| shrub_interactive::ShellError::IoError(io::Error::other(e)))?;

    // NOTE: We need to manually register builtins because we can't
    // serialize/deserialize them. TODO(serde): we should consider whether
    // we could/should at least track *which* are enabled.
    let builtin_set = if shell.options().sh_mode {
        shrub_builtins::BuiltinSet::ShMode
    } else {
        shrub_builtins::BuiltinSet::BashMode
    };

    let builtins = shrub_builtins::default_builtins(builtin_set);

    for (builtin_name, builtin) in builtins {
        shell.register_builtin(&builtin_name, builtin);
    }

    // Add experimental builtins (if enabled).
    #[cfg(feature = "experimental-builtins")]
    for (builtin_name, builtin) in shrub_experimental_builtins::experimental_builtins() {
        shell.register_builtin(&builtin_name, builtin);
    }

    Ok(shell)
}

/// Instantiates a shell from command-line arguments. Does *not* run any code in
/// the shell.
///
/// # Arguments
///
/// * `args` - The parsed command-line arguments.
/// * `cli_args` - The raw command-line arguments.
async fn instantiate_shell_from_args(
    args: &CommandLineArgs,
    cli_args: &[String],
) -> Result<ShrubShell, shrub_interactive::ShellError> {
    // Compute login flag.
    let login = args.login || cli_args.first().is_some_and(|argv0| argv0.starts_with('-'));

    // Compute shell name.
    let shell_name = if args.command.is_some() && !args.script_args.is_empty() {
        Some(args.script_args[0].clone())
    } else if !cli_args.is_empty() {
        Some(cli_args[0].clone())
    } else if args.sh_mode {
        // Simulate having been run as "sh".
        Some(String::from("sh"))
    } else {
        None
    };

    // Compute positional shell arguments.
    let shell_args = if args.command.is_some() {
        Some(args.script_args.iter().skip(1).cloned().collect())
    } else if args.read_commands_from_stdin {
        Some(args.script_args.clone())
    } else {
        None
    };

    // Commands are read from stdin if -s was provided, or if no command was
    // specified (either via -c or as a positional argument).
    let read_commands_from_stdin = args.will_read_commands_from_stdin();

    let builtin_set = if args.sh_mode {
        shrub_builtins::BuiltinSet::ShMode
    } else {
        shrub_builtins::BuiltinSet::BashMode
    };

    // Identify the file descriptors to inherit.
    let fds = args
        .inherited_fds
        .iter()
        .filter_map(|&fd| fd::try_get_file_for_open_fd(fd).map(|file| (fd, file)))
        .collect();

    // Select parser implementation to use.
    #[cfg(feature = "experimental-parser")]
    let parser_impl = if args.experimental_parser { ParserImpl::Winnow } else { ParserImpl::Peg };

    #[cfg(not(feature = "experimental-parser"))]
    let parser_impl = ParserImpl::Peg;

    // Set up the shell builder with the requested options.
    // NOTE: We skip loading profile and rc files here; that will be handled
    // later after we've fully instantiated everything we want set before
    // running any code.
    let shell = shrub_core::Shell::builder_with_extensions::<ShrubShellExtensions>()
        .disable_options(args.disabled_options.clone())
        .disable_shopt_options(args.disabled_shopt_options.clone())
        .disallow_overwriting_regular_files_via_output_redirection(
            args.disallow_overwriting_regular_files_via_output_redirection,
        )
        .enable_options(args.enabled_options.clone())
        .enable_shopt_options(args.enabled_shopt_options.clone())
        .do_not_execute_commands(args.do_not_execute_commands)
        .exit_after_one_command(args.exit_after_one_command)
        .login(login)
        .interactive(args.is_interactive())
        .command_string_mode(args.command.is_some())
        .no_editing(args.no_editing)
        .profile(shrub_core::ProfileLoadBehavior::Skip)
        .rc(shrub_core::RcLoadBehavior::Skip)
        .do_not_inherit_env(args.do_not_inherit_env)
        .fds(fds)
        .maybe_shell_args(shell_args)
        .posix(args.posix || args.sh_mode)
        .print_commands_and_arguments(args.print_commands_and_arguments)
        .read_commands_from_stdin(read_commands_from_stdin)
        .maybe_shell_name(shell_name)
        .shell_product_display_str(productinfo::get_product_display_str())
        .sh_mode(args.sh_mode)
        .treat_unset_variables_as_error(args.treat_unset_variables_as_error)
        .exit_on_nonzero_command_exit(args.exit_on_nonzero_command_exit)
        .disable_pathname_expansion(args.disable_pathname_expansion)
        .verbose(args.verbose)
        .parser(parser_impl)
        .error_formatter(new_error_behavior(args))
        .shell_version(env!("CARGO_PKG_VERSION").to_string());

    // Add builtins.
    let shell = shell.default_builtins(builtin_set).shrub_builtins();

    // Add experimental builtins (if enabled).
    #[cfg(feature = "experimental-builtins")]
    let shell = shell.experimental_builtins();

    // Build the shell.
    let mut shell = shell.build().await?;

    // Make adjustments.
    if let Some(xtrace_file_path) = &args.xtrace_file_path {
        enable_xtrace_to_file(&mut shell, xtrace_file_path)?;
    }

    Ok(shell)
}

fn enable_xtrace_to_file(
    shell: &mut shrub_core::Shell<impl shrub_core::ShellExtensions>,
    file_path: &Path,
) -> Result<(), shrub_interactive::ShellError> {
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(file_path)
        .map_err(|e| {
            shrub_interactive::ShellError::FailedToCreateXtraceFile(file_path.to_path_buf(), e)
        })?;

    let file = OpenFile::from(file);
    let file_fd = shell.open_files_mut().add(file)?;

    shell.options_mut().print_commands_and_arguments = true;
    shell.set_env_global(
        "BASH_XTRACEFD",
        shrub_core::ShellVariable::new(file_fd.to_string()),
    )?;

    Ok(())
}

const fn new_error_behavior(args: &CommandLineArgs) -> error_formatter::Formatter {
    error_formatter::Formatter {
        use_color: !args.disable_color,
    }
}

// The default input backend must be one this build offers.
#[cfg(not(any(reedline_backend, vt_backend, basic_backend, minimal_backend)))]
compile_error!("no input backend is enabled that works on this target; enable `minimal`");

/// Whether this build offers the given input backend; see `build.rs`.
const fn is_input_backend_available(backend: InputBackendName) -> bool {
    match backend {
        InputBackendName::Reedline => cfg!(reedline_backend),
        InputBackendName::Basic => cfg!(basic_backend),
        InputBackendName::Minimal => cfg!(minimal_backend),
        InputBackendName::Vt => cfg!(vt_backend),
    }
}

fn default_input_backend_for(args: &CommandLineArgs) -> InputBackendName {
    let input = if io::stdin().is_terminal() && args.will_read_commands_from_stdin() {
        CommandInput::Typed
    } else {
        CommandInput::Scripted
    };
    default_input_backend(input)
}

/// Where the shell's commands come from, as far as choosing an input backend
/// goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CommandInput {
    /// Commands are typed at a terminal.
    Typed,
    /// Commands come from a script, a `-c` string, or input that isn't a
    /// terminal.
    Scripted,
}

/// Returns the input backend to use if none is requested: the first this build
/// offers, of the richest for commands typed at a terminal, or else the
/// simplest.
///
/// # Arguments
///
/// * `input` - Where the shell's commands come from.
fn default_input_backend(input: CommandInput) -> InputBackendName {
    use InputBackendName as B;

    // If stdin isn't a terminal, then `reedline` doesn't do the right thing
    // (reference: https://github.com/nushell/reedline/issues/509), so it comes last.
    let preferred = match input {
        CommandInput::Typed => [B::Reedline, B::Vt, B::Basic, B::Minimal],
        CommandInput::Scripted => [B::Minimal, B::Vt, B::Basic, B::Reedline],
    };

    // Some backend is always offered (see the `compile_error!` above).
    preferred
        .into_iter()
        .find(|backend| is_input_backend_available(*backend))
        .unwrap_or(B::Minimal)
}

pub(crate) fn get_event_config() -> Arc<Mutex<Option<events::TraceEventConfig>>> {
    TRACE_EVENT_CONFIG.clone()
}

#[cfg_attr(
    not(any(unix, windows)),
    expect(
        clippy::unnecessary_wraps,
        reason = "only unix and windows have a terminal to reset"
    )
)]
fn try_reset_terminal_to_defaults() -> Result<(), io::Error> {
    #[cfg(any(unix, windows))]
    {
        // Reset the console.
        let exec_result = crossterm::execute!(
            io::stdout(),
            LeaveAlternateScreen,
            EnableLineWrap,
            ResetColor,
            DisableMouseCapture,
            DisableBracketedPaste,
            Show,
            MoveToNextLine(1),
        );

        let raw_result = terminal::disable_raw_mode();

        exec_result?;
        raw_result?;
    }

    Ok(())
}

#[cfg(test)]
#[expect(clippy::panic_in_result_fn, reason = "assertions in fallible tests")]
mod tests;
