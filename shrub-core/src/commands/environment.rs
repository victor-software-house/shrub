//! The environment a spawned command runs with.

use std::collections::BTreeMap;
use std::ffi::OsString;

use super::ExecutionContext;
use crate::extensions::ShellExtensions;

/// The environment a command composed by [`super::compose_spawn`] runs with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandEnvironment {
    /// The shell's exported variables that are set and its exported functions,
    /// with `_` set to the command's path.
    Exported,
    /// No variables at all, as `exec -c` asks.
    Empty,
}

impl CommandEnvironment {
    /// Returns the variables that `command_name`, run in `context`, gets.
    pub(super) fn variables<SE: ShellExtensions>(
        self,
        context: &ExecutionContext<'_, SE>,
        command_name: &str,
    ) -> BTreeMap<OsString, OsString> {
        let mut env = BTreeMap::new();
        match self {
            Self::Exported => {
                for (k, v) in context.shell.env().iter_exported() {
                    // NOTE: To match bash behavior, we only include exported
                    // variables that are set (i.e., have a value).
                    // This means a variable that shows up in
                    // `declare -p` but has no *set* value will be omitted.
                    if v.value().is_set() {
                        env.insert(
                            OsString::from(k.as_str()),
                            OsString::from(v.value().to_cow_str(context.shell).as_ref()),
                        );
                    }
                }
                // Set _ to the resolved command path for external commands.
                env.insert(OsString::from("_"), OsString::from(command_name));

                // Add in exported functions.
                for (func_name, registration) in context.shell.funcs().iter() {
                    if registration.is_exported() {
                        env.insert(
                            OsString::from(std::format!("BASH_FUNC_{func_name}%%")),
                            OsString::from(std::format!("() {}", registration.definition().body)),
                        );
                    }
                }
            }
            Self::Empty => {}
        }
        env
    }
}
