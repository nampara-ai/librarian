//! Native text can paint the same letters more than once. Keep the
//! original word slots. Use the second word of a pair to corroborate
//! the first, and require the PDF glyphs themselves to coincide.
use librarian_core::layout::{Exclusion, Origin, PageInput, Word};
use pdfium_render::prelude::{PdfPageTextChars, PdfPageTextRenderMode};
use std::{collections::HashMap, ops::Range};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ink {
    Fill,
    Stroke,
}

struct Glyph {
    value: char,
    ink: Ink,
    font: String,
    points: [f32; 6],
}

type Run = Vec<Glyph>;

fn letters(chars: &PdfPageTextChars<'_>, range: &Range<usize>, w: &Word) -> Option<Run> {
    if range.len() > 64 || range.len() != w.text.chars().count() {
        return None;
    }
    range
        .clone()
        .zip(w.text.chars())
        .map(|(index, value)| {
            let c = chars.get(index).ok()?;
            if c.is_generated().ok()? || c.unicode_char()? != value {
                return None;
            }
            let ink = match c.render_mode().ok()? {
                PdfPageTextRenderMode::FilledUnstroked => Ink::Fill,
                PdfPageTextRenderMode::StrokedUnfilled => Ink::Stroke,
                _ => return None,
            };
            let font = c.font_name();
            let (x, y) = c.origin().ok()?;
            let rect = c.tight_bounds().ok()?;
            let points = [
                x.value,
                y.value,
                rect.left().value,
                rect.bottom().value,
                rect.right().value,
                rect.top().value,
            ];
            (!font.is_empty()
                && points.iter().all(|v| v.is_finite())
                && points[4] > points[2]
                && points[5] > points[3])
                .then_some(Glyph {
                    value,
                    ink,
                    font,
                    points,
                })
        })
        .collect()
}

fn matches(left: &[Glyph], right: &[Glyph], extra: Ink, tolerance: f32) -> bool {
    left.len() == right.len()
        && left.iter().zip(right).all(|(a, b)| {
            a.ink == Ink::Fill
                && b.ink == extra
                && a.value == b.value
                && a.font == b.font
                // A small absolute distance is insufficient for narrow
                // digits or punctuation in a condensed font.
                && a.points[2].max(b.points[2]) < a.points[4].min(b.points[4])
                && a.points[3].max(b.points[3]) < a.points[5].min(b.points[5])
                && a.points
                    .iter()
                    .zip(b.points)
                    .all(|(x, y)| (x - y).abs() <= tolerance)
        })
}

fn usable(page: &PageInput, w: &Word) -> bool {
    w.origin == Origin::Native
        && !w.hidden
        && w.excluded.is_none()
        && !w.leftward
        && w.quarter_turns == 0
        && !w.reread
        && !w.corroborated
        && w.ink_font.is_none()
        && !w.rotated
        && !w.hyphen
        && w.marks.is_empty()
        && !w.has_glyph_readings()
        && w.scripts.is_empty()
        && w.superscript_start.is_none()
        && w.size.is_finite()
        && w.size > 0.0
        && w.bbox.finite()
        && w.bbox.area() > 0.0
        && w.baseline.is_finite()
        && !w.text.is_empty()
        && w.text.len() <= 128
        && !page
            .links
            .iter()
            .any(|a| a.rect.intersection_area(&w.bbox) > 0.)
}

fn beside(left: &Word, right: &Word) -> bool {
    let gap = right.bbox.x - left.bbox.right();
    left.font == right.font
        && left.line == right.line
        && (left.size - right.size).abs() < 0.01
        && (left.baseline - right.baseline).abs() < 0.02
        && gap >= -0.04 * right.size
        && gap < right.size
}

/// One group of intact native words and the corresponding second drawing.
/// The final word must match in full, independently of any missing initial
/// or internal separator in the preceding word.
struct Pair {
    keep: usize,
    extra: Range<usize>,
}

struct Print<'a, 'p> {
    page: &'a PageInput,
    chars: &'a PdfPageTextChars<'p>,
    slots: &'a [Range<usize>],
}

impl Print<'_, '_> {
    fn glyphs(&self, i: usize) -> Option<Run> {
        let w = &self.page.words[i];
        if !usable(self.page, w) {
            return None;
        }
        letters(self.chars, &self.slots[i], w)
    }

    fn space_after(&self, i: usize) -> bool {
        let gap = self.slots[i].end;
        gap.checked_add(1) == Some(self.slots[i + 1].start)
            && self.chars.get(gap).ok().and_then(|c| c.unicode_char()) == Some(' ')
    }

