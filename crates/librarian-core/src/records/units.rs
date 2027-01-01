//! A scale note outside the cells is a quotation with its own address.
//! It cannot supply a missing column header, change a decimal or establish
//! that a particular row is denominated in the indicated unit.
use super::{Element, Role, amounts, bands::Page};
use crate::layout::{Origin, Rect};
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize, JsonSchema)]
pub struct PrintedUnit {
    pub page: u32,
    /// ID of the adjacent table caption.
    pub caption: String,
    /// ID of the separate paragraph containing the printed unit.
    pub element: String,
    pub text: String,
    pub bbox: Rect,
    pub words: Vec<u32>,
    #[serde(skip)]
    caption_start: u32,
    #[serde(skip)]
    gap: (f32, f32),
}

fn notation(text: &str) -> bool {
    if text.len() > 128 {
        return false;
    }
    let s = text.trim();
    let Some(body) = s
        .strip_prefix('[')
        .and_then(|x| x.strip_suffix(']'))
        .or_else(|| s.strip_prefix('(').and_then(|x| x.strip_suffix(')')))
    else {
        return false;
    };
    let body = body.trim();
    if amounts::unit(body) {
        return true;
    }
    // A currency sign can directly precede a scale without the word 'in'.
    let Some(scale) = body.strip_prefix(['$', '€', '£', '¥']) else {
        return false;
    };
    matches!(
        scale.trim().to_ascii_lowercase().as_str(),
        "hundreds" | "thousands" | "millions" | "billions" | "trillions"
    )
}

pub(super) fn candidates(elements: &[Element]) -> BTreeMap<String, PrintedUnit> {
    let mut result = BTreeMap::new();
    for window in elements.windows(3) {
        let [title, note, table] = window else {
            continue;
        };
        if table.role != Role::Table
            || note.role != Role::Paragraph
            || title.role != Role::Caption
            || !title
                .text
                .split_whitespace()
                .next()
                .is_some_and(|s| s.eq_ignore_ascii_case("table"))
            || title.words.is_empty()
            || title.order.checked_add(1) != Some(note.order)
            || note.order.checked_add(1) != Some(table.order)
            || note.confidence != 1.0
            || !notation(&note.text)
            || !(1..=12).contains(&note.words.len())
            || window.iter().any(|e| {
                e.page != table.page
                    || e.id.len() > 128
                    || e.origin != Origin::Native
                    || e.continues
                    || !e.bbox.finite()
                    || e.bbox.h <= 0.
                    || e.bbox.w <= 0.
            })
        {
            continue;
        }
        let (a, b, c) = (title.bbox, note.bbox, table.bbox);
        if !(0.0..=b.h).contains(&(b.y - a.bottom()))
            || !(0.0..=b.h).contains(&(c.y - b.bottom()))
            || a.overlap_x(&c) < a.w * 0.85
            || (b.cx() - c.cx()).abs() > b.h
            || b.w > c.w * 0.75
        {
            continue;
        }
        result.insert(
            table.id.clone(),
            PrintedUnit {
                page: table.page,
                caption: title.id.clone(),
                element: note.id.clone(),
                text: note.text.clone(),
                bbox: b,
                words: note.words.clone(),
                caption_start: title.words[0],
                gap: (a.bottom(), c.y),
            },
        );
    }
    result
}

impl PrintedUnit {
    // Recheck actual word spelling and the whole line, including possible
    // qualifications printed next to the note. Require exclusive ownership.
    pub(super) fn matches(&self, page: &Page) -> bool {
        if !page
            .words
            .get(self.caption_start as usize)
            .is_some_and(|w| {
                w.origin == Origin::Native
                    && w.excluded.is_none()
                    && !w.hidden
                    && !w.marks.strikeout
                    && w.text.trim().eq_ignore_ascii_case("table")
            })
        {
            return false;
        }
        let mut baseline = None;
        let mut line = None;
        let mut right = None;
        let mut parts = Vec::new();
        for &id in &self.words {
            let Some(word) = page.words.get(id as usize) else {
                return false;
            };
            let b = word.bbox;
            if word.origin != Origin::Native
                || word.hidden
                || word.rotated
                || word.reread
                || word.excluded.is_some()
                || word.quarter_turns != 0
                || word.leftward
                || !word.scripts.is_empty()
                || word.has_glyph_readings()
                || word.superscript_start.is_some()
                || word.marks.strikeout
                || !word.baseline.is_finite()
                || word.baseline <= 0.
                || !word.size.is_finite()
                || word.size <= 0.
                || (word.baseline - *baseline.get_or_insert(word.baseline)).abs()
                    > 0.15 * self.bbox.h
                || word.confidence != 1.0
                || !b.finite()
                || b.w <= 0.
                || b.h <= 0.
                || word.text.trim().is_empty()
                || !self.bbox.grow(1.).contains_point(b.x, b.y)
                || !self.bbox.grow(1.).contains_point(b.right(), b.bottom())
                || b.overlap_y(&self.bbox) < self.bbox.h * 0.5
                || line.replace(word.line).is_some_and(|l| l != word.line)
                || right.replace(b.right()).is_some_and(|x| x > b.x + 1.)
            {
                return false;
            }
            parts.extend(word.text.split_whitespace());
        }
        self.text.split_whitespace().eq(parts)
            && !page.words.iter().enumerate().any(|(i, w)| {
                !w.hidden
                    && w.excluded.is_none()
                    && (line == Some(w.line)
                        || (self.gap.0..self.gap.1).contains(&w.bbox.cy())
                        || w.bbox.overlap_y(&self.bbox) > 0.25 * self.bbox.h)
                    && !self.words.contains(&(i as u32))
            })
    }
}
