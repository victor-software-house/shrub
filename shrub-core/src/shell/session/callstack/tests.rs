use std::iter;

use super::*;

/// Guards pop nothing -- not even part of what they entered -- if what ran
/// in them left the call stack or variable scopes out of balance (as a
/// buggy builtin could).
#[tokio::test]
async fn guards_pop_nothing_when_out_of_balance() -> Result<(), error::Error> {
    let mut shell = crate::Shell::builder()
        .profile(crate::ProfileLoadBehavior::Skip)
        .rc(crate::RcLoadBehavior::Skip)
        .build()
        .await?;
    let params = shell.default_exec_params();
    shell
        .run_string("f() { :; }", &crate::SourceOrigin::default(), &params)
        .await?;
    let f = shell
        .funcs()
        .get("f")
        .cloned()
        .ok_or_else(|| error::Failure::FunctionNotFound("f".into()))?;
    let frames = shell.call_stack.depth();
    let scopes = shell.env.scope_depth();

    // A function whose scope has another left on top of it.
    let mut function = shell.enter_function("f", &f, iter::empty())?;
    function.env_mut().push_scope(env::EnvironmentScope::Local);
    drop(function);
    assert_eq!(shell.call_stack.depth(), frames + 1);
    assert_eq!(shell.env.scope_depth(), scopes + 2);

    // A script whose frame was replaced by another.
    let mut script = shell.enter_script(
        callstack::ScriptInvocation::Source,
        &crate::SourceOrigin::default(),
        iter::empty(),
    );
    script.call_stack.pop();
    script.start_command_string_mode();
    drop(script);
    assert_eq!(shell.call_stack.depth(), frames + 2);

    Ok(())
}
