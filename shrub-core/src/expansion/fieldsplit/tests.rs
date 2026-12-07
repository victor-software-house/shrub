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

#[test]
fn splits_like_bash() {
    // (IFS, input fields, expected fields). Every expectation was checked
    // against bash.
    let cases: Vec<(&str, Pieces, Pieces)> = vec![
        // Whitespace collapses and is dropped at either end.
        (
            " \t\n",
            vec![vec![s("  a \t b\n")]],
            vec![vec![s("a")], vec![s("b")]],
        ),
        // Non-whitespace delimiters keep the empty fields between them.
        (":", vec![vec![s("a:b")]], vec![vec![s("a")], vec![s("b")]]),
        (
            ":",
            vec![vec![s("a::b")]],
            vec![vec![s("a")], vec![], vec![s("b")]],
        ),
        // A leading delimiter leaves an empty field; a trailing one does
        // not.
        (":", vec![vec![s(":a")]], vec![vec![], vec![s("a")]]),
        (":", vec![vec![s("a:")]], vec![vec![s("a")]]),
        (":", vec![vec![s(":")]], vec![vec![]]),
        (":", vec![vec![s("::")]], vec![vec![], vec![]]),
        // Whitespace next to a delimiter joins its run.
        (
            ": ",
            vec![vec![s("a : b")]],
            vec![vec![s("a")], vec![s("b")]],
        ),
        (
            ": ",
            vec![vec![s("a :: b")]],
            vec![vec![s("a")], vec![], vec![s("b")]],
        ),
        (": ", vec![vec![s(" :a")]], vec![vec![], vec![s("a")]]),
        (": ", vec![vec![s(": a")]], vec![vec![], vec![s("a")]]),
        (
            ": ",
            vec![vec![s(":  :a")]],
            vec![vec![], vec![], vec![s("a")]],
        ),
        (": ", vec![vec![s("a: ")]], vec![vec![s("a")]]),
        // The word's own literal text is never split; it joins whatever
        // field is open, and a delimiter that closed the previous field
        // keeps it out.
        (":", vec![vec![l("a:b")]], vec![vec![l("a:b")]]),
        (
            ":",
            vec![vec![s("1:2"), l(":3")]],
            vec![vec![s("1")], vec![s("2"), l(":3")]],
        ),
        (
            ":",
            vec![vec![s("1:"), l(":3")]],
            vec![vec![s("1")], vec![l(":3")]],
        ),
        // Quoted text is never split and keeps its own piece.
        (
            ":",
            vec![vec![u("a:b"), s(":c")]],
            vec![vec![u("a:b")], vec![s("c")]],
        ),
        (
            ":",
            vec![vec![u("a:b"), s("c")]],
            vec![vec![u("a:b"), s("c")]],
        ),
        (":", vec![vec![u("")]], vec![vec![u("")]]),
        (
            ":",
            vec![vec![u("A")], vec![u("")]],
            vec![vec![u("A")], vec![u("")]],
        ),
        // A delimiter run may span two splittable pieces of one field...
        (
            ":",
            vec![vec![s("1:"), s(":4")]],
            vec![vec![s("1")], vec![], vec![s("4")]],
        ),
        // ...but never two incoming fields.
        (
            ":",
            vec![vec![s("a:b")], vec![s("c::d")]],
            vec![
                vec![s("a")],
                vec![s("b")],
                vec![s("c")],
                vec![],
                vec![s("d")],
            ],
        ),
        // An empty unquoted expansion yields nothing.
        (":", vec![vec![s("")]], vec![]),
        // Empty IFS disables splitting.
        ("", vec![vec![s("a b")]], vec![vec![s("a b")]]),
        // The C-locale whitespace set is honored; Unicode spaces are
        // ordinary delimiters.
        (
            "\r",
            vec![vec![s("a\rb\r\rc")]],
            vec![vec![s("a")], vec![s("b")], vec![s("c")]],
        ),
        (
            "\u{a0}",
            vec![vec![s("a\u{a0}\u{a0}b")]],
            vec![vec![s("a")], vec![], vec![s("b")]],
        ),
    ];

    for (ifs, input, expected) in cases {
        let actual = split(ifs, input.clone());
        assert_eq!(actual, expected, "ifs={ifs:?} input={input:?}");
    }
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
