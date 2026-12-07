//! Tests of parsing `HISTCONTROL`.

use super::*;

/// `HISTCONTROL` parses as bash reads it: `ignoreboth` is two values, and
/// unknown values, empty ones, and other cases are ignored.
#[test]
fn history_control_parses_like_bash() {
    use HistoryControl::{EraseDups, IgnoreDups, IgnoreSpace};
    let parse = |value| {
        HistoryControl::parse_list(value)
            .into_iter()
            .collect::<Vec<_>>()
    };

    assert_eq!(parse("ignoredups"), [IgnoreDups]);
    assert_eq!(parse("ignorespace"), [IgnoreSpace]);
    assert_eq!(parse("erasedups"), [EraseDups]);
    assert_eq!(parse("ignoreboth"), [IgnoreSpace, IgnoreDups]);
    assert_eq!(parse("erasedups:ignorespace"), [IgnoreSpace, EraseDups]);
    assert_eq!(parse("bogus::ignoredups:"), [IgnoreDups]);
    assert_eq!(parse("IGNOREDUPS"), []);
    assert_eq!(parse(""), []);
}
