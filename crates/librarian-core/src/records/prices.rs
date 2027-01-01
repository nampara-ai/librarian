//! A printed price is optional. Require the native spelling, a single
//! baseline and an independently ruled amount column. Raw table cells
//! survive when the map lacks enough evidence or contains a conflict.
use super::{
    Cell, Table,
    bands::{Page, Pages},
};
use crate::layout::{Origin, Word};
use std::collections::BTreeMap;

fn label_end(s: &str) -> bool {
    // A trailing group may be the leading digits of a split price.
    // A sign in parentheses can describe how to apply the next cell.
    let s = s.trim_end().trim_end_matches(':').trim_end();
    s.ends_with(char::is_alphabetic)
        || s.strip_suffix('%').is_some_and(|prefix| {
            prefix
                .split_whitespace()
                .next_back()
                .is_some_and(|part| part.bytes().all(|c| c.is_ascii_digit()))
        })
}

pub(super) fn positioned<'a>(cell: &Cell, page: &'a Page, label: bool) -> Option<Vec<&'a Word>> {
    if cell.words.is_empty() || cell.words.len() > 64 || cell.spans.iter().any(|s| s.subscript) {
        return None;
    }
    let mut slots = Vec::new();
    for &id in &cell.words {
        let w = page.words.get(id as usize)?;
        let b = w.bbox;
        if w.origin != Origin::Native
            || w.hidden
            || w.rotated
            || w.reread
            || w.excluded.is_some()
            || w.quarter_turns != 0
            || w.leftward
            || !w.scripts.is_empty()
            || w.has_glyph_readings()
            || w.superscript_start.is_some()
            || w.marks.strikeout
            || w.text.trim().is_empty()
            || !b.finite()
            || w.size <= 0.
            || w.baseline <= 0.
            || !w.baseline.is_finite()
            || !w.size.is_finite()
            || b.h <= 0.
            || b.w <= 0.
            || b.y < cell.bbox.y - 1.
            || b.bottom() > cell.bbox.bottom() + 1.
            || b.x < cell.bbox.x - 1.
            || b.right() > cell.bbox.right() + 1.
                && !(label && w.text == ":" && b.right() <= cell.bbox.right() + w.size)
        {
            return None;
        }
        slots.push(w);
    }
    cell.text
        .split_whitespace()
        .eq(slots.iter().flat_map(|w| w.text.split_whitespace()))
        .then_some(slots)
}

fn agrees(label: &Cell, amount: &Cell, page: &Page) -> Option<()> {
    if !label_end(&label.text)
        || (label.bbox.right() - amount.bbox.x).abs() > 1.
        || label.bbox.overlap_y(&amount.bbox) <= 0.
    {
        return None;
    }
    let labels = positioned(label, page, true)?;
    let values = positioned(amount, page, false)?;
    let anchor = values[0];
    if values
        .iter()
        .any(|w| (w.baseline - anchor.baseline).abs() > 1. || w.bbox.overlap_y(&anchor.bbox) <= 0.)
        || values.windows(2).any(|w| {
            w[1].bbox.x < w[0].bbox.right() - 1. || w[1].bbox.x - w[0].bbox.right() > anchor.size
        })
        || !labels.iter().any(|w| w.bbox.overlap_y(&anchor.bbox) > 0.)
        || labels.iter().any(|w| w.bbox.right() >= anchor.bbox.x)
    {
        return None;
    }
    for edge in [amount.bbox.x, amount.bbox.right()] {
        if !page.rules.iter().any(|r| {
            r.finite()
                && r.w.abs() <= 1.
                && (r.cx() - edge).abs() <= 1.
                && r.y <= amount.bbox.y + 1.
                && r.bottom() >= amount.bbox.bottom() - 1.
        }) {
            return None;
        }
    }
    let region = label.bbox.union(&amount.bbox);
    if page.words.iter().enumerate().any(|(i, w)| {
        region.contains_center(&w.bbox)
            && !amount.words.contains(&(i as u32))
            && !label.words.contains(&(i as u32))
    }) {
        return None;
    }
    Some(())
}

pub(super) fn verify(tables: &mut [Table], bytes: &[u8], evidence: Option<&Pages>) {
    if !tables.iter().any(|t| {
        !t.printed_prices.is_empty()
            || t.printed_unit.is_some()
            || super::amounts::references::needed(t)
    }) {
        return;
    }
    // Only revisit positioned words for a candidate. The ordinary
    // projection does not retain a second transcript.
    let pages = if evidence.is_none() {
        serde_json::from_slice::<Pages>(bytes).ok()
    } else {
        None
    };
    let by_id: BTreeMap<_, _> = evidence
        .or(pages.as_ref())
        .into_iter()
        .flat_map(|p| &p.pages)
        .map(|p| (p.number, p))
        .collect();
    let mut remaining = 8_000_000usize;
    let mut reference_budget = 8_000_000usize;
    for t in tables {
        if super::amounts::references::needed(t)
            && let Some(page) = by_id.get(&t.page)
        {
            super::amounts::references::recover(t, page, &mut reference_budget);
        }
        if let Some(note) = t.printed_unit.take()
            && t.unit_source.is_none()
            && let Some(page) = by_id.get(&t.page)
            && let Some(next) = remaining.checked_sub(page.words.len())
        {
            remaining = next;
            if note.matches(page) {
                t.printed_unit = Some(note);
            }
        }
        t.printed_prices.retain(|price| {
            let Some(page) = by_id.get(&t.page) else {
                return false;
            };
            let Some(next) =
                remaining.checked_sub(page.rules.len().saturating_add(page.words.len()))
            else {
                return false;
            };
            remaining = next;
            let [label, value] = t.records[price.row as usize].cells.as_slice() else {
                return false;
            };
            agrees(label, value, page).is_some()
        })
    }
}
