use std::iter;

use anyhow::Result;

use super::*;

fn sprintf_via_uucore(
    format_string: &str,
    args: impl Iterator<Item = impl Into<OsString>>,
) -> Result<String> {
    let mut result = vec![];
    format_via_uucore(format_string, args, &mut result)?;

    Ok(String::from_utf8(result)?)
}

#[test]
fn test_basic_sprintf() -> Result<()> {
    assert_eq!(sprintf_via_uucore("%s", iter::once(&"xyz"))?, "xyz");
    assert_eq!(sprintf_via_uucore(r"%d\n", iter::once(&"1"))?, "1\n");

    Ok(())
}

#[test]
fn test_sprintf_without_args() -> Result<()> {
    let empty: [&str; 0] = [];

    assert_eq!(sprintf_via_uucore("xyz", empty.iter())?, "xyz");
    assert_eq!(sprintf_via_uucore("%s|", empty.iter())?, "|");

    Ok(())
}

#[test]
fn test_sprintf_with_cycles() -> Result<()> {
    assert_eq!(sprintf_via_uucore("%s|", ["x", "y"].iter())?, "x|y|");

    Ok(())
}
