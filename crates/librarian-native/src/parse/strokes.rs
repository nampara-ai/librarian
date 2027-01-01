//! Some generators print revisions by laying a dash across each glyph.
//! Preserve the raw character stream. A dash count is only a cheap filter.
//! Every stroke must be centered over its own letter, and the nominal
//! advances of those letters must independently account for the spacing.
use librarian_core::layout::{Marks, Origin, PageInput, Rect, StrikeShape, Word};
use pdfium_render::prelude::*;
use std::ops::Range;

const DASH: char = '–';

fn ink(c: PdfColor) -> bool {
    c.alpha() == 255 && c.red().min(c.green()).min(c.blue()) < 252
}

pub(super) fn solid(object: &PdfPageObject<'_>) -> bool {
    object.stroke_color().is_ok_and(ink) && object.dash_array().is_ok_and(|a| a.is_empty())
}

pub(super) enum Bar {
    Ink,
    Segmented,
    Light,
}

// A midpoint on a straight side contributes no extra corner. Never
// simplify a bend, reversal, gap or second subpath into a continuous bar.
fn between(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let inside = |a: f32, b: f32, c: f32| a.min(c) < b && b < a.max(c);
    (a.0 == b.0 && b.0 == c.0 && inside(a.1, b.1, c.1))
        || (a.1 == b.1 && b.1 == c.1 && inside(a.0, b.0, c.0))
}

// A thin bounding box can enclose multiple unrelated pieces of ink.
// Only use its entire extent for revision marks if a single painted
// segment or a simple bar actually spans the width in page coordinates.
// Both explicit and implicit closing edges occur in printed revisions.
pub(super) fn bar(
    object: &PdfPageObject<'_>,
    path: &PdfPagePathObject<'_>,
    chain: &[PdfMatrix],
    display: &super::Display,
    bounds: Rect,
    filled: bool,
    stroked: bool,
) -> Option<Bar> {
    let segments = path.segments();
    let count = segments.len();
    if !(2..=32).contains(&count) {
        return None;
    }
    let matrix = object.matrix().ok()?;
    let mut points = [(0., 0.); 5];
    let mut n = 0usize;
    for i in 0..count {
        let s = segments.get(i).ok()?;
        match (i, s.segment_type()) {
            (0, PdfPathSegmentType::MoveTo) | (1.., PdfPathSegmentType::LineTo) => {}
            _ => return None,
        }
        if s.is_close() && i + 1 != count {
            return None;
        }
        let (x, y) = s.point();
        let (x, y) = matrix.apply_to_points(x, y);
        let (x, y) = super::apply(chain, x.value, y.value);
        let next = display.point(x, y);
        if n >= 2 && between(points[n - 2], points[n - 1], next) {
            n -= 1;
        }
        *points.get_mut(n)? = next;
        n += 1;
    }
    let [a, b, c, d, end] = points;
    let across = |a: (f32, f32), b: (f32, f32)| {
        (a.1 - b.1).abs() <= 0.1
            && (a.0.min(b.0) - bounds.x).abs() <= 0.8
            && (a.0.max(b.0) - bounds.right()).abs() <= 0.8
    };
    let dark = if n == count as usize {
        Bar::Ink
    } else {
        Bar::Segmented
    };
    if n == 2 {
        return (stroked
            && !segments.get(count - 1).ok()?.is_close()
            && across(a, b)
            && solid(object))
        .then_some(dark);
    }
    let side = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() <= 0.1 && (a.1 - b.1).abs() > 0.;
    let rectangle = (n == 4 || (n == 5 && a == end))
        && ((across(a, b) && side(b, c) && across(c, d) && side(d, a))
            || (side(a, b) && across(b, c) && side(c, d) && across(d, a)));
    if !rectangle {
        return None;
    }
    if stroked && solid(object) {
        return Some(dark);
    }
    if !filled {
        return None;
    }
    let color = object.fill_color().ok()?;
    if color.alpha() != 255 {
        return None;
    }
    Some(if ink(color) { dark } else { Bar::Light })
}

struct Reading {
    first: Rect,
    last: Rect,
    space_before: Option<u16>,
}