    fn pair(&self, end: usize, copy: usize) -> Option<Pair> {
        let words = &self.page.words;
        let keep = end.checked_sub(1)?;
        let first = &words[keep];
        let last = &words[end];
        if !beside(first, last)
            || !self.space_after(keep)
            || !self.space_after(copy.checked_sub(1)?)
        {
            return None;
        }
        let target = self.glyphs(end)?;
        let repeated = self.glyphs(copy)?;
        let ink = repeated.first()?.ink;
        let tolerance = match ink {
            Ink::Stroke => (0.01 * last.size).min(0.5),
            Ink::Fill => (0.02 * last.size).min(0.2),
        };
        if !matches(&target, &repeated, ink, tolerance) {
            return None;
        }
        let whole = self.glyphs(keep)?;
        let start = match ink {
            Ink::Stroke => {
                // PDFium can return the initial letter from the outline
                // together with the fill and omit it from the second pass.
                let j = copy.checked_sub(1)?;
                let part = self.glyphs(j)?;
                let offset = whole.len().checked_sub(part.len())?;
                if offset > 1
                    || part.len() < 3
                    || !first.text.chars().all(char::is_alphabetic)
                    || (offset == 1
                        && (whole[0].ink != Ink::Stroke
                            || whole[0].font != whole[1].font
                            || (whole[0].points[1] - whole[1].points[1]).abs() > tolerance
                            || !(-0.12 * first.size..=0.2 * first.size)
                                .contains(&(whole[1].points[2] - whole[0].points[4]))))
                    || !matches(&whole[offset..], &part, ink, tolerance)
                {
                    return None;
                }
                j
            }
            Ink::Fill => {
                // A second drawing can supply printed hyphens precisely
                // where the first pass inserted generated blanks. Require
                // every letter and digit of the identifier in both copies.
                let segments: Vec<_> = first.text.split(['-', '\u{2010}']).collect();
                let letters = |s: &str| s.bytes().all(|b| b.is_ascii_alphabetic());
                if !(3..=8).contains(&segments.len())
                    || !letters(segments.first()?)
                    || !letters(segments.last()?)
                    || !segments
                        .iter()
                        .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric()))
                    || !first.text.bytes().any(|b| b.is_ascii_digit())
                    || whole.iter().any(|g| g.ink != Ink::Fill)
                {
                    return None;
                }
                let j = copy.checked_sub(segments.len())?;
                let mut at = 0;
                for (slot, part) in (j..copy).zip(segments) {
                    let end = at + part.len();
                    if words[slot].text != part
                        || !matches(whole.get(at..end)?, &self.glyphs(slot)?, ink, tolerance)
                    {
                        return None;
                    }
                    if slot + 1 < copy {
                        // Each printed separator must sit between the
                        // same digits or letters as the generated blank.
                        let dash = whole.get(end)?;
                        if dash.points[2] < whole[end - 1].points[4] - tolerance
                            || dash.points[4] > whole.get(end + 1)?.points[2] + tolerance
                        {
                            return None;
                        }
                        let gap = self.slots[slot].end;
                        let space = self.chars.get(gap).ok()?;
                        if gap + 1 != self.slots[slot + 1].start
                            || !space.is_generated().ok()?
                            || space.unicode_char()? != ' '
                        {
                            return None;
                        }
                    }
                    at = end + 1;
                }
                j
            }
        };
        if (start <= end && keep <= copy)
            || (start..copy).any(|i| !beside(&words[i], &words[i + 1]))
        {
            return None;
        }
        Some(Pair {
            keep,
            extra: start..copy + 1,
        })
    }
}

