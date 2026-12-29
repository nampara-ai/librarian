//! Tie an ambiguous text-layer character to a glyph in its actual font.
use super::figures::Tabular;
use librarian_core::layout::{GlyphReading, Origin, Rect, Word};
use pdfium_render::prelude::*;
use std::collections::{HashMap, HashSet};

/// Cache PDFium handles strictly within a loaded page. Reuse a catalog
/// across pages only by the exact bytes, never the name of the font.
#[derive(Default)]
pub(super) struct Catalogs(HashMap<blake3::Hash, Option<Tabular>>);

#[derive(Default)]
pub(super) struct Digits(HashMap<PdfFontToken, Option<blake3::Hash>>);

impl Catalogs {
    fn identify(&mut self, font: &PdfFont<'_>) -> Option<blake3::Hash> {
        if !font.is_embedded().ok()? {
            return None;
        }
        let data = font.data().ok()?;
        if data.len() > 512 * 1024 || data.first() != Some(&1) {
            return None;
        }
        let hash = blake3::hash(&data);
        if self.0.len() >= 32 && !self.0.contains_key(&hash) {
            return None;
        }
        self.0
            .entry(hash)
            .or_insert_with(|| Tabular::read(&data))
            .as_ref()?;
        Some(hash)
    }
}

impl Digits {
    pub(super) fn read(
        &mut self,
        catalogs: &mut Catalogs,
        ch: &PdfPageTextChar<'_>,
        original: char,
        byte: usize,
        to_rect: &impl Fn(PdfRect) -> Rect,
    ) -> Option<GlyphReading> {
        if !(original == char::REPLACEMENT_CHARACTER || original.is_ascii_punctuation()) {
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
        let key = font.token();
        if self.0.len() >= 64 && !self.0.contains_key(&key) {
            return None;
        }
        let hash = (*self
            .0
            .entry(key)
            .or_insert_with(|| catalogs.identify(&font)))?;
        let face = catalogs.0.get(&hash)?.as_ref()?;
        let (x, y) = ch.origin().ok()?;
        let bounds = ch.tight_bounds().ok()?;
        let value = face.digit([
            (bounds.left().value - x.value) * 1000. / dx,
            (bounds.bottom().value - y.value) * 1000. / dy,
            (bounds.right().value - x.value) * 1000. / dx,
            (bounds.top().value - y.value) * 1000. / dy,
        ])?;
        let bbox = to_rect(bounds);
        if !(bbox.finite() && bbox.w > 0. && bbox.h > 0.) || super::clip::away(ch) {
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A digit bound to the wrong letter prints a wrong number.
    #[test]
    fn a_digit_keeps_its_letter_when_repeated_letters_were_left_out() {
        let at = |x: f32| Rect {
            x,
            y: 10.0,
            w: 4.0,
            h: 6.0,
        };
        // Every letter is painted twice in a row: 0 and 1, 2 and 3, 4 and 5.
        let reading = |place: u32, value: char| GlyphReading {
            byte: 3 * place,
            index: 2 * place,
            original: char::REPLACEMENT_CHARACTER as u32,
            value,
            bbox: at(place as f32 * 5.0),
            font_blake3: String::new(),
        };
        let mut words = vec![Word {
            text: "\u{fffd}\u{fffd}\u{fffd}".into(),
            bbox: Rect { w: 14.0, ..at(0.0) },
            ..Word::default()
        }];
        // The third has no reading of its own.
        bind(&mut words, vec![(0, reading(0, '4')), (0, reading(1, '7'))]);
        apply(&mut words, &mut 3);
        assert_eq!(words[0].text, "47\u{fffd}");
    }
}
