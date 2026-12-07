use interfaces::KeyBindings as _;

use super::*;

fn ctrl(c: char) -> KeyStroke {
    KeyStroke {
        control: true,
        ..Key::Character(c).into()
    }
}

/// Returns the keys a terminal sends as `bytes`.
fn typed(bytes: &[u8]) -> Vec<Keypress> {
    keys::decode_all(bytes)
        .into_iter()
        .map(|key| Keypress {
            from_macro: false,
            ..key
        })
        .collect()
}

fn command(command: &str) -> KeyAction {
    KeyAction::ShellCommand(command.into())
}

fn bound_command(command: &str) -> Lookup {
    Lookup {
        bound: Some(Binding::Command(command.into())),
        prefix: false,
    }
}

fn unbound() -> Lookup {
    Lookup::default()
}

#[test]
fn starts_with_readline_emacs_bindings() {
    let bindings = VtKeyBindings::default();
    assert_eq!(
        bindings.lookup(&typed(b"\x01")).bound,
        Some(Binding::Function(InputFunction::BeginningOfLine))
    );
    assert_eq!(
        bindings.lookup(&typed(b"\x1b[1;5D")).bound,
        Some(Binding::Function(InputFunction::BackwardWord))
    );
    // `bind` sees them as it sees any other bindings.
    assert_eq!(
        bindings
            .get_current()
            .get(&KeySequence::Strokes(vec![ctrl('r')])),
        Some(&KeyAction::DoInputFunction(
            InputFunction::ReverseSearchHistory
        ))
    );
    // A plain character isn't bound; it inserts itself.
    assert_eq!(bindings.lookup(&typed(b"a")), unbound());
}

#[test]
fn finds_bindings_of_keys_as_strokes_or_bytes() -> Result<(), io::Error> {
    let mut bindings = VtKeyBindings::default();
    bindings.bind(KeySequence::Strokes(vec![ctrl('x')]), command("search"))?;
    bindings.bind(
        KeySequence::Bytes(vec![b"\x1b[A".to_vec()]),
        KeyAction::DoInputFunction(InputFunction::AcceptLine),
    )?;

    assert_eq!(bindings.lookup(&typed(b"\x18")), bound_command("search"));
    assert_eq!(
        bindings.lookup(&typed(b"\x1b[A")).bound,
        Some(Binding::Function(InputFunction::AcceptLine))
    );
    // The same key, sent differently, is the default binding's.
    assert_eq!(
        bindings.lookup(&typed(b"\x1bOA")).bound,
        Some(Binding::Function(InputFunction::PreviousHistory))
    );

    Ok(())
}

