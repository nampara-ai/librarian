//! Narrow columns can force a single printed code to wrap after
//! every character. A row of such headers is unlike stacked values.
use super::{Ctx, Element};
use crate::layout::{Cell, Origin, text::word_baseline};
use std::collections::BTreeMap;

fn code(ctx: &Ctx, cell: &Cell, terminal: bool) -> Option<String> {
    if !cell.header
        || cell.colspan != 1
        || !cell.spans.is_empty()
        || !(2..=12).contains(&cell.words.len())
        || cell.text.len() > 48
    {
        return None;
    }
    let first = ctx.word(cell.words[0]);
    let em = first.size;
    if !(2.0..=72.).contains(&em)
        || cell.bbox.w > 2.6 * em
        || cell.bbox.h < (if terminal { 1.5 } else { 2. }) * cell.bbox.w
    {
        return None;
    }
    // Some tables place one vertical abbreviation above an empty leaf
    // in the adjacent band. Only accept single letters on the same edge.
    if terminal
        && (!(3..=6).contains(&cell.words.len())
            || !cell.words.iter().all(|&i| {
                let w = ctx.word(i);
                matches!(w.text.as_bytes(), [b'A'..=b'Z'])
                    && (w.bbox.right() - first.bbox.right()).abs() < 0.1 * em
            }))
    {
        return None;
    }
    let mut previous: Option<(f32, f32)> = None;
    let mut lines = cell.text.split_whitespace();
    let mut printed = String::new();
    for &id in &cell.words {
        let w = ctx.word(id);
        if w.origin != Origin::Native
            || w.hidden
            || w.reread
            || w.rotated
            || w.leftward
            || w.font != first.font
            || (w.size - em).abs() > 0.08 * em
            || w.text.len() > 3
            || lines.next() != Some(w.text.as_str())
            || !cell.bbox.contains_center(&w.bbox)
            || (w.bbox.cx() - first.bbox.cx()).abs() > 0.8 * em
        {
            return None;
        }
        let y = word_baseline(w);
        if let Some((top, right)) = previous {
            let step = (y - top) / em;
            // A line-final hyphen can be in a second text object, with
            // a visible gap after the preceding letter on the same line.
            let join = step.abs() < 0.1
                && matches!(w.text.as_str(), "-" | "–" | "‐")
                && printed
                    .bytes()
                    .last()
                    .is_some_and(|b| b.is_ascii_uppercase())
                && w.bbox.x >= right
                && w.bbox.x - right <= em
                && (w.bbox.right() - first.bbox.right()).abs() < 0.15 * em;
            if !join && !(0.8..=1.6).contains(&step) {
                return None;
            }
        }
        previous = Some((y, w.bbox.right()));
        printed.push_str(&w.text);
    }
    if lines.next().is_some() {
        return None;
    }
    // One complete code, optionally followed by a second numeric value.
    // Do not infer boundaries between multiple adjacent codes.
    let caps = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_uppercase());
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    let (name, other) = printed
        .split_once('&')
        .map_or((printed.as_str(), None), |(s, t)| (s, Some(t)));
    let form = if let Some((stem, suffix)) = name.split_once(['-', '–', '‐']) {
        caps(stem) && (digits(suffix) || (other.is_none() && caps(suffix)))
    } else {
        other.is_none() && caps(name)
    };
    if !form || other.is_some_and(|s| !digits(s)) {
        return None;
    }
    Some(other.map_or_else(|| name.to_owned(), |value| format!("{name} & {value}")))
}

pub(in crate::layout) fn restore(ctx: &Ctx, e: &mut Element) {
    if e.cols < 4 {
        return;
    }
    let mut bands: BTreeMap<u32, Vec<_>> = BTreeMap::new();
    for (i, c) in e.cells.iter().enumerate() {
        if let Some(label) = code(ctx, c, false) {
            bands.entry(c.row).or_default().push((i, label));
        }
    }
    bands.retain(|_, band| {
        band.len() >= 3
            && band
                .iter()
                .filter(|(_, s)| s.contains(['-', '–', '‐']))
                .take(2)
                .count()
                == 2
    });
    if bands.is_empty() {
        return;
    }
    // One vertical abbreviation may sit directly above an empty leaf
    // in the same column. Never swallow text from another tier.
    let blank = e
        .cells
        .iter()
        .filter(|c| {
            c.header
                && c.colspan == 1
                && c.row > 0
                && bands.contains_key(&c.row)
                && c.words.is_empty()
                && c.text.is_empty()
        })
        .map(|c| (c.row - 1, c.col))
        .collect::<std::collections::BTreeSet<_>>();
    for c in &mut e.cells {
        if c.rowspan == 1
            && blank.contains(&(c.row, c.col))
            && let Some(label) = code(ctx, c, true)
        {
            c.text = label;
        }
    }
    for (i, label) in bands.into_values().flatten() {
        e.cells[i].text = label;
    }
}
