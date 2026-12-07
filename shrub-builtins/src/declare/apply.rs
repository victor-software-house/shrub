//! Applying declarations to variables and functions.

use std::io::Write;
use std::sync::LazyLock;

use shrub_core::Failure;
use shrub_core::env::{self, EnvironmentLookup, EnvironmentScope};
use shrub_core::parser::ast;
use shrub_core::variables::{
    ArrayLiteral, AssignmentMode, DeclaredShape, ShellValue, ShellValueLiteral, ShellVariable,
    ShellVariableUpdateTransform,
};

use super::{DeclareCommand, DeclareVerb};

impl DeclareCommand {
    /// `declare -f` with attribute flags applies them to the named function
    /// rather than displaying it (e.g. `declare -ft name`, `declare -fx
    /// name`).
    fn apply_function_attributes(
        &self,
        context: &mut shrub_core::ExecutionContext<'_, impl shrub_core::ShellExtensions>,
        declaration: &shrub_core::CommandArg,
    ) -> bool {
        let func = match declaration {
            shrub_core::CommandArg::String(name) => context.shell.func_mut(name),
            shrub_core::CommandArg::Assignment(_) => None,
        };

        // As with display, bash reports failure without printing an error
        // message here.
        let Some(func) = func else {
            return false;
        };

        match self.make_exported.to_bool() {
            Some(true) => func.export(),
            Some(false) => func.unexport(),
            None => (),
        }

        // TODO(declare): function tracing (-t) isn't tracked; it's accepted
        // silently.
        true
    }

    pub(super) fn process_declaration(
        &self,
        context: &mut shrub_core::ExecutionContext<'_, impl shrub_core::ShellExtensions>,
        declaration: &shrub_core::CommandArg,
        verb: DeclareVerb,
    ) -> Result<bool, shrub_core::Error> {
        let create_var_local = matches!(verb, DeclareVerb::Local)
            || (matches!(verb, DeclareVerb::Declare)
                && context.shell.in_function()
                && !self.create_global);

        if (self.function_names_or_defs_only || self.function_names_only)
            && (self.make_traced.to_bool().is_some() || self.make_exported.to_bool().is_some())
        {
            return Ok(self.apply_function_attributes(context, declaration));
        }

        if self.function_names_or_defs_only || self.function_names_only {
            return self.try_display_declaration(context, declaration, verb);
        }

        // Extract the variable name and the initial value being assigned (if
        // any).
        let (name, assigned_index, initial_value, name_is_array, append) =
            Self::split_declaration(declaration)?;
        let mode = if append { AssignmentMode::Append } else { AssignmentMode::Replace };
        // An existing variable takes `name+=value`, or an explicit index, as an
        // append.
        let existing_mode = if assigned_index.is_some() { AssignmentMode::Append } else { mode };

        // Special-case: `local -`
        if name == "-" && matches!(verb, DeclareVerb::Local) {
            // TODO(local): `local -` allows shadowing the current `set` options
            // (i.e., $-), with subsequent updates getting discarded
            // when the current local scope is popped.
            tracing::warn!("not yet implemented: local -");
            return Ok(true);
        }

        // Make sure it's a valid name.
        if !env::valid_variable_name(name.as_str()) {
            writeln!(
                context.stderr(),
                "{}: {name}: not a valid variable name",
                context.command_name
            )?;
            return Ok(false);
        }

        // Figure out where we should look.
        let lookup = if create_var_local {
            EnvironmentLookup::OnlyInCurrent(EnvironmentScope::Local)
        } else {
            EnvironmentLookup::Anywhere
        };

        // `local -I x[=v]` / `declare -I` (bash 5.0+): the new local inherits
        // value and attributes from the nearest same-name variable in an
        // enclosing scope instead of starting unset; `+=` appends to the
        // inherited value. With no same-name variable anywhere, fall through
        // to ordinary creation.
        if self.locals_inherit_from_prev_scope && create_var_local {
            let inherited = context
                .shell
                .env()
                .get_using_policy(name.as_str(), EnvironmentLookup::Anywhere)
                .cloned();

            if let Some(mut var) = inherited {
                self.apply_attributes_before_update(&mut var)?;

                if let Some(initial_value) = initial_value {
                    var.assign(initial_value, existing_mode)?;
                }

                if context.shell.options().export_variables_on_modification
                    && !var.value().is_array()
                {
                    var.export();
                }

                self.apply_attributes_after_update(&mut var, verb)?;

                context
                    .shell
                    .env_mut()
                    .add(name, var, EnvironmentScope::Local)?;
                return Ok(true);
            }
        }

        // Look up the variable.
        if let Some(var) = context
            .shell
            .env_mut()
            .get_mut_using_policy(name.as_str(), lookup)
        {
            if self.make_associative_array.is_some() {
                var.convert_to_associative_array()?;
            }
            if self.make_indexed_array.is_some() {
                var.convert_to_indexed_array()?;
            }

            self.apply_attributes_before_update(var)?;

            if let Some(initial_value) = initial_value {
                var.assign(initial_value, existing_mode)?;
            }

            self.apply_attributes_after_update(var, verb)?;
        } else {
            let unset_type = if self.make_indexed_array.is_some() {
                DeclaredShape::IndexedArray
            } else if self.make_associative_array.is_some() {
                DeclaredShape::AssociativeArray
            } else if name_is_array {
                DeclaredShape::IndexedArray
            } else {
                DeclaredShape::Untyped
            };

            let mut var = ShellVariable::new(ShellValue::Unset(unset_type));

            self.apply_attributes_before_update(&mut var)?;

            if let Some(initial_value) = initial_value {
                var.assign(initial_value, mode)?;
            }

            if context.shell.options().export_variables_on_modification && !var.value().is_array() {
                var.export();
            }

            self.apply_attributes_after_update(&mut var, verb)?;

            let scope = if create_var_local {
                EnvironmentScope::Local
            } else {
                EnvironmentScope::Global
            };

            context.shell.env_mut().add(name, var, scope)?;
        }

        Ok(true)
    }

