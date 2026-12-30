//! Narrow columns can force a single printed code to wrap after
//! every character. A row of such headers is unlike stacked values.
use super::{Ctx, Element};
use crate::layout::{Cell, Origin, text::word_baseline};
use std::collections::BTreeMap;

fn code(ctx: &Ctx, cell: &Cell) -> Option<String> {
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
    if !(2.0..=72.).contains(&em) || cell.bbox.w > 2.6 * em || cell.bbox.h < 2. * cell.bbox.w {
        return None;
    }
    let mut previous = None;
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
        if let Some(top) = previous
            && !(0.8..=1.6).contains(&((y - top) / em))
        {
            return None;
        }
        previous = Some(y);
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
        if let Some(label) = code(ctx, c) {
            bands.entry(c.row).or_default().push((i, label));
        }
    }
    for band in bands.into_values() {
        if band.len() < 3
            || band
                .iter()
                .filter(|(_, s)| s.contains(['-', '–', '‐']))
                .count()
                < 2
        {
            continue;
        }
        for (i, label) in band {
            e.cells[i].text = label;
        }
    }
}
