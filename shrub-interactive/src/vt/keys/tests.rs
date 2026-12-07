use super::*;

#[expect(
    clippy::unnecessary_wraps,
    reason = "what's decoded is compared as an Option"
)]
fn plain(key: Key) -> Option<KeyStroke> {
    Some(KeyStroke::from(key))
}

fn with_alt(key: Key) -> Option<KeyStroke> {
    plain(key).map(|stroke| KeyStroke {
        alt: true,
        ..stroke
    })
}

fn with_control(key: Key) -> Option<KeyStroke> {
    plain(key).map(|stroke| KeyStroke {
        control: true,
        ..stroke
    })
}

fn with_alt_control(key: Key) -> Option<KeyStroke> {
    plain(key).map(|stroke| KeyStroke {
        alt: true,
        control: true,
        ..stroke
    })
}

fn ch(c: char) -> Option<KeyStroke> {
    plain(Key::Character(c))
}

fn keys(bytes: &[u8]) -> Vec<Option<KeyStroke>> {
    decode_all(bytes)
        .into_iter()
        .map(|key| key.stroke)
        .collect()
}

#[test]
fn decodes_characters_and_controls() {
    assert_eq!(
        keys("aé界\r\t\x7f\x01\x12".as_bytes()),
        [
            ch('a'),
            ch('é'),
            ch('界'),
            plain(Key::Enter),
            plain(Key::Tab),
            plain(Key::Backspace),
            Some(ctrl('a')),
            Some(ctrl('r')),
        ]
    );
}

#[test]
fn decodes_every_control_character_as_a_ctrl_key() {
    // Bytes that readline treats as Ctrl keys, rather than as other keys:
    // \C-h (0x08), \C-j (0x0a), and the controls past \C-z.
    assert_eq!(
        // ast-grep-ignore: no-escaped-newline -- a sequence of key bytes
        keys(b"\x08\n\x00\x1c\x1d\x1e\x1f"),
        [
            Some(ctrl('h')),
            Some(ctrl('j')),
            Some(ctrl('@')),
            Some(ctrl('\\')),
            Some(ctrl(']')),
            Some(ctrl('^')),
            Some(ctrl('_')),
        ]
    );
}

#[test]
fn decodes_escape_sequences() {
    assert_eq!(
        keys(b"\x1b[A\x1b[B\x1bOC\x1b[D\x1b[H\x1b[4~\x1b[3~\x1bb\x1b\x7f\x1b\x08"),
        [
            plain(Key::Up),
            plain(Key::Down),
            plain(Key::Right),
            plain(Key::Left),
            plain(Key::Home),
            plain(Key::End),
            plain(Key::Delete),
            Some(alt('b')),
            with_alt(Key::Backspace),
            with_alt_control(Key::Character('h')),
        ]
    );
}

#[test]
fn decodes_modified_cursor_and_function_keys() {
    assert_eq!(
        keys(b"\x1b[1;5C\x1b[1;3D\x1b[1;7A\x1b[1;2B\x1b[5;5~\x1b[Z\x1b[2~\x1b[6~"),
        [
            with_control(Key::Right),
            with_alt(Key::Left),
            with_alt_control(Key::Up),
            // Shift isn't something `bind` can express, so it's left out.
            plain(Key::Down),
            with_control(Key::PageUp),
            plain(Key::BackTab),
            plain(Key::Insert),
            plain(Key::PageDown),
        ]
    );
    assert_eq!(
        keys(b"\x1bOP\x1b[1;5Q\x1b[15~\x1b[24~\x1b[1~\x1b[7~\x1b[8~"),
        [
            plain(Key::F(1)),
            with_control(Key::F(2)),
            plain(Key::F(5)),
            plain(Key::F(12)),
            plain(Key::Home),
            plain(Key::Home),
            plain(Key::End),
        ]
    );
}

#[test]
fn decodes_every_application_mode_key() {
    assert_eq!(
        keys(b"\x1bOA\x1bOB\x1bOC\x1bOD\x1bOH\x1bOF\x1bOP\x1bOQ\x1bOR\x1bOS"),
        [
            plain(Key::Up),
            plain(Key::Down),
            plain(Key::Right),
            plain(Key::Left),
            plain(Key::Home),
            plain(Key::End),
            plain(Key::F(1)),
            plain(Key::F(2)),
            plain(Key::F(3)),
            plain(Key::F(4)),
        ]
    );
    assert_eq!(
        keys(b"\x1b[1;3R\x1b[1;5S\x1b[1X\x1b[99~"),
        [with_alt(Key::F(3)), with_control(Key::F(4)), None, None]
    );
}

#[test]
fn decodes_escape_then_any_key_as_that_key_with_alt() {
    assert_eq!(keys(b"\x1b\x1b"), [plain(Key::Escape), plain(Key::Escape)]);
    assert_eq!(keys(b"\x1b\x01"), [with_alt_control(Key::Character('a'))]);
    assert_eq!(keys("\x1bé".as_bytes()), [with_alt(Key::Character('é'))]);
    assert_eq!(keys(b"\x1b\r"), [with_alt(Key::Enter)]);
}

#[test]
fn consumes_unknown_sequences_whole() {
    assert_eq!(keys(b"\x1b[200~x\x1bOZy"), [None, ch('x'), None, ch('y')]);
}

