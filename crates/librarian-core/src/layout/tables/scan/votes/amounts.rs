//! Attach OCR fragments to a measured field only when both its position
//! and the complete spelling support a single reading.
use super::{Axes, Ctx, Rect, number};
use crate::layout::blocks::cell_text;

const MONEY: &str = "$€£¥₹";
const MINUS: &str = "-−–\u{2014}";

pub(super) fn fragment(s: &str) -> bool {
    !s.is_empty()
        && !number(s)
        && s.chars().all(|c| {
            c.is_ascii_digit() || MONEY.contains(c) || MINUS.contains(c) || "+()%.,".contains(c)
        })
}

// Test the printed sequence as a whole. Do not interpret the amount,
// pick a locale, supply a missing parenthesis or change a dash.
fn amount(s: &str) -> bool {
    let currency = |c| MONEY.contains(c);
    let sign = |c| c == '+' || MINUS.contains(c);
    let mut text = s;
    let mut unit = false;
    if let Some(rest) = text.strip_prefix(currency) {
        unit = true;
        text = rest;
    }
    if let Some(rest) = text.strip_prefix('(') {
        let Some(inner) = rest.strip_suffix(')') else {
            return false;
        };
        text = inner;
    } else if let Some(rest) = text.strip_prefix(sign) {
        text = rest;
    }
    if !unit && let Some(rest) = text.strip_prefix(currency) {
        unit = true;
        text = rest;
    }
    if !unit {
        text = text.strip_suffix('%').unwrap_or(text);
    }
    text.split(['.', ','])
        .all(|digits| !digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit()))
}

fn tight(ctx: &Ctx, a: u32, b: u32, axes: Axes) -> bool {
    let (l, r) = (ctx.word(a), ctx.word(b));
    let gap = r.bbox.x - l.bbox.right();
    let span = l.bbox.union(&r.bbox);
    let y0 = l.bbox.cy().min(r.bbox.cy());
    let y1 = l.bbox.cy().max(r.bbox.cy());
    // A closing parenthesis can overlap the OCR box of the number.
    // Its matching opening mark must survive the whole-cell check.
    let paired = r.text == ")" || l.text == "(";
    let next = if paired {
        l.bbox.cx() < r.bbox.cx() && gap <= 1.25 * axes.em
    } else {
        (-0.15 * axes.em..=0.8 * axes.em).contains(&gap)
    };
    next && (axes.level(l.bbox) - axes.level(r.bbox)).abs() <= 0.5 * axes.em
        && !ctx.page.rules.iter().any(|rule| {
            if rule.h > rule.w {
                rule.y <= y1
                    && rule.bottom() >= y0
                    && rule.cx() > l.bbox.cx()
                    && rule.cx() < r.bbox.cx()
            } else {
                rule.cy() > y0 && rule.cy() < y1 && rule.overlap_x(&span) > 0.
            }
        })
        && !(l.text.ends_with(|c: char| c.is_ascii_digit())
            && r.text.starts_with(|c: char| c.is_ascii_digit()))
}

pub(super) fn place(
    ctx: &Ctx,
    corridors: &[Rect],
    values: Vec<Option<u32>>,
    pieces: Vec<u32>,
    axes: Axes,
) -> Option<Vec<Vec<u32>>> {
    let mut fields: Vec<Vec<u32>> = values.iter().map(|v| v.iter().copied().collect()).collect();
    if corridors.is_empty() {
        return Some(fields);
    }

    let bx = |i| ctx.word(i).bbox;
    for id in pieces {
        let b = bx(id);
        let mut possible = corridors.iter().enumerate().filter(|(_, lane)| {
            b.right() >= lane.x - 1.5 * axes.em && b.x <= lane.right() + 1.5 * axes.em
        });
        let (k, lane) = possible.next()?;
        if possible.next().is_some() || fields[k].len() >= 6 {
            return None;
        }
        if values[k].is_none() {
            // An isolated dash can denote an empty entry. Withhold it if
            // either neighboring field could claim the sign.
            let s = &ctx.word(id).text;
            if !fields[k].is_empty()
                || s.chars().count() != 1
                || !MINUS.contains(s)
                || b.cx() < lane.x - 0.5 * axes.em
                || b.cx() > lane.right() + 0.5 * axes.em
            {
                return None;
            }
        }
        fields[k].push(id);
    }
    for ids in &mut fields {
        // A partial numeric word may locate a column. A dangling opening
        // parenthesis or duplicate sign cannot certify a complete cell.
        if let [id] = ids.as_slice() {
            let s = &ctx.word(*id).text;
            if number(s) && !amount(s) {
                return None;
            }
            continue;
        }
        if ids.is_empty() {
            continue;
        }
        ids.sort_by(|&i, &j| bx(i).x.total_cmp(&bx(j).x));
        if !ids.windows(2).all(|p| tight(ctx, p[0], p[1], axes)) {
            return None;
        }
        let joined: String = ids.iter().map(|&i| ctx.word(i).text.as_str()).collect();
        if !amount(&joined)
            || !cell_text(ctx, ids)
                .text
                .split_whitespace()
                .flat_map(str::chars)
                .eq(joined.chars())
        {
            return None;
        }
    }
    Some(fields)
}
