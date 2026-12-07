use ctl_fixture::suite;

use super::*;

/// A directory carries the execute bit on Unix, so it must not be mistaken
/// for a command; an executable later in the search order takes its
/// place.
#[test]
fn directory_is_not_a_command() {
    let suite = suite!();
    let scratch = suite.scenario("path");
    let first = scratch.join("first");
    let second = scratch.join("second");
    scratch.dir("first/prog");
    scratch.file("second/prog", "");

    let paths = [first.as_path(), second.as_path()];

    // The plain (non-executable) file wins over the directory, rather than
    // the directory being reported as the command.
    assert_eq!(resolve_command(paths, "prog"), Some(second.join("prog")));

    // ...and a directory is never yielded as an executable at all.
    assert_eq!(search_for_executable(paths.iter(), "prog").next(), None);
}

/// On Windows, `PATHEXT` resolution has to run before directories are
/// rejected: a `prog` directory must not keep `prog.bat` in the same
/// PATH entry from being found.
#[cfg(windows)] // ast-grep-ignore: platform-cfg-outside-sys -- PATHEXT is Windows-only
#[test]
fn same_named_directory_does_not_hide_a_pathext_match() {
    let suite = suite!();
    let scratch = suite.scenario("path");
    scratch.dir("prog");
    scratch.file("prog.bat", "@echo off\r\n");

    let paths = [scratch.path()];
    assert_resolves_to_bat(
        search_for_executable(paths.iter(), "prog")
            .next()
            .as_deref(),
    );
    assert_resolves_to_bat(resolve_command(paths, "prog").as_deref());
}

#[cfg(windows)] // ast-grep-ignore: platform-cfg-outside-sys -- PATHEXT is Windows-only
#[track_caller]
fn assert_resolves_to_bat(found: Option<&Path>) {
    assert!(
        found.is_some_and(|path| path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("bat"))),
        "unexpected resolution: {found:?}"
    );
}