fn measure(
    word: &Word,
    indices: Range<usize>,
    chars: &PdfPageTextChars<'_>,
    to_rect: &impl Fn(PdfRect) -> Rect,
) -> Option<Reading> {
    if !(6..=160).contains(&indices.len())
        || !indices.len().is_multiple_of(2)
        || word.text.chars().count() != indices.len()
        || 2 * word.text.matches(DASH).count() != indices.len()
        || word.text.chars().filter(|c| c.is_alphabetic()).count() < 3
    {
        return None;
    }
    let em = word.size;
    let mut ink = Vec::new();
    let mut strokes = Vec::new();
    let mut letters: Vec<Rect> = Vec::new();
    let mut space_before = None;
    let mut total: Option<Rect> = None;
    for (idx, (byte, c)) in indices.zip(word.text.char_indices()) {
        let glyph = chars.get(idx).ok()?;
        if glyph.is_generated().ok()?
            || glyph.unicode_char() != Some(c)
            || !matches!(
                glyph.render_mode().ok()?,
                PdfPageTextRenderMode::FilledUnstroked | PdfPageTextRenderMode::FilledThenStroked
            )
        {
            return None;
        }
        let b = to_rect(glyph.tight_bounds().ok()?);
        if !b.finite() || b.w <= 0. || b.h <= 0. {
            return None;
        }
        total = Some(total.map_or(b, |r| r.union(&b)));
        if c == DASH {
            let color = glyph.fill_color().ok()?;
            if color.alpha() != 255 || color.red().min(color.green()).min(color.blue()) >= 252 {
                return None;
            }
            let lift = (word.baseline - b.cy()) / em;
            if !(0.31..=0.8).contains(&(b.w / em))
                || !(0.02..=0.14).contains(&(b.h / em))
                || !(0.18..=0.43).contains(&lift)
            {
                return None;
            }
            strokes.push(b);
            continue;
        }
        if !(c.is_alphabetic() || c == '/') {
            return None;
        }
        let cell = to_rect(glyph.loose_bounds().ok()?);
        if !cell.finite()
            || !(0.12..=1.25).contains(&(cell.w / em))
            || cell.h <= 0.
            || cell.overlap_x(&b) < 0.7 * b.w
        {
            return None;
        }
        if let Some(prev) = letters.last().copied() {
            let gap = (cell.x - prev.right()) / em;
            if (0.19..=0.52).contains(&gap) {
                if space_before.replace(u16::try_from(byte).ok()?).is_some() {
                    return None;
                }
            } else if !(-0.07..=0.07).contains(&gap) {
                return None;
            }
        }
        letters.push(cell);
        ink.push(b);
    }
    if total? != word.bbox || ink.len() != strokes.len() {
        return None;
    }
    for (i, (body, bar)) in ink.iter().zip(&strokes).enumerate() {
        if (bar.cx() - body.cx()).abs() > 0.1 * em
            || body.overlap_x(bar) < 0.73 * body.w.min(bar.w)
            || !(0.12..=0.9).contains(&((bar.cy() - body.y) / body.h))
        {
            return None;
        }
        if i > 0 {
            let prev = strokes[i - 1];
            if (bar.cy() - prev.cy()).abs() > 0.025 * em
                || (bar.w - prev.w).abs() > 0.03 * em
                || !(0.2..=0.85).contains(&((bar.x - prev.x) / em))
            {
                return None;
            }
        }
    }
    Some(Reading {
        first: *letters.first()?,
        last: *letters.last()?,
        space_before,
    })
}

pub(super) fn eligible(w: &Word) -> bool {
    w.origin == Origin::Native
        && !w.hidden
        && w.excluded.is_none()
        && !w.rotated
        && !w.leftward
        && w.quarter_turns == 0
        && !w.hyphen
        && w.scripts.is_empty()
        && w.superscript_start.is_none()
        && !w.has_glyph_readings()
        && w.bbox.finite()
        && w.size >= 1.
        && w.baseline > 0.
}

