//! The state each command leaves behind and the checks run between commands.

use std::borrow::Cow;

use shrub_parser::ast::Node;

use crate::env::EnvironmentLookup;
use crate::interactive::keywords::{self, ReservedWords};
use crate::shell::Shell;
use crate::variables::ShellVariable;
use crate::{ExecutionControlFlow, ExecutionResult, extensions};

impl<SE: extensions::ShellExtensions> Shell<SE> {
    /// Increments the interactive line offset in the shell by the indicated
    /// number of lines.
    ///
    /// # Arguments
    ///
    /// * `delta` - The number of lines to increment the current line offset by.
    pub fn increment_interactive_line_offset(&mut self, delta: usize) {
        self.call_stack.increment_current_line_offset(delta);
    }

    /// Updates the currently executing command in the shell.
    pub fn set_current_cmd(&mut self, cmd: &impl Node) {
        self.call_stack
            .set_current_pos(cmd.location().map(|span| span.start));
    }

    /// Updates the `$_` shell variable (last-argument of the previous simple
    /// command).
    ///
    /// Passes `Some(last_arg)` to record the last argument of the just-executed
    /// command, or `None` to clear `$_` (used for assignment-only statements,
    /// which bash treats as having no "last argument").
    ///
    /// The update is applied in-place so that attributes on `_` (notably
    /// `readonly`) are preserved: attempting to update a readonly `_` is a
    /// silent no-op, matching bash's observable stdout behavior.
    pub(crate) fn update_last_arg_variable(&mut self, last_arg: Option<String>) {
        // Bash refuses to update a readonly `_`, emitting an error to stderr
        // on each attempt. We silently skip the update here — the observable
        // stdout effect ($_ stays unchanged) matches bash; the missing stderr
        // diagnostics are harmless.
        if self
            .env
            .get_using_policy("_", EnvironmentLookup::Anywhere)
            .is_some_and(ShellVariable::is_readonly)
        {
            return;
        }

        // Replace the variable entirely (fresh, non-exported). This matches
        // bash, which never exports `_` — even under `set -a` — and always
        // clears any previously-set attributes (except readonly, handled
        // above).
        let value = last_arg.unwrap_or_default();
        let _ = self.env.set_global("_", ShellVariable::new(value));
    }

    /// Captures the state the last command left behind; see
    /// [`SavedCommandStatus`].
    pub fn save_command_status(&self) -> SavedCommandStatus {
        SavedCommandStatus {
            exit_status: self.last_exit_status,
            exit_status_change_count: self.last_exit_status_change_count,
            pipeline_statuses: self.last_pipeline_statuses.clone(),
            last_arg: self.env_str("_").map(Cow::into_owned),
        }
    }

    /// Reapplies a snapshot, exit-status change counter included. Consumes it;
    /// `clone` it to put the same one back more than once, e.g. between
    /// successive hook functions.
    ///
    /// # Arguments
    ///
    /// * `saved` - The snapshot to restore.
    pub fn restore_command_status(&mut self, saved: SavedCommandStatus) {
        self.last_pipeline_statuses = saved.pipeline_statuses;
        // Assigned directly rather than through `set_last_exit_status`, which
        // would bump the change counter we're about to put back.
        self.last_exit_status = saved.exit_status;
        self.last_exit_status_change_count = saved.exit_status_change_count;
        match saved.last_arg {
            Some(last_arg) => self.update_last_arg_variable(Some(last_arg)),
            // `_` was unset when the snapshot was taken, so put it back that
            // way. Unsetting a readonly `_` fails; ignore that, as
            // `update_last_arg_variable` does.
            None => _ = self.env.unset("_"),
        }
    }

    /// Applies errexit semantics to a result if enabled and appropriate.
    /// This should be called at "statement boundaries" where errexit should be
    /// checked.
    ///
    /// # Arguments
    ///
    /// * `result` - The execution result to potentially modify.
    pub const fn apply_errexit_if_enabled(&self, result: &mut ExecutionResult) {
        if self.options.exit_on_nonzero_command_exit
            && !result.is_success()
            && result.is_normal_flow()
        {
            result.next_control_flow = ExecutionControlFlow::ExitShell;
        }
    }

    /// Returns the keywords that are reserved by the shell, in the order bash
    /// lists them.
    pub(crate) fn get_keywords(&self) -> impl IntoIterator<Item = &'static str> {
        keywords::keywords(if self.options.sh_mode {
            ReservedWords::Sh
        } else {
            ReservedWords::Bash
        })
    }

    /// Checks if the given string is a keyword reserved in this shell.
    ///
    /// # Arguments
    ///
    /// * `s` - The string to check.
    pub fn is_keyword(&self, s: &str) -> bool {
        let words = if self.options.sh_mode { ReservedWords::Sh } else { ReservedWords::Bash };
        keywords::keywords(words).any(|keyword| keyword == s)
    }

    pub(crate) const fn last_exit_status_change_count(&self) -> usize {
        self.last_exit_status_change_count
    }
}

/// Snapshot of the state the last command left behind: `$?`, `PIPESTATUS`, and
/// `$_`.
///
/// Take one with [`Shell::save_command_status`] and put it back with
/// [`Shell::restore_command_status`] around anything the user didn't type -- a
/// shell hook, `PROMPT_COMMAND`, prompt expansion -- so it stays invisible to
/// the next command.
#[derive(Clone, Debug)]
pub struct SavedCommandStatus {
    exit_status: u8,
    exit_status_change_count: usize,
    pipeline_statuses: Vec<u8>,
    last_arg: Option<String>,
}
