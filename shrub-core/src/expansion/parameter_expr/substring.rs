//! Substring expansion, `${name:offset:length}`.

use std::cmp::min;

use shrub_parser::ast::UnexpandedArithmeticExpr;
use shrub_parser::word::{Parameter, SpecialParameter};

use crate::arithmetic::ExpandAndEvaluate;
use crate::expansion::WordExpander;
use crate::expansion::parameter::Indirection;
use crate::expansion::pieces::{Expansion, ExpansionPiece, ParameterState, WordField};
use crate::{error, extensions};

impl<SE: extensions::ShellExtensions> WordExpander<'_, SE> {
    /// Expands `${name:offset}` and `${name:offset:length}`.
    pub(crate) async fn expand_substring(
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
