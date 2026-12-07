use pretty_assertions::{assert_eq, assert_matches};

use super::keys::BindableReadlineTarget;
use super::*;

#[test]
fn parse_example_key_sequence_and_readline_func() {
    let (key_seq, target) =
        parse_key_sequence_and_readline_target(r#""\C-a":beginning-of-line"#).unwrap();

    assert_eq!(
        key_seq,
        KeySequence::Strokes(vec![interfaces::KeyStroke {
            alt: false,
            control: true,
            shift: false,
            key: interfaces::Key::Character('a'),
        }])
    );

    assert_matches!(
        target,
        BindableReadlineTarget::Function(InputFunction::BeginningOfLine)
    );
}

#[test]
fn parse_escape_char_key_binding() {
    let (key_seq, target) =
        parse_key_sequence_and_readline_target(r#""\er":transpose-chars"#).unwrap();

    assert_eq!(
        key_seq,
        KeySequence::Strokes(vec![interfaces::KeyStroke {
            alt: true,
            control: false,
            shift: false,
            key: interfaces::Key::Character('r'),
        }])
    );

    assert_matches!(
        target,
        BindableReadlineTarget::Function(InputFunction::TransposeChars)
    );
}
