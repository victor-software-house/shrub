use std::io::Write;

use cfg_if::cfg_if;
use clap::Parser;
use nix::sys::stat;
use nix::sys::stat::Mode;
use shrub_core::{ErrorKind, ExecutionResult, builtins, error, int_utils};

/// Manage the process umask.
#[derive(Parser)]
pub(crate) struct UmaskCommand {
    /// If MODE is omitted, output in a form that may be reused as input.
    #[arg(short = 'p')]
    print_roundtrippable: bool,

    /// Makes the output symbolic; otherwise an octal number is given.
    #[arg(short = 'S')]
    symbolic_output: bool,

    /// Mode mask.
    mode: Option<String>,
}

impl builtins::Command for UmaskCommand {
    type Error = shrub_core::Error;

    async fn execute<SE: shrub_core::ShellExtensions>(
        &self,
        context: shrub_core::ExecutionContext<'_, SE>,
    ) -> Result<ExecutionResult, Self::Error> {
        if let Some(mode) = &self.mode {
            if mode.starts_with(|c: char| c.is_digit(8)) {
                let parsed = int_utils::parse(mode.as_str(), 8)?;
                set_umask(parsed)?;
            } else {
                return error::unimp("umask setting mode from symbolic value");
            }
        } else {
            let umask = get_umask()?;

            let formatted = if self.symbolic_output {
                let u = symbolic_mask_from_bits((!umask & 0o700) >> 6);
                let g = symbolic_mask_from_bits((!umask & 0o070) >> 3);
                let o = symbolic_mask_from_bits(!umask & 0o007);
                std::format!("u={u},g={g},o={o}")
            } else {
                std::format!("{umask:04o}")
            };

            if self.print_roundtrippable {
                writeln!(context.stdout(), "umask {formatted}")?;
            } else {
                writeln!(context.stdout(), "{formatted}")?;
            }
        }

        Ok(ExecutionResult::success())
    }
}

cfg_if! {
    if #[cfg(any(target_os = "linux", target_os = "android"))] {
        fn get_umask() -> Result<u32, shrub_core::Error> {
            use procfs::process::Process;

            let umask = Process::myself().ok().and_then(|me| me.status().ok()).and_then(|status| status.umask);
            umask.ok_or_else(|| ErrorKind::InvalidUmask.into())
        }
    } else {
        #[expect(
            clippy::unnecessary_wraps,
            reason = "the Linux get_umask is fallible and both share one signature"
        )]
        fn get_umask() -> Result<u32, shrub_core::Error> {
            let u = stat::umask(Mode::empty());
            stat::umask(u);
            Ok(u32::from(u.bits()))
        }
    }
}

fn set_umask(value: stat::mode_t) -> Result<(), shrub_core::Error> {
    // value of mode_t can be platform dependent
    let mode = Mode::from_bits(value).ok_or_else(|| ErrorKind::InvalidUmask)?;
    stat::umask(mode);
    Ok(())
}

fn symbolic_mask_from_bits(bits: u32) -> String {
    let mut result = String::new();

    if (bits & 0b100) != 0 {
        result.push('r');
    }
    if (bits & 0b010) != 0 {
        result.push('w');
    }
    if (bits & 0b001) != 0 {
        result.push('x');
    }

    result
}
