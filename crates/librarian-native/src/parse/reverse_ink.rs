//! A white rectangle can be an erasure, page furniture or a revision.
//! Require pale type and an independently visible stripe in the final
//! composite. Never use it as evidence for showing covered text.
use super::{pictures::PageWindows, redlines, rule_key, strokes};
use librarian_core::layout::{PageInput, Rect, StrikeShape};
use pdfium_render::prelude::*;
use std::ops::Range;

fn luma([r, g, b]: [u8; 3]) -> u32 {
    (54 * u32::from(r) + 183 * u32::from(g) + 19 * u32::from(b)) / 256
}

// Check the restored page, then isolate this path in the same crop.
// Preserve its visibility even on early return or inspection failure.
fn visible(
    windows: &PageWindows<'_, '_>,
    input: &PageInput,
    rule: Rect,
    ordinal: usize,
    pale: bool,
) -> anyhow::Result<bool> {
    if !(0.0..=1.5).contains(&rule.h) || (pale && rule.h < 0.3) || !(6.0..=420.).contains(&rule.w) {
        return Ok(false);
    }
    let margin = rule.h.max(1.);
    let requested = Rect::new(rule.x, rule.y - margin, rule.w, rule.h + 2. * margin);
    if requested.x < 0.
        || requested.y < 0.
        || requested.right() > input.width
        || requested.bottom() > input.height
    {
        return Ok(false);
    }
    // Never toggle a hidden path or a different kind of object.
    let page = windows.page;
    if !page.objects().get(ordinal).is_ok_and(|object| {
        matches!(object, PdfPageObject::Path(_)) && object.is_active().unwrap_or(false)
    }) {
        return Ok(false);
    }
    let inspect = || windows.mark_crop(input.width, input.height, requested);
    let Some((image, window)) = inspect() else {
        return Ok(false);
    };
    let rgb = image.into_rgb8();
    let (width, height) = rgb.dimensions();
    if width < 24 || height < 12 {
        return Ok(false);
    }
    let sy = height as f32 / window.h;
    let mid = ((rule.cy() - window.y) * sy).floor() as u32;
    let offset = ((rule.h * 0.5 + 0.35) * sy).ceil() as u32;
    if mid <= offset || mid + offset >= height {
        return Ok(false);
    }
    let mut distinct = 0;
    for x in 1..width - 1 {
        let color = rgb.get_pixel(x, mid).0;
        if pale {
            if color.into_iter().any(|c| c < 235) {
                return Ok(false);
            }
            let dark = |y| luma(rgb.get_pixel(x, y).0) < 170;
            distinct += u32::from(dark(mid - offset) && dark(mid + offset));
        } else if luma(color) > 100 {
            return Ok(false);
        }
    }
    if pale && distinct * 2 < width - 2 {
        return Ok(false);
    }
    let Some((without, area)) = super::paint::without(page, &[ordinal], || Ok(inspect()))? else {
        return Ok(false);
    };
    let other = without.into_rgb8();
    if area != window || other.dimensions() != (width, height) {
        return Ok(false);
    }
    // Letter stems may already be the same shade as a line. Require
    // independent changes along its length and at both actual endpoints.
    let mut changed = [0u32; 8];
    for x in 1..width - 1 {
        let a = luma(rgb.get_pixel(x, mid).0);
        let b = luma(other.get_pixel(x, mid).0);
        let exposed = if pale { a >= b + 50 } else { b >= a + 50 };
        if exposed {
            changed[((x - 1) * 8 / (width - 2)) as usize] += 1;
        } else if x == 1 || x == width - 2 {
            return Ok(false);
        }
    }
    Ok(!changed.contains(&0) && changed.iter().sum::<u32>() * 3 >= width - 2)
}

