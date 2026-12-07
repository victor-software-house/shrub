use std::iter;

use strum::IntoEnumIterator;

use super::*;

#[test]
fn generation_options_enable_and_disable_each_option() {
    let mut options: GenerationOptions = iter::once(CompleteOption::NoSpace).collect();
    assert!(options.get(CompleteOption::NoSpace));
    assert!(!options.get(CompleteOption::NoSort));

    options.set(CompleteOption::NoSort, true);
    options.set(CompleteOption::NoSpace, false);
    assert!(options.get(CompleteOption::NoSort));
    assert!(!options.get(CompleteOption::NoSpace));
    assert_eq!(
        options,
        iter::once(CompleteOption::NoSort).collect::<GenerationOptions>()
    );
}

#[test]
fn special_specs_have_bash_names() {
    assert_eq!(SpecialSpec::Default.command_name(), "_DefaultCmD_");
    assert_eq!(SpecialSpec::EmptyLine.command_name(), "_EmptycmD_");
    assert_eq!(SpecialSpec::InitialWord.command_name(), "_InitialWorD_");
}

#[test]
fn special_specs_are_each_stored_on_their_own() {
    let mut config = Config::default();
    store_word_list(&mut config, SpecialSpec::Default, "d");
    store_word_list(&mut config, SpecialSpec::EmptyLine, "e");
    store_word_list(&mut config, SpecialSpec::InitialWord, "i");

    check_word_list(&mut config, SpecialSpec::Default, "d");
    check_word_list(&mut config, SpecialSpec::EmptyLine, "e");
    check_word_list(&mut config, SpecialSpec::InitialWord, "i");
}

/// Stores a spec with the word list `word` for `special`, which has none yet.
fn store_word_list(config: &mut Config, special: SpecialSpec, word: &str) {
    assert!(config.get(SpecName::Special(special)).is_none());
    let spec = Spec {
        word_list: Some(word.to_owned()),
        ..Spec::default()
    };
    config.set(SpecName::Special(special), spec);
}

/// Checks that `special`'s spec still has the word list `word`, then sets its
/// prefix and reads it back through Bash's name for the spec.
fn check_word_list(config: &mut Config, special: SpecialSpec, word: &str) {
    let spec = config.get(SpecName::Special(special));
    assert_eq!(spec.and_then(|spec| spec.word_list.as_deref()), Some(word));

    if let Some(spec) = config.get_mut(SpecName::Special(special)) {
        spec.prefix = Some(word.to_uppercase());
    }
    // Bash's name for the spec names the same one.
    let spec = config.get(SpecName::parse(special.command_name()));
    assert_eq!(
        spec.and_then(|spec| spec.prefix.clone()),
        Some(word.to_uppercase())
    );
}

#[test]
fn spec_names_parse_bash_names_for_special_specs() {
    assert_eq!(
        SpecName::parse("_DefaultCmD_"),
        SpecName::Special(SpecialSpec::Default)
    );
    assert_eq!(SpecName::parse("mycmd"), SpecName::Command("mycmd"));
    for special in SpecialSpec::iter() {
        let name = SpecName::Special(special);
        assert_eq!(SpecName::parse(name.as_str()), name);
    }
    assert_eq!(SpecName::Command("mycmd").as_str(), "mycmd");
}

#[test]
fn special_specs_round_trip_through_bash_names() {
    for special in SpecialSpec::iter() {
        assert_eq!(
            SpecialSpec::from_command_name(special.command_name()),
            Some(special)
        );
    }
    assert_eq!(
        SpecialSpec::from_command_name("_DefaultCmD_"),
        Some(SpecialSpec::Default)
    );
    assert_eq!(SpecialSpec::from_command_name("mycmd"), None);
}

#[test]
fn completion_names_are_bash_names() {
    for action in CompleteAction::iter() {
        assert_eq!(<&str>::from(action).parse::<CompleteAction>(), Ok(action));
    }
    for option in CompleteOption::iter() {
        assert_eq!(<&str>::from(&option).parse::<CompleteOption>(), Ok(option));
    }
    assert_eq!(<&str>::from(CompleteAction::ArrayVar), "arrayvar");
    assert_eq!(<&str>::from(CompleteOption::BashDefault), "bashdefault");
}
