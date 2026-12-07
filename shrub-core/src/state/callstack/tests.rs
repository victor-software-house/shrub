use std::path::PathBuf;

use pretty_assertions::assert_matches;

use super::*;
use crate::SourceOrigin;

#[test]
fn test_call_stack_new() {
    let stack = CallStack::new();
    assert!(stack.is_empty());
    assert_eq!(stack.depth(), 0);
}

#[test]
fn test_call_stack_default() {
    let stack = CallStack::default();
    assert!(stack.is_empty());
    assert_eq!(stack.depth(), 0);
}

#[test]
fn test_call_stack_push_pop() {
    let mut stack = CallStack::new();

    stack.push_script(
        ScriptInvocation::Source,
        &SourceOrigin::from(PathBuf::from("script1.sh")),
        vec![],
    );
    assert!(!stack.is_empty());
    assert_eq!(stack.depth(), 1);

    stack.push_script(
        ScriptInvocation::Run,
        &SourceOrigin::from(PathBuf::from("script2.sh")),
        vec![],
    );
    assert_eq!(stack.depth(), 2);

    let frame = stack.pop().unwrap();
    assert_matches!(
        frame.origin,
        FrameOrigin::Script(ScriptCall {
            invocation: ScriptInvocation::Run,
            source_origin: SourceOrigin {
                source: file_path,
                start: _
            },
        }) if &file_path == "script2.sh"
    );
    assert_eq!(stack.depth(), 1);

    let frame = stack.pop().unwrap();
    assert_matches!(
        frame.origin,
        FrameOrigin::Script(ScriptCall {
            invocation: ScriptInvocation::Source,
            source_origin: SourceOrigin {
                source: file_path,
                start: _
            },
        }) if &file_path == "script1.sh"
    );
    assert_eq!(stack.depth(), 0);
    assert!(stack.is_empty());
}

#[test]
fn test_call_stack_pop_empty() {
    let mut stack = CallStack::new();
    assert!(stack.pop().is_none());
}

#[test]
fn test_in_sourced_script() {
    let mut stack = CallStack::new();
    assert!(!stack.in_sourced_script());

    stack.push_script(
        ScriptInvocation::Run,
        &SourceOrigin::from(PathBuf::from("script1.sh")),
        vec![],
    );
    assert!(!stack.in_sourced_script());

    stack.push_script(
        ScriptInvocation::Source,
        &SourceOrigin::from(PathBuf::from("script2.sh")),
        vec![],
    );
    assert!(stack.in_sourced_script());

    stack.pop();
    assert!(!stack.in_sourced_script());
}

#[test]
fn test_call_stack_iter() {
    let mut stack = CallStack::new();
    stack.push_script(
        ScriptInvocation::Source,
        &SourceOrigin::from(PathBuf::from("script1.sh")),
        vec![],
    );
    stack.push_script(
        ScriptInvocation::Run,
        &SourceOrigin::from(PathBuf::from("script2.sh")),
        vec![],
    );
    stack.push_script(
        ScriptInvocation::Source,
        &SourceOrigin::from(PathBuf::from("script3.sh")),
        vec![],
    );

    let frames: Vec<_> = stack.iter().collect();
    assert_eq!(frames.len(), 3);
    assert_matches!(&frames[0].origin, FrameOrigin::Script(ScriptCall { source_origin: SourceOrigin { source: file_path, start: _ }, invocation: _ }) if file_path == "script3.sh");
    assert_matches!(&frames[1].origin, FrameOrigin::Script(ScriptCall { source_origin: SourceOrigin { source: file_path, start: _ }, invocation: _ }) if file_path == "script2.sh");
    assert_matches!(&frames[2].origin, FrameOrigin::Script(ScriptCall { source_origin: SourceOrigin { source: file_path, start: _ }, invocation: _ }) if file_path == "script1.sh");
}
