//! The forms of parameter expansion other than a bare parameter.

use std::cmp::min;

use itertools::Itertools;
use shrub_parser::ast::UnexpandedArithmeticExpr;
use shrub_parser::word::{
    MatchScope, Parameter, ParameterTest, ParameterTransformOp, SpecialParameter,
};

use super::parameter::{ElementJoin, Indirection};
use super::{
    Expansion, ExpansionPiece, ExpansionShape, ParameterState, WordExpander, WordField,
    transform_expansion,
};
use crate::arithmetic::ExpandAndEvaluate;
use crate::patterns::MatchSpan;
use crate::variables::ShellValue;
use crate::{error, extensions, patterns};

impl<SE: extensions::ShellExtensions> WordExpander<'_, SE> {
    /// Expands `${name:-word}` and `${name-word}`.
    pub(super) async fn expand_use_default(
        &mut self,
        parameter: Parameter,
        indirect: Indirection,
        test: ParameterTest,
        word: Option<String>,
    ) -> Result<Expansion, error::Error> {
        let expanded_parameter = self
            .expand_parameter_allowing_unset(&parameter, indirect)
            .await?;
        let word = word.as_ref().map_or("", |v| v.as_str());

        match (test, expanded_parameter.classify()) {
            (_, ParameterState::NonZeroLength)
            | (ParameterTest::Unset, ParameterState::DefinedEmptyString) => Ok(expanded_parameter),
            _ => Ok(self.expand_parameter_word(word).await?),
        }
    }

    /// Expands `${name:=word}` and `${name=word}`.
    pub(super) async fn expand_assign_default(
        &mut self,
        parameter: Parameter,
        indirect: Indirection,
        test: ParameterTest,
        word: Option<String>,
    ) -> Result<Expansion, error::Error> {
        let expanded_parameter = self
            .expand_parameter_allowing_unset(&parameter, indirect)
            .await?;
        let word = word.as_ref().map_or("", |v| v.as_str());

        match (test, expanded_parameter.classify()) {
            (_, ParameterState::NonZeroLength)
            | (ParameterTest::Unset, ParameterState::DefinedEmptyString) => Ok(expanded_parameter),
            _ => {
                let expanded_default = self.expand_parameter_word(word).await?;
                let expanded_default_value = self.fields_to_string(expanded_default);
                self.assign_to_parameter(&parameter, expanded_default_value.clone())
                    .await?;
                Ok(Expansion::from(expanded_default_value))
            }
        }
    }

    /// Expands `${name:?message}` and `${name?message}`.
    pub(super) async fn expand_indicate_error_if_null_or_unset(
        &mut self,
        parameter: Parameter,
        indirect: Indirection,
        test: ParameterTest,
        error_message: Option<String>,
    ) -> Result<Expansion, error::Error> {
        let expanded_parameter = self
            .expand_parameter_allowing_unset(&parameter, indirect)
            .await?;
        let error_message = error_message.as_ref().map_or("", |v| v.as_str());

        match (test, expanded_parameter.classify()) {
            (_, ParameterState::NonZeroLength)
            | (ParameterTest::Unset, ParameterState::DefinedEmptyString) => Ok(expanded_parameter),
            _ => {
                let result = self.basic_expand_to_str(error_message).await?;
                let err: error::Error = error::Failure::CheckedExpansionError(result).into();

                // Expansion errors are fatal per POSIX spec
                Err(err.into_fatal())
            }
        }
    }

    /// Expands `${name:+word}` and `${name+word}`.
    pub(super) async fn expand_use_alternative(
        &mut self,
        parameter: Parameter,
        indirect: Indirection,
        test: ParameterTest,
        word: Option<String>,
    ) -> Result<Expansion, error::Error> {
        let expanded_parameter = self
            .expand_parameter_allowing_unset(&parameter, indirect)
            .await?;
        let word = word.as_ref().map_or("", |v| v.as_str());

        match (test, expanded_parameter.classify()) {
            (_, ParameterState::NonZeroLength)
            | (ParameterTest::Unset, ParameterState::DefinedEmptyString) => {
                Ok(self.expand_parameter_word(word).await?)
            }
            _ => Ok(Expansion::from(String::new())),
        }
    }
}