pub(super) fn observe(
    page: &mut PageInput,
    ranges: &[Range<usize>],
    chars: &PdfPageTextChars<'_>,
    to_rect: impl Fn(PdfRect) -> Rect,
    notes: &[(Rect, Marks)],
) {
    if page.clip_reading.is_some()
        || !page.covered_text.is_empty()
        || page.words.len() != ranges.len()
        || ranges.len() > 32768
    {
        return;
    }
    let mut left: Option<(usize, Rect)> = None;
    let mut budget = 4096usize;
    let mut rules = Vec::new();
    if page
        .rules
        .len()
        .saturating_add(notes.len())
        .saturating_mul(ranges.len())
        <= 2_000_000
    {
        rules.extend(
            page.rules
                .iter()
                .filter(|r| r.finite() && r.h <= 1.5 && r.w >= 3.),
        );
    }
    for (i, indices) in ranges.iter().enumerate() {
        let w = &page.words[i];
        if !eligible(w) {
            continue;
        }
        if w.text.contains(DASH) && indices.len() <= 160 {
            let Some(rest) = budget.checked_sub(indices.len()) else {
                break;
            };
            budget = rest;
            let Some(reading) = measure(w, indices.clone(), chars, &to_rect) else {
                continue;
            };
            let continuation_of = left
                .filter(|&(j, last)| {
                    let prev = &page.words[j];
                    j + 1 == i
                        && ranges[j].end == indices.start
                        && prev.font == w.font
                        && prev.line == w.line
                        && (prev.baseline - w.baseline).abs() <= 0.025 * w.size
                        && (prev.size - w.size).abs() <= 0.02 * w.size
                        && (reading.first.x - last.right()).abs() <= 0.07 * w.size
                })
                .map(|(j, _)| j as u32);
            let marks = &mut page.words[i].marks;
            marks.strikeout = true;
            marks.strike_shape = Some(StrikeShape::Overprint {
                space_before: reading.space_before,
                continuation_of,
            });
            left = Some((i, reading.last));
        } else if !w.marks.underline
            && !w.marks.strikeout
            && !rules.is_empty()
            && let Some(next) = page.words.get(i + 1)
            && padded(w, next, &rules)
        {
            page.words[i].marks.underline = true;
        } else if w.marks.underline
            && w.marks.strikeout
            && !rules.is_empty()
            && w.text.chars().all(char::is_alphabetic)
            && (2..=96).contains(&indices.len())
            && !notes
                .iter()
                .any(|(b, m)| m.strikeout && w.bbox.intersection_area(b) > 0.)
            && let Some(cut) = prefix(w, &rules)
        {
            let Some(rest) = budget.checked_sub(indices.len()) else {
                break;
            };
            budget = rest;
            if let Some((at, _, _)) =
                super::redlines::measured(w, cut, indices.clone(), chars, &to_rect)
                && let Ok(end) = u16::try_from(at)
            {
                page.words[i].marks.strike_shape = Some(StrikeShape::Prefix { end });
            }
        }
    }
}

// A full underline can continue across a change of ink. Only cut the
// strike when its other end hugs the word and no second stroke competes.
fn prefix(w: &Word, rules: &[&Rect]) -> Option<f32> {
    let mut strike = None;
    let mut underline = false;
    for r in rules {
        if r.overlap_x(&w.bbox) <= 0. {
            continue;
        }
        let rise = (w.baseline - r.cy()) / w.size;
        if (0.14..=0.5).contains(&rise) {
            if strike.is_some() || (r.x - w.bbox.x).abs() > 0.17 * w.size {
                return None;
            }
            strike = Some(r.right());
        } else if (-0.34..=0.08).contains(&rise) && r.overlap_x(&w.bbox) >= 0.98 * w.bbox.w {
            underline = true;
        }
    }
    let cut = strike?;
    (underline && cut > w.bbox.x + 0.42 * w.size && cut + 0.28 * w.size < w.bbox.right())
        .then_some(cut)
}

// A padded underline on a short insertion can stop exactly where a
// deletion starts. Require both rules and the delimited neighboring word.
fn padded(w: &Word, next: &Word, rules: &[&Rect]) -> bool {
    if !next.marks.strikeout
        || !eligible(next)
        || w.line != next.line
        || w.bbox.right() >= next.bbox.x
        || w.bbox.w > 4. * w.size
        || (w.baseline - next.baseline).abs() > 0.06 * w.size
        || (w.size - next.size).abs() > 0.05 * w.size
    {
        return false;
    }
    let mut candidates = rules.iter().filter(|r| {
        let drop = (r.cy() - w.baseline) / w.size;
        let a = (w.bbox.x - r.x) / w.size;
        let b = (r.right() - w.bbox.right()) / w.size;
        (0.08..=0.26).contains(&drop)
            && (0.1..=0.65).contains(&a)
            && (a - b).abs() < 0.09
            && (0.1..=0.65).contains(&b)
            && w.bbox.w >= 0.66 * r.w
            && r.right() <= next.bbox.x
    });
    let Some(line) = candidates.next() else {
        return false;
    };
    candidates.next().is_none()
        && rules.iter().any(|r| {
            (r.x - line.right()).abs() <= 0.04 * w.size
                && (0.14..=0.5).contains(&((next.baseline - r.cy()) / next.size))
                && r.overlap_x(&next.bbox) > 0.94 * next.bbox.w
        })
}
