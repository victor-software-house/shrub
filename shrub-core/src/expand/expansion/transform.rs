//! Case transforms, pattern helpers and coalescing of expansions.

use itertools::Itertools;
use shrub_parser::word::{MatchScope, ParameterTransformOp};

use super::WordExpander;
use super::pieces::{Expansion, WordField};
use crate::expand::regex::{Regex, RegexPiece};
use crate::interactive::prompt;
use crate::patterns::MatchSpan;
use crate::{error, escape, extensions, patterns};

impl<SE: extensions::ShellExtensions> WordExpander<'_, SE> {
    pub(super) async fn basic_expand_opt_pattern(
        &mut self,
        word: Option<&str>,
    ) -> Result<Option<patterns::Pattern>, error::Error> {
        if let Some(word) = word {
            let pattern = self
                .basic_expand_pattern(word)
                .await?
                .set_extended_globbing(self.parser_options.enable_extended_globbing);

            Ok(Some(pattern))
        } else {
            Ok(None)
        }
    }

    pub(super) async fn basic_expand_pattern(
        &mut self,
        word: &str,
    ) -> Result<patterns::Pattern, error::Error> {
        let expansion = self.basic_expand(word).await?;

        // TODO(IFS): Use IFS instead for separator?
        #[expect(
            unstable_name_collisions,
            reason = "itertools' intersperse shares its name with an unstable std method"
        )]
        let pattern_pieces: Vec<_> = expansion
            .fields
            .into_iter()
            .map(|field| {
                field
                    .0
                    .into_iter()
                    .map(patterns::PatternPiece::from)
                    .collect::<Vec<_>>()
            })
            .intersperse(vec![patterns::PatternPiece::Literal(String::from(" "))])
            .flatten()
            .collect();

        let pattern = patterns::Pattern::from(pattern_pieces);

        Ok(pattern)
    }

    pub(super) async fn basic_expand_regex(&mut self, word: &str) -> Result<Regex, error::Error> {
        let expansion = self.basic_expand(word).await?;

        // TODO(IFS): Use IFS instead for separator?
        #[expect(
            unstable_name_collisions,
            reason = "itertools' intersperse shares its name with an unstable std method"
        )]
        let regex_pieces: Vec<_> = expansion
            .fields
            .into_iter()
            .map(|field| {
                field
                    .0
                    .into_iter()
                    .map(RegexPiece::from)
                    .collect::<Vec<_>>()
            })
            .intersperse(vec![RegexPiece::Literal(String::from(" "))])
            .flatten()
            .collect();

        Ok(Regex::from(regex_pieces)
            .set_case_insensitive(self.shell.options().case_insensitive_conditionals))
    }

    pub(super) fn pattern_to_first_char<F, I>(
        s: String,
        pattern: Option<&patterns::Pattern>,
        transform: F,
    ) -> Result<String, error::Error>
    where
        F: Fn(char) -> I,
        I: Iterator<Item = char>,
    {
        if let Some(first_char) = s.chars().next() {
            let applicable = if let Some(pattern) = pattern {
                pattern.is_empty() || pattern.exactly_matches(first_char.to_string().as_str())?
            } else {
                true
            };

            if applicable && let Some(upper_char) = transform(first_char).next() {
                let mut result = upper_char.to_string();
                result.extend(s.chars().skip(1));
                return Ok(result);
            }
        }

        Ok(s)
    }

    pub(super) fn pattern_to_string<F>(
        s: &str,
        pattern: Option<&patterns::Pattern>,
        transform: F,
    ) -> Result<String, error::Error>
    where
        F: Fn(&str) -> String,
    {
        if let Some(pattern) = pattern {
            if pattern.is_empty() {
                Ok(transform(s))
            } else {
                let regex = pattern.to_regex(MatchSpan::Substring)?;
                let result = regex
                    .replace_all(s.as_ref(), |caps: &fancy_regex::Captures<'_, str>| {
                        transform(&caps[0])
                    });
                Ok(result.into_owned())
            }
        } else {
            Ok(transform(s))
        }
    }

    pub(super) fn replace_substring(
        s: &str,
        regex: &fancy_regex::Regex,
        replacement: &str,
        scope: &MatchScope,
    ) -> String {
        match scope {
            MatchScope::Prefix | MatchScope::Suffix | MatchScope::FirstOccurrence => {
                regex.replace(s, replacement).into_owned()
            }

            MatchScope::Anywhere => regex.replace_all(s, replacement).into_owned(),
        }
    }

    pub(super) async fn apply_transform_to(
        &mut self,
        op: &ParameterTransformOp,
        s: &str,
    ) -> Result<String, error::Error> {
        match op {
            ParameterTransformOp::PromptExpand => {
                prompt::expand_prompt(self.shell, self.params, s).await
            }
            ParameterTransformOp::CapitalizeInitial => Ok(to_initial_capitals(s)),
            ParameterTransformOp::ExpandEscapeSequences => {
                let (result, _) =
                    escape::expand_backslash_escapes(s, escape::EscapeExpansionMode::AnsiCQuotes)?;
                Ok(String::from_utf8_lossy(result.as_slice()).into_owned())
            }
            // TODO(expansion): PossiblyQuoteWithArraysExpanded isn't right for
            // arrays and doesn't honor 'separate_words'.
            ParameterTransformOp::PossiblyQuoteWithArraysExpanded { separate_words: _ }
            | ParameterTransformOp::Quoted => {
                Ok(escape::force_quote(s, escape::QuoteMode::SingleQuote))
            }
            ParameterTransformOp::ToLowerCase => Ok(s.to_lowercase()),
            ParameterTransformOp::ToUpperCase => Ok(s.to_uppercase()),
            ParameterTransformOp::ToAssignmentLogic | ParameterTransformOp::ToAttributeFlags => {
                unreachable!("covered in caller")
            }
        }
    }
}

