//! Whether the run's report carries ANSI colour, and the styles it uses.

use std::env;
use std::io::{self, IsTerminal};

use clap::builder::styling::{AnsiColor, Style};

/// Whether the run's terminal output carries ANSI colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Coloring {
    /// Plain text, for a pipe, `NO_COLOR` or a dumb terminal.
    Plain,
    /// Bold, coloured status words.
    Ansi,
}

impl Coloring {
    /// What standard error takes: colour on a terminal, unless `NO_COLOR` is
    /// set and not empty or `TERM` is `dumb`.
    pub(super) fn for_stderr() -> Self {
        if io::stderr().is_terminal()
            && env::var_os("NO_COLOR").is_none_or(|value| value.is_empty())
            && env::var_os("TERM").is_none_or(|value| value != "dumb")
        {
            Self::Ansi
        } else {
            Self::Plain
        }
    }
}

/// The style of a status word in `foreground`, or no style for plain text.
pub(super) fn e2e_style(color: Coloring, foreground: AnsiColor) -> Style {
    match color {
        Coloring::Ansi => Style::new().bold().fg_color(Some(foreground.into())),
        Coloring::Plain => Style::new(),
    }
}
