//! The code the token grammar's rule actions run to build syntax tree nodes.

use crate::ast::{self, SeparatorOperator, SourceLocation, maybe_location};
use crate::tokenizer::Token;
use crate::{ParserOptions, SourceSpan, word};

pub(super) fn complete_command(
    first: ast::AndOrList,
    remainder: Vec<(SeparatorOperator, ast::AndOrList)>,
    last_sep: Option<SeparatorOperator>,
) -> ast::CompleteCommand {
    let mut and_ors = vec![first];
    let mut seps = Vec::with_capacity(remainder.len());

    for (sep, ao) in remainder {
        seps.push(sep);
        and_ors.push(ao);
    }

    // N.B. We default to synchronous if no separator op is given.
    seps.push(last_sep.unwrap_or(SeparatorOperator::Sequence));

    let items = and_ors
        .into_iter()
        .enumerate()
        .map(|(i, ao)| ast::CompoundTerm(ao, seps[i].clone()))
        .collect();

    ast::CompoundList(items)
}

pub(super) fn pipeline(
    timed: Option<ast::PipelineTimed>,
    bang: &[bool],
    seq: Vec<ast::Command>,
) -> Result<ast::Pipeline, &'static str> {
    if timed.is_none() && bang.is_empty() && seq.is_empty() {
        Err("empty pipeline")
    } else {
        let invert = bang.len() % 2 == 1;
        Ok(ast::Pipeline {
            timed,
            bang: invert,
            seq,
        })
    }
}

pub(super) fn pipeline_timed(s: &Token, posix_output: Option<&Token>) -> ast::PipelineTimed {
    let start = s.location();
    posix_output.map_or_else(
        || ast::PipelineTimed::Timed(start.to_owned()),
        |end| ast::PipelineTimed::TimedWithPosixOutput(SourceSpan::within(start, end.location())),
    )
}

pub(super) fn piped_command(c: ast::Command, r: Option<&Token>) -> ast::Command {
    let mut c = c;
    if r.is_some() {
        add_pipe_extension_redirection(&mut c);
    }
    c
}

pub(super) fn arithmetic_command(
    start: &Token,
    expr: ast::UnexpandedArithmeticExpr,
    end: &Token,
) -> ast::ArithmeticCommand {
    let loc = SourceSpan::within(start.location(), end.location());
    ast::ArithmeticCommand { expr, loc }
}

pub(super) fn subshell(
    start: &Token,
    list: ast::CompoundList,
    end: &Token,
) -> ast::SubshellCommand {
    let loc = SourceSpan::within(start.location(), end.location());
    ast::SubshellCommand { list, loc }
}

pub(super) fn compound_list(
    first: ast::AndOrList,
    remainder: Vec<(Option<SeparatorOperator>, ast::AndOrList)>,
    last_sep: Option<SeparatorOperator>,
) -> ast::CompoundList {
    let mut and_ors = vec![first];
    let mut seps = Vec::with_capacity(remainder.len());

    for (sep, ao) in remainder {
        seps.push(sep.unwrap_or(SeparatorOperator::Sequence));
        and_ors.push(ao);
    }

    // N.B. We default to synchronous if no separator op is given.
    seps.push(last_sep.unwrap_or(SeparatorOperator::Sequence));

    let items = and_ors
        .into_iter()
        .enumerate()
        .map(|(i, ao)| ast::CompoundTerm(ao, seps[i].clone()))
        .collect();

    ast::CompoundList(items)
}

pub(super) fn for_clause(
    s: &Token,
    n: &str,
    w: Option<Vec<ast::Word>>,
    d: ast::DoGroupCommand,
) -> ast::ForClauseCommand {
    let start = s.location();
    let end = &d.loc;
    let loc = SourceSpan::within(start, end);
    ast::ForClauseCommand {
        variable_name: n.to_owned(),
        words: w,
        body: d,
        loc,
    }
}

pub(super) fn arithmetic_for_clause(
    s: &Token,
    initializer: Option<ast::UnexpandedArithmeticExpr>,
    condition: Option<ast::UnexpandedArithmeticExpr>,
    updater: Option<ast::UnexpandedArithmeticExpr>,
    body: ast::DoGroupCommand,
) -> ast::ArithmeticForClauseCommand {
    let start = s.location();
    let end = &body.loc;
    let loc = SourceSpan::within(start, end);
    ast::ArithmeticForClauseCommand {
        initializer,
        condition,
        updater,
        body,
        loc,
    }
}

pub(super) fn extended_test_command(
    s: &Token,
    expr: ast::ExtendedTestExpr,
    e: &Token,
) -> ast::ExtendedTestExprCommand {
    let start = s.location();
    let end = e.location();
    let loc = SourceSpan::within(start, end);

    ast::ExtendedTestExprCommand { expr, loc }
}

