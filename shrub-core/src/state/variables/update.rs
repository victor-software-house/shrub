//! Array conversion, assignment, and unsetting an element of a variable.

use std::collections::BTreeMap;

use super::content::get_key_for_indexed_array;
use super::{
    ArrayLiteral, AssignmentMode, DeclaredShape, ShellValue, ShellValueLiteral, ShellVariable,
    ShellVariableUpdateTransform,
};
use crate::error;

impl ShellVariable {
    /// Converts the variable to an indexed array.
    ///
    /// # Errors
    ///
    /// Returns [`error::Failure::ConvertingAssociativeArrayToIndexedArray`]
    /// if the variable already holds an associative array.
    pub fn convert_to_indexed_array(&mut self) -> Result<(), error::Error> {
        match self.value() {
            ShellValue::IndexedArray(_) => Ok(()),
            ShellValue::AssociativeArray(_) => {
                Err(error::Failure::ConvertingAssociativeArrayToIndexedArray.into())
            }
            ShellValue::Unset(_)
            | ShellValue::String(_)
            | ShellValue::Dynamic {
                getter: _,
                setter: _,
            } => {
                let mut new_values = BTreeMap::new();
                new_values.insert(
                    0,
                    self.value.to_cow_str_without_dynamic_support().to_string(),
                );
                self.value = ShellValue::IndexedArray(new_values);
                Ok(())
            }
        }
    }

    /// Converts the variable to an associative array.
    ///
    /// # Errors
    ///
    /// Returns [`error::Failure::ConvertingIndexedArrayToAssociativeArray`]
    /// if the variable already holds an indexed array.
    pub fn convert_to_associative_array(&mut self) -> Result<(), error::Error> {
        match self.value() {
            ShellValue::AssociativeArray(_) => Ok(()),
            ShellValue::IndexedArray(_) => {
                Err(error::Failure::ConvertingIndexedArrayToAssociativeArray.into())
            }
            ShellValue::Unset(_)
            | ShellValue::String(_)
            | ShellValue::Dynamic {
                getter: _,
                setter: _,
            } => {
                let mut new_values: BTreeMap<String, String> = BTreeMap::new();
                new_values.insert(
                    String::from("0"),
                    self.value.to_cow_str_without_dynamic_support().to_string(),
                );
                self.value = ShellValue::AssociativeArray(new_values);
                Ok(())
            }
        }
    }

