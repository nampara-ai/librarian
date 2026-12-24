//! Look only beside a line already recognized as a contents entry.
//! A crop may corroborate damaged digits. A detached number stays excluded
//! from the transcript and can only be offered for human review.
use crate::layout::{Exclusion, Origin, PageInput, RasterStatus, Rect, Role};
use crate::studio::{Block, Layer, SourceMap};

pub(in crate::studio) struct Line<'a> {
    pub page: &'a PageInput,
    pub block: &'a Block,
    pub slot: u32,
    pub crop: Rect,
    ink: Rect,
}

pub(in crate::studio) fn lines(map: &SourceMap) -> impl Iterator<Item = Line<'_>> {
    map.blocks.iter().filter_map(|b| line(map, b))
}

// Keep the reading edition's compact leader after a page-number
// acceptance. Other edits, including changes to the dots, stay literal.
pub(in crate::studio) fn appended(map: &SourceMap, b: &Block) -> bool {
    let Some(candidate) = line(map, b) else {
        return false;
    };
    let Some(other) = candidate.detached() else {
        return false;
    };
    let words = &candidate.page.words;
    let original = b
        .element
        .words
        .iter()
        .map(|&id| words[id as usize].text.trim());
    let revised = original.chain([words[other as usize].text.as_str()]);
    revised.eq(b.element.text.split(' '))
}

fn line<'a>(map: &'a SourceMap, b: &'a Block) -> Option<Line<'a>> {
    if b.layer != Layer::Contents || b.removed || b.element.role != Role::ListItem {
        return None;
    }
    let number = b.element.page;
    let p = map.input.pages.get(number.checked_sub(1)? as usize)?;
    let ids = &b.element.words;
    let &slot = ids.last()?;
    let end = p.words.get(slot as usize)?;
    let last = end.text.trim();
    if p.number != number
        || super::Row::terminal(last).is_some()
        || last.is_empty()
        || p.raster_regions.len() > 1024
        || p.images.len() > 32
        || p.images.is_empty()
    {
        return None;
    }
    // A short line of print with a scan behind it. Build the box
    // from the source even when a later edit has moved the block.
    let mut ink = end.bbox;
    let mut max_h = 0_f32;
    let mut label = false;
    for &id in ids {
        let w = p.words.get(id as usize)?;
        let r = w.bbox;
        if w.excluded.is_some()
            || w.rotated
            || w.quarter_turns != 0
            || !(w.origin == Origin::OcrLayer || (w.origin == Origin::Native && w.hidden))
            || !r.finite()
            || r.h <= 0.
            || r.w <= 0.
        {
            return None;
        }
        label |= w.text.contains(char::is_alphabetic);
        max_h = max_h.max(r.h);
        ink = ink.union(&r);
    }
    let h = ink.h;
    let area = p.width * p.height;
    if !label
        || h > 1.65 * max_h
        || h > 0.06 * p.height
        || !area.is_finite()
        || !p.images.iter().any(|r| {
            r.finite() && r.area() >= 0.4 * area && r.intersection_area(&ink) >= 0.8 * ink.area()
        })
    {
        return None;
    }
    // On dotted leaders a whole line can swamp an isolated digit.
    // Keep the last few dots as context for the number.
    let leader = last.chars().all(|c| ".…·‥".contains(c))
        && ids
            .iter()
            .rev()
            .map(|&i| p.words[i as usize].text.as_str())
            .take_while(|s| s.chars().all(|c| ".…·‥ ".contains(c)))
            .flat_map(str::chars)
            .filter(|c| !c.is_whitespace())
            .take(8)
            .count()
            >= 8;
    let left = if leader {
        (ink.right() - 8. * h).max(ink.x - h)
    } else {
        ink.x - h
    };
    let crop = Rect::from_edges(
        left.max(0.),
        (ink.y - 0.55 * h).max(0.),
        (ink.right() + 5. * h).min(p.width),
        (ink.bottom() + 0.55 * h).min(p.height),
    );
    (crop.finite() && crop.w > 0. && crop.h > 0. && crop.area() <= 0.08 * area).then_some(Line {
        page: p,
        block: b,
        slot,
        crop,
        ink,
    })
}

