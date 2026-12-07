//! String escaping utilities

use std::borrow::Cow;

mod backslash;

pub use backslash::expand_backslash_escapes;

/// Escape expansion mode.
#[derive(Clone, Copy, Debug)]
pub enum EscapeExpansionMode {
    /// echo builtin mode.
    EchoBuiltin,
    /// ANSI-C quotes.
    AnsiCQuotes,
}

/// Quoting mode to use for escaping.
#[derive(Clone, Copy, Debug, Default)]
pub enum QuoteMode {
    /// Single-quote.
    #[default]
    SingleQuote,
    /// Double-quote.
    DoubleQuote,
    /// Backslash-escape.
    BackslashEscape,
}

pub use self::quoting::{QuoteOptions, QuoteOptionsBuilder};

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "the builder has one setter per quoting rule, and each takes the rule's value"
)]
mod quoting {
    use super::QuoteMode;

    /// Options for [`quote`](super::quote): how to quote a string so that, read
    /// back as a shell word, it yields just that string, and which chars
    /// that are special only in some places (or to some readers) to treat
    /// as special.
    ///
    /// Build one with [`QuoteOptions::builder`]; every option defaults to off
    /// (and the mode to [`QuoteMode::SingleQuote`]), which is what
    /// [`quote_if_needed`](super::quote_if_needed) uses.
    #[derive(Clone, Debug, Default, bon::Builder)]
    #[expect(
        clippy::struct_excessive_bools,
        reason = "one field per quoting rule, each set on its own through the builder"
    )]
    pub struct QuoteOptions {
        /// Whether to quote the input even if nothing in it needs quoting.
        #[builder(default)]
        pub(crate) always_quote: bool,
        /// Preferred mode for quoting. It's upgraded to ANSI-C quoting
        /// (`$'...'`) if the input has chars only that can express.
        #[builder(default)]
        pub(crate) preferred_mode: QuoteMode,
        /// Whether to avoid ANSI-C quoting just for newlines, which otherwise
        /// require it.
        #[builder(default)]
        pub(crate) avoid_ansi_c_quoting_newline: bool,
        /// Whether to leave a `#` starting the input unquoted. Bash does in
        /// some output that isn't read back as shell input, e.g.
        /// tracing a `[[ -n ... ]]` test.
        #[builder(default)]
        pub(crate) leave_leading_hash: bool,
        /// Whether to leave a `~` unquoted where it would be tilde-expanded.
        /// Bash does when quoting a file name it completes, so that a
        /// `~user` completion still expands.
        #[builder(default)]
        pub(crate) leave_tilde: bool,
        /// Whether to quote commas, which aren't special on their own. Bash's
        /// `printf %q` does, so its output is safe even inside a brace
        /// expansion.
        #[builder(default)]
        pub(crate) quote_commas: bool,
    }
}

/// Quotes `s` as `options` say, so that, read back as a shell word, it yields
/// just `s`.
///
/// # Arguments
///
/// * `s` - The string to quote.
/// * `options` - How to quote it.
#[must_use]
pub fn quote<'a>(s: &'a str, options: &QuoteOptions) -> Cow<'a, str> {
    let use_ansi_c_quotes = s.contains(|c| {
        needs_ansi_c_quoting(c) && (!options.avoid_ansi_c_quoting_newline || c != '\n')
    });

    if use_ansi_c_quotes {
        return ansi_c_quote(s).into();
    }

    let use_default_quotes =
        !use_ansi_c_quotes && (options.always_quote || s.is_empty() || needs_quoting(s, options));

    if !use_default_quotes {
        return s.into();
    }

    match options.preferred_mode {
        QuoteMode::BackslashEscape => backslash_escape(s, options),
        QuoteMode::SingleQuote => single_quote(s),
        QuoteMode::DoubleQuote => double_quote(s).into(),
    }
}

/// Escape the given string, forcing quoting.
///
/// # Arguments
///
/// * `s` - The string to escape.
/// * `mode` - The quoting mode to use.
#[must_use]
pub fn force_quote(s: &str, mode: QuoteMode) -> String {
    let options = QuoteOptions {
        always_quote: true,
        preferred_mode: mode,
        ..Default::default()
    };

    quote(s, &options).to_string()
}

/// Applies the given quoting mode to the provided string, only changing it if
/// required.
///
/// # Arguments
///
/// * `s` - The string to escape.
/// * `mode` - The quoting mode to use.
#[must_use]
pub fn quote_if_needed(s: &str, mode: QuoteMode) -> Cow<'_, str> {
    let options = QuoteOptions {
        always_quote: false,
        preferred_mode: mode,
        ..Default::default()
    };

    quote(s, &options)
}

