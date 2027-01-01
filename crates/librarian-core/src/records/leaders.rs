//! Preserve the literal type and the ink separately. A damaged text map
//! may report a dash for each dot. A reader can merge several into an
//! ellipsis or omit them. Neither spelling establishes a numeric value.
use crate::layout::{Cell, Exclusion, Origin, PageInput, Role, Word};
use crate::studio::Block;
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Serialize, JsonSchema)]
pub struct DotLeader {
    pub row: u32,
    pub col: u32,
    /// Native word on the same page. It may be excluded from the transcript.
    pub source_word: u32,
    pub count: u8,
}

#[derive(Clone, Copy, Serialize, JsonSchema)]
pub struct PairedDash {
    pub row: u32,
    pub col: u32,
    /// One optical separator spanning exactly two printed glyphs.
    pub word: u32,
    pub source_word: u32,
}

#[derive(Default)]
pub(crate) struct Cells {
    pub dots: BTreeMap<(u32, u32), DotLeader>,
    pub dashes: BTreeMap<(u32, u32), PairedDash>,
}
pub(super) type Index = BTreeMap<String, Cells>;

pub(crate) fn observed(w: &Word) -> bool {
    w.native_measurements
        .as_ref()
        .is_some_and(|d| !d.dots.is_empty() || d.dash_pair.is_some())
}

// Only an undecodable source can explain an otherwise empty cell or
// disagree with a separately boxed optical ellipsis.
fn compatible(c: &Cell, id: u32, w: &Word, words: &[Word]) -> bool {
    if c.header
        || c.rowspan != 1
        || c.colspan != 1
        || c.legend_col.is_some()
        || c.spans
            .iter()
            .any(|s| s.strikeout || s.overprint || s.link.is_some())
        || !c.bbox.contains_point(w.bbox.x, w.bbox.y)
        || !c.bbox.contains_point(w.bbox.right(), w.bbox.bottom())
    {
        return false;
    }
    match (c.words.as_slice(), w.excluded) {
        ([slot], None) => *slot == id && c.text == w.text,
        ([], Some(Exclusion::Undecodable)) => c.text.is_empty(),
        ([slot], Some(Exclusion::Undecodable)) => words.get(*slot as usize).is_some_and(|v| {
            v.origin == Origin::Ocr
                && v.excluded.is_none()
                && !v.hidden
                && !v.rotated
                && !v.text.is_empty()
                && v.text == c.text
                && v.text.chars().all(|ch| matches!(ch, '.' | '…'))
                && v.scan_bounds().grow(1.).contains_center(&w.bbox)
        }),
        _ => false,
    }
}

// Scope this display correction to one OCR separator between words
// in the label column. Do not add or remove a sign on either side of a number.
fn separator(c: &Cell, id: u32, w: &Word, words: &[Word]) -> Option<PairedDash> {
    if w.excluded != Some(Exclusion::Undecodable)
        || c.header
        || c.col != 0
        || c.rowspan != 1
        || c.colspan != 1
        || c.legend_col.is_some()
        || !c.spans.is_empty()
        || !(3..=96).contains(&c.words.len())
        || c.text.len() > 2048
        || c.text.matches(" - ").count() != 1
    {
        return None;
    }
    let pair = w.native_measurements.as_ref()?.dash_pair?;
    let mut matched = None;
    let mut parts = c.text.split(' ');
    let mut slots = c.words.iter().copied().peekable();
    let mut prior: Option<&Word> = None;
    while let Some(i) = slots.next() {
        let v = words.get(i as usize)?;
        if v.origin != Origin::Ocr
            || v.excluded.is_some()
            || v.text.is_empty()
            || v.hidden
            || v.leftward
            || v.rotated
            || v.quarter_turns != 0
            || parts.next()? != v.text
        {
            return None;
        }
        if v.text == "-" {
            let a = prior?;
            let b = words.get(*slots.peek()? as usize)?;
            let r = v.scan_bounds();
            if matched.is_some()
                || a.line != v.line
                || v.line != b.line
                || !a.text.chars().all(char::is_alphabetic)
                || !b.text.chars().all(char::is_alphabetic)
                || a.bbox.right() > pair[0].x
                || b.bbox.x < pair[1].right()
                || !pair
                    .iter()
                    .all(|p| c.bbox.contains_center(p) && r.contains_center(p))
                || !pair[0]
                    .union(&pair[1])
                    .grow(0.1 * w.size)
                    .contains_center(&r)
                || r.w > w.size
                || r.h > 0.3 * w.size
            {
                return None;
            }
            matched = Some(PairedDash {
                row: c.row,
                col: c.col,
                word: i,
                source_word: id,
            });
        }
        prior = Some(v);
    }
    if parts.next().is_some() {
        return None;
    }
    matched
}

pub(super) fn locate<'a>(
    words: &[Word],
    width: f32,
    height: f32,
    cells: impl Iterator<Item = (&'a str, &'a Cell, bool)>,
) -> Index {
    if !words.iter().any(observed) {
        return Index::new();
    }
    let cells: Vec<_> = cells.take(65_537).collect();
    if cells.len() > 65_536 {
        return Index::new();
    }
    let mut out = Index::new();
    let mut budget = super::optical::MAX_PAIRS;
    for (i, w) in words.iter().enumerate().filter(|(_, w)| observed(w)) {
        if !w.valid_native_measurements(width, height) {
            continue;
        }
        let bars = w.native_measurements.as_ref().and_then(|m| m.dash_pair);
        let ink = bars.map_or(w.bbox, |[a, b]| a.union(&b));
        let mut owner = None;
        for &(key, c, original) in &cells {
            if budget == 0 {
                return Index::new();
            }
            budget -= 1;
            if !c.bbox.contains_center(&ink) {
                continue;
            }
            if !original || owner.is_some() {
                owner = None;
                break;
            }
            owner = Some((key, c));
        }
        let Some((key, c)) = owner else { continue };
        if budget < words.len() {
            return Index::new();
        }
        budget -= words.len();
        // A competing native number, sign or second leader must never be
        // hidden by this display hint, even if it too was undecodable.
        if words.iter().enumerate().any(|(j, v)| {
            i != j
                && v.origin == Origin::Native
                && !v.hidden
                && matches!(v.excluded, None | Some(Exclusion::Undecodable))
                && if bars.is_some() {
                    ink.intersection_area(&v.bbox) > 0.
                } else {
                    c.bbox.contains_center(&v.bbox)
                }
        }) {
            continue;
        }
        if bars.is_some() {
            if let Some(run) = separator(c, i as u32, w, words) {
                out.entry(key.to_owned())
                    .or_default()
                    .dashes
                    .insert((c.row, c.col), run);
            }
            continue;
        }
        if !compatible(c, i as u32, w, words) {
            continue;
        }
        let dots = DotLeader {
            row: c.row,
            col: c.col,
            source_word: i as u32,
            count: w.text.len() as u8,
        };
        out.entry(key.to_owned())
            .or_default()
            .dots
            .insert((c.row, c.col), dots);
    }
    out
}

pub(crate) fn current<'a>(p: &PageInput, blocks: impl Iterator<Item = &'a Block>) -> Index {
    locate(
        &p.words,
        p.width,
        p.height,
        blocks
            .filter(|b| b.element.page == p.number && b.element.role == Role::Table)
            .flat_map(|b| {
                b.element
                    .cells
                    .iter()
                    .map(move |c| (b.element.id.as_str(), c, b.visible() && !b.cell_replaced(c)))
            }),
    )
}