impl Line<'_> {
    fn reading(&self) -> impl Iterator<Item = Rect> + '_ {
        self.page
            .raster_regions
            .iter()
            .filter(|r| {
                matches!(
                    r.status,
                    RasterStatus::Recognized | RasterStatus::NoText | RasterStatus::NativeCovered
                )
            })
            .map(|r| r.bbox)
    }

    pub(in crate::studio) fn needed(&self) -> bool {
        !self.block.edited
            && !self
                .reading()
                .any(|r| r.contains_center(&self.page.words[self.slot as usize].bbox))
    }

    // OCR may include line spacing while the old layer fits the ink
    // tightly. Treat a short, isolated terminal token separately from
    // running text. Keep every digit already present in the source.
    pub(in crate::studio) fn number_over(&self, other: u32) -> bool {
        let end = &self.page.words[self.slot as usize];
        let Some(w) = self.page.words.get(other as usize) else {
            return false;
        };
        let (a, b) = (end.bbox, w.bbox);
        w.origin == Origin::Ocr
            && w.excluded == Some(Exclusion::OcrConflict(self.slot))
            && !w.rotated
            && w.quarter_turns == 0
            && end.text.len() == w.text.len()
            && (2..=5).contains(&w.text.len())
            && end.text.bytes().any(|c| c.is_ascii_digit())
            && end.text.bytes().any(|c| c.is_ascii_alphabetic())
            && end
                .text
                .bytes()
                .zip(w.text.bytes())
                .all(|(x, y)| y.is_ascii_digit() && (x == y || x.is_ascii_alphabetic()))
            && self
                .block
                .element
                .words
                .iter()
                .any(|&k| self.page.words[k as usize].corroborated)
            && b.finite()
            && b.h <= 2.6 * a.h
            && b.w <= 2.1 * a.w
            && a.intersection_area(&b) >= 0.9 * a.area()
            && (a.cy() - b.cy()).abs() <= 0.25 * b.h
            && (a.cx() - b.cx()).abs() <= 0.25 * b.h
            && self.observed(b, w.text.len())
            && self.page.words.iter().enumerate().all(|(i, word)| {
                i == self.slot as usize
                    || i == other as usize
                    || (word.excluded != Some(Exclusion::OcrConflict(self.slot))
                        && word.bbox.intersection_area(&b) <= 0.15 * word.bbox.area().min(b.area()))
            })
    }

    fn observed(&self, b: Rect, digits: usize) -> bool {
        // A clipped digit at the end of a crop can change the value.
        let margin = 0.25 * self.ink.h;
        // Leave space for a possible next digit. An OCR box can stop
        // short of the crop when the last glyph is clipped away.
        let right = (0.75 * self.ink.h).max(1.25 * b.w / digits.max(1) as f32);
        let end = &self.page.words[self.slot as usize];
        self.page.raster_regions.iter().any(|r| {
            matches!(
                r.status,
                RasterStatus::Recognized | RasterStatus::NativeCovered
            ) && r.bbox.contains_center(&end.bbox)
                && r.bbox.contains_center(&b)
                && b.x >= r.bbox.x + margin
                && b.right() + right <= r.bbox.right()
        })
    }

    /// Only a single, clearly separated decimal in the same strip of
    /// pixels can extend a label. Never append digits to a suspect number.
    pub(in crate::studio) fn detached(&self) -> Option<u32> {
        let end = &self.page.words[self.slot as usize];
        if end.text.contains(char::is_numeric)
            || !self.reading().any(|r| r.contains_center(&end.bbox))
        {
            return None;
        }
        let mut hit = None;
        for (i, w) in self.page.words.iter().enumerate() {
            let b = w.bbox;
            if b.cx() <= self.ink.right()
                || !self.crop.contains_center(&b)
                || b.overlap_y(&self.ink) < 0.5 * b.h.min(self.ink.h)
            {
                continue;
            }
            if hit.is_some()
                || w.origin != Origin::Ocr
                || w.excluded != Some(Exclusion::UnanchoredOcr)
                || w.rotated
                || w.quarter_turns != 0
                || !b.finite()
                || b.w <= 0.
                || !(0.35 * self.ink.h..=1.9 * self.ink.h).contains(&b.h)
                || b.x < self.ink.right()
                || b.right() > self.crop.right()
                || w.text.is_empty()
                || w.text.len() > 5
                || w.text.starts_with('0')
                || !w.text.bytes().all(|v| v.is_ascii_digit())
                || !self.observed(b, w.text.len())
            {
                return None;
            }
            hit = Some(u32::try_from(i).ok()?);
        }
        hit
    }
}

/// A tight pair of lines can share a baseline. One OCR token cannot
/// justify two different destinations. Reject both claims when they tie.
pub(in crate::studio) fn choices(lines: Vec<Line<'_>>) -> impl Iterator<Item = (Line<'_>, u32)> {
    use std::collections::BTreeMap;
    let mut proposed = BTreeMap::new();
    for line in lines {
        if let Some(other) = line.detached() {
            proposed
                .entry((line.page.number, other))
                .and_modify(|prior| *prior = None)
                .or_insert(Some((line, other)));
        }
    }
    proposed.into_values().flatten()
}
