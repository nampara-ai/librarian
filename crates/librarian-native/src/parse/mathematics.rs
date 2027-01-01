//! Resolve single mis-mapped mathematical signs only with agreement
//! between the source index, actual printed geometry, embedded subset
//! inventory and a small independent rendering. Keep the text-layer
//! scalar and font identity in the source map.
mod inventory;
mod shape;
use super::{pictures::PageWindows, tabular};
use inventory::Subset;
use librarian_core::layout::{Font, GlyphReading, Origin, PageInput, Rect, Word};
use pdfium_render::prelude::*;
use std::ops::Range;

#[derive(Default)]
pub(super) struct Catalog {
    programs: tabular::Programs<Subset>,
    attempts: u32,
}

fn original(word: &Word) -> Option<char> {
    let c = word.text.chars().next()?;
    (matches!(c, '→' | 'R')
        && word.text.len() == c.len_utf8()
        && word.origin == Origin::Native
        && word.excluded.is_none()
        && !word.hidden
        && !word.rotated
        && !word.leftward
        && word.quarter_turns == 0
        && !word.hyphen
        && !word.has_glyph_readings()
        && word.marks.is_empty()
        && word.scripts.is_empty()
        && word.superscript_start.is_none()
        && (2.0..=72.0).contains(&word.size)
        && word.bbox.finite()
        && word.bbox.w > 0.0
        && word.bbox.h > 0.0)
        .then_some(c)
}

fn measure(ch: &PdfPageTextChar<'_>, bounds: PdfRect) -> Option<[f32; 4]> {
    if ch.is_generated().ok()?
        || !ch
            .fill_color()
            .is_ok_and(|ink| ink.alpha() == 255 && ink.red().max(ink.green()).max(ink.blue()) < 160)
        || !matches!(
            ch.render_mode().ok()?,
            PdfPageTextRenderMode::FilledUnstroked
        )
    {
        return None;
    }
    let m = ch.matrix().ok()?;
    let size = ch.unscaled_font_size().value;
    let (dx, dy) = (size * m.a(), size * m.d());
    if m.b() != 0. || m.c() != 0. || !(2.0..=72.).contains(&dx) || dx != dy {
        return None;
    }
    let (x, y) = ch.origin().ok()?;
    Some([
        (bounds.left().value - x.value) * 1000. / dx,
        (bounds.bottom().value - y.value) * 1000. / dy,
        (bounds.right().value - x.value) * 1000. / dx,
        (bounds.top().value - y.value) * 1000. / dy,
    ])
}

impl Catalog {
    pub(super) fn restore(
        &mut self,
        windows: &PageWindows<'_, '_>,
        input: &mut PageInput,
        fonts: &[Font],
        chars: &PdfPageTextChars<'_>,
        ranges: &[Range<usize>],
        to_rect: impl Fn(PdfRect) -> Rect,
    ) {
        if input.clip_reading.is_some() || ranges.is_empty() || ranges.len() > input.words.len() {
            return;
        }
        let mut handles = tabular::Handles::default();
        let mut attempts = 0;
        for (slot, range) in ranges.iter().enumerate() {
            if attempts >= 8 || self.attempts >= 64 {
                break;
            }
            let word = &input.words[slot];
            if range.len() != 1 {
                continue;
            }
            let Some(c) = original(word) else {
                continue;
            };
            let Some(face) = fonts.get(word.font as usize) else {
                continue;
            };
            if !face
                .name
                .starts_with(if c == '→' { "CMSY" } else { "MSBM" })
            {
                continue;
            }
            let Ok(ch) = chars.get(range.start) else {
                continue;
            };
            let Ok(bounds) = ch.tight_bounds() else {
                continue;
            };
            let bbox = word.bbox;
            if ch.index() != range.start
                || ch.unicode_char() != Some(c)
                || to_rect(bounds) != bbox
                || bbox.x < 0.
                || bbox.y < 0.
                || bbox.right() > input.width
                || bbox.bottom() > input.height
            {
                continue;
            }
            let Some(metrics) = measure(&ch, bounds) else {
                continue;
            };
            let Some(candidate) = inventory::candidate(c, &face.name, metrics) else {
                continue;
            };
            let Ok(index) = u32::try_from(ch.index()) else {
                continue;
            };
            // Charge failures as well, including ambiguous placements
            // and embedded programs we decline to interpret.
            attempts += 1;
            self.attempts += 1;
            if input
                .words
                .iter()
                .enumerate()
                .any(|(i, w)| i != slot && bbox.intersection_area(&w.bbox) > 0.)
            {
                continue;
            }
            let Ok(object) = ch.text_object() else {
                continue;
            };
            let Some((hash, subset)) = tabular::lookup(
                &object.font(),
                &mut handles,
                &mut self.programs,
                &[b"%!PS-AdobeFont-1.0: "],
                Subset::read,
            ) else {
                continue;
            };
            if !subset.owns(&face.name, &ch.font_name()) {
                continue;
            }
            let Some((image, window)) = windows.mark_crop(input.width, input.height, bbox) else {
                continue;
            };
            // A fraction of a point can be a whole arm. Allow only f32
            // coordinate rounding in the return from the pixel grid.
            let epsilon = 0.001;
            if window.x > bbox.x + epsilon
                || window.y > bbox.y + epsilon
                || window.right() + epsilon < bbox.right()
                || window.bottom() + epsilon < bbox.bottom()
            {
                continue;
            }
            let Some(value) = shape::inspect(image, candidate) else {
                continue;
            };
            if !subset.confirms(&face.name, c, metrics, value) {
                continue;
            }
            let word = &mut input.words[slot];
            word.math_sign = Some(Box::new(GlyphReading {
                byte: 0,
                index,
                original: c as u32,
                value,
                bbox,
                font_blake3: hash.to_hex().to_string(),
            }));
            word.text = value.to_string();
        }
    }
}