impl<SE: extensions::ShellExtensions> WordExpander<'_, SE> {
    /// Expands `${#name}`.
    pub(super) async fn expand_parameter_length(
        &mut self,
        parameter: Parameter,
        indirect: Indirection,
    ) -> Result<Expansion, error::Error> {
        // In bash, ${#arr[i]} returns 0 for unset elements of a
        // declared array even with `set -u`. But ${#unset_var} still
        // errors. Allow unset only for array element/all-indices
        // access on variables that exist.
        let allow_unset = match &parameter {
            Parameter::NamedWithIndex { name, index: _ }
            | Parameter::NamedWithAllIndices {
                name,
                concatenate: _,
            } => self.shell.env().get(name).is_some(),
            Parameter::Positional(_) | Parameter::Special(_) | Parameter::Named(_) => false,
        };
        let expansion = if allow_unset {
            self.expand_parameter_allowing_unset(&parameter, indirect)
                .await?
        } else {
            self.expand_parameter(&parameter, indirect).await?
        };
        Ok(Expansion::from(expansion.polymorphic_len().to_string()))
    }
}

impl<SE: extensions::ShellExtensions> WordExpander<'_, SE> {
    /// Expands `${name#pattern}`, `${name##pattern}`, `${name%pattern}` and
    /// `${name%%pattern}`, removing from each field what `remove` matches.
    pub(super) async fn expand_pattern_removal(
        &mut self,
        parameter: Parameter,
        indirect: Indirection,
        pattern: Option<String>,
        remove: for<'s> fn(&'s str, Option<&patterns::Pattern>) -> Result<&'s str, error::Error>,
    ) -> Result<Expansion, error::Error> {
        let expanded_parameter = self.expand_parameter(&parameter, indirect).await?;
        let expanded_pattern = self.basic_expand_opt_pattern(pattern.as_deref()).await?;
        transform_expansion(expanded_parameter, async |s| {
            remove(s.as_str(), expanded_pattern.as_ref()).map(ToOwned::to_owned)
        })
        .await
    }
}

impl<SE: extensions::ShellExtensions> WordExpander<'_, SE> {
    /// Expands `${name:offset}` and `${name:offset:length}`.
    pub(super) async fn expand_substring(
        &mut self,
        parameter: Parameter,
        indirect: Indirection,
        offset: UnexpandedArithmeticExpr,
        length: Option<UnexpandedArithmeticExpr>,
    ) -> Result<Expansion, error::Error> {
        let mut expanded_parameter = self.expand_parameter(&parameter, indirect).await?;

        // If this is ${@:...} then make sure $0 is in the array being
        // sliced.
        if matches!(
            parameter,
            Parameter::Special(SpecialParameter::AllPositionalParameters { concatenate: _ },)
        ) {
            let shell_name = self.shell.current_shell_name().unwrap_or_else(|| "".into());

            expanded_parameter.fields.insert(
                0,
                WordField::from(ExpansionPiece::Splittable(shell_name.to_string())),
            );
        }

        self.slice_expansion(expanded_parameter, offset, length)
            .await
    }

    /// Slices an expanded parameter at the offset and length of
    /// `${name:offset:length}`.
    async fn slice_expansion(
        &mut self,
        expanded_parameter: Expansion,
        offset: UnexpandedArithmeticExpr,
        length: Option<UnexpandedArithmeticExpr>,
    ) -> Result<Expansion, error::Error> {
        let expanded_parameter_len =
            i64::try_from(expanded_parameter.slice_len()).unwrap_or(i64::MAX);

        // bash has nothing to slice when the parameter is unset, or
        // when it expanded to no fields at all -- an
        // empty array, say -- and yields an empty slice
        // without validating the offset or the length.
        if matches!(expanded_parameter.classify(), ParameterState::Undefined) {
            return Ok(expanded_parameter.polymorphic_subslice(0, 0));
        }

        // A negative offset counts back from the end of the offset
        // space: -1 addresses the last character or
        // position, or -- for an indexed array --
        // the highest subscript.
        let mut expanded_offset = offset.eval(self.shell, self.params).await?;
        if expanded_offset < 0 {
            expanded_offset += expanded_parameter
                .shape
                .offset_space(expanded_parameter_len);
        }

        // bash validates the offset before it looks at the length: an
        // offset that is out of range -- still negative
        // after counting back from the end, or at or
        // past the end -- yields an empty slice, whatever the length
        // says.
        if expanded_offset < 0
            || expanded_offset
                >= expanded_parameter
                    .shape
                    .offset_limit(expanded_parameter_len)
        {
            return Ok(expanded_parameter.polymorphic_subslice(0, 0));
        }

        // Offsets are validated in the space they were written in; from
        // here on we need a position in the element
        // list.
        let expanded_offset = expanded_parameter.shape.offset_to_position(expanded_offset);

        let end_offset = if let Some(length) = length {
            let expanded_length = length.eval(self.shell, self.params).await?;

            if expanded_length < 0 {
                // For a string, a negative length says where the slice
                // *ends*, counting back from
                // the end of the value, instead of how long it
                // is: `${s:2:-2}` on `abcdefgh` ends at index 6, giving
                // `cdef`. bash has no such
                // reading for an array, and rejects a negative length
                // there outright.
                let end_offset = expanded_parameter_len + expanded_length;
                if expanded_parameter.shape.is_array() || end_offset < expanded_offset {
                    return Err(error::Failure::CheckedExpansionError(format!(
                        "{expanded_length}: substring expression < 0"
                    ))
                    .into());
                }
                end_offset
            } else {
                min(
                    expanded_offset.saturating_add(expanded_length),
                    expanded_parameter_len,
                )
            }
        } else {
            expanded_parameter_len
        };

        Ok(expanded_parameter.polymorphic_subslice(
            usize::try_from(expanded_offset)?,
            usize::try_from(end_offset)?,
        ))
    }
}

