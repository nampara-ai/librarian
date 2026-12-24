//! Recover horizontal breaks across two prose columns. The column reader can
//! place a side caption after the left column's text and notes. Only move whole
//! blocks in a fresh projection, leaving their IDs, words and source geometry intact.
use super::Block;
use crate::layout::{Element, PageInput, Rect, Role};

fn opener(blocks: &[Block], width: f32, right: bool) -> Option<&Element> {
    blocks
        .iter()
        .filter(|b| b.visible())
        .map(|b| &b.element)
        .filter(|e| {
            e.role == Role::Paragraph
                && e.words.len() >= 16
                && e.font_size > 0.0
                && e.bbox.h >= e.font_size * 2.0
                && e.bbox.w >= width * 0.26
                && e.bbox.w < width * 0.51
                && (e.bbox.cx() > width * 0.5) == right
        })
        .min_by(|a, b| a.bbox.y.total_cmp(&b.bbox.y))
}

// A short horizontal rule at the start of each column followed by smaller
// type is strong evidence of a shared footnote area. A single line might
// just be an underline or a local section break.
fn notes(page: &PageInput, blocks: &[Block], pair: [&Element; 2], em: f32) -> Option<[Rect; 2]> {
    let separator = |e: &Element| {
        let mut rules = page.rules.iter().filter(|r| {
            (r.x - e.bbox.x).abs() <= em
                && r.h <= 0.15 * em
                && r.y > page.height * 0.5
                && r.y > e.bbox.bottom()
                && (0.1..0.55).contains(&(r.w / e.bbox.w))
        });
        let line = *rules.next()?;
        rules.next().is_none().then_some(line)
    };
    let rules = [separator(pair[0])?, separator(pair[1])?];
    if (rules[0].y - rules[1].y).abs() > 3.0 * em || (rules[0].w - rules[1].w).abs() > em {
        return None;
    }
    let middle = (pair[0].bbox.right() + pair[1].bbox.x) * 0.5;
    let mut nearest = [f32::MAX; 2];
    for b in blocks.iter().filter(|b| b.visible()) {
        let e = &b.element;
        let col = usize::from(e.bbox.cx() > middle);
        let line = rules[col];
        if e.bbox.bottom() <= line.y {
            continue;
        }
        if e.bbox.y < line.y
            || e.bbox.x < pair[col].bbox.x - em
            || e.bbox.right() > pair[col].bbox.right() + em
            || e.role != Role::Paragraph
            || e.font_size <= 0.0
            || e.font_size >= 0.96 * em
        {
            return None;
        }
        nearest[col] = nearest[col].min(e.bbox.y - line.y);
    }
    nearest.iter().all(|gap| *gap <= 2.0 * em).then_some(rules)
}

pub(super) fn order(page: &PageInput, blocks: &mut [Block]) {
    let (Some(left), Some(right)) = (
        opener(blocks, page.width, false),
        opener(blocks, page.width, true),
    ) else {
        return;
    };
    let em = left.font_size.min(right.font_size);
    if left.bbox.right() >= right.bbox.x
        || left.font_size.max(right.font_size) > 1.1 * em
        || (left.bbox.y - right.bbox.y).abs() > em
        || (left.bbox.w - right.bbox.w).abs() > 3.0 * em
    {
        return;
    }
    let top = left.bbox.y.min(right.bbox.y);
    let above = |e: &Element| e.bbox.bottom() + 0.5 * em <= top;
    let is_above = |role| {
        blocks
            .iter()
            .any(|b| b.visible() && b.element.role == role && above(&b.element))
    };
    let figure = is_above(Role::Caption)
        && is_above(Role::Picture)
        && blocks
            .iter()
            .filter(|b| b.visible())
            .all(|b| above(&b.element) || b.element.bbox.y >= top);
    let notes = notes(page, blocks, [left, right], em);
    if !figure && notes.is_none() {
        return;
    }
    let middle = (left.bbox.right() + right.bbox.x) * 0.5;
    // Stable within each band. A left note may start higher than the final
    // line of the opposite body column, so use that column's own separator.
    blocks.sort_by_key(|b| {
        let e = &b.element;
        if figure && above(e) {
            0
        } else if notes.is_some_and(|rules| e.bbox.y >= rules[usize::from(e.bbox.cx() > middle)].y)
        {
            2
        } else {
            1
        }
    });
}