    /// Assign the given value to the variable, as `mode` says.
    ///
    /// # Arguments
    ///
    /// * `value` - The value to assign to the variable.
    /// * `mode` - Whether the value replaces or extends the preexisting value.
    ///
    /// # Errors
    ///
    /// * [`error::Failure::ReadonlyVariable`] if the variable is read-only.
    /// * [`error::Failure::ArrayIndexOutOfRange`] if an element assignment uses
    ///   a negative index that falls before the start of the array.
    /// * [`error::Failure::Unimplemented`] if an associative array literal has
    ///   misaligned keys and values.
    #[expect(
        clippy::too_many_lines,
        reason = "each value and literal pair has an arm"
    )]
    pub fn assign(
        &mut self,
        value: ShellValueLiteral,
        mode: AssignmentMode,
    ) -> Result<(), error::Error> {
        if self.is_readonly() {
            return Err(error::Failure::ReadonlyVariable.into());
        }

        let value = self.convert_value_literal_for_assignment(value);

        if mode == AssignmentMode::Append {
            match (&self.value, &value) {
                // If we're appending an array to a declared-but-unset variable
                // (or appending anything to a declared-but-unset array), then
                // fill it out first.
                (ShellValue::Unset(_), ShellValueLiteral::Array(_))
                | (
                    ShellValue::Unset(
                        DeclaredShape::IndexedArray | DeclaredShape::AssociativeArray,
                    ),
                    _,
                ) => {
                    self.assign(
                        ShellValueLiteral::Array(ArrayLiteral(vec![])),
                        AssignmentMode::Replace,
                    )?;
                }
                // If we're appending a scalar to a declared-but-unset variable,
                // then start with the empty string. This will result in the
                // right thing happening, even in treat-as-integer cases.
                (ShellValue::Unset(_), ShellValueLiteral::Scalar(_)) => {
                    self.assign(
                        ShellValueLiteral::Scalar(String::new()),
                        AssignmentMode::Replace,
                    )?;
                }
                // If we're trying to append an array to a string, we first
                // promote the string to be an array with the string being
                // present at index 0.
                (ShellValue::String(_), ShellValueLiteral::Array(_)) => {
                    self.convert_to_indexed_array()?;
                }
                _ => (),
            }

            let treat_as_int = self.is_treated_as_integer();
            let update_transform = self.get_update_transform();

            match &mut self.value {
                ShellValue::String(base) => match value {
                    ShellValueLiteral::Scalar(suffix) => {
                        if treat_as_int {
                            let int_value = base.parse::<i64>().unwrap_or(0)
                                + suffix.parse::<i64>().unwrap_or(0);
                            base.clear();
                            base.push_str(int_value.to_string().as_str());
                        } else {
                            base.push_str(suffix.as_str());
                            Self::apply_update_transform(base, update_transform);
                        }
                        Ok(())
                    }
                    ShellValueLiteral::Array(_) => {
                        // This case was already handled (see above).
                        Ok(())
                    }
                },
                ShellValue::IndexedArray(existing_values) => match value {
                    ShellValueLiteral::Scalar(new_value) => {
                        self.assign_at_index(String::from("0"), new_value, mode)
                    }
                    ShellValueLiteral::Array(new_values) => {
                        ShellValue::update_indexed_array_from_literals(existing_values, new_values);
                        Ok(())
                    }
                },
                ShellValue::AssociativeArray(existing_values) => match value {
                    ShellValueLiteral::Scalar(new_value) => {
                        self.assign_at_index(String::from("0"), new_value, mode)
                    }
                    ShellValueLiteral::Array(new_values) => {
                        ShellValue::update_associative_array_from_literals(
                            existing_values,
                            new_values,
                        )
                    }
                },
                ShellValue::Unset(_) => unreachable!("covered in conversion above"),
                // TODO(dynamic): implement appending to dynamic vars
                ShellValue::Dynamic {
                    getter: _,
                    setter: _,
                } => Ok(()),
            }
        } else {
            match (&self.value, value) {
                // If we're updating an array value with a string, then treat it
                // as an update to just the "0"-indexed element of the array.
                (
                    ShellValue::IndexedArray(_)
                    | ShellValue::AssociativeArray(_)
                    | ShellValue::Unset(
                        DeclaredShape::AssociativeArray | DeclaredShape::IndexedArray,
                    ),
                    ShellValueLiteral::Scalar(s),
                ) => self.assign_at_index(String::from("0"), s, AssignmentMode::Replace),

                // If we're updating an indexed array value with an array, then
                // preserve the array type. We also default to using an indexed
                // array if we are assigning an array to a previously
                // string-holding variable.
                (
                    ShellValue::IndexedArray(_)
                    | ShellValue::Unset(DeclaredShape::IndexedArray | DeclaredShape::Untyped)
                    | ShellValue::String(_)
                    | ShellValue::Dynamic {
                        getter: _,
                        setter: _,
                    },
                    ShellValueLiteral::Array(literal_values),
                ) => {
                    self.value = ShellValue::indexed_array_from_literals(literal_values);
                    Ok(())
                }

                // If we're updating an associative array value with an array,
                // then preserve the array type.
                (
                    ShellValue::AssociativeArray(_)
                    | ShellValue::Unset(DeclaredShape::AssociativeArray),
                    ShellValueLiteral::Array(literal_values),
                ) => {
                    self.value = ShellValue::associative_array_from_literals(literal_values)?;
                    Ok(())
                }

                // Handle updates to dynamic values; for now we just drop them.
                // TODO(dynamic): Allow updates to dynamic values
                (
                    ShellValue::Dynamic {
                        getter: _,
                        setter: _,
                    },
                    _,
                ) => Ok(()),

                // Assign a scalar value to a scalar or unset (and untyped)
                // variable.
                (ShellValue::String(_) | ShellValue::Unset(_), ShellValueLiteral::Scalar(s)) => {
                    self.value = ShellValue::String(s);
                    Ok(())
                }
            }
        }
    }

    /// Assign the given value to the variable at the given index, conditionally
    /// appending to the preexisting value present at that element within
    /// the value.
    ///
    /// # Arguments
    ///
    /// * `array_index` - The index at which to assign the value.
    /// * `value` - The value to assign to the variable at the given index.
    /// * `mode` - Whether the value replaces or extends the element's value.
    ///
    /// # Errors
    ///
    /// * [`error::Failure::ArrayIndexOutOfRange`] if the variable is an indexed
    ///   array and `array_index` is negative and reaches before the first
    ///   element.
    /// * [`error::Failure::Unimplemented`] if the variable holds a dynamic
    ///   value.
    pub fn assign_at_index(
        &mut self,
        array_index: String,
        value: String,
        mode: AssignmentMode,
    ) -> Result<(), error::Error> {
        match &self.value {
            ShellValue::Unset(_) => {
                self.assign(
                    ShellValueLiteral::Array(ArrayLiteral(vec![])),
                    AssignmentMode::Replace,
                )?;
            }
            ShellValue::String(_) => {
                self.convert_to_indexed_array()?;
            }
            ShellValue::AssociativeArray(_)
            | ShellValue::IndexedArray(_)
            | ShellValue::Dynamic {
                getter: _,
                setter: _,
            } => (),
        }

        let treat_as_int = self.is_treated_as_integer();
        let value = self.convert_value_str_for_assignment(value);

        match &mut self.value {
            ShellValue::IndexedArray(arr) => {
                let key = get_key_for_indexed_array(arr, array_index.as_str())?;

                if mode == AssignmentMode::Append {
                    let existing_value = arr.get(&key).map_or("", |v| v.as_str());

                    let mut new_value;
                    if treat_as_int {
                        new_value = (existing_value.parse::<i64>().unwrap_or(0)
                            + value.parse::<i64>().unwrap_or(0))
                        .to_string();
                    } else {
                        new_value = existing_value.to_owned();
                        new_value.push_str(value.as_str());
                    }

                    arr.insert(key, new_value);
                } else {
                    arr.insert(key, value);
                }

                Ok(())
            }
            ShellValue::AssociativeArray(arr) => {
                if mode == AssignmentMode::Append {
                    let existing_value = arr.get(array_index.as_str()).map_or("", |v| v.as_str());

                    let mut new_value;
                    if treat_as_int {
                        new_value = (existing_value.parse::<i64>().unwrap_or(0)
                            + value.parse::<i64>().unwrap_or(0))
                        .to_string();
                    } else {
                        new_value = existing_value.to_owned();
                        new_value.push_str(value.as_str());
                    }

                    arr.insert(array_index, new_value.clone());
                } else {
                    arr.insert(array_index, value);
                }
                Ok(())
            }
            ShellValue::Unset(_)
            | ShellValue::String(_)
            | ShellValue::Dynamic {
                getter: _,
                setter: _,
            } => {
                tracing::error!("assigning to index {array_index} of {:?}", self.value);
                error::unimp("assigning to index of non-array variable")
            }
        }
    }

    fn convert_value_literal_for_assignment(&self, value: ShellValueLiteral) -> ShellValueLiteral {
        match value {
            ShellValueLiteral::Scalar(s) => {
                ShellValueLiteral::Scalar(self.convert_value_str_for_assignment(s))
            }
            ShellValueLiteral::Array(literals) => ShellValueLiteral::Array(ArrayLiteral(
                literals
                    .0
                    .into_iter()
                    .map(|(k, v)| (k, self.convert_value_str_for_assignment(v)))
                    .collect(),
            )),
        }
    }

    fn convert_value_str_for_assignment(&self, mut s: String) -> String {
        if self.is_treated_as_integer() {
            return s.parse::<i64>().unwrap_or(0).to_string();
        }
        Self::apply_update_transform(&mut s, self.get_update_transform());
        s
    }

    fn apply_update_transform(s: &mut String, update_transform: ShellVariableUpdateTransform) {
        match update_transform {
            ShellVariableUpdateTransform::None => (),
            ShellVariableUpdateTransform::Lowercase => *s = (*s).to_lowercase(),
            ShellVariableUpdateTransform::Uppercase => *s = (*s).to_uppercase(),
            ShellVariableUpdateTransform::Capitalize => {
                // Only the first character is capitalized, not each word's.
                *s = s.to_lowercase();
                if let Some(c) = s.chars().next() {
                    s.replace_range(0..c.len_utf8(), &c.to_uppercase().to_string());
                }
            }
        }
    }

    /// Tries to unset the value stored at the given index in the variable.
    /// Returns whether or not a value was unset.
    ///
    /// # Arguments
    ///
    /// * `index` - The index at which to unset the value.
    ///
    /// # Errors
    ///
    /// * [`error::Failure::NotArray`] if the variable is a string, or is unset
    ///   without an array type.
    /// * [`error::Failure::ArrayIndexOutOfRange`] if the variable is an indexed
    ///   array and `index` is negative and reaches before the first element.
    pub fn unset_index(&mut self, index: &str) -> Result<bool, error::Error> {
        match &mut self.value {
            ShellValue::Unset(ty) => match ty {
                DeclaredShape::Untyped => Err(error::Failure::NotArray.into()),
                DeclaredShape::AssociativeArray | DeclaredShape::IndexedArray => Ok(false),
            },
            ShellValue::String(_) => Err(error::Failure::NotArray.into()),
            ShellValue::AssociativeArray(values) => Ok(values.remove(index).is_some()),
            ShellValue::IndexedArray(values) => {
                let key = get_key_for_indexed_array(values, index)?;
                Ok(values.remove(&key).is_some())
            }
            ShellValue::Dynamic {
                getter: _,
                setter: _,
            } => Ok(false),
        }
    }
}
