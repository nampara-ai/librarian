//! Look only inside recognized contents and index entries.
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

// Use the same evidence as the spelling screen. A mixed token alone
// could be an identifier. A plausible number must have other citations
// in this index, even when a second reader agrees with the guess.
pub(in crate::studio) fn index_lines(
    map: &SourceMap,
) -> impl Iterator<Item = (Line<'_>, crate::studio::spelling::Recovery)> {
    let mut guesses = Vec::new();
    crate::studio::spelling::index_recovery(map, &mut guesses);
    let mut numbers: std::collections::BTreeMap<_, _> = guesses
        .into_iter()
        .filter_map(|q| {
            let [slot] = q.words.as_slice() else {
                return None;
            };
            Some(((q.page, *slot), q))
        })
        .collect();
    map.blocks.iter().filter_map(move |b| {
        if b.layer != Layer::Index
            || b.removed
            || b.element.role != Role::ListItem
            || numbers.is_empty()
        {
            return None;
        }
        let number = b.element.page;
        // index_tail rejects a second suspect in one entry.
        let (slot, expected) = b
            .element
            .words
            .iter()
            .find_map(|&slot| numbers.remove(&(number, slot)).map(|s| (slot, s)))?;
        let p = map.input.pages.get(number.checked_sub(1)? as usize)?;
        Some((index_slot(p, b, slot)?, expected))
    })
}

