use indoc::indoc;

use super::*;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn finds_common_prefixes() {
    assert_eq!(common_prefix(&strings(&["foo", "foobar", "fox"])), "fo");
    assert_eq!(common_prefix(&strings(&["été", "étage"])), "ét");
    assert_eq!(common_prefix(&strings(&["a", "b"])), "");
    assert_eq!(common_prefix(&strings(&["same", "same"])), "same");
    assert_eq!(common_prefix(&[]), "");
}

#[test]
fn lays_out_candidates_in_columns() {
    let names = strings(&["a", "bb", "ccc", "d", "e"]);
    assert_eq!(
        format_in_columns(&names, 12),
        indoc! {"
            a    d
            bb   e
            ccc
        "}
    );
    assert_eq!(
        format_in_columns(&names, 4),
        indoc! {"
            a
            bb
            ccc
            d
            e
        "}
    );
}

#[test]
fn lays_out_names_wider_than_the_terminal_one_per_row() {
    let names = strings(&["abcdef", "ghijkl"]);
    assert_eq!(
        format_in_columns(&names, 4),
        indoc! {"
            abcdef
            ghijkl
        "}
    );
}

#[test]
fn lays_out_wide_names_by_the_cells_they_take() {
    let names = strings(&["日本", "ab", "c"]);
    assert_eq!(
        format_in_columns(&names, 12),
        indoc! {"
            日本  c
            ab
        "}
    );
}

#[test]
fn shows_file_names_without_their_directories() {
    let filenames = ProcessingOptions::default();
    assert_eq!(display_name("dir/sub/file ", &filenames), "file");
    assert_eq!(display_name("dir/sub/", &filenames), "sub/");
    assert_eq!(display_name("plain ", &filenames), "plain");
    assert_eq!(display_name("dossier/été ", &filenames), "été");
    assert_eq!(display_name("dir/my\\ file ", &filenames), "my file");
    assert_eq!(display_name("dir/my\\ sub/", &filenames), "my sub/");
    assert_eq!(display_name("'dir/my file' ", &filenames), "my file");
    assert_eq!(display_name("dir/foo\\  ", &filenames), "foo ");
    assert_eq!(display_name("dir/foo\\ ", &filenames), "foo ");
    assert_eq!(display_name("dir/foo\\\\ ", &filenames), "foo\\");

    let unquoted = ProcessingOptions {
        no_autoquote_filenames: true,
        ..Default::default()
    };
    assert_eq!(display_name("dir/it's ", &unquoted), "it's");

    let words = ProcessingOptions {
        treat_as_filenames: false,
        ..Default::default()
    };
    assert_eq!(display_name("a/b ", &words), "a/b");
    assert_eq!(display_name("a\\ b ", &words), "a\\ b");
}
