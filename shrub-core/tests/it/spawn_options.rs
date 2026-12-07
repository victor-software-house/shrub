//! Integration tests for `SpawnOptions`: the guard held across each spawn,
//! the observer that sees each external process the shell starts, and the
//! file each child writes `0` to before its program runs, which an embedder
//! points at a cgroup's `cgroup.procs`.
//!
//! The join file here is a plain file, so the tests run without a cgroup and
//! on every Unix: what they check is that the child writes `0` to it after the
//! fork and before the program, and that a child that cannot write it never
//! runs its program. `shrub-core` alone has no builtins, so every command in
//! these scripts is an external program. The open-file limit tests read the
//! child's limit with `ulimit -n`, the process limit tests read the child's
//! `/proc/self/limits` on Linux, and the process count tests use plain files
//! in place of `pids.current`.

#![cfg(unix)]
#![expect(clippy::panic_in_result_fn, reason = "assertions in fallible tests")]
use anyhow::Result;
use shrub_core::options::SpawnOptions;

mod cgroup_join;
mod process_counts;
mod resource_limits;
mod spawn_hooks;

async fn new_shell(spawn: SpawnOptions) -> Result<shrub_core::Shell> {
    let mut shell = shrub_core::Shell::builder()
        .do_not_inherit_env(true)
        .skip_well_known_vars(true)
        .kill_external_commands_on_drop(true)
        .build()
        .await?;
    shell.options_mut().spawn = spawn;
    Ok(shell)
}

async fn run(shell: &mut shrub_core::Shell, script: &str) -> Result<shrub_core::ExecutionResult> {
    let params = shell.default_exec_params();
    Ok(shell
        .run_string(script, &shrub_core::SourceOrigin::default(), &params)
        .await?)
}
