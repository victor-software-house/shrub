//! Keys: decoding them from the bytes a terminal sends, and encoding them back.

use std::collections::VecDeque;
use std::io::ErrorKind;
use std::time::Duration;
use std::{io, str};

use shrub_core::interfaces::{Key, KeyStroke};

use super::terminal::Terminal;

/// How long to wait for the rest of a key sequence: readline's default
/// `keyseq-timeout`.
pub(crate) const KEYSEQ_TIMEOUT: Duration = Duration::from_millis(500);

const ESC: u8 = 0x1b;

/// Whether more bytes of a key may be about to arrive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Continuation {
    /// More bytes may arrive, so the start of a key is held back until they
    /// do.
    MayFollow,
    /// No more bytes are expected, so the start of an escape sequence is taken
    /// to be keys of its own (e.g., a lone Escape is the Escape key).
    NoneExpected,
}

/// A key pressed at the terminal (or typed by a macro).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Keypress {
    /// The key, or `None` for a sequence this backend doesn't recognize.
    pub stroke: Option<KeyStroke>,
    /// The bytes it arrived as.
    pub bytes: Vec<u8>,
    /// Whether a macro typed it.
    pub from_macro: bool,
}

impl Keypress {
    /// Returns the char this key types, if it's a plain character key.
    pub(super) const fn typed_char(&self) -> Option<char> {
        match &self.stroke {
            Some(KeyStroke {
                alt: false,
                control: false,
                key: Key::Character(c),
                shift: _,
            }) => Some(*c),
            _ => None,
        }
    }

    /// Whether this is the Escape key on its own.
    pub(super) fn is_escape(&self) -> bool {
        self.stroke.as_ref() == Some(&KeyStroke::from(Key::Escape))
    }
}

/// Reads keys from a terminal. Bytes arrive in arbitrary chunks, so an escape
/// sequence or UTF-8 character may be split between them; the reader holds on
/// to an incomplete one until the rest arrives, waiting only briefly for the
/// rest of an escape sequence before taking what it has as keys of their own.
#[derive(Default)]
pub(crate) struct KeyReader {
    /// Bytes read but not yet decoded.
    pending: Vec<u8>,
    /// Keys to return before decoding any more (e.g., those a macro types).
    queued: VecDeque<Keypress>,
}

impl KeyReader {
    /// Returns the next key, waiting for one if need be; `None` at the end of
    /// input.
    pub(super) fn next(&mut self, terminal: &mut impl Terminal) -> io::Result<Option<Keypress>> {
        loop {
            if let Some(key) = self.queued.pop_front() {
                return Ok(Some(key));
            }
            if let Some(key) = self.decode(Continuation::MayFollow) {
                return Ok(Some(key));
            }

            // Part of a key sequence may have arrived without the rest. Wait a
            // little for it, as readline does, before taking what's
            // there on its own (e.g., a lone Escape as the Escape
            // key).
            if !self.pending.is_empty()
                && !terminal.wait_for_input(KEYSEQ_TIMEOUT)?
                && let Some(key) = self.decode(Continuation::NoneExpected)
            {
                return Ok(Some(key));
            }

            let mut bytes = [0; 256];
            let count = loop {
                match terminal.read(&mut bytes) {
                    Err(err) if err.kind() == ErrorKind::Interrupted => {}
                    result => break result?,
                }
            };
            if count == 0 {
                return Ok(self.decode(Continuation::NoneExpected));
            }
            self.pending
                .extend_from_slice(bytes.get(..count).unwrap_or_default());
        }
    }

    /// Returns the next key if it arrives within `timeout`.
    pub(super) fn next_within(
        &mut self,
        terminal: &mut impl Terminal,
        timeout: Duration,
    ) -> io::Result<Option<Keypress>> {
        if self.queued.is_empty() && self.pending.is_empty() && !terminal.wait_for_input(timeout)? {
            return Ok(None);
        }
        self.next(terminal)
    }

    /// Puts keys back, to be returned, in order, before any others.
    pub(super) fn push_front(&mut self, keys: Vec<Keypress>) {
        for key in keys.into_iter().rev() {
            self.queued.push_front(key);
        }
    }

    /// Decodes the next key from the bytes read, if they hold a whole one.
    /// `continuation` is as for [`decode`].
    fn decode(&mut self, continuation: Continuation) -> Option<Keypress> {
        let (stroke, len) = decode(&self.pending, continuation)?;
        Some(Keypress {
            stroke,
            bytes: self.pending.drain(..len).collect(),
            from_macro: false,
        })
    }
}

/// Decodes all the keys in `bytes` (e.g., a macro's), as if typed.
pub(crate) fn decode_all(mut bytes: &[u8]) -> Vec<Keypress> {
    let mut keys = vec![];
    while let Some((stroke, len)) = decode(bytes, Continuation::NoneExpected) {
        let (key, rest) = bytes.split_at(len);
        keys.push(Keypress {
            stroke,
            bytes: key.to_vec(),
            from_macro: true,
        });
        bytes = rest;
    }
    keys
}

