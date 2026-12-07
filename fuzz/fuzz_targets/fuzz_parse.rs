#![no_main]
#![expect(missing_docs, reason = "a fuzz target is not a library API")]
#![expect(
    clippy::unwrap_used,
    reason = "a fuzz target reports a failure by panicking"
)]

use std::process::Command;
use std::sync::LazyLock;
use std::time::Duration;

use anyhow::Result;
use libfuzzer_sys::fuzz_target;
use tokio::runtime::Runtime;

static TOKIO_RT: LazyLock<Runtime> = LazyLock::new(|| Runtime::new().unwrap());

static SHELL_TEMPLATE: LazyLock<shrub_core::Shell> = LazyLock::new(|| {
    TOKIO_RT
        .block_on(
            shrub_core::Shell::builder()
                .profile(shrub_core::ProfileLoadBehavior::Skip)
                .rc(shrub_core::RcLoadBehavior::Skip)
                .build(),
        )
        .unwrap()
});

fn parse(shell: &shrub_core::Shell, input: String) -> Result<()> {
    const DEFAULT_TIMEOUT_IN_SECONDS: u64 = 15;

    //
    // Instantiate a shrub shell with defaults, then try to parse the input.
    //
    let our_parse_result = shell.parse_string(input.clone());

    //
    // Now run it under 'bash -n -t' as a crude way to see if it's at least
    // valid syntax.
    //
    let mut oracle_cmd = Command::new("bash");
    oracle_cmd
        .arg("--noprofile")
        .arg("--norc")
        .arg("-O")
        .arg("extglob")
        .arg("-n")
        .arg("-t");

    let mut oracle_cmd = assert_cmd::Command::from_std(oracle_cmd);

    oracle_cmd.timeout(Duration::from_secs(DEFAULT_TIMEOUT_IN_SECONDS));

    let mut input = input;
    input.push('\n');
    oracle_cmd.write_stdin(input.as_bytes());

    let oracle_result = oracle_cmd.output()?;

    //
    // Compare results.
    //
    if our_parse_result.is_ok() == oracle_result.status.success() {
        Ok(())
    } else {
        Err(anyhow::anyhow!(
            "Mismatched parse results: {oracle_result:?} vs {our_parse_result:?}"
        ))
    }
}

fuzz_target!(|input: String| {
    // Ignore known problematic cases without actually running them.
    if input.is_empty()
        || input.contains(|c: char| c.is_ascii_control() || !c.is_ascii()) // non-ascii chars (or control sequences)
        || input.contains('!') // history expansions
        || (input.contains('[') && !input.contains(']')) // ???
        || input.contains("<<") // weirdness with here docs
        || input.ends_with('\\') // unterminated trailing escape char?
        || input.contains("|&")
    // unimplemented bash-ism
    {
        return;
    }

    parse(&SHELL_TEMPLATE, input).unwrap();
});
