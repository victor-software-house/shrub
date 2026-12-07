use indoc::indoc;

use super::*;
use crate::entry;

#[test]
fn empty_config() {
    let config: Config = toml::from_str("").unwrap();
    assert!(config.ui.syntax_highlighting.is_none());
    assert!(config.experimental.zsh_hooks.is_none());
    assert!(config.experimental.terminal_shell_integration.is_none());
}

#[test]
fn full_config() {
    let toml = indoc! {r"

            [ui]
            syntax-highlighting = true

            [experimental]
            zsh-hooks = true
            terminal-shell-integration = false
        "};

    let config: Config = toml::from_str(toml).unwrap();
    assert_eq!(config.ui.syntax_highlighting, Some(true));
    assert_eq!(config.experimental.zsh_hooks, Some(true));
    assert_eq!(config.experimental.terminal_shell_integration, Some(false));
}

#[test]
fn partial_config() {
    let toml = indoc! {r"

            [ui]
            syntax-highlighting = false
        "};

    let config: Config = toml::from_str(toml).unwrap();
    assert_eq!(config.ui.syntax_highlighting, Some(false));
    assert!(config.experimental.zsh_hooks.is_none());
}

#[test]
fn unknown_fields_ignored() {
    let toml = indoc! {r#"

            [ui]
            syntax-highlighting = true
            unknown-field = "should be ignored"
            another-unknown = 42

            [experimental]
            zsh-hooks = false
            future-feature = true

            [unknown-section]
            foo = "bar"
        "#};

    let config: Config = toml::from_str(toml).unwrap();
    assert_eq!(config.ui.syntax_highlighting, Some(true));
    assert_eq!(config.experimental.zsh_hooks, Some(false));
}

#[test]
fn load_config_disabled() {
    let result = load_config(ConfigLoadBehavior::Skip, None);
    assert!(result.path.is_none());
    assert!(result.error.is_none());
}

#[test]
fn load_config_nonexistent_default() {
    // When using default path and file doesn't exist, should return
    // defaults without error
    let result = load_config(ConfigLoadBehavior::Load, None);
    // We may or may not get a path depending on platform, but shouldn't
    // error
    assert!(result.error.is_none());
}

#[test]
fn load_config_nonexistent_explicit() {
    let path = Path::new("/nonexistent/path/to/config.toml");
    let result = load_config(ConfigLoadBehavior::Load, Some(path));
    assert!(result.error.is_some());
    assert!(matches!(result.error, Some(ConfigLoadError::Io(_))));
}

#[test]
fn to_ui_options_defaults_only() {
    let config = Config::default();
    let args = CommandLineArgs::defaults();
    let ui = config.to_ui_options(&args);

    assert!(!ui.disable_bracketed_paste);
    assert!(!ui.disable_color);
    // Note: whether highlighting is enabled by default depends on the
    // compile-time DEFAULT_ENABLE_HIGHLIGHTING constant (true with
    // reedline, false without)
    assert!(!ui.terminal_shell_integration);
    assert!(!ui.zsh_style_hooks);
}

#[test]
fn to_ui_options_config_overrides_defaults() {
    let toml = indoc! {r"

            [ui]
            syntax-highlighting = true

            [experimental]
            zsh-hooks = true
            terminal-shell-integration = true
        "};
    let config: Config = toml::from_str(toml).unwrap();
    let args = CommandLineArgs::defaults();

    // CLI values match defaults, so config should take effect
    let ui = config.to_ui_options(&args);

    assert!(!ui.disable_highlighting); // config enabled highlighting
    assert!(ui.terminal_shell_integration);
    assert!(ui.zsh_style_hooks);
}

#[test]
fn to_ui_options_cli_overrides_config() {
    let toml = indoc! {r"

            [ui]
            syntax-highlighting = false

            [experimental]
            zsh-hooks = false
        "};
    let config: Config = toml::from_str(toml).unwrap();

    // Simulate CLI explicitly setting values different from defaults
    // by parsing with the flags enabled
    let args = CommandLineArgs::try_parse_from(
        ["shrub", "--enable-highlighting", "--enable-zsh-hooks"].map(String::from),
    )
    .unwrap();

    // CLI explicitly enables highlighting and zsh-hooks (differs from
    // default)
    let ui = config.to_ui_options(&args);

    // A flag that matches its default can't be told apart from an unset
    // one, so where highlighting is on by default (the `experimental`
    // feature) the config wins.
    assert_eq!(ui.disable_highlighting, entry::DEFAULT_ENABLE_HIGHLIGHTING);
    assert!(ui.zsh_style_hooks); // CLI enabled
}

#[test]
fn to_ui_options_cli_only_settings() {
    let config = Config::default();
    let args = CommandLineArgs::try_parse_from(
        ["shrub", "--disable-bracketed-paste", "--disable-color"].map(String::from),
    )
    .unwrap();

    let ui = config.to_ui_options(&args);

    assert!(ui.disable_bracketed_paste);
    assert!(ui.disable_color);
}

/// Editors fetch the committed schema by URL, so it must match `Config`.
#[cfg(feature = "schema")]
#[test]
fn committed_schema_matches_config() {
    let schema = schemars::schema_for!(Config);
    let generated = format!("{}\n", serde_json::to_string_pretty(&schema).unwrap());
    pretty_assertions::assert_eq!(
        include_str!("../../../schemas/config.schema.json"),
        generated,
        "schemas/config.schema.json is stale; regenerate it with `cargo xtask gen schema config --out schemas/config.schema.json`"
    );
}
