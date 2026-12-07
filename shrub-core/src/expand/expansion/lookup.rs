//! Resolving and assigning parameters, array indexes and special parameters.

use std::process;

use shrub_parser::word;
use shrub_parser::word::{Parameter, SpecialParameter};

use super::WordExpander;
use super::parameter::{FieldSource, Indirection, UnsetParameter};
use super::pieces::{Expansion, ExpansionPiece, ExpansionShape, WordField};
use crate::variables::{self, DeclaredShape, ShellValue, ShellVariable};
use crate::{arithmetic, env, error, extensions};

impl<SE: extensions::ShellExtensions> WordExpander<'_, SE> {
    pub(super) async fn assign_to_parameter<T: Into<String>>(
        &mut self,
        parameter: &Parameter,
        value: T,
    ) -> Result<(), error::Error> {
        let (variable_name, index) = match parameter {
            Parameter::Named(name) => (name, None),
            Parameter::NamedWithIndex { name, index } => {
                let index_to_use = self.expand_array_index(name, index.as_str()).await?;
                (name, Some(index_to_use))
            }
            Parameter::Positional(_)
            | Parameter::NamedWithAllIndices {
                name: _,
                concatenate: _,
            }
            | Parameter::Special(_) => {
                return Err(error::Failure::CannotAssignToSpecialParameter.into());
            }
        };

        let value = value.into();

        if let Some(index) = index {
            self.shell.env_mut().update_or_add_array_element(
                variable_name,
                index,
                value,
                |_| Ok(()),
                env::EnvironmentLookup::Anywhere,
                env::EnvironmentScope::Global,
            )
        } else {
            self.shell.env_mut().update_or_add(
                variable_name,
                variables::ShellValueLiteral::Scalar(value),
                |_| Ok(()),
                env::EnvironmentLookup::Anywhere,
                env::EnvironmentScope::Global,
            )
        }
    }

    pub(super) async fn try_resolve_parameter_to_variable(
        &mut self,
        parameter: &Parameter,
        indirect: Indirection,
    ) -> Result<(Option<String>, Option<String>, Option<ShellVariable>), error::Error> {
        if indirect == Indirection::Indirect {
            let expansion = self
                .expand_parameter(parameter, Indirection::Direct)
                .await?;
            let parameter_str: String = self.fields_to_string(expansion);
            let inner_parameter =
                word::parse_parameter(parameter_str.as_str(), &self.parser_options)?;
            Ok(self.try_resolve_parameter_to_variable_without_indirect(&inner_parameter))
        } else {
            Ok(self.try_resolve_parameter_to_variable_without_indirect(parameter))
        }
    }

    fn try_resolve_parameter_to_variable_without_indirect(
        &self,
        parameter: &Parameter,
    ) -> (Option<String>, Option<String>, Option<ShellVariable>) {
        let (name, index) = match parameter {
            Parameter::Positional(_) | Parameter::Special(_) => (None, None),
            Parameter::Named(name) => (Some(name.to_owned()), Some("0".into())),
            Parameter::NamedWithIndex { name, index } => {
                (Some(name.to_owned()), Some(index.to_owned()))
            }
            Parameter::NamedWithAllIndices {
                name,
                concatenate: _concatenate,
            } => (Some(name.to_owned()), None),
        };

        let var = name
            .as_ref()
            .and_then(|name| self.shell.env().get(name).map(|(_, var)| var.clone()));

        (name, index, var)
    }

    fn undefined_expansion(
        &self,
        parameter: &Parameter,
        unset: UnsetParameter,
    ) -> Result<Expansion, error::Error> {
        if unset == UnsetParameter::Permitted
            || !self.shell.options().treat_unset_variables_as_error
        {
            Ok(Expansion::undefined())
        } else {
            let err: error::Error =
                error::Failure::ExpandingUnsetVariable(parameter.to_string()).into();
            Err(err.into_fatal())
        }
    }

    pub(super) async fn expand_parameter(
        &mut self,
        parameter: &Parameter,
        indirect: Indirection,
    ) -> Result<Expansion, error::Error> {
        self.expand_parameter_internal(parameter, indirect, UnsetParameter::Fatal)
            .await
    }

    pub(super) async fn expand_parameter_allowing_unset(
        &mut self,
        parameter: &Parameter,
        indirect: Indirection,
    ) -> Result<Expansion, error::Error> {
        self.expand_parameter_internal(parameter, indirect, UnsetParameter::Permitted)
            .await
    }

    async fn expand_parameter_internal(
        &mut self,
        parameter: &Parameter,
        indirect: Indirection,
        unset: UnsetParameter,
    ) -> Result<Expansion, error::Error> {
        let expansion = self
            .expand_parameter_without_indirect(parameter, unset)
            .await?;
        if indirect == Indirection::Indirect {
            let parameter_str: String = self.fields_to_string(expansion);
            let inner_parameter =
                word::parse_parameter(parameter_str.as_str(), &self.parser_options)?;

            self.expand_parameter_without_indirect(&inner_parameter, unset)
                .await
        } else {
            Ok(expansion)
        }
    }

    async fn expand_parameter_without_indirect(
        &mut self,
        parameter: &Parameter,
        unset: UnsetParameter,
    ) -> Result<Expansion, error::Error> {
        match parameter {
            Parameter::Positional(p) => {
                if *p == 0 {
                    Ok(self.expand_special_parameter(&SpecialParameter::ShellName))
                } else if let Some(parameter) = self
                    .shell
                    .current_shell_args()
                    .get(usize::try_from(p - 1).unwrap_or(usize::MAX))
                {
                    Ok(Expansion::from(parameter.to_owned()))
                } else {
                    self.undefined_expansion(parameter, unset)
                }
            }
            Parameter::Special(s) => Ok(self.expand_special_parameter(s)),
            Parameter::Named(n) => {
                if !env::valid_variable_name(n.as_str()) {
                    Err(error::Failure::BadSubstitution(n.clone()).into())
                } else if let Some((_, var)) = self.shell.env().get(n) {
                    if matches!(var.value(), ShellValue::Unset(_)) {
                        self.undefined_expansion(parameter, unset)
                    } else {
                        let value = var.value().try_get_cow_str(self.shell);
                        value.map_or_else(
                            || self.undefined_expansion(parameter, unset),
                            |value| Ok(Expansion::from(value.to_string())),
                        )
                    }
                } else {
                    self.undefined_expansion(parameter, unset)
                }
            }
            Parameter::NamedWithIndex { name, index } => {
                let index_to_use = self.expand_array_index(name, index.as_str()).await?;

                // Index into the array.
                if let Some((_, var)) = self.shell.env().get(name)
                    && let Ok(Some(value)) = var.value().get_at(index_to_use.as_str(), self.shell)
                {
                    Ok(Expansion::from(value.to_string()))
                } else {
                    self.undefined_expansion(parameter, unset)
                }
            }
            Parameter::NamedWithAllIndices { name, concatenate } => {
                if let Some((_, var)) = self.shell.env().get(name) {
                    // Resolve a dynamic value once, so its shape and elements
                    // agree: a getter like RANDOM's changes on every read.
                    let resolved;
                    let value = match var.value() {
                        ShellValue::Dynamic { getter, setter: _ } => {
                            resolved = getter(self.shell);
                            &resolved
                        }
                        other @ (ShellValue::Unset(_)
                        | ShellValue::String(_)
                        | ShellValue::AssociativeArray(_)
                        | ShellValue::IndexedArray(_)) => other,
                    };
                    let source =
                        if value.is_array() { FieldSource::List } else { FieldSource::Scalar };
                    let fields = list_element_fields(value.elements(self.shell), source);

                    Ok(Expansion {
                        fields,
                        concatenate: *concatenate,
                        shape: match value {
                            // Slicing addresses an indexed array by subscript,
                            // so it needs the subscripts themselves and not
                            // just the element count.
                            ShellValue::IndexedArray(array) => {
                                ExpansionShape::IndexedArray(array.keys().copied().collect())
                            }
                            // A scalar written `${x[@]}`: bash slices it as a
                            // string.
                            ShellValue::String(_) => ExpansionShape::ScalarAsArray,
                            // Associative arrays land here. bash documents
                            // substring expansion of one as producing undefined
                            // results -- it selects from an offset of 1 rather
                            // than 0 -- so we deliberately address them like
                            // any other element list.
                            ShellValue::AssociativeArray(_)
                            | ShellValue::Unset(_)
                            | ShellValue::Dynamic {
                                getter: _,
                                setter: _,
                            } => ExpansionShape::ElementList,
                        },
                        undefined: false,
                    })
                } else {
                    Ok(Expansion {
                        fields: vec![],
                        concatenate: *concatenate,
                        shape: ExpansionShape::ElementList,
                        undefined: false,
                    })
                }
            }
        }
    }

    /// Expands `index`, a subscript of the array variable `name`: as a word
    /// for an associative array, as an arithmetic expression otherwise.
    async fn expand_array_index(
        &mut self,
        name: &str,
        index: &str,
    ) -> Result<String, error::Error> {
        let is_set_assoc_array = if let Some((_, var)) = self.shell.env().get(name) {
            matches!(
                var.value(),
                ShellValue::AssociativeArray(_)
                    | ShellValue::Unset(DeclaredShape::AssociativeArray)
            )
        } else {
            false
        };

        let index_to_use = if is_set_assoc_array {
            self.basic_expand_to_str(index).await?
        } else {
            arithmetic::expand_and_eval(self.shell, self.params, index)
                .await?
                .to_string()
        };

        Ok(index_to_use)
    }

    fn expand_special_parameter(&self, parameter: &SpecialParameter) -> Expansion {
        match parameter {
            SpecialParameter::AllPositionalParameters { concatenate } => Expansion {
                fields: list_element_fields(
                    self.shell.current_shell_args().to_vec(),
                    FieldSource::List,
                ),
                concatenate: *concatenate,
                shape: ExpansionShape::ElementList,
                undefined: false,
            },
            SpecialParameter::PositionalParameterCount => {
                Expansion::from(self.shell.current_shell_args().len().to_string())
            }
            SpecialParameter::LastExitStatus => {
                Expansion::from(self.shell.last_exit_status().to_string())
            }
            SpecialParameter::CurrentOptionFlags => {
                Expansion::from(self.shell.options().option_flags())
            }
            SpecialParameter::ProcessId => Expansion::from(process::id().to_string()),
            SpecialParameter::LastBackgroundProcessId => {
                if let Some(job) = self.shell.jobs().current_job()
                    && let Some(pid) = job.representative_pid()
                {
                    return Expansion::from(pid.to_string());
                }
                Expansion::from(String::new())
            }
            SpecialParameter::ShellName => Expansion::from(
                self.shell
                    .current_shell_name()
                    .map_or_else(String::new, |name| name.to_string()),
            ),
        }
    }
}

fn list_element_fields(values: Vec<String>, source: FieldSource) -> Vec<WordField> {
    let value_count = values.len();
    values
        .into_iter()
        .enumerate()
        .map(|(i, value)| {
            let piece = match source {
                FieldSource::List if value.is_empty() => ExpansionPiece::EmptyListElement {
                    has_following: i + 1 < value_count,
                },
                FieldSource::List | FieldSource::Scalar => ExpansionPiece::Splittable(value),
            };
            WordField(vec![piece])
        })
        .collect()
}