impl<SE: extensions::ShellExtensions> WordExpander<'_, SE> {
    /// Expands `${name@a}`.
    pub(super) async fn expand_attribute_flags(
        &mut self,
        parameter: Parameter,
        indirect: Indirection,
    ) -> Result<Expansion, error::Error> {
        if let (_, _, Some(var)) = self
            .try_resolve_parameter_to_variable(&parameter, indirect)
            .await?
        {
            Ok(var.attribute_flags(self.shell).into())
        } else {
            Ok(String::new().into())
        }
    }

    /// Expands `${name@A}`.
    pub(super) async fn expand_assignment_logic(
        &mut self,
        parameter: Parameter,
        indirect: Indirection,
    ) -> Result<Expansion, error::Error> {
        if let (Some(name), index, Some(var)) = self
            .try_resolve_parameter_to_variable(&parameter, indirect)
            .await?
        {
            let assignable_value_str = var
                .value()
                .to_assignable_str(index.as_deref(), self.shell)?;

            let mut attr_str = var.attribute_flags(self.shell);
            if attr_str.is_empty() {
                attr_str.push('-');
            }

            match var.value() {
                ShellValue::IndexedArray(_)
                | ShellValue::AssociativeArray(_)
                // TODO(dynamic): confirm this
                | ShellValue::Dynamic { getter: _, setter: _ } => {
                    let equals_or_nothing = if assignable_value_str.is_empty() {
                        ""
                    } else {
                        "="
                    };

                    Ok(std::format!(
                    "declare -{attr_str} {name}{equals_or_nothing}{assignable_value_str}"
                )
                    .into())
                }
                ShellValue::String(_) => {
                    Ok(std::format!("{name}={assignable_value_str}").into())
                }
                ShellValue::Unset(_) => {
                    Ok(std::format!("declare -{attr_str} {name}").into())
                }
            }
        } else {
            Ok(String::new().into())
        }
    }

    /// Expands the other `${name@op}` transforms.
    pub(super) async fn expand_transform(
        &mut self,
        parameter: Parameter,
        indirect: Indirection,
        op: ParameterTransformOp,
    ) -> Result<Expansion, error::Error> {
        let expanded_parameter = self.expand_parameter(&parameter, indirect).await?;
        // Quoting an unset parameter yields nothing, not `''`.
        let quotes_nothing = expanded_parameter.undefined
            && matches!(
                op,
                ParameterTransformOp::PossiblyQuoteWithArraysExpanded { separate_words: _ }
                    | ParameterTransformOp::Quoted
            );

        //
        // For typing reasons (issues with FnMut and our mut use of
        // self), we can't use transform_expansion.
        // Instead, we inline its logic here.
        //

        let mut transformed_fields = vec![];
        for field in expanded_parameter.fields {
            let s = String::from(field);
            let transformed = if quotes_nothing {
                String::new()
            } else {
                self.apply_transform_to(&op, &s).await?
            };
            transformed_fields.push(WordField::from(transformed));
        }

        Ok(Expansion {
            fields: transformed_fields,
            concatenate: expanded_parameter.concatenate,
            shape: expanded_parameter.shape,
            undefined: expanded_parameter.undefined,
        })
    }
}