/// A busy row of the same word is not evidence. Index only short anchors,
/// bound the number of paint checks on hostile files, and decline ambiguous
/// assignments instead of following chains of exclusions.
pub(super) fn observe(
    page: &PageInput,
    chars: &PdfPageTextChars<'_>,
    slots: &[Range<usize>],
    found: &mut Vec<Proof>,
) {
    if slots.len() != page.words.len()
        || slots.len() < 4
        || slots.len() > 32_768
        || slots.windows(2).any(|r| r[0].end > r[1].start)
        || found.len() >= MAX_PAIRS
        || page.clip_reading.is_some()
        || !page.covered_text.is_empty()
        || page.links.len() > 512
    {
        return;
    }
    let print = Print { page, chars, slots };
    let mut positions: Vec<_> = page
        .words
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, w)| {
            w.origin == Origin::Native
                && w.excluded.is_none()
                && !w.hidden
                && (3..=96).contains(&w.text.len())
                && w.text.chars().all(char::is_alphabetic)
                && w.text.chars().count() >= 3
        })
        .map(|(i, _)| i)
        .collect();
    // Keep immutable indices and stable text order without allocating
    // a list for each distinct word on ordinary pages.
    let label = |i: usize| page.words[i].text.as_str();
    positions.sort_unstable_by(|&a, &b| label(a).cmp(label(b)).then(a.cmp(&b)));
    let mut pairs = Vec::new();
    let mut checks = 0;
    let mut assigned = HashMap::new();
    for group in positions
        .chunk_by(|&a, &b| label(a) == label(b))
        .filter(|g| (2..=16).contains(&g.len()))
    {
        for (at, &i) in group.iter().enumerate() {
            let a = &page.words[i];
            for &j in &group[at + 1..] {
                let b = &page.words[j];
                if j - i < 2
                    || a.font != b.font
                    || (a.size - b.size).abs() > 0.01
                    || (a.baseline - b.baseline).abs() > 0.5
                    || (a.bbox.x - b.bbox.x).abs() > 0.5
                    || (a.bbox.right() - b.bbox.right()).abs() > 0.5
                {
                    continue;
                }
                checks += 1;
                if checks > 128 {
                    return;
                }
                if let Some(pair) = print.pair(i, j).or_else(|| print.pair(j, i)) {
                    for id in (pair.keep..pair.keep + 2).chain(pair.extra.clone()) {
                        *assigned.entry(id).or_insert(0usize) += 1;
                    }
                    pairs.push(pair);
                }
            }
        }
    }
    for pair in pairs {
        if found.len() >= MAX_PAIRS {
            break;
        }
        if pair.slots().all(|i| assigned[&i] == 1) {
            let original = pair.slots().map(|i| page.words[i].clone()).collect();
            found.push(Proof {
                number: page.number,
                transform: page.pdf_to_view,
                size: (page.width, page.height),
                pair,
                original,
            });
        }
    }
}

impl Pair {
    fn slots(&self) -> impl Iterator<Item = usize> {
        (self.keep..self.keep + 2).chain(self.extra.clone())
    }
}

// Only the few matched words survive the PDFium borrow. Do not let an
// adversarial series of repeated rows duplicate an entire document.
const MAX_PAIRS: usize = 4096;
pub(super) struct Proof {
    pub(super) number: u32,
    transform: Option<[f32; 6]>,
    size: (f32, f32),
    pair: Pair,
    original: Vec<Word>,
}

// OCR routing, visibility and operator recovery must see the unmodified
// source. Recheck the exact slots after those passes. A competing reading
// or a third drawing on either word invalidates the entire pair.
pub(super) fn apply(
    pages: &mut [PageInput],
    proofs: Vec<Proof>,
    tilts: &HashMap<usize, f32>,
) -> bool {
    let mut changed = false;
    for Proof {
        number,
        transform,
        size,
        pair,
        original,
    } in proofs
    {
        let Some(page) = number
            .checked_sub(1)
            .and_then(|n| pages.get_mut(n as usize))
        else {
            continue;
        };
        if page.number != number
            || tilts.contains_key(&(number as usize - 1))
            || page.pdf_to_view != transform
            || (page.width, page.height) != size
            || page.clip_reading.is_some()
            || !page.covered_text.is_empty()
            || page.words.len() > 32_768
            || page.links.len() > 512
            || page.overlays.as_ref().is_some_and(|s| {
                !s.complete
                    || s.items
                        .iter()
                        .any(|x| x.kind == librarian_core::layout::OverlayKind::Redaction)
            })
            || !pair
                .slots()
                .zip(&original)
                .all(|(i, before)| page.words.get(i) == Some(before) && usable(page, before))
        {
            continue;
        }
        let line = &page.words[pair.keep..pair.keep + 2];
        // Grid rules can have zero width. A shared baseline and font
        // do not give separate fields the same owner.
        if page.rules.len() + page.frames.len() > 16_384 {
            continue;
        }
        let span = line[0].bbox.union(&line[1].bbox);
        let inside = |x: f32| x > span.x && x < span.right();
        if page.rules.iter().chain(&page.frames).any(|r| {
            r.y <= span.cy() && span.cy() <= r.bottom() && (inside(r.x) || inside(r.right()))
        }) {
            continue;
        }
        if page.words.iter().enumerate().any(|(i, w)| {
            if pair.extra.contains(&i) || (pair.keep..pair.keep + 2).contains(&i) {
                return false;
            }
            if let Some(Exclusion::OcrConflict(target)) = w.excluded
                && pair.slots().any(|id| id == target as usize)
            {
                return true;
            }
            line.iter()
                .any(|ink| ink.bbox.contains_center(&w.bbox) || w.bbox.contains_center(&ink.bbox))
        }) {
            continue;
        }
        changed = true;
        let last = pair.extra.end - 1;
        for j in pair.extra {
            let kept = pair.keep + usize::from(j == last);
            page.words[j].excluded = Some(Exclusion::Coincident(kept as u32));
        }
    }
    changed
}
