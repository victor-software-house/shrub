use std::iter;

use itertools::Itertools;
use shrub_parser::word;
use shrub_parser::word::BraceExpressionOrText;

pub(crate) fn generate_and_combine_brace_expansions(
    pieces: Vec<BraceExpressionOrText>,
) -> impl IntoIterator<Item = String> {
    let expansions: Vec<Vec<String>> = pieces
        .into_iter()
        .map(|piece| expand_brace_expr_or_text(piece).collect())
        .collect();

    expansions
        .into_iter()
        .multi_cartesian_product()
        .map(|v| v.join(""))
}

fn expand_brace_expr_or_text(beot: BraceExpressionOrText) -> Box<dyn Iterator<Item = String>> {
    match beot {
        BraceExpressionOrText::Expr(members) => {
            // Chain all member iterators together
            Box::new(members.into_iter().flat_map(expand_brace_expr_member))
        }
        BraceExpressionOrText::Text(text) => Box::new(iter::once(text)),
    }
}

fn expand_brace_expr_member(bem: word::BraceExpressionMember) -> Box<dyn Iterator<Item = String>> {
    match bem {
        word::BraceExpressionMember::NumberSequence {
            start,
            end,
            increment,
            zero_padded_width,
        } => {
            let increment = increment.unsigned_abs().max(1);

            // A bound written with a leading zero asks for every member to be
            // padded out to the width of the longer bound, so
            // `{01..10}` counts `01 02 ...` and not `1 2 ...`. The
            // sign takes one of those columns.
            let format = move |n: i64| {
                zero_padded_width.map_or_else(|| n.to_string(), |width| std::format!("{n:0width$}"))
            };

            if start <= end {
                let step = usize::try_from(increment).unwrap_or(usize::MAX);
                Box::new((start..=end).step_by(step).map(format))
            } else {
                // Iterate from start down to end by decrementing.
                Box::new(
                    iter::successors(Some(start), move |&n| {
                        let next = n.checked_sub_unsigned(increment)?;
                        (next >= end).then_some(next)
                    })
                    .map(format),
                )
            }
        }

        word::BraceExpressionMember::CharSequence {
            start,
            end,
            increment,
        } => {
            let increment = increment.unsigned_abs().max(1);

            if start <= end {
                let step = usize::try_from(increment).unwrap_or(usize::MAX);
                Box::new((start..=end).step_by(step).map(|c| c.to_string()))
            } else {
                // Iterate from start down to end by decrementing.
                let increment = u32::try_from(increment).unwrap_or(u32::MAX);
                Box::new(
                    iter::successors(Some(start), move |&c| {
                        let next = char::from_u32(u32::from(c).checked_sub(increment)?)?;
                        (next >= end).then_some(next)
                    })
                    .map(|c| c.to_string()),
                )
            }
        }

        word::BraceExpressionMember::Child(elements) => {
            // Chain all element iterators together
            Box::new(generate_and_combine_brace_expansions(elements).into_iter())
        }
    }
}