// Simplifying a drawn path nominates a candidate only. Leave rules in
// table geometry even when the finished page does not support a strike.
pub(super) fn check_segments(
    windows: &PageWindows<'_, '_>,
    input: &PageInput,
    candidates: &[(usize, Rect)],
    layout_only: &mut std::collections::HashSet<[u32; 3]>,
    budget: &mut u32,
) -> anyhow::Result<()> {
    if candidates.is_empty()
        || input.clip_reading.is_some()
        || !input.covered_text.is_empty()
        || candidates
            .len()
            .saturating_mul(input.words.len().saturating_add(input.rules.len()))
            > 2_000_000
    {
        return Ok(());
    }
    let mut tried = 0;
    for &(ordinal, r) in candidates {
        if tried == 8 || *budget == 0 {
            break;
        }
        let key = rule_key(&super::horizontal_rule(r));
        if input.rules.iter().filter(|b| rule_key(b) == key).count() != 1
            || input.rules.iter().any(|b| {
                b.h > 0.
                    && b.x >= r.x - 1.
                    && b.x <= r.right() + 1.
                    && b.y <= r.cy() + 1.
                    && b.bottom() >= r.cy() - 1.
            })
        {
            continue;
        }
        let mut touched = input
            .words
            .iter()
            .filter(|w| w.bbox.y < r.cy() && w.bbox.bottom() > r.cy() && w.bbox.overlap_x(&r) > 0.)
            .peekable();
        if touched.peek().is_none()
            || !touched.all(|w| {
                strokes::eligible(w)
                    && w.marks.is_empty()
                    && (-0.48..=-0.17).contains(&((r.cy() - w.baseline) / w.size))
                    && r.x <= w.bbox.x + 0.04 * w.size
                    && r.right() >= w.bbox.right() - 0.04 * w.size
            })
        {
            continue;
        }
        tried += 1;
        *budget -= 1;
        if visible(windows, input, r, ordinal, false)? {
            layout_only.remove(&key);
        }
    }
    Ok(())
}

pub(super) fn observe(
    windows: &PageWindows<'_, '_>,
    input: &mut PageInput,
    candidates: &[(usize, Rect)],
    ranges: &[Range<usize>],
    chars: &PdfPageTextChars<'_>,
    to_rect: impl Fn(PdfRect) -> Rect,
    budget: &mut u32,
) -> anyhow::Result<()> {
    if candidates.is_empty()
        || *budget == 0
        || input.clip_reading.is_some()
        || !input.covered_text.is_empty()
        || ranges.len() != input.words.len()
        || candidates
            .len()
            .saturating_mul(ranges.len().saturating_add(input.rules.len()))
            > 2_000_000
    {
        return Ok(());
    }
    let mut tried = 0;
    for &(ordinal, r) in candidates {
        if *budget == 0 || tried >= 8 {
            break;
        }
        let key = rule_key(&super::horizontal_rule(r));
        if input.rules.iter().filter(|b| rule_key(b) == key).count() != 1 {
            continue;
        }
        let mut targets = input
            .words
            .iter()
            .enumerate()
            .filter(|(_, w)| w.bbox.intersection_area(&r) > 0.);
        let Some((i, w)) = targets.next() else {
            continue;
        };
        if targets.next().is_some()
            || !strokes::eligible(w)
            || !w.marks.is_empty()
            || !(-0.48..=-0.17).contains(&((r.cy() - w.baseline) / w.size))
            || (r.x - w.bbox.x).abs() > 0.2 * w.size
            || r.right() > w.bbox.right() + 0.2 * w.size
            || r.overlap_x(&w.bbox) < 0.75 * w.bbox.w
        {
            continue;
        }
        let indices = &ranges[i];
        if !(2..=128).contains(&indices.len()) || indices.len() != w.text.chars().count() {
            continue;
        }
        tried += 1;
        *budget -= 1;
        if !indices.clone().zip(w.text.chars()).all(|(at, c)| {
            chars.get(at).is_ok_and(|ch| {
                ch.unicode_char() == Some(c)
                    && ch.is_generated().is_ok_and(|v| !v)
                    && matches!(ch.render_mode(), Ok(PdfPageTextRenderMode::FilledUnstroked))
                    && ch.fill_color().is_ok_and(|c| {
                        c.alpha() == 255 && c.red().min(c.green()).min(c.blue()) >= 252
                    })
            })
        }) {
            continue;
        }
        // Preserve a trailing parenthesis (or other uncovered suffix) at
        // the measured UTF-8 boundary. Do not split a source slot.
        let punctuation = w.text.ends_with(|c: char| c.is_ascii_punctuation());
        let detail = if r.right() + 0.08 * w.size < w.bbox.right()
            || (punctuation && r.right() < w.bbox.right())
        {
            let Some((end, _, _)) =
                redlines::measured(w, r.right(), indices.clone(), chars, &to_rect)
            else {
                continue;
            };
            let Ok(end) = u16::try_from(end) else {
                continue;
            };
            Some(StrikeShape::Prefix { end })
        } else {
            None
        };
        if visible(windows, input, r, ordinal, true)? {
            input.words[i].marks.strikeout = true;
            input.words[i].marks.strike_shape = detail;
        }
    }
    Ok(())
}
