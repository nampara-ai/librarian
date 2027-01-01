//! Tie an ambiguous text-layer character to a glyph in its actual font.
use super::{currency::Euro, figures::Tabular};
use librarian_core::layout::{GlyphReading, Origin, Rect, Word};
use pdfium_render::prelude::*;
use std::collections::{HashMap, HashSet};

pub(super) type Programs<T> = HashMap<blake3::Hash, Option<T>>;
pub(super) type Handles = HashMap<PdfFontToken, Option<blake3::Hash>>;

/// Cache PDFium handles strictly within a loaded page. Reuse a catalog
/// across pages only by the exact bytes, never the name of the font.
/// The exceptional currency check cannot displace a digit lookup.
#[derive(Default)]
pub(super) struct Catalogs {
    digits: Programs<Tabular>,
    symbols: Programs<Euro>,
}

#[derive(Default)]
pub(super) struct Glyphs {
    digits: Handles,
    symbols: Handles,
}

pub(super) fn lookup<'a, T>(
    font: &PdfFont<'_>,
    handles: &mut Handles,
    programs: &'a mut Programs<T>,
    signatures: &[&[u8]],
    parse: impl FnOnce(&[u8]) -> Option<T>,
) -> Option<(blake3::Hash, &'a T)> {
    let key = font.token();
    if handles.len() >= 64 && !handles.contains_key(&key) {
        return None;
    }
    let hash = (*handles.entry(key).or_insert_with(|| {
        if !font.is_embedded().ok()? {
            return None;
        }
        let data = font.data().ok()?;
        if data.len() > 512 * 1024 || !signatures.iter().any(|prefix| data.starts_with(prefix)) {
            return None;
        }
        let hash = blake3::hash(&data);
        if programs.len() >= 32 && !programs.contains_key(&hash) {
            return None;
        }
        programs
            .entry(hash)
            .or_insert_with(|| parse(&data))
            .as_ref()?;
        Some(hash)
    }))?;
    Some((hash, programs.get(&hash)?.as_ref()?))
}

impl Glyphs {
    pub(super) fn read(
        &mut self,
        catalogs: &mut Catalogs,
        ch: &PdfPageTextChar<'_>,
        original: char,
        byte: usize,
        bounds: PdfRect,
        bbox: Rect,
    ) -> Option<GlyphReading> {
        let currency = original == '¤';
        if !(currency || original == char::REPLACEMENT_CHARACTER || original.is_ascii_punctuation())
        {
            return None;
        }
        if ch.is_generated().ok()?
            || !matches!(
                ch.render_mode().ok()?,
                PdfPageTextRenderMode::FilledUnstroked | PdfPageTextRenderMode::FilledThenStroked
            )
        {
            return None;
        }
        let matrix = ch.matrix().ok()?;
        let size = ch.unscaled_font_size().value;
        let (dx, dy) = (size * matrix.a(), size * matrix.d());
        if !(matrix.b() == 0.
            && matrix.c() == 0.
            && dx.is_finite()
            && dy.is_finite()
            && dx >= 1.
            && dy >= 1.)
        {
            return None;
        }
        let object = ch.text_object().ok()?;
        let font = object.font();
        let (x, y) = ch.origin().ok()?;
        let measured = [
            (bounds.left().value - x.value) * 1000. / dx,
            (bounds.bottom().value - y.value) * 1000. / dy,
            (bounds.right().value - x.value) * 1000. / dx,
            (bounds.top().value - y.value) * 1000. / dy,
        ];
        let (hash, value) = if currency {
            let (hash, face) = lookup(
                &font,
                &mut self.symbols,
                &mut catalogs.symbols,
                // Both use the same TrueType outline checks, including the
                // exact measured position and conflicts with other glyphs.
                &[&[0, 1, 0, 0], b"true"],
                Euro::read,
            )?;
            if !face.matches(measured) {
                return None;
            }
            (hash, '€')
        } else {
            let (hash, face) = lookup(
                &font,
                &mut self.digits,
                &mut catalogs.digits,
                &[&[1]],
                Tabular::read,
            )?;
            (hash, face.digit(measured)?)
        };
        // The caller accepts only visible glyphs and passes both views
        // of the very same successful tight-bounds read.
        if !(bbox.finite() && bbox.w > 0. && bbox.h > 0.) {
            return None;
        }
        Some(GlyphReading {
            byte: byte.try_into().ok()?,
            index: ch.index().try_into().ok()?,
            original: ch.unicode_char()? as u32,
            value,
            bbox,
            font_blake3: hash.to_hex().to_string(),
        })
    }
}

