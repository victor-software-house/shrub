//! Example of instantiating a shell and calling a shell function in it.

use std::iter;

use anyhow::Result;
use indoc::indoc;
use shrub_core::openfiles;
use shrub_core::openfiles::OpenFiles;
use tokio::runtime::Builder;

async fn instantiate_shell() -> Result<shrub_core::Shell> {
    let shell = shrub_core::Shell::builder().build().await?;
    Ok(shell)
}

async fn define_func(shell: &mut shrub_core::Shell) -> Result<()> {
    let script = indoc! {r#"
        hello() { echo "Hello, world: $@"; return 42; }
    "#};

    let result = shell
        .run_string(
            script,
            &shrub_core::SourceOrigin::default(),
            &shell.default_exec_params(),
        )
        .await?;

    eprintln!("[Function definition result: {}]", result.is_success());

    Ok(())
}

/// Calls the function with its standard output discarded.
async fn run_func(shell: &mut shrub_core::Shell) -> Result<()> {
    let mut params = shell.default_exec_params();
    params.set_fd(OpenFiles::STDOUT_FD, openfiles::null()?);

    let result = shell
        .invoke_function("hello", iter::once("arg"), params)
        .await?;

    eprintln!(
        "[Function invocation result: {}]",
        u8::from(result.exit_code)
    );

    Ok(())
}

async fn run() -> Result<()> {
    let mut shell = instantiate_shell().await?;

    define_func(&mut shell).await?;

    for (name, _) in shell.funcs().iter() {
        eprintln!("[Found function: {name}]");
    }

    run_func(&mut shell).await?;

    Ok(())
}

fn main() -> Result<()> {
    // Construct a runtime for us to run async code on.
    let rt = Builder::new_multi_thread().enable_all().build()?;

    rt.block_on(run())?;

    Ok(())
}
