use rstest::rstest;

use super::*;

type Pieces = Vec<Vec<ExpansionPiece>>;

fn s(text: &str) -> ExpansionPiece {
    ExpansionPiece::Splittable(text.into())
}

fn u(text: &str) -> ExpansionPiece {
    ExpansionPiece::Unsplittable(text.into())
}

fn l(text: &str) -> ExpansionPiece {
    ExpansionPiece::UnquotedLiteral(text.into())
}

/// An empty list element that another element follows.
const fn e_followed() -> ExpansionPiece {
    ExpansionPiece::EmptyListElement {
        has_following: true,
    }
}

/// An empty list element that ends its list.
const fn e_last() -> ExpansionPiece {
    ExpansionPiece::EmptyListElement {
        has_following: false,
    }
}

fn split(ifs: &str, fields: Pieces) -> Pieces {
    let expansion = Expansion {
        fields: fields.into_iter().map(WordField).collect(),
        ..Expansion::default()
    };
    split_fields(ifs, expansion)
        .into_iter()
        .map(|field| field.0)
        .collect()
}

/// Every expectation was checked against bash.
#[rstest]
// Whitespace collapses and is dropped at either end.
#[case::whitespace_collapses_and_trims(
    " \t\n",
    vec![vec![s("  a \t b\n")]],
    &[vec![s("a")], vec![s("b")]]
)]
// Non-whitespace delimiters keep the empty fields between them.
#[case::delimiter_splits(":", vec![vec![s("a:b")]], &[vec![s("a")], vec![s("b")]])]
#[case::adjacent_delimiters_keep_empty_field(
    ":",
    vec![vec![s("a::b")]],
    &[vec![s("a")], vec![], vec![s("b")]]
)]
// A leading delimiter leaves an empty field; a trailing one does
// not.
#[case::leading_delimiter_leaves_empty_field(":", vec![vec![s(":a")]], &[vec![], vec![s("a")]])]
#[case::trailing_delimiter_leaves_none(":", vec![vec![s("a:")]], &[vec![s("a")]])]
#[case::lone_delimiter(":", vec![vec![s(":")]], &[vec![]])]
#[case::two_delimiters(":", vec![vec![s("::")]], &[vec![], vec![]])]
// Whitespace next to a delimiter joins its run.
#[case::whitespace_joins_delimiter_run(
    ": ",
    vec![vec![s("a : b")]],
    &[vec![s("a")], vec![s("b")]]
)]
#[case::whitespace_around_adjacent_delimiters(
    ": ",
    vec![vec![s("a :: b")]],
    &[vec![s("a")], vec![], vec![s("b")]]
)]
#[case::whitespace_before_leading_delimiter(": ", vec![vec![s(" :a")]], &[vec![], vec![s("a")]])]
#[case::whitespace_after_leading_delimiter(": ", vec![vec![s(": a")]], &[vec![], vec![s("a")]])]
#[case::leading_delimiters_around_whitespace(
    ": ",
    vec![vec![s(":  :a")]],
    &[vec![], vec![], vec![s("a")]]
)]
#[case::whitespace_after_trailing_delimiter(": ", vec![vec![s("a: ")]], &[vec![s("a")]])]
// The word's own literal text is never split; it joins whatever
// field is open, and a delimiter that closed the previous field
// keeps it out.
#[case::literal_text_is_not_split(":", vec![vec![l("a:b")]], &[vec![l("a:b")]])]
#[case::literal_joins_open_field(
    ":",
    vec![vec![s("1:2"), l(":3")]],
    &[vec![s("1")], vec![s("2"), l(":3")]]
)]
#[case::closed_field_keeps_literal_out(
    ":",
    vec![vec![s("1:"), l(":3")]],
    &[vec![s("1")], vec![l(":3")]]
)]
// Quoted text is never split and keeps its own piece.
#[case::quoted_text_is_not_split(
    ":",
    vec![vec![u("a:b"), s(":c")]],
    &[vec![u("a:b")], vec![s("c")]]
)]
#[case::quoted_text_joins_following_text(
    ":",
    vec![vec![u("a:b"), s("c")]],
    &[vec![u("a:b"), s("c")]]
)]
#[case::empty_quoted_text(":", vec![vec![u("")]], &[vec![u("")]])]
#[case::empty_quoted_field_after_field(
    ":",
    vec![vec![u("A")], vec![u("")]],
    &[vec![u("A")], vec![u("")]]
)]
// A delimiter run may span two splittable pieces of one field...
#[case::delimiter_run_spans_pieces(
    ":",
    vec![vec![s("1:"), s(":4")]],
    &[vec![s("1")], vec![], vec![s("4")]]
)]
// ...but never two incoming fields.
#[case::delimiter_run_stops_at_field(
    ":",
    vec![vec![s("a:b")], vec![s("c::d")]],
    &[
        vec![s("a")],
        vec![s("b")],
        vec![s("c")],
        vec![],
        vec![s("d")],
    ]
)]
// An empty unquoted expansion yields nothing.
#[case::empty_unquoted_expansion(":", vec![vec![s("")]], &[])]
// Empty IFS disables splitting.
#[case::empty_ifs_disables_splitting("", vec![vec![s("a b")]], &[vec![s("a b")]])]
// The C-locale whitespace set is honored; Unicode spaces are
// ordinary delimiters.
#[case::carriage_return_is_whitespace(
    "\r",
    vec![vec![s("a\rb\r\rc")]],
    &[vec![s("a")], vec![s("b")], vec![s("c")]]
)]
#[case::unicode_space_is_not_whitespace(
    "\u{a0}",
    vec![vec![s("a\u{a0}\u{a0}b")]],
    &[vec![s("a")], vec![], vec![s("b")]]
)]
fn splits_like_bash(
    #[case] ifs: &str,
    #[case] input: Pieces,
    #[case] expected: &[Vec<ExpansionPiece>],
) {
    assert_eq!(split(ifs, input), expected);
}

#[test]
fn preserves_non_trailing_empty_list_elements_with_hard_ifs() {
    assert_eq!(
        split(":", vec![vec![e_followed()], vec![s("2")]]),
        vec![vec![], vec![s("2")]]
    );
    assert_eq!(
        split(":", vec![vec![s("2")], vec![e_last()]]),
        vec![vec![s("2")]]
    );
    assert_eq!(
        split(" ", vec![vec![e_followed()], vec![s("2")]]),
        vec![vec![s("2")]]
    );
}
