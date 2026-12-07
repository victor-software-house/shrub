//! Assigning `read`'s input to variables, split into fields by `IFS`.

use std::collections::VecDeque;
use std::mem;

use itertools::Itertools;
use shrub_core::{env, variables};

/// How `read` divides its input into fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FieldSplitting {
    /// Splits the input at the characters of `IFS`.
    Ifs,
    /// Keeps the whole input as one field, as `-N` does.
    Whole,
}

/// Assigns read input to shell variables based on the specified options.
///
/// This handles three modes:
/// - Array mode (`-a`): Split input by IFS and assign to array elements
/// - Named variables: Split input by IFS and assign to each variable, with
///   remainder to last
/// - Default (`REPLY`): Assign entire input line to the `REPLY` variable
pub(super) fn assign_input_to_variables(
    shell: &mut shrub_core::Shell<impl shrub_core::ShellExtensions>,
    input_line: Option<&str>,
    ifs: &str,
    field_splitting: FieldSplitting,
    array_variable: Option<&str>,
    variable_names: &[String],
) -> Result<(), shrub_core::Error> {
    if let Some(array_variable) = array_variable {
        let literal_fields = build_array_fields(input_line, ifs, field_splitting);
        shell.env_mut().update_or_add(
            array_variable,
            variables::ShellValueLiteral::Array(variables::ArrayLiteral(literal_fields)),
            |_| Ok(()),
            env::EnvironmentLookup::Anywhere,
            env::EnvironmentScope::Global,
        )?;
    } else if !variable_names.is_empty() {
        assign_to_named_variables(shell, input_line, ifs, field_splitting, variable_names)?;
    } else {
        shell.env_mut().update_or_add(
            "REPLY",
            variables::ShellValueLiteral::Scalar(input_line.unwrap_or_default().to_owned()),
            |_| Ok(()),
            env::EnvironmentLookup::Anywhere,
            env::EnvironmentScope::Global,
        )?;
    }
    Ok(())
}

/// Assigns split fields to named variables.
///
/// Fields are assigned one per variable, with any remaining fields joined by
/// space and assigned to the last variable. If there are more variables than
/// fields, the extra variables are set to empty strings.
fn assign_to_named_variables(
    shell: &mut shrub_core::Shell<impl shrub_core::ShellExtensions>,
    input_line: Option<&str>,
    ifs: &str,
    field_splitting: FieldSplitting,
    variable_names: &[String],
) -> Result<(), shrub_core::Error> {
    let mut fields = build_variable_fields(input_line, ifs, field_splitting, variable_names.len());

    for (i, name) in variable_names.iter().enumerate() {
        let is_last = i == variable_names.len() - 1;

        let value = if fields.is_empty() {
            String::new()
        } else if is_last {
            // Last variable gets all remaining fields joined by space.
            mem::take(&mut fields).into_iter().join(" ")
        } else {
            fields.pop_front().unwrap_or_default()
        };

        shell.env_mut().update_or_add(
            name,
            variables::ShellValueLiteral::Scalar(value),
            |_| Ok(()),
            env::EnvironmentLookup::Anywhere,
            env::EnvironmentScope::Global,
        )?;

        if is_last {
            break;
        }
    }
    Ok(())
}

/// Builds array field values from input, divided as `field_splitting` says.
pub(super) fn build_array_fields(
    input_line: Option<&str>,
    ifs: &str,
    field_splitting: FieldSplitting,
) -> Vec<(Option<String>, String)> {
    match (input_line, field_splitting) {
        (Some(line), FieldSplitting::Whole) => {
            // With -N, don't split - put entire input as single element.
            vec![(None, line.to_string())]
        }
        (Some(line), FieldSplitting::Ifs) => {
            let fields: VecDeque<_> = split_line_by_ifs(ifs, line, None /* max_fields */);
            fields.into_iter().map(|f| (None, f)).collect()
        }
        (None, FieldSplitting::Ifs | FieldSplitting::Whole) => vec![],
    }
}

