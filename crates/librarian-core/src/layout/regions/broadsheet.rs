//! A scanned broadsheet can have very narrow full-height gutters.
//! One projecting letter is enough to close a whitespace cut. Require
//! independent support from paragraph boxes and from the actual words
//! before separating columns. Never split a glyph, figure or table.
use super::{Ctx, Entry, Item, Rect, RegionKind, median};
use crate::layout::bidi;

struct Column {
    left: f32,
    right: f32,
}

fn column_bounds(ctx: &Ctx) -> Option<Vec<Column>> {
    let page = ctx.page;
    let regions = page.regions.as_deref()?;
    let mut boxes: Vec<Rect> = regions
        .iter()
        .filter(|r| r.kind == RegionKind::Text && r.score >= 0.5)
        .map(|r| r.bbox)
        .collect();
    if boxes.len() < 24 || boxes.iter().any(|r| !r.finite() || r.w <= 0. || r.h <= 0.) {
        return None;
    }
    let width = median(&mut boxes.iter().map(|r| r.w).collect::<Vec<_>>());
    if !(0.060 * page.width..=0.26 * page.width).contains(&width) {
        return None;
    }
    boxes.retain(|b| (b.w - width).abs() <= 0.16 * width);
    boxes.sort_by(|a, b| a.cx().total_cmp(&b.cx()));
    let mut columns = Vec::new();
    for strip in boxes.chunk_by(|a, b| b.cx() - a.cx() < 0.22 * width) {
        if strip.len() < 5
            || strip.last()?.cx() - strip[0].cx() > 0.22 * width
            || !strip.iter().any(|r| r.y < 0.24 * page.height)
            || !strip.iter().any(|r| r.bottom() > 0.76 * page.height)
        {
            return None;
        }
        let left = median(&mut strip.iter().map(|r| r.x).collect::<Vec<_>>());
        let right = median(&mut strip.iter().map(Rect::right).collect::<Vec<_>>());
        columns.push(Column { left, right });
    }
    if !(4..=12).contains(&columns.len())
        || columns.last()?.right - columns[0].left < 0.72 * page.width
        || columns
            .windows(2)
            .any(|pair| !(0.0..=0.24 * width).contains(&(pair[1].left - pair[0].right)))
    {
        return None;
    }
    Some(columns)
}

fn supported(ctx: &Ctx, column: &Column, entries: &[Entry]) -> bool {
    let mut count = 0;
    let mut prose = 0;
    let mut left = 0u16;
    let mut right = 0u16;
    let slack = 0.085 * (column.right - column.left);
    for e in entries {
        let Item::Word(id) = e.item else { continue };
        let word = ctx.word(id);
        if word.leftward || word.quarter_turns != 0 || bidi::word_kind(&word.text).right_to_left() {
            return false;
        }
        count += 1;
        if word
            .text
            .chars()
            .filter(|c| c.is_alphabetic())
            .nth(2)
            .is_some()
        {
            prose += 1;
        }
        let band = 1u16 << (e.bbox.cy() * 12.0 / ctx.page.height).clamp(0., 11.) as u32;
        if (e.bbox.x - column.left).abs() <= slack {
            left |= band;
        }
        if (e.bbox.right() - column.right).abs() <= slack {
            right |= band;
        }
    }
    // Both edges must be populated down the sheet, not just in a
    // cluster of labels or a header across otherwise empty columns.
    count >= 120 && prose * 3 >= count && (left & right).count_ones() >= 8
}

pub(super) fn strips(ctx: &Ctx, entries: &[Entry]) -> Option<Vec<Vec<Entry>>> {
    if entries.len() < 1200 || !ctx.page.height.is_finite() || ctx.page.height <= 0. {
        return None;
    }
    let cols = column_bounds(ctx)?;
    let cuts: Vec<f32> = cols
        .windows(2)
        .map(|c| (c[0].right + c[1].left) * 0.5)
        .collect();
    let overhang = 0.25 * ctx.stats.body.clamp(1., 20.);
    let crosses = |b: Rect, slack: f32| {
        cuts.iter()
            .any(|&x| b.x + slack < x && x < b.right() - slack)
    };
    if ctx
        .page
        .regions
        .as_deref()?
        .iter()
        .any(|r| crosses(r.bbox, overhang))
    {
        return None;
    }
    let mut strips = vec![Vec::new(); cols.len()];
    let mut touches = 0;
    for e in entries {
        let b = e.bbox;
        if !b.finite() {
            return None;
        }
        if crosses(b, 0.) {
            touches += 1;
            if !matches!(e.item, Item::Word(_))
                || touches > cuts.len()
                || b.w <= 2. * overhang
                || crosses(b, overhang)
            {
                return None;
            }
        }
        let i = cuts.partition_point(|&x| x < b.cx());
        strips[i].push(*e);
    }
    if !cols
        .iter()
        .zip(&strips)
        .all(|(column, entries)| supported(ctx, column, entries))
    {
        return None;
    }
    Some(strips)
}