    #[expect(
        clippy::type_complexity,
        reason = "the tuple is destructured at once by the one caller"
    )]
    fn split_declaration(
        declaration: &shrub_core::CommandArg,
    ) -> Result<
        (
            String,
            Option<String>,
            Option<ShellValueLiteral>,
            bool,
            bool,
        ),
        shrub_core::Error,
    > {
        let name;
        let assigned_index;
        let initial_value;
        let name_is_array;
        let append;

        match declaration {
            shrub_core::CommandArg::String(s) => {
                // We need to handle the case of someone invoking `declare
                // array[index]`. In such case, we ignore the
                // index and treat it as a declaration of
                // the array.
                #[expect(clippy::unwrap_used, reason = "regex is valid and should not fail")]
                static ARRAY_AND_INDEX_RE: LazyLock<fancy_regex::Regex> =
                    LazyLock::new(|| fancy_regex::Regex::new(r"^(.*?)\[(.*?)\]$").unwrap());

                if let Some(captures) = ARRAY_AND_INDEX_RE.captures(s)? {
                    name = captures
                        .get(1)
                        .ok_or_else(|| Failure::InternalError("declaration parse error".into()))?
                        .as_str()
                        .to_owned();

                    assigned_index = captures.get(2).map(|m| m.as_str().to_owned());
                    name_is_array = true;
                } else {
                    name = s.clone();
                    assigned_index = None;
                    name_is_array = false;
                }
                initial_value = None;
                append = false;
            }
            shrub_core::CommandArg::Assignment(assignment) => {
                match &assignment.name {
                    ast::AssignmentName::VariableName(var_name) => {
                        name = var_name.to_owned();
                        assigned_index = None;
                    }
                    ast::AssignmentName::ArrayElementName(var_name, index) => {
                        if matches!(assignment.value, ast::AssignmentValue::Array(_)) {
                            return Err(Failure::AssigningListToArrayMember.into());
                        }

                        name = var_name.to_owned();
                        assigned_index = Some(index.to_owned());
                    }
                }

                append = assignment.append;

                match &assignment.value {
                    ast::AssignmentValue::Scalar(s) => {
                        if let Some(index) = &assigned_index {
                            initial_value = Some(ShellValueLiteral::Array(ArrayLiteral(vec![(
                                Some(index.to_owned()),
                                s.text.clone(),
                            )])));
                            name_is_array = true;
                        } else {
                            initial_value = Some(ShellValueLiteral::Scalar(s.text.clone()));
                            name_is_array = false;
                        }
                    }
                    ast::AssignmentValue::Array(a) => {
                        initial_value = Some(ShellValueLiteral::Array(ArrayLiteral(
                            a.iter()
                                .map(|(i, v)| (i.as_ref().map(|w| w.text.clone()), v.text.clone()))
                                .collect(),
                        )));
                        name_is_array = true;
                    }
                }
            }
        }

        Ok((name, assigned_index, initial_value, name_is_array, append))
    }

    #[expect(
        clippy::unnecessary_wraps,
        reason = "mirrors the fallible apply_attributes_after_update"
    )]
    const fn apply_attributes_before_update(
        &self,
        var: &mut ShellVariable,
    ) -> Result<(), shrub_core::Error> {
        if let Some(value) = self.make_integer.to_bool() {
            if value {
                var.treat_as_integer();
            } else {
                var.unset_treat_as_integer();
            }
        }
        if let Some(value) = self.capitalize_value_on_assignment.to_bool() {
            if value {
                var.set_update_transform(ShellVariableUpdateTransform::Capitalize);
            } else if matches!(
                var.get_update_transform(),
                ShellVariableUpdateTransform::Capitalize
            ) {
                var.set_update_transform(ShellVariableUpdateTransform::None);
            }
        }
        if let Some(value) = self.lowercase_value_on_assignment.to_bool() {
            if value {
                var.set_update_transform(ShellVariableUpdateTransform::Lowercase);
            } else if matches!(
                var.get_update_transform(),
                ShellVariableUpdateTransform::Lowercase
            ) {
                var.set_update_transform(ShellVariableUpdateTransform::None);
            }
        }
        if let Some(value) = self.make_nameref.to_bool() {
            if value {
                var.treat_as_nameref();
            } else {
                var.unset_treat_as_nameref();
            }
        }
        if let Some(value) = self.make_traced.to_bool() {
            if value {
                var.enable_trace();
            } else {
                var.disable_trace();
            }
        }
        if let Some(value) = self.uppercase_value_on_assignment.to_bool() {
            if value {
                var.set_update_transform(ShellVariableUpdateTransform::Uppercase);
            } else if matches!(
                var.get_update_transform(),
                ShellVariableUpdateTransform::Uppercase
            ) {
                var.set_update_transform(ShellVariableUpdateTransform::None);
            }
        }
        if let Some(value) = self.make_exported.to_bool() {
            if value {
                var.export();
            } else {
                var.unexport();
            }
        }

        Ok(())
    }

    fn apply_attributes_after_update(
        &self,
        var: &mut ShellVariable,
        verb: DeclareVerb,
    ) -> Result<(), shrub_core::Error> {
        if matches!(verb, DeclareVerb::Readonly) {
            var.set_readonly();
        } else if let Some(value) = self.make_readonly.to_bool() {
            if value {
                var.set_readonly();
            } else {
                var.unset_readonly()?;
            }
        }

        Ok(())
    }
}
