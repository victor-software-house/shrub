use InputFunction as F;
use indoc::indoc;

use super::*;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

/// An editor, what it's killed, and what it's drawn.
struct Editing<'a> {
    editor: LineEditor<'a>,
    history: &'a [String],
    kills: KillBuffer,
    out: Vec<u8>,
}

impl<'a> Editing<'a> {
    fn new(history: &'a [String], style: Style) -> Self {
        Self {
            editor: LineEditor::new("$ ", String::new(), style),
            history,
            kills: KillBuffer::default(),
            out: vec![],
        }
    }

    /// Takes actions as the line reader does, returning the line if
    /// accepted.
    fn act(&mut self, actions: &[Action]) -> io::Result<Option<String>> {
        for action in actions {
            if self.editor.searching()
                && self.editor.search_step(action, self.history) == SearchStep::Taken
            {
                continue;
            }
            match action {
                Action::Function(function) => {
                    let accepted = self.editor.perform(
                        function,
                        &mut self.kills,
                        self.history,
                        &mut self.out,
                        80,
                    )?;
                    if accepted.is_some() {
                        return Ok(accepted);
                    }
                }
                Action::Insert(c) => self.editor.insert(*c),
                Action::Command(_) | Action::Unbound { escape: _ } => {}
            }
            self.kills.chained = matches!(action, Action::Function(f) if is_kill(f));
        }
        Ok(None)
    }

    fn text(&self) -> &str {
        self.editor.buffer.text()
    }
}

fn f(function: F) -> Action {
    Action::Function(function)
}

fn typing(text: &str) -> Vec<Action> {
    text.chars().map(Action::Insert).collect()
}

#[test]
fn performs_editing_functions() -> io::Result<()> {
    let mut e = Editing::new(&[], Style::Vt);
    e.editor.buffer = LineBuffer::new("one two three");

    e.act(&[f(F::BackwardWord), f(F::BackwardWord), f(F::BackwardChar)])?;
    assert_eq!(e.editor.buffer.cursor(), 3);
    e.act(&[f(F::ForwardChar), f(F::ForwardWord), f(F::ForwardWord)])?;
    assert_eq!(e.editor.buffer.cursor(), "one two three".len());
    e.act(&[f(F::BeginningOfLine), f(F::KillWord)])?;
    assert_eq!(e.text(), " two three");
    e.act(&[f(F::EndOfLine), f(F::BackwardKillWord)])?;
    assert_eq!(e.text(), " two ");
    e.act(&[f(F::BeginningOfLine), f(F::DeleteChar), f(F::KillLine)])?;
    assert_eq!(e.text(), "");
    e.act(&[f(F::Yank)])?;
    assert_eq!(e.text(), "two ");
    e.act(&[f(F::BackwardDeleteChar), f(F::UnixLineDiscard)])?;
    assert_eq!(e.text(), "");
    e.act(&[typing("ab"), vec![f(F::TransposeChars)]].concat())?;
    assert_eq!(e.text(), "ba");

    // Functions this editor doesn't perform do nothing.
    e.act(&[f(F::Undo), f(F::UpcaseWord)])?;
    assert_eq!(e.text(), "ba");
    assert_eq!(e.act(&[f(F::AcceptLine)])?, Some("ba".to_owned()));

    Ok(())
}

#[test]
fn kills_and_yanks() -> io::Result<()> {
    let mut e = Editing::new(&[], Style::Vt);
    e.editor.buffer = LineBuffer::new("echo hello world");
    e.act(&[f(F::UnixWordRubout)])?;
    assert_eq!(e.text(), "echo hello ");
    e.act(&[f(F::BeginningOfLine), f(F::Yank)])?;
    assert_eq!(e.text(), "worldecho hello ");
    Ok(())
}

#[test]
fn adds_consecutive_kills_together() -> io::Result<()> {
    let mut e = Editing::new(&[], Style::Vt);
    e.editor.buffer = LineBuffer::new("one two three four");

    // Backward kills go before what was killed, forward kills after.
    e.act(&[f(F::UnixWordRubout), f(F::UnixWordRubout)])?;
    assert_eq!(e.text(), "one two ");
    e.act(&[f(F::Yank)])?;
    assert_eq!(e.text(), "one two three four");
    e.act(&[f(F::BeginningOfLine), f(F::KillWord), f(F::KillWord)])?;
    assert_eq!(e.text(), " three four");
    e.act(&[f(F::EndOfLine), f(F::Yank)])?;
    assert_eq!(e.text(), " three fourone two");

    // Anything else in between starts afresh: only the last kill is yanked.
    e.act(&[
        f(F::BeginningOfLine),
        f(F::KillWord),
        f(F::ForwardChar),
        f(F::KillWord),
    ])?;
    assert_eq!(e.text(), "  two");
    e.act(&[f(F::Yank)])?;
    assert_eq!(e.text(), " fourone two");
    Ok(())
}