impl<SE: extensions::ShellExtensions> WordExpander<'_, SE> {
    /// Expands `${name^pattern}`.
    pub(super) async fn expand_uppercase_first_char(
        &mut self,
        parameter: Parameter,
        indirect: Indirection,
        pattern: Option<String>,
    ) -> Result<Expansion, error::Error> {
        let expanded_parameter = self.expand_parameter(&parameter, indirect).await?;
        let expanded_pattern = self.basic_expand_opt_pattern(pattern.as_deref()).await?;

        transform_expansion(expanded_parameter, async |s| {
            Self::pattern_to_first_char(s, expanded_pattern.as_ref(), char::to_uppercase)
        })
        .await
    }

    /// Expands `${name^^pattern}`.
    pub(super) async fn expand_uppercase_pattern(
        &mut self,
        parameter: Parameter,
        indirect: Indirection,
        pattern: Option<String>,
    ) -> Result<Expansion, error::Error> {
        let expanded_parameter = self.expand_parameter(&parameter, indirect).await?;
        let expanded_pattern = self.basic_expand_opt_pattern(pattern.as_deref()).await?;

        transform_expansion(expanded_parameter, async |s| {
            Self::pattern_to_string(s.as_str(), expanded_pattern.as_ref(), |str| {
                str.to_uppercase()
            })
        })
        .await
    }

    /// Expands `${name,pattern}`.
    pub(super) async fn expand_lowercase_first_char(
        &mut self,
        parameter: Parameter,
        indirect: Indirection,
        pattern: Option<String>,
    ) -> Result<Expansion, error::Error> {
        let expanded_parameter = self.expand_parameter(&parameter, indirect).await?;
        let expanded_pattern = self.basic_expand_opt_pattern(pattern.as_deref()).await?;

        transform_expansion(expanded_parameter, async |s| {
            Self::pattern_to_first_char(s, expanded_pattern.as_ref(), char::to_lowercase)
        })
        .await
    }

    /// Expands `${name,,pattern}`.
    pub(super) async fn expand_lowercase_pattern(
        &mut self,
        parameter: Parameter,
        indirect: Indirection,
        pattern: Option<String>,
    ) -> Result<Expansion, error::Error> {
        let expanded_parameter = self.expand_parameter(&parameter, indirect).await?;
        let expanded_pattern = self.basic_expand_opt_pattern(pattern.as_deref()).await?;

        transform_expansion(expanded_parameter, async |s| {
            Self::pattern_to_string(s.as_str(), expanded_pattern.as_ref(), |str| {
                str.to_lowercase()
            })
        })
        .await
    }
}

impl<SE: extensions::ShellExtensions> WordExpander<'_, SE> {
    /// Expands `${name/pattern/replacement}` and its anchored and global forms.
    pub(super) async fn expand_replace_substring(
        &mut self,
        parameter: Parameter,
        indirect: Indirection,
        pattern: String,
        replacement: Option<String>,
        scope: MatchScope,
    ) -> Result<Expansion, error::Error> {
        let expanded_parameter = self.expand_parameter(&parameter, indirect).await?;
        let expanded_pattern = self
            .basic_expand_pattern(pattern.as_str())
            .await?
            .set_extended_globbing(self.parser_options.enable_extended_globbing)
            .set_case_insensitive(self.shell.options().case_insensitive_conditionals);

        // If no replacement was provided, then we replace with an empty
        // string.
        let replacement = replacement.unwrap_or_default();
        let expanded_replacement = self.basic_expand_to_str(&replacement).await?;

        let regex = expanded_pattern.to_regex(MatchSpan::of_substitution(&scope))?;

        transform_expansion(expanded_parameter, async |s| {
            Ok(Self::replace_substring(
                s.as_str(),
                &regex,
                expanded_replacement.as_str(),
                &scope,
            ))
        })
        .await
    }
}

impl<SE: extensions::ShellExtensions> WordExpander<'_, SE> {
    /// Expands `${!prefix*}` and `${!prefix@}`.
    pub(super) fn expand_variable_names(&self, prefix: &str, join: ElementJoin) -> Expansion {
        if prefix.is_empty() {
            Expansion::from(String::new())
        } else {
            let matching_names = self
                .shell
                .env()
                .iter()
                .filter(|&(name, _)| name.starts_with(prefix))
                .map(|(name, _)| name.to_owned())
                .sorted();

            Expansion {
                fields: matching_names
                    .into_iter()
                    .map(|name| WordField(vec![ExpansionPiece::Splittable(name)]))
                    .collect(),
                concatenate: join == ElementJoin::Concatenate,
                shape: ExpansionShape::ElementList,
                undefined: false,
            }
        }
    }

    /// Expands `${!name[*]}` and `${!name[@]}`.
    pub(super) fn expand_member_keys(&self, variable_name: String, join: ElementJoin) -> Expansion {
        let keys = if let Some((_, var)) = self.shell.env().get(variable_name) {
            var.value().element_keys(self.shell)
        } else {
            vec![]
        };

        Expansion {
            fields: keys
                .into_iter()
                .map(|key| WordField(vec![ExpansionPiece::Splittable(key)]))
                .collect(),
            concatenate: join == ElementJoin::Concatenate,
            shape: ExpansionShape::ElementList,
            undefined: false,
        }
    }
}
