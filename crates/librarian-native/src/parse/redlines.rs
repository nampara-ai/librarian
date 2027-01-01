//! Separate adjacent deletion and insertion runs only when two printed rules
//! meet at the same measured glyph boundary. Do not infer revised wording.
use librarian_core::layout::{Origin, PageInput, Rect, Word};
use pdfium_render::prelude::*;
use std::ops::Range;

// Preserve the same thresholds as layout::mark_words. An underline alone
// cannot establish a split, nor can a line through the middle of a glyph.
fn boundary(w: &Word, rules: &[&Rect]) -> Option<(f32, bool)> {
    if w.origin != Origin::Native
        || w.hidden
        || w.rotated
        || w.leftward
        || w.excluded.is_some()
        || !w.marks.is_empty()
        || w.hyphen
        || w.superscript_start.is_some()
        || !w.scripts.is_empty()
        || w.has_glyph_readings()
        || !w.bbox.finite()
        || w.size < 1.0
        || w.baseline <= 0.0
        || w.text.len() < 2
    {
        return None;
    }
    let edge = 0.12 * w.size;
    let mut left = None;
    let mut right = None;
    for r in rules {
        if r.x >= w.bbox.right() || r.right() <= w.bbox.x {
            continue;
        }
        let offset = (r.cy() - w.baseline) / w.size;
        let underline = if (-0.08..=0.34).contains(&offset) {
            true
        } else if (-0.5..=-0.14).contains(&offset) {
            false
        } else {
            continue;
        };
        match (r.x <= w.bbox.x + edge, r.right() >= w.bbox.right() - edge) {
            (true, false) if left.is_none() => left = Some((r.right(), underline)),
            (false, true) if right.is_none() => right = Some((r.x, underline)),
            _ => return None,
        }
    }
    let (end, a) = left?;
    let (start, b) = right?;
    (a != b && (end - start).abs() <= (0.06 * w.size).min(0.6)).then_some(((end + start) * 0.5, a))
}

pub(super) fn measured(
    w: &Word,
    cut: f32,
    indices: Range<usize>,
    chars: &PdfPageTextChars<'_>,
    to_rect: &impl Fn(PdfRect) -> Rect,
) -> Option<(usize, Rect, Rect)> {
    if !(2..=256).contains(&indices.len()) || indices.len() != w.text.chars().count() {
        return None;
    }
    let mut left: Option<Rect> = None;
    let mut right: Option<Rect> = None;
    let mut split = None;
    let slack = 0.09 * w.size;
    for (at, (i, c)) in indices.zip(w.text.char_indices()) {
        let ch = chars.get(at).ok()?;
        if ch.is_generated().ok()? || ch.unicode_char() != Some(c) || c.is_whitespace() {
            return None;
        }
        let b = to_rect(ch.tight_bounds().ok()?);
        if !b.finite() || b.w <= 0.0 || b.h <= 0.0 {
            return None;
        }
        if b.cx() < cut {
            if right.is_some() || b.right() > cut + slack {
                return None;
            }
            left = Some(left.map_or(b, |l| l.union(&b)));
        } else {
            if b.x < cut - slack {
                return None;
            }
            if split.is_none() && unicode_normalization::char::is_combining_mark(c) {
                return None;
            }
            split.get_or_insert(i);
            right = Some(right.map_or(b, |r| r.union(&b)));
        }
    }
    let (l, r) = (left?, right?);
    if l.union(&r) != w.bbox
        || l.overlap_y(&r) <= 0.0
        || cut - l.right() > 0.4 * w.size
        || r.x - cut > 0.4 * w.size
    {
        return None;
    }
    Some((split?, l, r))
}

pub(super) fn try_mark(
    page: &mut PageInput,
    ranges: &mut Vec<Range<usize>>,
    chars: &PdfPageTextChars<'_>,
    to_rect: impl Fn(PdfRect) -> Rect,
    mut mark: impl FnMut(&mut PageInput),
) -> bool {
    if page.clip_reading.is_some()
        || !page.covered_text.is_empty()
        || page.rules.len() < 2
        || ranges.len() > 32768
        || ranges.len() != page.words.len()
    {
        return false;
    }
    let lines: Vec<_> = page
        .rules
        .iter()
        .filter(|r| r.h <= 1.5 && r.w >= 3.0 && r.finite())
        .collect();
    if lines.len() < 2 || lines.len().saturating_mul(ranges.len()) > 2_000_000 {
        return false;
    }
    let mut cuts = Vec::new();
    for (i, (w, indices)) in page.words.iter().zip(ranges.iter()).enumerate() {
        if let Some((x, underlined)) = boundary(w, &lines)
            && let Some(found) = measured(w, x, indices.clone(), chars, &to_rect)
        {
            cuts.push((i, found, underlined));
        }
    }
    if cuts.is_empty() {
        return false;
    }
    // Do not invent a source space for a deletion and its replacement.
    // Divide the matching PDFium slots as well as the UTF-8 text so later
    // overprint checks on unrelated words still see the same glyphs.
    // An ambiguous edit elsewhere on this page need not veto two
    // independently confirmed marks. Try the confirmed subset once,
    // starting again from the unmarked words and their original ranges.
    // A mark shared with a rejected split must still pass in that view.
    for _ in 0..2 {
        let mut next = Vec::with_capacity(page.words.len() + cuts.len());
        let mut slots = Vec::with_capacity(next.capacity());
        let mut expected = Vec::with_capacity(cuts.len());
        let mut splits = cuts.iter().copied().peekable();
        for (i, (mut w, mut indices)) in page
            .words
            .iter()
            .cloned()
            .zip(ranges.iter().cloned())
            .enumerate()
        {
            if let Some((_, (at, l, r), underlined)) = splits.next_if(|(j, _, _)| *j == i) {
                let tail = w.text.split_off(at);
                let split = indices.start + w.text.chars().count();
                slots.push(indices.start..split);
                indices.start = split;
                w.bbox = l;
                expected.push((next.len(), underlined));
                next.push(w.clone());
                w.text = tail;
                w.bbox = r;
            }
            slots.push(indices);
            next.push(w);
        }
        // Rules can also be furniture or only partly cover the row. Require the
        // ordinary full-line classifier to confirm both opposite marks.
        let original = std::mem::replace(&mut page.words, next);
        mark(page);
        let confirmed = |i: usize, underline: bool| {
            let marks = page.words[i].marks;
            marks.underline == underline && marks.strikeout != underline
        };

        let mut checks = expected
            .into_iter()
            .map(|(i, u)| confirmed(i, u) && confirmed(i + 1, !u));
        let attempted = cuts.len();
        cuts.retain(|_| checks.next().unwrap_or(false));
        if cuts.len() == attempted {
            *ranges = slots;
            return true;
        }
        page.words = original;
        if cuts.is_empty() {
            break;
        }
    }
    false
}
