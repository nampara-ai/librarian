//! A short numeric field can split a note number onto a separate line:
//! the general line grouper caps the length of a raised run relative
//! to the body. Require two independently composed, longer peers in
//! the column and recompose only the mark, keeping the measured bytes.
use super::{Ctx, Element};
use crate::layout::{Cell, Origin, Span, Word};
use std::collections::BTreeMap;

fn pair<'a>(ctx: &'a Ctx, c: &Cell) -> Option<(&'a Word, &'a Word)> {
    let [first, second] = c.words.as_slice() else {
        return None;
    };
    let a = ctx.word(*first);
    let b = ctx.word(*second);
    if c.header
        || c.col == 0
        || c.colspan != 1
        || c.rowspan != 1
        || !(1..=2).contains(&a.text.len())
        || !a.text.bytes().all(|v| v.is_ascii_digit())
        || b.text.len() > 24
        || !b.text.is_ascii()
        || !(0.4 * b.size..=0.70 * b.size).contains(&a.size)
        || !(0.0..=0.4 * b.size).contains(&(b.bbox.x - a.bbox.right()))
        || !(0.25 * b.size..=0.6 * b.size).contains(&(b.baseline - a.baseline))
        || a.bbox.overlap_y(&b.bbox) < 0.5 * a.bbox.h
        || [a, b].into_iter().any(|w| {
            w.origin != Origin::Native
                || w.ocr_typography()
                || w.rotated
                || w.leftward
                || w.hidden
                || w.reread
                || w.excluded.is_some()
                || w.quarter_turns != 0
                || w.has_glyph_readings()
                || w.marks != Default::default()
                || w.superscript_start.is_some()
                || !w.scripts.is_empty()
                || !w.bbox.finite()
                || w.size <= 0.
                || w.bbox.h <= 0.
                || w.bbox.w <= 0.
                || !c.bbox.contains_center(&w.bbox)
        })
        || ctx.font(*first).is_none()
        || ctx.font(*second).is_none()
        || c.text != format!("{} {}", a.text, b.text)
        || ctx.divided(a.bbox, b.bbox)
    {
        return None;
    }
    Some((a, b))
}

fn fits((a, b): (&Word, &Word), (x, y): (&Word, &Word)) -> bool {
    a.text == x.text
        && a.font == x.font
        && b.font == y.font
        && (a.size - x.size).abs() <= 0.1
        && (b.size - y.size).abs() <= 0.1
        && (b.bbox.right() - y.bbox.right()).abs() <= 0.15 * b.size
        && ((b.baseline - a.baseline) - (y.baseline - x.baseline)).abs() <= 0.08 * b.size
}

fn raised(note: &Word) -> Span {
    Span {
        end: note.text.len() as u32,
        superscript: true,
        ..Default::default()
    }
}

pub(in crate::layout) fn restore(ctx: &Ctx, e: &mut Element) {
    if e.rows < 4 || e.cols < 3 {
        return;
    }
    let mut witnesses = BTreeMap::new();
    for c in &e.cells {
        if c.spans.len() != 1 {
            continue;
        }
        let Some(pair @ (a, b)) = pair(ctx, c) else {
            continue;
        };
        let mut parts = b.text.strip_prefix('-').unwrap_or(&b.text).split(',');
        if c.spans[0] != raised(a)
            || !b.text.contains(',')
            || !parts.next().is_some_and(|s| {
                (1..=3).contains(&s.len()) && s.bytes().all(|v| v.is_ascii_digit())
            })
            || !parts.all(|s| s.len() == 3 && s.bytes().all(|v| v.is_ascii_digit()))
        {
            continue;
        }
        let (sample, row, confirmed) = witnesses.entry(c.col).or_insert((pair, c.row, false));
        if *row != c.row && fits(*sample, pair) {
            *confirmed = true
        }
    }
    if witnesses.is_empty() {
        return;
    }
    for c in &mut e.cells {
        if !c.spans.is_empty() {
            continue;
        }
        let Some(&(sample, _, true)) = witnesses.get(&c.col) else {
            continue;
        };
        let Some(pair @ (a, b)) = pair(ctx, c) else {
            continue;
        };
        let s = b.text.strip_prefix('-').unwrap_or(&b.text);
        if (1..=3).contains(&s.len()) && s.bytes().all(|v| v.is_ascii_digit()) && fits(sample, pair)
        {
            c.spans.push(raised(a));
        }
    }
}