#[test]
fn binds_keys_that_send_the_same_bytes_as_others() -> Result<(), io::Error> {
    // `bind` records \C-i, \C-m, and \C-? as Ctrl strokes, but terminals
    // send them as Tab, Enter, and Backspace; and \C-h is 0x08.
    let mut bindings = VtKeyBindings::default();
    for (c, name) in [
        ('i', "tab"),
        ('m', "enter"),
        ('?', "rubout"),
        ('h', "ctrl-h"),
    ] {
        bindings.bind(KeySequence::Strokes(vec![ctrl(c)]), command(name))?;
    }
    for (bytes, name) in [
        (&b"\t"[..], "tab"),
        (b"\r", "enter"),
        (b"\x7f", "rubout"),
        (b"\x08", "ctrl-h"),
    ] {
        assert_eq!(
            bindings.lookup(&typed(bytes)),
            bound_command(name),
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn binds_keys_beyond_the_editing_keys() -> Result<(), io::Error> {
    let mut bindings = VtKeyBindings::default();
    let keys = [
        (ctrl(']'), &b"\x1d"[..]),
        (ctrl('_'), b"\x1f"),
        (ctrl('@'), b"\x00"),
        (Key::BackTab.into(), b"\x1b[Z"),
        (Key::PageUp.into(), b"\x1b[5~"),
        (Key::Insert.into(), b"\x1b[2~"),
        (Key::F(5).into(), b"\x1b[15~"),
    ];
    for (index, (stroke, _)) in keys.iter().enumerate() {
        bindings.bind(
            KeySequence::Strokes(vec![stroke.clone()]),
            command(&index.to_string()),
        )?;
    }
    for (index, (stroke, bytes)) in keys.iter().enumerate() {
        assert_eq!(
            bindings.lookup(&typed(bytes)),
            bound_command(&index.to_string()),
            "{stroke:?}"
        );
    }
    Ok(())
}

#[test]
fn uses_the_latest_of_a_binding_and_a_macro() -> Result<(), io::Error> {
    let mut bindings = VtKeyBindings::default();
    let ctrl_o = KeySequence::Strokes(vec![ctrl('o')]);

    bindings.bind(ctrl_o.clone(), command("cmd"))?;
    bindings.define_macro(ctrl_o.clone(), KeySequence::Bytes(vec![b"zz".to_vec()]))?;
    assert_eq!(
        bindings.lookup(&typed(b"\x0f")).bound,
        Some(Binding::Macro(b"zz".to_vec()))
    );
    assert!(!bindings.get_current().contains_key(&ctrl_o));

    bindings.bind(ctrl_o, command("again"))?;
    assert_eq!(bindings.lookup(&typed(b"\x0f")), bound_command("again"));
    assert!(bindings.get_macros().is_empty());

    // A later binding of a key that sends the same bytes wins too.
    bindings.bind(KeySequence::Strokes(vec![ctrl('i')]), command("tab"))?;
    assert_eq!(bindings.lookup(&typed(b"\t")), bound_command("tab"));
    bindings.bind(
        KeySequence::Strokes(vec![Key::Tab.into()]),
        KeyAction::DoInputFunction(InputFunction::Complete),
    )?;
    assert_eq!(
        bindings.lookup(&typed(b"\t")).bound,
        Some(Binding::Function(InputFunction::Complete))
    );

    Ok(())
}

#[test]
fn unbinds_defaults_too() {
    let mut bindings = VtKeyBindings::default();
    assert!(bindings.try_unbind(KeySequence::Strokes(vec![ctrl('a')])));
    assert!(!bindings.try_unbind(KeySequence::Strokes(vec![ctrl('a')])));
    assert_eq!(bindings.lookup(&typed(b"\x01")), unbound());
}

#[test]
fn rebinds_and_unbinds_a_key_however_its_written() -> Result<(), io::Error> {
    // Enter is bound by default; \C-m is another way to write it.
    let mut bindings = VtKeyBindings::default();
    let ctrl_m = KeySequence::Strokes(vec![ctrl('m')]);
    bindings.bind(ctrl_m.clone(), command("enter"))?;
    assert!(
        !bindings
            .get_current()
            .contains_key(&KeySequence::Strokes(vec![Key::Enter.into()]))
    );

    assert!(bindings.try_unbind(ctrl_m));
    assert_eq!(bindings.lookup(&typed(b"\r")), unbound());

    // Up can be sent other ways too, so binding one of them leaves the
    // rest.
    bindings.bind(KeySequence::Bytes(vec![b"\x1b[A".to_vec()]), command("up"))?;
    assert_eq!(
        bindings.lookup(&typed(b"\x1bOA")).bound,
        Some(Binding::Function(InputFunction::PreviousHistory))
    );
    Ok(())
}

#[test]
fn keeps_bindings_and_macros_for_bind() -> Result<(), io::Error> {
    let mut bindings = VtKeyBindings::default();
    let ctrl_x = KeySequence::Strokes(vec![ctrl('x')]);
    let up = KeySequence::Bytes(vec![b"\x1b[A".to_vec()]);

    bindings.bind(ctrl_x.clone(), command("cmd"))?;
    bindings.bind(up, command("cmd"))?;
    bindings.define_macro(KeySequence::Strokes(vec![ctrl('o')]), ctrl_x.clone())?;

    assert_eq!(bindings.get_current().get(&ctrl_x), Some(&command("cmd")));
    assert_eq!(bindings.get_untranslated(b"\x1b[A"), Some(&command("cmd")));
    assert_eq!(bindings.get_untranslated(b"\x1b[B"), None);
    assert_eq!(
        bindings.get_macros(),
        HashMap::from([(KeySequence::Strokes(vec![ctrl('o')]), ctrl_x)])
    );
    Ok(())
}

#[test]
fn finds_sequences_and_macros() -> Result<(), io::Error> {
    let mut bindings = VtKeyBindings::default();
    // As atuin's bash integration binds them.
    let chained = KeySequence::Bytes(vec![
        vec![0x18],
        vec![0x1f],
        b"A".to_vec(),
        b"1".to_vec(),
        vec![0x07],
    ]);
    bindings.bind(chained.clone(), command("widget"))?;
    bindings.define_macro(KeySequence::Strokes(vec![ctrl('r')]), chained)?;

    assert_eq!(
        bindings.lookup(&typed(b"\x12")).bound,
        Some(Binding::Macro(b"\x18\x1fA1\x07".to_vec()))
    );
    assert_eq!(
        bindings.lookup(&typed(b"\x18\x1f")),
        Lookup {
            bound: None,
            prefix: true
        }
    );
    assert_eq!(
        bindings.lookup(&typed(b"\x18\x1fA1\x07")),
        bound_command("widget")
    );
    assert_eq!(bindings.lookup(&typed(b"\x18e")), unbound());
    Ok(())
}

#[test]
fn reports_keys_both_bound_and_starting_a_longer_sequence() -> Result<(), io::Error> {
    let mut bindings = VtKeyBindings::default();
    bindings.bind(KeySequence::Strokes(vec![ctrl('x')]), command("short"))?;
    bindings.bind(
        KeySequence::Strokes(vec![ctrl('x'), ctrl('e')]),
        command("long"),
    )?;
    assert_eq!(
        bindings.lookup(&typed(b"\x18")),
        Lookup {
            bound: Some(Binding::Command("short".into())),
            prefix: true
        }
    );
    assert_eq!(bindings.lookup(&typed(b"\x18\x05")), bound_command("long"));
    // More keys than a sequence has don't match it.
    assert_eq!(bindings.lookup(&typed(b"\x18\x05a")), unbound());
    Ok(())
}

#[test]
fn ignores_sequences_of_actions() -> Result<(), io::Error> {
    let mut bindings = VtKeyBindings::default();
    bindings.bind(
        KeySequence::Strokes(vec![ctrl('x')]),
        KeyAction::Sequence(vec![command("cmd")]),
    )?;
    assert_eq!(bindings.lookup(&typed(b"\x18")), unbound());
    Ok(())
}

#[test]
fn expands_macros_to_the_bytes_a_terminal_sends() {
    assert_eq!(
        sequence_bytes(&KeySequence::Strokes(vec![ctrl('a'), Key::Home.into()])),
        b"\x01\x1b[H"
    );
    assert_eq!(
        sequence_bytes(&KeySequence::Bytes(vec![b"\x18".to_vec(), b"e".to_vec()])),
        b"\x18e"
    );
}