fn backslash_escape<'a>(s: &'a str, options: &QuoteOptions) -> Cow<'a, str> {
    if s.is_empty() {
        // An empty string must be represented as '' to be a valid shell word.
        Cow::Owned("''".to_string())
    } else if !needs_quoting(s, options) {
        Cow::Borrowed(s)
    } else {
        let mut output = String::with_capacity(s.len());
        for (i, c) in s.char_indices() {
            if needs_escaping_at(s, i, c, options) {
                output.push('\\');
            }
            output.push(c);
        }
        Cow::Owned(output)
    }
}

/// Plain single-quoting, as bash's `sh_single_quote` does it.
///
/// Unlike [`force_quote`] and [`quote_if_needed`], this never upgrades to
/// ANSI-C quoting; control characters are emitted literally. Use it where bash
/// prints values verbatim, such as `alias` output.
///
/// # Arguments
///
/// * `s` - The string to quote.
#[must_use]
pub fn single_quote(s: &str) -> Cow<'_, str> {
    // Special-case the empty string and a lone single quote; both are rendered
    // without any empty quoted runs.
    match s {
        "" => return Cow::Borrowed("''"),
        "'" => return Cow::Borrowed(r"\'"),
        _ => (),
    }

    let mut result = String::with_capacity(s.len() + 2);

    // Go through the string; put everything in single quotes except for
    // the single quote character itself. It will get escaped outside
    // all quoting, with the quoted runs on either side of it kept even
    // when they're empty.
    for (i, part) in s.split('\'').enumerate() {
        if i > 0 {
            result.push_str(r"\'");
        }

        result.push('\'');
        result.push_str(part);
        result.push('\'');
    }

    Cow::Owned(result)
}

fn double_quote(s: &str) -> String {
    let mut result = String::with_capacity(s.len());

    result.push('"');

    for c in s.chars() {
        if matches!(c, '$' | '`' | '"' | '\\') {
            result.push('\\');
        }

        result.push(c);
    }

    result.push('"');

    result
}

fn ansi_c_quote(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    result.push_str("$'");

    for c in s.chars() {
        match c {
            '\x07' => result.push_str("\\a"),
            '\x08' => result.push_str("\\b"),
            '\x1b' => result.push_str("\\E"),
            '\x0c' => result.push_str("\\f"),
            '\n' => result.push_str("\\n"),
            '\r' => result.push_str("\\r"),
            '\t' => result.push_str("\\t"),
            '\x0b' => result.push_str("\\v"),
            '\\' => result.push_str("\\\\"),
            '\'' => result.push_str("\\'"),
            c if needs_ansi_c_quoting(c) => {
                result.push_str(std::format!("\\{:03o}", u32::from(c)).as_str());
            }
            _ => result.push(c),
        }
    }

    result.push('\'');

    result
}

/// Returns whether `s` has a char that needs quoting for `s` to be a shell word
/// that expands to just `s`, as `options` say.
fn needs_quoting(s: &str, options: &QuoteOptions) -> bool {
    s.char_indices()
        .any(|(i, c)| needs_escaping_at(s, i, c, options))
}

/// Returns whether `c`, at byte offset `i` in `s`, needs quoting: if it's
/// always special, or, like bash, it's a `#` starting the word (which would
/// start a comment), or a `~` starting it or following a `=` or `:` (where it
/// would be tilde-expanded) -- unless `options` say to leave those.
fn needs_escaping_at(s: &str, i: usize, c: char, options: &QuoteOptions) -> bool {
    match c {
        '#' => i == 0 && !options.leave_leading_hash,
        '~' if options.leave_tilde => false,
        ',' => options.quote_commas,
        '~' => {
            let prev = s.get(..i).and_then(|before| before.chars().next_back());
            matches!(prev, None | Some('=' | ':'))
        }
        _ => needs_escaping(c),
    }
}

// Returns whether or not the given character needs to be escaped (or quoted) if
// outside quotes.
const fn needs_escaping(c: char) -> bool {
    matches!(
        c,
        '(' | ')'
            | '['
            | ']'
            | '{'
            | '}'
            | '$'
            | '*'
            | '?'
            | '|'
            | '&'
            | ';'
            | '<'
            | '>'
            | '`'
            | '\\'
            | '"'
            | '!'
            | '^'
            | ' '
            | '\''
    )
}

const fn needs_ansi_c_quoting(c: char) -> bool {
    c.is_ascii_control()
}

#[cfg(test)]
mod tests;
