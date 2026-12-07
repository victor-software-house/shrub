use ctl_fixture::suite;

use super::*;

/// A lister that answers for `/v` and `/v/d`; `/v/gone` it lists as a
/// directory but does not answer for, and no such directory exists.
struct Fake;

impl DirectoryLister for Fake {
    fn list(&self, path: &Path) -> Option<Vec<ListedEntry>> {
        let entry = |name: &str, is_dir: bool, line: &str| ListedEntry {
            name: name.to_owned(),
            is_dir,
            line: line.to_owned(),
        };
        match path.to_str()? {
            "/v" => Some(vec![
                entry("d", true, "d/  a directory"),
                entry("f.md", false, "f.md  a file"),
            ]),
            "/v/d" => Some(vec![entry("g.md", false, "g.md  inside")]),
            "/w" => Some(vec![
                entry("gone", true, "gone/"),
                entry("z.md", false, "z.md"),
            ]),
            "/x" => Some(vec![entry(".", true, "./"), entry("a/b", true, "a/b/")]),
            _ => None,
        }
    }
}

/// A walk with `lister`, hidden entries left out, to `level`.
fn walk(lister: Option<Arc<dyn DirectoryLister>>, level: Option<usize>) -> Walk {
    Walk {
        lister,
        all: false,
        level,
    }
}

/// The lines `walk` prints for `root`, and the directories, files and
/// unreadable directories it counted.
fn printed(walk: &Walk, root: &Path) -> (Vec<String>, u64, u64, u64) {
    let mut out = Vec::new();
    let mut counts = Counts::default();
    let entries = walk.entries(root).unwrap();
    walk.print(&mut out, root, &entries, "", 1, &mut counts)
        .unwrap();
    let text = String::from_utf8(out).unwrap();
    let lines = text.lines().map(str::to_owned).collect();
    (lines, counts.dirs, counts.files, counts.errors)
}

#[test]
fn a_listed_directory_prints_its_lines_and_descends_through_the_lister() {
    let (lines, dirs, files, _) = printed(&walk(Some(Arc::new(Fake)), None), Path::new("/v"));
    assert_eq!(
        lines,
        [
            "├── d/  a directory",
            "│   └── g.md  inside",
            "└── f.md  a file"
        ]
    );
    assert_eq!((dirs, files), (1, 2));
}

#[test]
fn the_level_stops_the_descent() {
    let (lines, ..) = printed(&walk(Some(Arc::new(Fake)), Some(1)), Path::new("/v"));
    assert_eq!(lines, ["├── d/  a directory", "└── f.md  a file"]);
}

#[test]
fn a_file_system_directory_prints_names_sorted_without_hidden_entries() {
    let suite = suite!();
    let root = suite.scenario("tree");
    root.dir("b");
    root.file("b/c", "");
    root.file("a", "");
    root.file(".hidden", "");
    let (lines, dirs, files, _) = printed(&walk(None, None), root.path());
    assert_eq!(lines, ["├── a", "└── b", "    └── c"]);
    assert_eq!((dirs, files), (1, 2));
}

#[test]
fn a_directory_that_cannot_be_read_is_marked_and_the_walk_goes_on() {
    let (lines, dirs, files, errors) = printed(&walk(Some(Arc::new(Fake)), None), Path::new("/w"));
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert_eq!(lines[0], "├── gone/");
    assert!(
        lines[1].starts_with("│   [error opening dir: "),
        "{lines:?}"
    );
    assert_eq!(lines[2], "└── z.md");
    assert_eq!((dirs, files, errors), (1, 1, 1));
}

#[test]
fn a_listed_name_that_is_not_one_component_is_not_descended_into() {
    let (lines, dirs, _, errors) = printed(&walk(Some(Arc::new(Fake)), None), Path::new("/x"));
    assert_eq!(lines, ["├── ./", "└── a/b/"]);
    assert_eq!((dirs, errors), (2, 0));
}
