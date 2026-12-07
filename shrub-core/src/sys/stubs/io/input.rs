//! Terminal input utilities

use crate::interfaces;

/// Translates a key code (byte sequence) into a `Key` enum value. Returns
/// `None` if the key code is not recognized.
///
/// This is a stub implementation that recognizes single-byte non-control
/// characters but does not support terminal-specific key sequences.
#[must_use]
pub fn try_get_key_from_key_code(key_code: &[u8]) -> Option<interfaces::Key> {
    match key_code {
        [byte] if !byte.is_ascii_control() => Some(interfaces::Key::Character(char::from(*byte))),
        _ => None,
    }
}