/// Decodes the key at the start of `bytes`, returning it (or `None` if it isn't
/// one this backend recognizes) and how many bytes it took. Returns `None` if
/// `bytes` is empty or holds only the start of a key.
///
/// # Arguments
///
/// * `bytes` - The bytes to decode.
/// * `continuation` - Whether more bytes may be about to arrive.
fn decode(bytes: &[u8], continuation: Continuation) -> Option<(Option<KeyStroke>, usize)> {
    let &first = bytes.first()?;
    let stroke = match first {
        ESC => return decode_escape(bytes, continuation),
        b'\r' => Key::Enter.into(),
        b'\t' => Key::Tab.into(),
        0x7f => Key::Backspace.into(),
        // Ctrl-A through Ctrl-Z (including Ctrl-H, Ctrl-J, and so on, which
        // readline binds as such).
        0x01..=0x1a => ctrl(char::from(first - 1 + b'a')),
        // Ctrl-@, Ctrl-\, Ctrl-], Ctrl-^, and Ctrl-_.
        0x00..=0x1f => ctrl(char::from(first + 0x40)),
        _ => {
            return decode_char(bytes).map(|(c, len)| (Some(Key::Character(c).into()), len));
        }
    };
    Some((Some(stroke), 1))
}

/// Decodes a UTF-8 character at the start of `bytes`.
fn decode_char(bytes: &[u8]) -> Option<(char, usize)> {
    let len = match bytes.first()? {
        0x00..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf7 => 4,
        // Not the start of a character; skip it.
        _ => return Some((char::REPLACEMENT_CHARACTER, 1)),
    };
    // Give up on a character as soon as a byte arrives that can't continue it,
    // rather than holding that byte back until the rest of the character would
    // have arrived.
    if bytes.iter().take(len).skip(1).any(|&b| b & 0xc0 != 0x80) {
        return Some((char::REPLACEMENT_CHARACTER, 1));
    }
    let encoded = bytes.get(..len)?;
    str::from_utf8(encoded).map_or(Some((char::REPLACEMENT_CHARACTER, 1)), |s| {
        s.chars().next().map(|c| (c, len))
    })
}

/// Decodes a key that starts with Escape.
fn decode_escape(bytes: &[u8], continuation: Continuation) -> Option<(Option<KeyStroke>, usize)> {
    let Some(&second) = bytes.get(1) else {
        return match continuation {
            Continuation::MayFollow => None,
            Continuation::NoneExpected => Some((Some(Key::Escape.into()), 1)),
        };
    };

    match second {
        b'[' => decode_csi(bytes, continuation),
        b'O' => decode_ss3(bytes, continuation),
        ESC => Some((Some(Key::Escape.into()), 1)),
        // Escape and then a key is that key with Alt (or Meta) held.
        _ => {
            let (stroke, len) = decode(bytes.get(1..)?, continuation)?;
            Some((
                stroke.map(|stroke| KeyStroke {
                    alt: true,
                    ..stroke
                }),
                len + 1,
            ))
        }
    }
}

/// Decodes a control sequence: `ESC [`, parameter bytes (0x30–0x3f),
/// intermediate bytes (0x20–0x2f), and a final byte (0x40–0x7e). If what
/// follows `ESC [` can't be one, it's Alt-[.
fn decode_csi(bytes: &[u8], continuation: Continuation) -> Option<(Option<KeyStroke>, usize)> {
    let alt_bracket = || Some((Some(alt('[')), 2));
    let body = bytes.get(2..)?;
    let Some(final_index) = body.iter().position(|b| !(0x20..=0x3f).contains(b)) else {
        return match continuation {
            Continuation::MayFollow => None,
            Continuation::NoneExpected => alt_bracket(),
        };
    };
    let final_byte = body.get(final_index).copied()?;
    if !(0x40..=0x7e).contains(&final_byte) {
        return alt_bracket();
    }

    let params = str::from_utf8(body.get(..final_index)?).unwrap_or_default();
    let mut params = params.split(';').map(|p| p.parse::<u32>().ok());
    let number = params.next().flatten();
    // A modifier, if present, is the second parameter (e.g., `ESC [ 1 ; 5 C`):
    // 1 plus 2 for Alt and 4 for Ctrl (and 1 for Shift, which `bind` can't
    // express, so it's left out).
    let modifier = params.next().flatten().unwrap_or(1).saturating_sub(1);

    let key = match (final_byte, number) {
        (b'A', _) => Some(Key::Up),
        (b'B', _) => Some(Key::Down),
        (b'C', _) => Some(Key::Right),
        (b'D', _) => Some(Key::Left),
        (b'H', _) => Some(Key::Home),
        (b'F', _) => Some(Key::End),
        (b'Z', _) => Some(Key::BackTab),
        (b'P', _) => Some(Key::F(1)),
        (b'Q', _) => Some(Key::F(2)),
        (b'R', _) => Some(Key::F(3)),
        (b'S', _) => Some(Key::F(4)),
        (b'~', Some(number)) => tilde_key(number),
        _ => None,
    };
    let stroke = key.map(|key| KeyStroke {
        alt: modifier & 2 != 0,
        control: modifier & 4 != 0,
        shift: false,
        key,
    });
    Some((stroke, 2 + final_index + 1))
}

