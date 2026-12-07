use nu_ansi_term::{Color, Style};
use tokio::runtime::Handle;
use tokio::task;

use crate::{highlighting, refs};

mod styles {
    use super::{Color, Style};

    pub(super) fn default() -> Style {
        Style::new().fg(Color::Default)
    }

    pub(super) fn comment() -> Style {
        Style::new().fg(Color::DarkGray)
    }

    pub(super) fn arithmetic() -> Style {
        Style::new().fg(Color::LightBlue)
    }

    pub(super) fn parameter() -> Style {
        Style::new().fg(Color::LightMagenta)
    }

    pub(super) fn command_substitution() -> Style {
        Style::new().fg(Color::LightBlue)
    }

    pub(super) fn quoted() -> Style {
        Style::new().fg(Color::Yellow)
    }

    pub(super) fn operator() -> Style {
        Style::new().fg(Color::Default).italic()
    }

    pub(super) fn assignment() -> Style {
        Style::new().fg(Color::LightGray).dimmed()
    }

    pub(super) fn hyphen_option() -> Style {
        Style::new().fg(Color::Default).italic()
    }

    pub(super) fn function() -> Style {
        Style::new().bold().fg(Color::Yellow)
    }

    pub(super) fn keyword() -> Style {
        Style::new().bold().fg(Color::LightYellow).italic()
    }

    pub(super) fn builtin() -> Style {
        Style::new().bold().fg(Color::Green)
    }

    pub(super) fn alias() -> Style {
        Style::new().bold().fg(Color::Cyan)
    }

    pub(super) fn external_command() -> Style {
        Style::new().bold().fg(Color::Green)
    }

    pub(super) fn not_found_command() -> Style {
        Style::new().bold().fg(Color::Red)
    }

    pub(super) fn unknown_command() -> Style {
        Style::new().bold().fg(Color::Default)
    }
}

pub(crate) struct ReedlineHighlighter<SE: shrub_core::ShellExtensions> {
    pub shell: refs::ShellRef<SE>,
}

pub(crate) struct PlainTextHighlighter;

impl reedline::Highlighter for PlainTextHighlighter {
    fn highlight(&self, line: &str, _cursor: usize) -> reedline::StyledText {
        let mut styled = reedline::StyledText::new();
        styled.push((Style::new(), line.to_owned()));
        styled
    }
}

impl<SE: shrub_core::ShellExtensions> reedline::Highlighter for ReedlineHighlighter<SE> {
    #[expect(clippy::significant_drop_tightening)]
    fn highlight(&self, line: &str, cursor: usize) -> reedline::StyledText {
        let shell = task::block_in_place(|| Handle::current().block_on(self.shell.lock()));

        let highlighted = highlighting::highlight_command(shell.as_ref(), line, cursor);

        let mut styled = reedline::StyledText::new();
        for (kind, text) in highlighted.iter() {
            styled.push((kind_to_style(kind), text.to_owned()));
        }

        styled
    }
}

fn kind_to_style(kind: highlighting::HighlightKind) -> Style {
    match kind {
        highlighting::HighlightKind::Default => styles::default(),
        highlighting::HighlightKind::Comment => styles::comment(),
        highlighting::HighlightKind::Arithmetic => styles::arithmetic(),
        highlighting::HighlightKind::Parameter => styles::parameter(),
        highlighting::HighlightKind::CommandSubstitution => styles::command_substitution(),
        highlighting::HighlightKind::Quoted => styles::quoted(),
        highlighting::HighlightKind::Operator => styles::operator(),
        highlighting::HighlightKind::Assignment => styles::assignment(),
        highlighting::HighlightKind::HyphenOption => styles::hyphen_option(),
        highlighting::HighlightKind::Function => styles::function(),
        highlighting::HighlightKind::Keyword => styles::keyword(),
        highlighting::HighlightKind::Builtin => styles::builtin(),
        highlighting::HighlightKind::Alias => styles::alias(),
        highlighting::HighlightKind::ExternalCommand => styles::external_command(),
        highlighting::HighlightKind::NotFoundCommand => styles::not_found_command(),
        highlighting::HighlightKind::UnknownCommand => styles::unknown_command(),
    }
}

#[cfg(test)]
mod tests {
    use reedline::Highlighter;

    use super::*;

    #[test]
    fn plain_text_highlighter_uses_terminal_default_colors() {
        let styled = PlainTextHighlighter.highlight("echo hello", 0);

        assert_eq!(styled.buffer.len(), 1);
        assert_eq!(styled.buffer[0].0.foreground, None);
        assert_eq!(styled.buffer[0].0.background, None);
        assert_eq!(styled.buffer[0].1, "echo hello");
    }
}