fn index_slot<'a>(p: &'a PageInput, b: &'a Block, slot: u32) -> Option<Line<'a>> {
    let area = p.width * p.height;
    if p.number != b.element.page
        || !area.is_finite()
        || p.raster_regions.len() > 1024
        || p.images.len() > 32
        || p.images.is_empty()
    {
        return None;
    }
    let w = p.words.get(slot as usize)?;
    let r = w.bbox;
    if w.excluded.is_some()
        || w.rotated
        || w.quarter_turns != 0
        || !(w.origin == Origin::OcrLayer || (w.origin == Origin::Native && w.hidden))
        || !r.finite()
        || r.h <= 0.
        || r.w <= 0.
        || r.h > 0.06 * p.height
    {
        return None;
    }
    if !p.images.iter().any(|img| {
        img.finite() && img.area() >= 0.4 * area && img.intersection_area(&r) >= 0.8 * r.area()
    }) {
        return None;
    }
    // A fixed distance from the number can slice a word in half and
    // manufacture a second conflict. Include the entire physical line
    // within this entry, leaving room for an additional printed digit.
    let mut ink = r;
    let mut h = r.h;
    for &id in &b.element.words {
        let other = p.words.get(id as usize)?;
        let a = other.bbox;
        if (a.cy() - r.cy()).abs() >= r.h {
            continue;
        }
        if other.excluded.is_some()
            || other.rotated
            || other.quarter_turns != 0
            || !a.finite()
            || a.w <= 0.
            || a.h <= 0.
        {
            return None;
        }
        ink = ink.union(&a);
        h = h.max(a.h);
    }
    if ink.h > 1.8 * h || ink.h > 0.06 * p.height {
        return None;
    }
    let crop = Rect::from_edges(
        (ink.x - h).max(0.),
        (ink.y - 0.8 * h).max(0.),
        (ink.right() + 2.5 * h).min(p.width),
        (ink.bottom() + 0.8 * h).min(p.height),
    );
    (crop.finite() && crop.w > 0. && crop.h > 0. && crop.area() <= 0.08 * area).then_some(Line {
        page: p,
        block: b,
        slot,
        crop,
        ink: r,
    })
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

pub(in crate::studio) fn backward(map: &SourceMap) -> impl Iterator<Item = (Line<'_>, u32)> {
    crate::studio::sections::backward_rows(&map.blocks)
        .into_iter()
        .filter_map(|(index, number)| {
            let b = &map.blocks[index];
            Some((printed_line(map, b, true)?, number))
        })
}

fn line<'a>(map: &'a SourceMap, b: &'a Block) -> Option<Line<'a>> {
    printed_line(map, b, false)
}

fn printed_line<'a>(map: &'a SourceMap, b: &'a Block, numeric: bool) -> Option<Line<'a>> {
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
        || super::Row::terminal(last).is_some() != numeric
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

// A crop is allowed to inspect its label, but only the last printed
// number can acquire a competing reading. Keep the original slots even
// when the hidden text introduced a spurious space inside that number.
impl Line<'_> {
    pub(in crate::studio) fn terminal(&self) -> Option<(u32, &[u32])> {
        let ids = &self.block.element.words;
        let (last, rest) = ids.split_last()?;
        let word = |i: &u32| &self.page.words[*i as usize];
        let end = word(last);
        if !(1..=4).contains(&end.text.len())
            || !end.text.bytes().all(|c| c.is_ascii_digit())
            || end.text.starts_with('0')
            || end.corroborated
        {
            return None;
        }
        let (next, earlier) = rest.split_last()?;
        let first = word(next);
        let (anchor, slots) = if first.text.len() == 1 && first.text.as_bytes()[0].is_ascii_digit()
        {
            if first.line != end.line
                || first.corroborated
                || first.bbox.right() > end.bbox.x
                || end.bbox.x - first.bbox.right() > self.ink.h
                || first.bbox.overlap_y(&end.bbox) < 0.5 * first.bbox.h.min(end.bbox.h)
            {
                return None;
            }
            (earlier.last()?, 2)
        } else {
            (next, 1)
        };
        let span = &ids[ids.len() - slots..];
        let caption = word(anchor);
        let start = word(&span[0]);
        let gap = start.bbox.x - caption.bbox.right();
        (caption.line == end.line
            && caption
                .text
                .chars()
                .filter(|c| c.is_alphabetic())
                .take(3)
                .count()
                == 3
            && (0.45 * self.ink.h..=4.0 * self.ink.h).contains(&gap))
        .then_some((*anchor, span))
    }

    // Recheck the saved evidence independently of edition text, which
    // may now contain an accepted choice or a separate manual change.
    pub(in crate::studio) fn terminal_over(&self, other: u32) -> Option<&[u32]> {
        let (_, slots) = self.terminal()?;
        let words = &self.page.words;
        let w = words.get(other as usize)?;
        let observed = w.bbox;
        let current = &words[self.slot as usize];
        let first = &words[slots[0] as usize];
        let area = first.bbox.union(&current.bbox);
        let text = w.text.as_str();
        let tail = current.text.as_str();
        if w.origin != Origin::Ocr
            || w.excluded != Some(Exclusion::OcrConflict(self.slot))
            || w.rotated
            || w.quarter_turns != 0
            || !observed.finite()
            || !(0.6..=1.).contains(&w.confidence)
            || !text.bytes().all(|c| c.is_ascii_digit())
            || text.len() != tail.len() + 1
            || text.starts_with('0')
            || !self
                .page
                .raster_regions
                .iter()
                .any(|r| r.status == RasterStatus::NativeCovered && !r.ruled && self.crop == r.bbox)
            || !self.observed(observed, text.len())
        {
            return None;
        }
        let same_digits = if slots.len() == 2 {
            text.strip_prefix(first.text.as_str()) == Some(tail)
        } else {
            text.starts_with(tail) || text.ends_with(tail)
        };
        if !same_digits
            || observed.w <= 0.
            || observed.h <= 0.
            || observed.w > 0.9 * observed.h * text.len() as f32
            || observed.h > 2.5 * self.ink.h
            || (area.cy() - observed.cy()).abs() > 0.4 * observed.h
            || slots.iter().any(|i| {
                let r = words[*i as usize].bbox;
                observed.intersection_area(&r) < 0.8 * r.area()
            }) || words.iter().enumerate().any(|(i, word)| {
            i != other as usize
                && !slots.contains(&(i as u32))
                && (matches!(word.excluded,Some(Exclusion::OcrConflict(id)) if slots.contains(&id))
                    || observed.intersection_area(&word.bbox)
                        > 0.10 * observed.area().min(word.bbox.area()))
        }) {
            return None;
        }
        Some(slots)
    }
}

pub(in crate::studio) fn checked_numbers(map: &SourceMap) -> impl Iterator<Item = Line<'_>> {
    map.blocks
        .iter()
        .filter_map(|b| printed_line(map, b, true))
        .filter(|line| !line.page.raster_regions.is_empty() && line.terminal().is_some())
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
        self.anchored_number(other, |old, new| {
            (2..=5).contains(&new.len())
                && old.bytes().any(|c| c.is_ascii_digit())
                && old.bytes().any(|c| c.is_ascii_alphabetic())
                && old
                    .bytes()
                    .zip(new.bytes())
                    .all(|(a, b)| b.is_ascii_digit() && (a == b || a.is_ascii_alphabetic()))
        })
    }

    // The expected reading preserves all existing digits and punctuation.
    pub(in crate::studio) fn index_number_over(&self, other: u32, expected: &str) -> bool {
        self.anchored_number(other, |_, new| new == expected)
    }

    fn anchored_number(&self, other: u32, compatible: impl FnOnce(&str, &str) -> bool) -> bool {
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
            && compatible(&end.text, &w.text)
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
