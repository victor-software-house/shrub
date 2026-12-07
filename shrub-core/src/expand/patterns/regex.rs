//! Translating shell patterns to regular expressions.

use shrub_parser::pattern;
use shrub_parser::pattern::GlobSyntax;

use super::{MatchSpan, Pattern, PatternPiece};
use crate::expand::regex::{self, LineMode};
use crate::pathsearch::CaseSensitivity;
use crate::{error, trace_categories};

impl Pattern {
    /// Converts the pattern to a regular expression string.
    ///
    /// # Arguments
    ///
    /// * `span` - Which part of a string the regular expression must match.
    pub(crate) fn to_regex_str(&self, span: MatchSpan) -> Result<String, error::Error> {
        let (anchored_at_start, anchored_at_end) = match span {
            MatchSpan::WholeString => (true, true),
            MatchSpan::Prefix => (true, false),
            MatchSpan::Suffix => (false, true),
            MatchSpan::Substring => (false, false),
        };
        let mut regex_str = String::new();

        if anchored_at_start {
            regex_str.push('^');
        }

        let mut current_pattern = String::new();
        for piece in &self.pieces {
            match piece {
                PatternPiece::Pattern(s) => {
                    current_pattern.push_str(s);
                }
                PatternPiece::Literal(s) => {
                    for c in s.chars() {
                        if regex::regex_char_is_special(c) {
                            current_pattern.push('\\');
                        }
                        current_pattern.push(c);
                    }
                }
            }
        }

        let syntax = if self.enable_extended_globbing {
            GlobSyntax::Extended
        } else {
            GlobSyntax::Basic
        };
        let regex_piece = pattern_to_regex_str(current_pattern.as_str(), syntax)?;
        regex_str.push_str(regex_piece.as_str());

        if anchored_at_end {
            regex_str.push('$');
        }

        Ok(regex_str)
    }

    /// Converts the pattern to a regular expression.
    ///
    /// # Arguments
    ///
    /// * `span` - Which part of a string the regular expression must match.
    pub(crate) fn to_regex(&self, span: MatchSpan) -> Result<fancy_regex::Regex, error::Error> {
        let regex_str = self.to_regex_str(span)?;

        tracing::debug!(target: trace_categories::PATTERN, "pattern: '{self:?}' => regex: '{regex_str}'");

        let case = if self.case_insensitive {
            CaseSensitivity::Insensitive
        } else {
            CaseSensitivity::Sensitive
        };
        let lines = if self.multiline { LineMode::Multiline } else { LineMode::SingleLine };
        let re = regex::compile_regex(regex_str, case, lines)?;
        Ok(re)
    }

    /// Checks if the pattern exactly matches the given string. An error result
    /// is returned if the pattern is found to be invalid or malformed
    /// during processing.
    ///
    /// # Arguments
    ///
    /// * `value` - The string to check for a match.
    ///
    /// # Errors
    ///
    /// Returns an error if the pattern cannot be translated to a regular
    /// expression (an invalid pattern), if that expression does not compile
    /// ([`error::Failure::InvalidRegexError`]), or if matching fails
    /// ([`error::Failure::RegexError`]).
    pub fn exactly_matches(&self, value: &str) -> Result<bool, error::Error> {
        let re = self.to_regex(MatchSpan::WholeString)?;
        Ok(re.is_match(value)?)
    }
}

fn pattern_to_regex_str(pattern: &str, syntax: GlobSyntax) -> Result<String, error::Error> {
    Ok(pattern::pattern_to_regex_str(pattern, syntax)?)
}
