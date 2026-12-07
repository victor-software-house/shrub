//! The environment a spawned command runs with.

/// The environment a command composed by [`super::compose_spawn`] runs with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandEnvironment {
    /// The shell's exported variables that are set and its exported functions,
    /// with `_` set to the command's path.
    Exported,
    /// No variables at all, as `exec -c` asks.
    Empty,
}