#[test]
fn killing_nothing_keeps_what_was_killed() -> io::Result<()> {
    let mut e = Editing::new(&[], Style::Vt);
    e.editor.buffer = LineBuffer::new("echo word");
    e.act(&[f(F::UnixWordRubout)])?;
    // At the end of the line, there's nothing to kill.
    e.act(&[f(F::ForwardChar), f(F::KillLine), f(F::Yank)])?;
    assert_eq!(e.text(), "echo word");
    Ok(())
}

#[test]
fn browses_history_and_keeps_the_draft() -> io::Result<()> {
    let history = strings(&["first", "second"]);
    let mut e = Editing::new(&history, Style::Vt);

    e.act(&typing("dra"))?;
    e.act(&[f(F::PreviousHistory)])?;
    assert_eq!(e.text(), "second");
    e.act(&[f(F::PreviousHistory), f(F::PreviousHistory)])?;
    assert_eq!(e.text(), "first");
    assert_eq!(e.out, b"\x07");
    e.act(&[f(F::NextHistory), f(F::NextHistory)])?;
    assert_eq!(e.text(), "dra");
    Ok(())
}

#[test]
fn jumps_to_either_end_of_history() -> io::Result<()> {
    let history = strings(&["first", "second"]);
    let mut e = Editing::new(&history, Style::Vt);

    e.act(&typing("x"))?;
    e.act(&[f(F::BeginningOfHistory)])?;
    assert_eq!(e.text(), "first");
    e.act(&[f(F::NextHistory)])?;
    assert_eq!(e.text(), "second");
    e.act(&[f(F::EndOfHistory)])?;
    assert_eq!(e.text(), "x");

    // Past the end, there's nothing more to show.
    e.act(&[f(F::NextHistory)])?;
    assert_eq!(e.text(), "x");
    assert_eq!(e.out, b"\x07");
    Ok(())
}

#[test]
fn keeps_the_draft_when_already_at_the_end() -> io::Result<()> {
    let mut e = Editing::new(&[], Style::Vt);
    e.act(&typing("foo"))?;
    e.act(&[f(F::EndOfHistory), f(F::BeginningOfHistory)])?;
    assert_eq!(e.text(), "foo");
    Ok(())
}

#[test]
fn keeps_the_draft_through_a_search() -> io::Result<()> {
    let history = strings(&["one", "two"]);
    let mut e = Editing::new(&history, Style::Vt);
    e.act(&typing("foo"))?;
    e.act(&[vec![f(F::ReverseSearchHistory)], typing("tw")].concat())?;
    assert_eq!(e.text(), "two");
    // Moving on ends the search; going back to the end shows the draft.
    e.act(&[f(F::ForwardChar), f(F::NextHistory)])?;
    assert_eq!(e.text(), "foo");
    Ok(())
}

#[test]
fn rings_the_bell_only_in_the_vt_style() -> io::Result<()> {
    let mut e = Editing::new(&[], Style::Basic);
    e.act(&[f(F::PreviousHistory), f(F::NextHistory), f(F::Abort)])?;
    assert_eq!(e.out, b"");

    let mut e = Editing::new(&[], Style::Vt);
    e.act(&[f(F::Abort)])?;
    assert_eq!(e.out, b"\x07");
    Ok(())
}

#[test]
fn searches_history_incrementally() -> io::Result<()> {
    let history = strings(&["echo one", "ls -l", "echo two"]);
    let mut e = Editing::new(&history, Style::Vt);

    e.act(&[vec![f(F::ReverseSearchHistory)], typing("echo")].concat())?;
    assert_eq!(e.text(), "echo two");
    e.act(&[f(F::ReverseSearchHistory)])?;
    assert_eq!(e.text(), "echo one");
    assert_eq!(
        e.editor.search_prompt().as_deref(),
        Some("(reverse-i-search)`echo': ")
    );

    // Another key ends the search, keeping the match, and takes effect.
    e.act(&[f(F::EndOfLine)])?;
    assert!(!e.editor.searching());
    e.act(&typing("!"))?;
    assert_eq!(e.text(), "echo one!");

    // Like readline, a search goes back from the entry being shown.
    e.act(&[f(F::ReverseSearchHistory), Action::Insert('l')])?;
    assert_eq!(
        e.editor.search_prompt().as_deref(),
        Some("(failed reverse-i-search)`l': ")
    );

    // Cancelling restores the line as it was.
    e.act(&[f(F::Abort)])?;
    assert_eq!(e.text(), "echo one!");
    Ok(())
}