/// Builds field values from input for assignment to named variables.
pub(super) fn build_variable_fields(
    input_line: Option<&str>,
    ifs: &str,
    field_splitting: FieldSplitting,
    num_variables: usize,
) -> VecDeque<String> {
    match (input_line, field_splitting) {
        (Some(line), FieldSplitting::Whole) => {
            // With -N, don't split - put entire input in first variable.
            VecDeque::from([line.to_string()])
        }
        (Some(line), FieldSplitting::Ifs) => split_line_by_ifs(ifs, line, Some(num_variables)),
        (None, FieldSplitting::Ifs | FieldSplitting::Whole) => VecDeque::new(),
    }
}

/// Splits a line by IFS (Internal Field Separator) according to shell rules.
///
/// Shell IFS splitting has special rules:
/// - Whitespace IFS chars (space, tab, newline) are "IFS whitespace"
/// - Leading/trailing IFS whitespace is trimmed from the input
/// - Consecutive IFS whitespace chars act as a single delimiter
/// - Non-whitespace IFS chars each act as individual delimiters
/// - Trailing non-whitespace delimiter does NOT create an empty final field
///
/// # Arguments
/// * `ifs` - The IFS string (typically " \t\n")
/// * `line` - The input line to split
/// * `max_fields` - Optional limit on number of fields (for `read var1 var2`)
pub(super) fn split_line_by_ifs(
    ifs: &str,
    line: &str,
    max_fields: Option<usize>,
) -> VecDeque<String> {
    let ifs_chars: Vec<char> = ifs.chars().collect();

    // Helper to check if a char is IFS whitespace (space, tab, or newline AND
    // in IFS).
    let is_ifs_whitespace =
        |c: char| -> bool { (c == ' ' || c == '\t' || c == '\n') && ifs_chars.contains(&c) };

    // Trim leading/trailing IFS whitespace from the input.
    let trimmed_line = line.trim_matches(&is_ifs_whitespace);
    if trimmed_line.is_empty() {
        return VecDeque::new();
    }

    let max_fields = max_fields.unwrap_or(usize::MAX);

    // State machine for splitting:
    // - `consuming_whitespace_run`: Currently skipping consecutive IFS
    //   whitespace
    // - `prev_was_non_ws_delim`: Previous char was a non-whitespace delimiter
    // - `collecting_remainder`: We've hit max_fields, collect everything into
    //   last field
    let mut fields = VecDeque::new();
    let mut current_field = String::new();
    let mut consuming_whitespace_run = false;
    let mut prev_was_non_ws_delim = false;
    let mut collecting_remainder = false;

    for c in trimmed_line.chars() {
        // Skip consecutive IFS whitespace (they act as single delimiter).
        if consuming_whitespace_run && is_ifs_whitespace(c) {
            continue;
        }
        consuming_whitespace_run = false;

        let is_delimiter = ifs_chars.contains(&c);
        let at_field_limit = fields.len() + 1 >= max_fields;

        if !at_field_limit && is_delimiter {
            // Normal case: delimiter ends current field, start new one.
            fields.push_back(mem::take(&mut current_field));
            consuming_whitespace_run = is_ifs_whitespace(c);
            prev_was_non_ws_delim = !consuming_whitespace_run;
        } else if at_field_limit && !collecting_remainder && is_delimiter {
            // At field limit but haven't started last field content yet.
            // Skip leading IFS whitespace for the final field.
            if is_ifs_whitespace(c) {
                consuming_whitespace_run = true;
            } else {
                // Non-whitespace delimiters at boundary: include in remainder.
                // e.g., "x::y" with IFS=":" and 2 vars gives ["x", ":y"]
                collecting_remainder = true;
                current_field.push(c);
            }
        } else {
            // Regular character: add to current field.
            collecting_remainder = at_field_limit;
            current_field.push(c);
            prev_was_non_ws_delim = false;
        }
    }

    // Finalize: push last field unless it's empty AND we ended with non-ws
    // delimiter. e.g., "a,b,c," with IFS="," gives ["a", "b", "c"], not
    // ["a", "b", "c", ""].
    if !current_field.is_empty() || !prev_was_non_ws_delim {
        fields.push_back(current_field);
    }

    fields
}