// A PDF glyph can have several entries in the text layer. An ambiguous
// placement is never evidence for printing the same digit twice.
fn position(d: &GlyphReading) -> [i32; 4] {
    [d.bbox.x, d.bbox.y, d.bbox.right(), d.bbox.bottom()].map(|v| (v * 64.).round() as i32)
}

fn raw(d: &GlyphReading) -> Option<char> {
    char::from_u32(d.original).map(|c| {
        if c.is_control() {
            char::REPLACEMENT_CHARACTER
        } else {
            c
        }
    })
}

/// Attach each candidate to the word being built when its glyph was
/// emitted. Only the page-wide duplicate check needs the remaining glyphs.
/// No correction participates in fraction or script parsing.
pub(super) fn bind(words: &mut [Word], readings: Vec<(usize, GlyphReading)>) {
    let mut seen = HashSet::new();
    let mut repeated = HashSet::new();
    for (_, d) in &readings {
        let key = position(d);
        if !seen.insert(key) {
            repeated.insert(key);
        }
    }
    for (slot, d) in readings {
        let Some(w) = words.get_mut(slot) else {
            continue;
        };
        if w.hidden
            || w.rotated
            || w.excluded.is_some()
            || w.superscript_start.is_some()
            || !w.scripts.is_empty()
            || w.text.contains(['/', '⁄', '∕'])
            || repeated.contains(&position(&d))
            || !w.bbox.contains_center(&d.bbox)
            || w.text.get(d.byte as usize..).and_then(|s| s.chars().next()) != raw(&d)
        {
            continue;
        }
        w.tabular_digits.push(d);
    }
}

/// Visibility, exclusion and the final word must still agree. A retained
/// byte offset addresses the corrected word. The index and original scalar
/// address the PDF text layer.
pub(super) fn apply(words: &mut [Word], bad: &mut u32) {
    for w in words.iter_mut().filter(|w| !w.tabular_digits.is_empty()) {
        if w.origin != Origin::Native
            || w.hidden
            || w.rotated
            || w.leftward
            || w.excluded.is_some()
            || w.superscript_start.is_some()
            || !w.scripts.is_empty()
            || w.text.contains(['/', '⁄', '∕'])
            || w.tabular_digits
                .windows(2)
                .any(|pair| pair[0].byte >= pair[1].byte)
            || w.tabular_digits
                .iter()
                .any(|d| w.text.get(d.byte as usize..).and_then(|s| s.chars().next()) != raw(d))
        {
            w.tabular_digits.clear();
            continue;
        }
        let mut after = String::with_capacity(w.text.len());
        let mut from = 0;
        for d in &mut w.tabular_digits {
            let start = d.byte as usize;
            after.push_str(&w.text[from..start]);
            d.byte = after.len() as u32;
            after.push(d.value);
            let scalar = raw(d).unwrap();
            if scalar == char::REPLACEMENT_CHARACTER {
                *bad = bad.saturating_sub(1);
            }
            from = start + scalar.len_utf8();
        }
        after.push_str(&w.text[from..]);
        w.text = after;
        // Carry one ordered list through spacing and operator adjustments.
        // Split the public evidence only once the final byte offsets are known.
        if w.tabular_digits.iter().any(|d| d.value == '€') {
            (w.currency_signs, w.tabular_digits) = std::mem::take(&mut w.tabular_digits)
                .into_iter()
                .partition(|d| d.value == '€');
        }
    }
}