pub(super) fn regex_test(left: &Token, right: ast::Word) -> ast::ExtendedTestExpr {
    if right.text.starts_with(['\'', '\"']) {
        // TODO(test): Confirm it ends with that too?
        ast::ExtendedTestExpr::BinaryTest(
            ast::BinaryPredicate::StringContainsSubstring,
            ast::Word::from(left),
            right,
        )
    } else {
        ast::ExtendedTestExpr::BinaryTest(
            ast::BinaryPredicate::StringMatchesRegex,
            ast::Word::from(left),
            right,
        )
    }
}

pub(super) fn case_clause(
    start: &Token,
    w: &Token,
    first_items: Vec<ast::CaseItem>,
    last_item: Option<ast::CaseItem>,
    end: &Token,
) -> ast::CaseClauseCommand {
    let mut cases = first_items;

    if let Some(last_item) = last_item {
        cases.push(last_item);
    }

    let loc = SourceSpan::within(start.location(), end.location());
    ast::CaseClauseCommand {
        word: ast::Word::from(w),
        cases,
        loc,
    }
}

pub(super) fn last_case_arm(
    s: Option<&Token>,
    p: Vec<ast::Word>,
    c: ast::CompoundList,
) -> ast::CaseItem {
    let start = s
        .map(Token::location)
        .or_else(|| p.first().and_then(|w| w.loc.as_ref()));
    let end = c.location();

    let loc = maybe_location(start, end.as_ref());

    ast::CaseItem {
        patterns: p,
        cmd: Some(c),
        post_action: ast::CaseItemPostAction::ExitCase,
        loc,
    }
}

pub(super) fn empty_last_case_arm(
    s: Option<&Token>,
    p: Vec<ast::Word>,
    e: &Token,
) -> ast::CaseItem {
    let start = s
        .map(Token::location)
        .or_else(|| p.first().and_then(|w| w.loc.as_ref()));
    let end = Some(e.location());

    let loc = maybe_location(start, end);
    ast::CaseItem {
        patterns: p,
        cmd: None,
        post_action: ast::CaseItemPostAction::ExitCase,
        loc,
    }
}

pub(super) fn case_arm(
    s: Option<&Token>,
    p: Vec<ast::Word>,
    cmd: Option<ast::CompoundList>,
    post_action: (ast::CaseItemPostAction, &SourceSpan),
) -> ast::CaseItem {
    let start = s
        .map(Token::location)
        .or_else(|| p.first().and_then(|w| w.loc.as_ref()));
    let end = Some(post_action.1);
    let loc = maybe_location(start, end);
    ast::CaseItem {
        patterns: p,
        cmd,
        post_action: post_action.0,
        loc,
    }
}

pub(super) fn if_clause(
    s: &Token,
    condition: ast::CompoundList,
    then: ast::CompoundList,
    elses: Option<Vec<ast::ElseClause>>,
    e: &Token,
) -> ast::IfClauseCommand {
    let start = s.location();
    let end = e.location();
    let loc = SourceSpan::within(start, end);

    ast::IfClauseCommand {
        condition,
        then,
        elses,
        loc,
    }
}

pub(super) fn else_clauses(
    cs: Vec<ast::ElseClause>,
    u: Option<ast::ElseClause>,
) -> Vec<ast::ElseClause> {
    let mut parts = Vec::with_capacity(cs.len() + 1);
    parts.extend(cs);

    if let Some(uncond) = u {
        parts.push(uncond);
    }

    parts
}

pub(super) fn while_or_until_clause(
    s: &Token,
    c: ast::CompoundList,
    d: ast::DoGroupCommand,
) -> ast::WhileOrUntilClauseCommand {
    let start = s.location();
    let end = &d.loc;
    let loc = SourceSpan::within(start, end);

    ast::WhileOrUntilClauseCommand(c, d, loc)
}

pub(super) fn coproc_clause(
    s: &Token,
    name: Option<ast::Word>,
    body: ast::Command,
) -> ast::CoprocessCommand {
    let start = s.location();
    let loc = body.location().unwrap_or_else(|| start.clone());

    ast::CoprocessCommand {
        name,
        body: Box::new(body),
        loc: SourceSpan::within(start, &loc),
    }
}

pub(super) fn brace_group(
    start: &Token,
    list: ast::CompoundList,
    end: &Token,
) -> ast::BraceGroupCommand {
    let loc = SourceSpan::within(start.location(), end.location());
    ast::BraceGroupCommand { list, loc }
}

pub(super) fn do_group(start: &Token, list: ast::CompoundList, end: &Token) -> ast::DoGroupCommand {
    let loc = SourceSpan::within(start.location(), end.location());
    ast::DoGroupCommand { list, loc }
}

pub(super) fn prefixed_simple_command(
    prefix: ast::CommandPrefix,
    word_and_suffix: Option<(&Token, Option<ast::CommandSuffix>)>,
) -> ast::SimpleCommand {
    match word_and_suffix {
        Some((word_or_name, suffix)) => ast::SimpleCommand {
            prefix: Some(prefix),
            word_or_name: Some(ast::Word::from(word_or_name)),
            suffix,
        },
        None => ast::SimpleCommand {
            prefix: Some(prefix),
            word_or_name: None,
            suffix: None,
        },
    }
}

