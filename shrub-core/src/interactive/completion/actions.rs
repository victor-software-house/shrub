//! Completion actions and the candidates each one generates.

use itertools::Itertools;
use strum::IntoEnumIterator;

use super::files::{FileFilter, get_file_completions};
use super::lookup::{command_completions, extend_matching};
use super::{Context, Spec, SpecCandidates};
use crate::sys::{self, users};
use crate::{Shell, error, extensions, interfaces, jobs, namedoptions, trace_categories, traps};

/// Type of action to take to generate completion candidates. Each one's name
/// (e.g. `arrayvar`) is what `complete -A` takes.
#[derive(
    Clone,
    Copy,
    Debug,
    Eq,
    PartialEq,
    strum_macros::EnumIter,
    strum_macros::EnumMessage,
    strum_macros::EnumString,
    strum_macros::IntoStaticStr,
)]
#[strum(serialize_all = "lowercase")]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CompleteAction {
    /// Complete with valid aliases.
    Alias,
    /// Complete with names of array shell variables.
    ArrayVar,
    /// Complete with names of key bindings.
    Binding,
    /// Complete with names of shell builtins.
    Builtin,
    /// Complete with names of executable commands.
    Command,
    /// Complete with directory names.
    Directory,
    /// Complete with names of disabled shell builtins.
    Disabled,
    /// Complete with names of enabled shell builtins.
    Enabled,
    /// Complete with names of exported shell variables.
    Export,
    /// Complete with filenames.
    File,
    /// Complete with names of shell functions.
    Function,
    /// Complete with valid user groups.
    Group,
    /// Complete with names of valid shell help topics.
    HelpTopic,
    /// Complete with the system's hostname(s).
    HostName,
    /// Complete with the command names of shell-managed jobs.
    Job,
    /// Complete with valid shell keywords.
    Keyword,
    /// Complete with the command names of running shell-managed jobs.
    Running,
    /// Complete with names of system services.
    Service,
    /// Complete with the names of options settable via set -o.
    SetOpt,
    /// Complete with the names of options settable via shopt.
    ShOpt,
    /// Complete with the names of trappable signals.
    Signal,
    /// Complete with the command names of stopped shell-managed jobs.
    Stopped,
    /// Complete with valid usernames.
    User,
    /// Complete with names of shell variables.
    Variable,
}

impl Spec {
    /// Generates the candidates of this spec's actions.
    #[expect(clippy::too_many_lines, reason = "a flat match over the actions")]
    pub(super) async fn generate_action_completions(
        &self,
        shell: &Shell<impl extensions::ShellExtensions>,
        context: &Context<'_>,
    ) -> Result<SpecCandidates, error::Error> {
        let prefix = context.word;
        let mut candidates = Vec::new();
        let mut file_names = false;

        for action in &self.actions {
            let c = &mut candidates;
            match action {
                // Aliases and functions are stored unordered; bash enumerates
                // them sorted by name.
                CompleteAction::Alias => {
                    extend_matching(c, shell.aliases().keys().sorted(), prefix);
                }
                CompleteAction::ArrayVar => extend_matching(
                    c,
                    shell
                        .env()
                        .iter()
                        .filter(|(_, var)| var.value().is_array())
                        .map(|(name, _)| name),
                    prefix,
                ),
                CompleteAction::Binding => extend_matching(
                    c,
                    interfaces::InputFunction::iter().map(<&'static str>::from),
                    prefix,
                ),
                // For now, we only have help topics for built-in commands.
                CompleteAction::Builtin | CompleteAction::HelpTopic => {
                    extend_matching(c, shell.builtins().keys(), prefix);
                }
                CompleteAction::Command => c.extend(command_completions(shell, prefix)),
                CompleteAction::Directory => {
                    let dirs =
                        get_file_completions(shell, context.word, FileFilter::Directories).await;
                    file_names |= !dirs.is_empty();
                    c.extend(dirs);
                }
                CompleteAction::Disabled => extend_matching(
                    c,
                    shell
                        .builtins()
                        .iter()
                        .filter(|(_, registration)| registration.disabled)
                        .map(|(name, _)| name),
                    prefix,
                ),
                CompleteAction::Enabled => extend_matching(
                    c,
                    shell
                        .builtins()
                        .iter()
                        .filter(|(_, registration)| !registration.disabled)
                        .map(|(name, _)| name),
                    prefix,
                ),
                CompleteAction::Export => extend_matching(
                    c,
                    shell
                        .env()
                        .iter()
                        .filter(|(_, var)| var.is_exported())
                        .map(|(name, _)| name),
                    prefix,
                ),
                CompleteAction::File => {
                    file_names = true;
                    c.extend(get_file_completions(shell, context.word, FileFilter::All).await);
                }
                CompleteAction::Function => extend_matching(
                    c,
                    shell.funcs().iter().map(|(name, _)| name).sorted(),
                    prefix,
                ),
                CompleteAction::Group => extend_matching(c, users::get_all_groups()?, prefix),
                // N.B. We only retrieve one hostname.
                CompleteAction::HostName => extend_matching(
                    c,
                    sys::network::get_hostname()
                        .ok()
                        .map(|name| name.to_string_lossy().into_owned()),
                    prefix,
                ),
                CompleteAction::Job => extend_matching(
                    c,
                    shell.jobs().jobs.iter().map(jobs::Job::command_name),
                    prefix,
                ),
                CompleteAction::Keyword => extend_matching(c, shell.get_keywords(), prefix),
                CompleteAction::Running => extend_matching(
                    c,
                    shell
                        .jobs()
                        .jobs
                        .iter()
                        .filter(|job| matches!(job.state, jobs::JobState::Running))
                        .map(jobs::Job::command_name),
                    prefix,
                ),
                CompleteAction::Service => {
                    tracing::debug!(target: trace_categories::COMPLETION, "unimplemented: complete -A service");
                }
                CompleteAction::SetOpt => extend_matching(
                    c,
                    namedoptions::options(namedoptions::OptionNamespace::SetO)
                        .iter()
                        .map(|option| option.name),
                    prefix,
                ),
                CompleteAction::ShOpt => extend_matching(
                    c,
                    namedoptions::options(namedoptions::OptionNamespace::Shopt)
                        .iter()
                        .map(|option| option.name),
                    prefix,
                ),
                CompleteAction::Signal => extend_matching(
                    c,
                    traps::TrapSignal::iterator().map(traps::TrapSignal::as_str),
                    prefix,
                ),
                CompleteAction::Stopped => extend_matching(
                    c,
                    shell
                        .jobs()
                        .jobs
                        .iter()
                        .filter(|job| matches!(job.state, jobs::JobState::Stopped))
                        .map(jobs::Job::command_name),
                    prefix,
                ),
                CompleteAction::User => extend_matching(c, users::get_all_users()?, prefix),
                CompleteAction::Variable => {
                    extend_matching(c, shell.env().iter().map(|(name, _)| name), prefix);
                }
            }
        }

        Ok(SpecCandidates {
            candidates,
            file_names,
        })
    }
}
