use std::collections::HashMap;

use pretty_assertions::assert_matches;

use super::*;

impl TerminalEnvironment for HashMap<&str, &str> {
    fn get_env_var(&self, key: &str) -> Option<String> {
        self.get(key).map(|v| (*v).to_string())
    }
}

#[test]
fn no_term_program() {
    let test_env = HashMap::new();

    let term_info = detect_terminal_profile(&test_env);
    assert_matches!(term_info.terminal, None);
    assert!(term_info.osc_support_unknown);
}

#[test]
fn unknown_term_program() {
    let test_env = HashMap::from([("TERM_PROGRAM", "unknown_terminal")]);

    let term_info = detect_terminal_profile(&test_env);
    assert_matches!(term_info.terminal, None);
    assert!(term_info.osc_support_unknown);
}

#[test]
fn vscode_recognition() {
    let test_env = HashMap::from([("TERM_PROGRAM", "vscode"), ("VSCODE_NONCE", "test_nonce")]);

    let term_info = detect_terminal_profile(&test_env);
    assert_matches!(term_info.terminal, Some(KnownTerminal::VSCode));
    assert!(term_info.supports_osc_633);
    assert_eq!(term_info.session_nonce, Some("test_nonce".to_string()));
}

#[test]
fn windows_terminal_recognition() {
    let test_env = HashMap::from([("WT_SESSION", "some_value")]);

    let term_info = detect_terminal_profile(&test_env);
    assert_matches!(term_info.terminal, Some(KnownTerminal::WindowsTerminal));
    assert!(term_info.supports_osc_9001);
}
