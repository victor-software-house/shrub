//! The `compopt` builtin, which sets the options of completion specs.

use std::collections::HashMap;
use std::io::Write;

use clap::Parser;
use shrub_core::completion::{self, CompleteOption, Spec, SpecName, SpecialSpec};
use shrub_core::{ExecutionExitCode, ExecutionResult, builtins};

use super::name_parser;

/// Set programmable command completion options.
#[derive(Parser)]
pub(crate) struct CompOptCommand {
    /// Update the default completion settings.
    #[arg(short = 'D')]
    update_default: bool,

    /// Update the completion settings for empty lines.
    #[arg(short = 'E')]
    update_empty: bool,

    /// Update the completion settings for the initial word of the input line.
    #[arg(short = 'I')]
    update_initial_word: bool,

    /// Enable the specified option for selected completion scenarios.
    #[arg(short = 'o', value_name = "OPT", value_parser = name_parser::<CompleteOption>())]
    enabled_options: Vec<CompleteOption>,
    #[arg(long = "+o", hide = true, value_parser = name_parser::<CompleteOption>())]
    disabled_options: Vec<CompleteOption>,

    /// If specified, scopes updates to completions of the named commands.
    names: Vec<String>,
}

impl builtins::Command for CompOptCommand {
    type Error = shrub_core::Error;

    fn takes_plus_options() -> bool {
        true
    }

    async fn execute<SE: shrub_core::ShellExtensions>(
        &self,
        context: shrub_core::ExecutionContext<'_, SE>,
    ) -> Result<ExecutionResult, Self::Error> {
        // Like bash, an option given with both `-o` and `+o` is disabled,
        // whatever their order.
        let mut options =
            HashMap::with_capacity(self.disabled_options.len() + self.enabled_options.len());
        for option in &self.enabled_options {
            options.insert(*option, true);
        }
        for option in &self.disabled_options {
            options.insert(*option, false);
        }

        if !self.names.is_empty()
            && (self.update_default || self.update_empty || self.update_initial_word)
        {
            writeln!(
                context.stderr(),
                "compopt: cannot specify names with -D, -E, or -I"
            )?;
            return Ok(ExecutionExitCode::InvalidUsage.into());
        }

        // -D, -E, and -I select a special spec, which, like bash, messages name
        // by bash's name for it.
        let special = [
            (self.update_default, SpecialSpec::Default),
            (self.update_empty, SpecialSpec::EmptyLine),
            (self.update_initial_word, SpecialSpec::InitialWord),
        ]
        .into_iter()
        .find_map(|(selected, special)| selected.then_some(special));
        let names: Vec<SpecName<'_>> = special.map_or_else(
            || {
                self.names
                    .iter()
                    .map(|name| SpecName::parse(name))
                    .collect()
            },
            |special| vec![SpecName::Special(special)],
        );

        if !names.is_empty() {
            // Like bash, a spec that doesn't exist is an error, rather than
            // being created.
            let mut result = ExecutionResult::success();
            for name in names {
                if let Some(spec) = context.shell.completion_config_mut().get_mut(name) {
                    Self::set_options_for_spec(spec, &options);
                } else {
                    writeln!(
                        context.stderr(),
                        "compopt: {}: no completion specification",
                        name.as_str()
                    )?;
                    result = ExecutionResult::general_error();
                }
            }
            return Ok(result);
        }

        // With no names, apply to the completion in progress, if there is one.
        let Some(in_progress_options) = context.shell.in_progress_completion_options_mut() else {
            writeln!(
                context.stderr(),
                "compopt: not currently executing completion function"
            )?;
            return Ok(ExecutionResult::general_error());
        };
        Self::set_options(in_progress_options, &options);

        Ok(ExecutionResult::success())
    }
}

impl CompOptCommand {
    fn set_options_for_spec<'a, I>(spec: &mut Spec, options: I)
    where
        I: IntoIterator<Item = (&'a CompleteOption, &'a bool)>,
    {
        Self::set_options(&mut spec.options, options);
    }

    fn set_options<'a, I>(target_options: &mut completion::GenerationOptions, options: I)
    where
        I: IntoIterator<Item = (&'a CompleteOption, &'a bool)>,
    {
        for (option, value) in options {
            target_options.set(*option, *value);
        }
    }
}
