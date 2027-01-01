//! Screen the glyph itself, never the union of a word's digits. Only
//! pages with damaged encodings take this extra pass over PDFium slots.
use super::{Display, unpainted};
use librarian_core::layout::{self, NativeMeasurements, PageInput, Rect, ScriptRun, Word};
use pdfium_render::prelude::*;
use std::ops::Range;

pub(super) struct Measurement {
    page: usize,
    slot: usize,
    original: String,
    bounds: Rect,
    data: NativeMeasurements,
}

fn measure(
    word: &Word,
    range: &Range<usize>,
    chars: &PdfPageTextChars<'_>,
    display: Display,
    to_rect: impl Fn(PdfRect) -> Rect,
) -> Option<NativeMeasurements> {
    let len = word.text.len();
    let mut dots = ((4..=12).contains(&len)
        && word.text.bytes().all(|c| c == b'-')
        && word.bbox.h < 0.2 * word.size)
        .then(|| Vec::with_capacity(len));
    if !word.scripts.is_empty() || word.hyphen {
        return None;
    }
    let pair = word.isolated_pair();
    let pair_text;
    let (positions, text) = if let Some((pos, key)) = pair {
        if word.text.chars().count() != range.len() {
            return None;
        }
        pair_text = [key; 2];
        let first = range.start + pos;
        (first..first + 2, pair_text.as_slice())
    } else {
        if (!(5..=32).contains(&len) && dots.is_none())
            || range.len() != len
            || !word.text.bytes().all(|c| c.is_ascii_graphic())
        {
            return None;
        }
        (range.clone(), word.text.as_bytes())
    };
    let mut bars = [Rect::default(); 2];
    let mut prior = None;
    let mut found = None;
    let mut bbox: Option<Rect> = None;
    let mut face = None;
    for (k, (pos, &ch)) in positions.zip(text).enumerate() {
        let g = chars.get(pos).ok()?;
        if g.unicode_char()? != char::from(ch)
            || g.is_generated().ok()?
            || unpainted(Some(g.render_mode().ok()?))
        {
            return None;
        }
        let m = g.matrix().ok()?;
        let size = g.unscaled_font_size().value.abs() * m.c().hypot(m.d());
        let (x, y) = g.origin().ok()?;
        let (x, y) = display.point(x.value, y.value);
        if !(m.a() > 0.
            && m.d() > 0.
            && m.b().abs() <= 0.001 * m.a()
            && m.c().abs() <= 0.001 * m.d()
            && x.is_finite()
            && y.is_finite()
            && size.is_finite()
            && size > 0.
            && (size - word.size).abs() <= 0.01
            && (y - word.baseline).abs() <= 0.02)
            || prior.is_some_and(|last| x <= last)
        {
            return None;
        }
        let name = g.font_name();
        if face.as_ref().is_some_and(|v| v != &name) {
            return None;
        }
        face = Some(name);
        prior = Some(x);
        let r = to_rect(g.tight_bounds().ok()?);
        if !r.finite() || r.w <= 0. || r.h <= 0. {
            return None;
        }
        bbox = Some(bbox.map_or(r, |q| q.union(&r)));
        if let Some(rects) = &mut dots {
            rects.push(r);
        }
        if pair.is_some() {
            bars[k] = r;
        } else if k == len - 4 {
            found = Some(r);
        }
    }
    if pair.is_some() {
        return Some(NativeMeasurements {
            dash_pair: Some(bars),
            ..Default::default()
        });
    }
    if let Some(dots) = dots {
        // The shared geometry check runs at attachment and again on reopen.
        return Some(NativeMeasurements {
            dots,
            ..Default::default()
        });
    }
    let r = found?;
    if bbox? != word.bbox || !(0.08..=0.28).contains(&((r.bottom() - word.baseline) / word.size)) {
        return None;
    }
    // An absent face name is never evidence of font identity. Keep
    // the observation separate even if all characters agree on absence.
    let anonymous = face?.is_empty();
    Some(NativeMeasurements {
        mark: (!anonymous).then_some(r),
        anonymous_mark: anonymous.then_some(r),
        ..Default::default()
    })
}

pub(super) struct Prefix {
    pub slot: usize,
    pub text: String,
    pub bounds: Rect,
    pub runs: Vec<ScriptRun>,
}

pub(super) struct Positions<'a, 'b> {
    pub runs: Vec<Prefix>,
    pub ranges: &'a [Range<usize>],
    pub chars: &'a PdfPageTextChars<'b>,
    pub display: Display,
}

impl Positions<'_, '_> {
    pub fn collect(
        self,
        page: &PageInput,
        index: usize,
        to_rect: impl Fn(PdfRect) -> Rect + Copy,
        out: &mut Vec<Measurement>,
    ) {
        // The cap applies only to additional PDFium work. Keep the
        // leading script already observed even on large or scrambled pages.
        let scan = self.display.upright
            && page.words.len() <= 8192
            && page.bad_chars > 0
            && out.len() < 65_536;
        if self.runs.is_empty() && !scan {
            return;
        }
        let damaged = layout::decoding::local_failures(page);
        if damaged.is_empty() {
            return;
        }
        let mut runs = self.runs.into_iter().peekable();
        for (slot, word) in page.words.iter().enumerate() {
            let prefix = runs.next_if(|p| p.slot == slot);
            if !damaged.contains(&word.font)
                || word.excluded.is_some()
                || word.hidden
                || word.rotated
                || word.origin != layout::Origin::Native
            {
                continue;
            }
            let scripts = prefix
                .filter(|p| p.text == word.text && p.bounds == word.bbox)
                .map(|p| p.runs)
                .unwrap_or_default();
            let data = if !scripts.is_empty() {
                Some(NativeMeasurements {
                    scripts,
                    ..Default::default()
                })
            } else if scan && out.len() < 65_536 {
                self.ranges
                    .get(slot)
                    .and_then(|range| measure(word, range, self.chars, self.display, to_rect))
            } else {
                None
            };
            if let Some(data) = data {
                out.push(Measurement {
                    page: index,
                    slot,
                    original: word.text.clone(),
                    bounds: word.bbox,
                    data,
                });
            }
        }
    }
}

pub(super) fn apply(input: &mut layout::DocumentInput, candidates: Vec<Measurement>) {
    if candidates.is_empty() {
        return;
    }
    let broken = layout::decoding::broken_native_fonts(input);
    for m in candidates {
        let Some(p) = input.pages.get_mut(m.page) else {
            continue;
        };
        let Some(w) = p.words.get_mut(m.slot) else {
            continue;
        };
        if broken.get(w.font as usize) != Some(&true) || w.text != m.original || w.bbox != m.bounds
        {
            continue;
        }
        w.native_measurements = Some(Box::new(m.data));
        if !w.valid_native_measurements(p.width, p.height) {
            w.native_measurements = None;
        }
    }
}