/// Decodes a single-shift sequence: `ESC O` and a final byte, as cursor and
/// function keys send in application mode. If what follows `ESC O` can't be
/// one, it's Alt-O.
fn decode_ss3(bytes: &[u8], continuation: Continuation) -> Option<(Option<KeyStroke>, usize)> {
    let Some(&third) = bytes.get(2) else {
        return match continuation {
            Continuation::MayFollow => None,
            Continuation::NoneExpected => Some((Some(alt('O')), 2)),
        };
    };
    if !(0x40..=0x7e).contains(&third) {
        return Some((Some(alt('O')), 2));
    }

    let key = match third {
        b'A' => Some(Key::Up),
        b'B' => Some(Key::Down),
        b'C' => Some(Key::Right),
        b'D' => Some(Key::Left),
        b'H' => Some(Key::Home),
        b'F' => Some(Key::End),
        b'P' => Some(Key::F(1)),
        b'Q' => Some(Key::F(2)),
        b'R' => Some(Key::F(3)),
        b'S' => Some(Key::F(4)),
        _ => None,
    };
    Some((key.map(KeyStroke::from), 3))
}

/// The keys that send `ESC [ <number> ~`, by number, as xterm sends them.
const TILDE_KEYS: [(u32, Key); 16] = [
    (1, Key::Home),
    (2, Key::Insert),
    (3, Key::Delete),
    (4, Key::End),
    (5, Key::PageUp),
    (6, Key::PageDown),
    (15, Key::F(5)),
    (17, Key::F(6)),
    (18, Key::F(7)),
    (19, Key::F(8)),
    (20, Key::F(9)),
    (21, Key::F(10)),
    (23, Key::F(11)),
    (24, Key::F(12)),
    // Other terminals' Home and End.
    (7, Key::Home),
    (8, Key::End),
];

fn tilde_key(number: u32) -> Option<Key> {
    TILDE_KEYS
        .iter()
        .find(|(n, _)| *n == number)
        .map(|(_, key)| key.clone())
}

fn tilde_number(key: &Key) -> Option<u32> {
    TILDE_KEYS.iter().find(|(_, k)| k == key).map(|(n, _)| *n)
}

/// Returns the bytes a terminal (xterm, or one like it) sends for `stroke`, or
/// nothing if it doesn't send any this backend knows.
pub(crate) fn encode(stroke: &KeyStroke) -> Vec<u8> {
    let alt_prefix = if stroke.alt { &[ESC][..] } else { &[] };
    let modifier = 1 + 2 * u32::from(stroke.alt) + 4 * u32::from(stroke.control);
    // Cursor and function keys carry their modifiers as a parameter.
    let csi = |final_byte: char| {
        if modifier == 1 {
            format!("\x1b[{final_byte}").into_bytes()
        } else {
            format!("\x1b[1;{modifier}{final_byte}").into_bytes()
        }
    };

    match &stroke.key {
        Key::Character(c) if stroke.control && c.is_ascii() => {
            // Ctrl-? is Delete; other Ctrl characters keep the character's low
            // bits.
            #[expect(
                clippy::as_conversions,
                reason = "a control character is the low five bits of an ASCII character"
            )]
            let byte = if *c == '?' { 0x7f } else { *c as u8 & 0x1f };
            [alt_prefix, &[byte]].concat()
        }
        Key::Character(c) => [alt_prefix, c.encode_utf8(&mut [0; 4]).as_bytes()].concat(),
        Key::Enter => [alt_prefix, b"\r"].concat(),
        Key::Tab => [alt_prefix, b"\t"].concat(),
        Key::Backspace => [alt_prefix, b"\x7f"].concat(),
        Key::Escape => [alt_prefix, &[ESC]].concat(),
        Key::BackTab => b"\x1b[Z".to_vec(),
        Key::Up => csi('A'),
        Key::Down => csi('B'),
        Key::Right => csi('C'),
        Key::Left => csi('D'),
        Key::Home => csi('H'),
        Key::End => csi('F'),
        Key::F(n @ 1..=4) => {
            let final_byte = char::from(b'P' + n - 1);
            if modifier == 1 {
                format!("\x1bO{final_byte}").into_bytes()
            } else {
                csi(final_byte)
            }
        }
        key @ (Key::PageUp | Key::PageDown | Key::Delete | Key::Insert | Key::F(_)) => {
            match tilde_number(key) {
                Some(number) if modifier == 1 => format!("\x1b[{number}~").into_bytes(),
                Some(number) => format!("\x1b[{number};{modifier}~").into_bytes(),
                None => vec![],
            }
        }
    }
}

const fn ctrl(c: char) -> KeyStroke {
    KeyStroke {
        alt: false,
        control: true,
        shift: false,
        key: Key::Character(c),
    }
}

const fn alt(c: char) -> KeyStroke {
    KeyStroke {
        alt: true,
        control: false,
        shift: false,
        key: Key::Character(c),
    }
}

#[cfg(test)]
mod tests;