pub(super) fn coalesce_expansions(expansions: Vec<Expansion>) -> Expansion {
    expansions
        .into_iter()
        .fold(Expansion::default(), |mut acc, expansion| {
            for (i, mut field) in expansion.fields.into_iter().enumerate() {
                match acc.fields.last_mut() {
                    Some(last) if i == 0 => {
                        last.0.append(&mut field.0);
                    }
                    _ => acc.fields.push(field),
                }
            }

            // TODO(expansion): What if expansions have different concatenation
            // values?
            acc.concatenate = expansion.concatenate;
            // The last shape wins, like `concatenate` above. An IndexedArray
            // shape's subscripts no longer describe the merged
            // fields; nothing slices a coalesced expansion today,
            // and `polymorphic_subslice` must not until that's fixed.
            acc.shape = expansion.shape;

            acc
        })
}

pub(super) fn to_initial_capitals(s: &str) -> String {
    let mut result = String::new();
    let mut capitalize_next = true;

    for c in s.chars() {
        if c.is_whitespace() {
            capitalize_next = true;
            result.push(c);
        } else if capitalize_next {
            result.push_str(c.to_uppercase().to_string().as_str());
            capitalize_next = false;
        } else {
            result.push(c);
        }
    }

    result
}

pub(super) async fn transform_expansion<F, FReturn>(
    expansion: Expansion,
    mut f: F,
) -> Result<Expansion, error::Error>
where
    F: FnMut(String) -> FReturn,
    FReturn: Future<Output = Result<String, error::Error>>,
{
    let mut transformed_fields = vec![];
    for field in expansion.fields {
        let transformed_field = WordField::from(f(String::from(field)).await?);
        transformed_fields.push(transformed_field);
    }

    Ok(Expansion {
        fields: transformed_fields,
        concatenate: expansion.concatenate,
        shape: expansion.shape,
        undefined: expansion.undefined,
    })
}