#[test]
fn ends_a_control_sequence_at_a_byte_that_cant_be_in_one() {
    // `ESC [` then Enter is Alt-[ then Enter, not a sequence that swallows
    // Enter and whatever follows.
    assert_eq!(
        keys(b"\x1b[\rls"),
        [Some(alt('[')), plain(Key::Enter), ch('l'), ch('s')]
    );
    assert_eq!(keys(b"\x1bO\x01"), [Some(alt('O')), Some(ctrl('a'))]);
}

#[test]
fn waits_for_the_rest_of_an_escape_sequence_only_while_more_may_come() {
    for (bytes, alone) in [
        (&b"\x1b"[..], plain(Key::Escape)),
        (b"\x1b[", Some(alt('['))),
        (b"\x1b[1;", Some(alt('['))),
        (b"\x1bO", Some(alt('O'))),
    ] {
        assert_eq!(decode(bytes, Continuation::MayFollow), None, "{bytes:?}");
        assert_eq!(
            decode(bytes, Continuation::NoneExpected).map(|(key, _)| key),
            Some(alone),
            "{bytes:?}"
        );
    }
}

#[test]
fn replaces_bytes_that_arent_utf8() {
    // A stray continuation byte, a lead byte followed by something else,
    // and a byte that never starts a character.
    let replacement = ch(char::REPLACEMENT_CHARACTER);
    assert_eq!(
        keys(b"\x80a\xe7bc\xff"),
        [
            replacement.clone(),
            ch('a'),
            replacement.clone(),
            ch('b'),
            ch('c'),
            replacement
        ]
    );
    assert_eq!(keys("🦀".as_bytes()), [ch('🦀')]);
}

#[test]
fn replaces_overlong_and_surrogate_encodings() {
    // An overlong `/`, and an encoded surrogate: neither is UTF-8, so each
    // byte is replaced.
    let replaced = keys(b"\xc0\xaf\xed\xa0\x80x");
    assert_eq!(replaced.len(), 6);
    assert!(
        replaced
            .iter()
            .take(5)
            .all(|key| *key == ch(char::REPLACEMENT_CHARACTER))
    );
    assert_eq!(replaced.last(), Some(&ch('x')));
}

#[test]
fn doesnt_hold_back_a_key_after_a_stray_lead_byte() {
    // A lead byte of a 3-byte character, then a plain `a`: the `a` can't
    // continue the character, so it's decoded straight away.
    assert_eq!(
        decode(b"\xe7a", Continuation::MayFollow),
        Some((ch(char::REPLACEMENT_CHARACTER), 1))
    );
    // The start of a character that may yet be completed is held.
    assert_eq!(
        decode("界".as_bytes().get(..2).unwrap(), Continuation::MayFollow),
        None
    );
}

#[test]
fn encodes_keys_as_the_terminal_sends_them() {
    for (stroke, bytes) in [
        (ch('é'), "é".as_bytes()),
        (Some(ctrl('a')), b"\x01"),
        (Some(ctrl('?')), b"\x7f"),
        (Some(alt('b')), b"\x1bb"),
        (with_alt_control(Key::Character('a')), b"\x1b\x01"),
        (plain(Key::Enter), b"\r"),
        (plain(Key::Tab), b"\t"),
        (plain(Key::Backspace), b"\x7f"),
        (plain(Key::Escape), b"\x1b"),
        (plain(Key::Up), b"\x1b[A"),
        (with_control(Key::Left), b"\x1b[1;5D"),
        (with_alt(Key::Right), b"\x1b[1;3C"),
        (plain(Key::Home), b"\x1b[H"),
        (plain(Key::End), b"\x1b[F"),
        (plain(Key::Delete), b"\x1b[3~"),
        (with_control(Key::Delete), b"\x1b[3;5~"),
        (plain(Key::Insert), b"\x1b[2~"),
        (plain(Key::PageUp), b"\x1b[5~"),
        (plain(Key::PageDown), b"\x1b[6~"),
        (plain(Key::BackTab), b"\x1b[Z"),
        (plain(Key::F(1)), b"\x1bOP"),
        (with_control(Key::F(4)), b"\x1b[1;5S"),
        (plain(Key::F(5)), b"\x1b[15~"),
        (plain(Key::F(12)), b"\x1b[24~"),
        (plain(Key::F(13)), b""),
    ] {
        let stroke = stroke.unwrap();
        assert_eq!(encode(&stroke), bytes, "{stroke:?}");
    }
}

#[test]
fn decodes_what_it_encodes() {
    let named = [
        Key::Up,
        Key::Down,
        Key::Left,
        Key::Right,
        Key::Home,
        Key::End,
        Key::Delete,
        Key::Insert,
        Key::PageUp,
        Key::PageDown,
        Key::F(1),
        Key::F(4),
        Key::F(5),
        Key::F(10),
        Key::F(12),
    ];
    let mut strokes = vec![];
    for key in named {
        for (alt, control) in [(false, false), (true, false), (false, true), (true, true)] {
            strokes.push(KeyStroke {
                alt,
                control,
                shift: false,
                key: key.clone(),
            });
        }
    }
    strokes.extend([
        ctrl('x'),
        alt('x'),
        KeyStroke {
            alt: true,
            ..ctrl('x')
        },
        KeyStroke {
            alt: true,
            ..Key::Enter.into()
        },
        KeyStroke {
            alt: true,
            ..Key::Backspace.into()
        },
    ]);

    for stroke in strokes {
        assert_eq!(keys(&encode(&stroke)), [Some(stroke.clone())], "{stroke:?}");
    }
}