pub(super) fn assignment_affix(
    assignment_and_word: (ast::Assignment, ast::Word),
) -> ast::CommandAffix {
    let (assignment, word) = assignment_and_word;
    ast::CommandAffix::AssignmentWord(assignment, word)
}

pub(super) fn process_substitution_affix(
    sub: (ast::ProcessSubstitutionDirection, ast::SubshellCommand),
) -> ast::CommandAffix {
    let (kind, subshell) = sub;
    ast::CommandAffix::ProcessSubstitution(kind, subshell)
}

pub(super) fn file_redirect(
    n: Option<ast::IoFd>,
    f: (ast::IoFileRedirectOperator, ast::IoFileRedirectTarget),
) -> ast::IoRedirect {
    let (kind, target) = f;
    ast::IoRedirect::File(n, kind, target)
}

pub(super) fn process_substitution_target(
    sub: (ast::ProcessSubstitutionDirection, ast::SubshellCommand),
) -> ast::IoFileRedirectTarget {
    let (kind, subshell) = sub;
    ast::IoFileRedirectTarget::ProcessSubstitution(kind, subshell)
}

pub(super) fn tab_stripped_here_document(here_tag: &Token, doc: &Token) -> ast::IoHereDocument {
    let requires_expansion = !here_tag.to_str().contains(['\'', '"', '\\']);
    ast::IoHereDocument {
        remove_tabs: true,
        requires_expansion,
        here_end: ast::Word::from(here_tag),
        doc: ast::Word::from(doc),
    }
}

pub(super) fn here_document(here_tag: &Token, doc: &Token) -> ast::IoHereDocument {
    let requires_expansion = !here_tag.to_str().contains(['\'', '"', '\\']);
    ast::IoHereDocument {
        remove_tabs: false,
        requires_expansion,
        here_end: ast::Word::from(here_tag),
        doc: ast::Word::from(doc),
    }
}

pub(super) fn array_assignment_word(
    w: &str,
    l: &SourceSpan,
    elements: &[&String],
    end: &Token,
    parser_options: &ParserOptions,
) -> Result<(ast::Assignment, ast::Word), &'static str> {
    let mut parsed = word::parse_array_assignment(w, elements, parser_options)?;

    let mut all_as_word = w.to_owned();
    all_as_word.push('(');
    for (i, e) in elements.iter().enumerate() {
        if i > 0 {
            all_as_word.push(' ');
        }
        all_as_word.push_str(e);
    }
    all_as_word.push(')');

    let loc = SourceSpan::within(l, end.location());
    parsed.loc = loc.clone();
    Ok((parsed, ast::Word::with_location(&all_as_word, &loc)))
}

pub(super) fn scalar_assignment_word(
    w: &str,
    l: &SourceSpan,
    parser_options: &ParserOptions,
) -> Result<(ast::Assignment, ast::Word), &'static str> {
    #[expect(
        clippy::map_err_ignore,
        reason = "the error type is `&'static str`, which has no place for a source"
    )]
    let mut parsed =
        word::parse_scalar_assignment(w, parser_options).map_err(|_| "not assignment word")?;
    parsed.loc = l.clone();
    Ok((parsed, ast::Word::with_location(w, l)))
}

pub(super) fn io_number(w: &str) -> Result<ast::IoFd, &'static str> {
    // A run of ASCII digits still need not fit in an `IoFd`; e.g.
    // `echo 99999999999999999999>&1` overflows. Decline the rule
    // instead of unwrapping, so the token is reconsidered as an
    // ordinary word rather than panicking the parser.
    #[expect(
        clippy::map_err_ignore,
        reason = "the error type is `&'static str`, which has no place for a source"
    )]
    let io_number = w.parse().map_err(|_| "io number out of range")?;
    Ok(io_number)
}

// add `2>&1` to the command if the pipeline is `|&`
fn add_pipe_extension_redirection(c: &mut ast::Command) {
    fn add_to_redirect_list(l: &mut Option<ast::RedirectList>, r: ast::IoRedirect) {
        if let Some(l) = l {
            l.0.push(r);
        } else {
            let v = vec![r];
            *l = Some(ast::RedirectList(v));
        }
    }

    let r = ast::IoRedirect::File(
        Some(2),
        ast::IoFileRedirectOperator::DuplicateOutput,
        ast::IoFileRedirectTarget::Fd(1),
    );

    match c {
        ast::Command::Simple(c) => {
            let r = ast::CommandAffix::IoRedirect(r);
            if let Some(l) = &mut c.suffix {
                l.0.push(r);
            } else {
                c.suffix = Some(ast::CommandSuffix(vec![r]));
            }
        }
        ast::Command::Compound(_, l) => add_to_redirect_list(l, r),
        ast::Command::Function(f) => add_to_redirect_list(&mut f.body.1, r),
    }
}

#[inline]
pub(super) fn locations_are_contiguous(loc_left: &SourceSpan, loc_right: &SourceSpan) -> bool {
    loc_left.end.index == loc_right.start.index
}