#[test]
fn refines_ends_and_cancels_searches() -> io::Result<()> {
    let history = strings(&["make test", "cargo build", "make all"]);
    let mut e = Editing::new(&history, Style::Vt);

    e.act(&[Action::Insert('d'), f(F::ReverseSearchHistory)])?;
    assert_eq!(
        e.editor.search_prompt().as_deref(),
        Some("(reverse-i-search)`': ")
    );
    e.act(&typing("ma"))?;
    assert_eq!(e.text(), "make all");
    // Searching again finds an older match, with the cursor on the match.
    e.act(&[f(F::ReverseSearchHistory)])?;
    assert_eq!(e.text(), "make test");
    assert_eq!(e.editor.buffer.cursor(), 0);
    // With no older match, the last one stays.
    e.act(&[f(F::ReverseSearchHistory)])?;
    assert_eq!(e.text(), "make test");

    // A query that matches nothing fails, until it's shortened.
    e.act(&typing("z"))?;
    assert_eq!(
        e.editor.search_prompt().as_deref(),
        Some("(failed reverse-i-search)`maz': ")
    );
    e.act(&[vec![f(F::BackwardDeleteChar); 3], typing("b")].concat())?;
    assert_eq!(e.text(), "cargo build");
    assert_eq!(e.editor.buffer.cursor(), "cargo ".len());

    // Escape ends the search, keeping the match, as in readline.
    e.act(&[Action::Unbound { escape: true }])?;
    assert!(!e.editor.searching());
    assert_eq!(e.text(), "cargo build");

    // Ctrl-G cancels, going back to the line as it was before searching.
    // (This search goes back from the entry shown, so it finds the
    // older `make`.)
    e.act(&[vec![f(F::ReverseSearchHistory)], typing("make")].concat())?;
    assert_eq!(e.text(), "make test");
    e.act(&[f(F::Abort)])?;
    assert!(!e.editor.searching());
    assert_eq!(e.text(), "cargo build");
    Ok(())
}

#[test]
fn keeps_the_last_match_when_a_search_fails() -> io::Result<()> {
    let history = strings(&["cargo test", "make build", "cargo doc"]);
    let mut e = Editing::new(&history, Style::Vt);

    e.act(&[vec![f(F::ReverseSearchHistory)], typing("ca")].concat())?;
    e.act(&[f(F::ReverseSearchHistory), f(F::ReverseSearchHistory)])?;
    assert_eq!(e.text(), "cargo test");
    assert_eq!(
        e.editor.search_prompt().as_deref(),
        Some("(failed reverse-i-search)`ca': ")
    );

    // The search goes on from the match that's shown.
    e.act(&typing("r"))?;
    assert_eq!(e.text(), "cargo test");
    assert_eq!(
        e.editor.search_prompt().as_deref(),
        Some("(reverse-i-search)`car': ")
    );
    Ok(())
}

#[test]
fn leaves_the_line_as_it_is_for_an_empty_search() -> io::Result<()> {
    let history = strings(&["echo aaa", "echo bbb"]);
    let mut e = Editing::new(&history, Style::Vt);
    e.act(&typing("echo DRAFT"))?;

    // An empty query matches nothing, so the line stays.
    e.act(&[f(F::ReverseSearchHistory), f(F::BackwardDeleteChar)])?;
    assert_eq!(e.text(), "echo DRAFT");
    e.act(&[f(F::ReverseSearchHistory)])?;
    assert_eq!(e.text(), "echo DRAFT");
    assert_eq!(
        e.editor.search_prompt().as_deref(),
        Some("(reverse-i-search)`': ")
    );

    // Nor does shortening the query to nothing go elsewhere.
    e.act(&[Action::Insert('a'), f(F::BackwardDeleteChar)])?;
    assert_eq!(e.text(), "echo aaa");
    Ok(())
}

#[test]
fn clears_the_screen() -> io::Result<()> {
    let no_history: &[String] = &[];
    let mut editor = LineEditor::new("$ ", "above".to_owned(), Style::Vt);
    let mut out = vec![];
    editor.perform(
        &F::ClearScreen,
        &mut KillBuffer::default(),
        no_history,
        &mut out,
        80,
    )?;
    assert_eq!(out, b"\x1b[H\x1b[2Jabove\n");

    // Without cursor addressing, the line is drawn afresh below instead.
    let mut editor = LineEditor::new("$ ", "above".to_owned(), Style::Basic);
    editor.insert('x');
    let mut out = vec![];
    editor.perform(
        &F::ClearScreen,
        &mut KillBuffer::default(),
        no_history,
        &mut out,
        80,
    )?;
    assert_eq!(
        out,
        indoc! {b"
            $ x
            above
        "}
    );
    Ok(())
}
