/// The shell's reserved words, in the order bash lists them (e.g. for `compgen
/// -k`), each with whether it's reserved in sh mode too.
const KEYWORDS: [(&str, bool); 22] = [
    ("if", true),
    ("then", true),
    ("else", true),
    ("elif", true),
    ("fi", true),
    ("case", true),
    ("esac", true),
    ("for", true),
    ("select", false),
    ("while", true),
    ("until", true),
    ("do", true),
    ("done", true),
    ("in", true),
    ("function", false),
    ("time", false),
    ("{", true),
    ("}", true),
    ("!", true),
    ("[[", false),
    ("]]", false),
    ("coproc", false),
];

/// Which shell's reserved words [`keywords`] lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReservedWords {
    /// All of bash's.
    Bash,
    /// Only those sh reserves too, as in sh mode.
    Sh,
}

/// Returns the reserved words `words` names, in bash's order.
pub(crate) fn keywords(words: ReservedWords) -> impl Iterator<Item = &'static str> {
    KEYWORDS
        .iter()
        .filter(move |(_, in_sh_mode)| match words {
            ReservedWords::Bash => true,
            ReservedWords::Sh => *in_sh_mode,
        })
        .map(|(keyword, _)| *keyword)
}
