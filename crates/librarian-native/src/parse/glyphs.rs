//! One residual, printed ligature on an otherwise legible native page.
//! Bulk font loss and multi-script pages remain with their own readers.
use super::{decoding, pictures};
use crate::ocr::Paddle;
use anyhow::Result;
use librarian_core::layout::{LigatureReading, Origin, PageInput, Rect};
use pdfium_render::prelude::PdfPage;

pub(super) fn nominate(page: &PageInput, broken: &[bool]) -> Option<usize> {
    if page.bad_chars != 1
        || page.text_chars < 24
        || page.blank_text_preview
        || page.unopened
        || page.ligature.is_some()
        || page.omitted_printable_widgets.is_some()
        || page.omitted_clipped_runs.is_some()
        || !page.covered_text.is_empty()
        || page.has_hidden_ocr_layer()
    {
        return None;
    }
    let mut gaps = page
        .words
        .iter()
        .enumerate()
        .filter(|(_, w)| w.text.chars().any(decoding::lost));
    let (index, word) = gaps.next()?;
    // An invisible overlay is not evidence of legible surrounding prose.
    let visible = page
        .words
        .iter()
        .filter(|w| w.origin == Origin::Native && !w.hidden && w.excluded.is_none())
        .flat_map(|w| w.text.chars())
        .take(24)
        .count();
    if visible < 24 {
        return None;
    }
    let r = word.bbox;
    let (left, right) = word.text.split_once(char::REPLACEMENT_CHARACTER)?;
    if gaps.next().is_some()
        || *broken.get(word.font as usize)?
        || word.origin != Origin::Native
        || word.excluded.is_some()
        || word.hidden
        || word.rotated
        || word.leftward
        || word.quarter_turns != 0
        || word.hyphen
        || word.superscript_start.is_some()
        || !word.scripts.is_empty()
        || word.has_glyph_readings()
        || !word.marks.is_empty()
        || word.ink_font.is_some()
        || !(4..=48).contains(&(left.len() + right.len()))
        || !left
            .bytes()
            .chain(right.bytes())
            .all(|b| b.is_ascii_alphabetic())
        || !r.finite()
        || !(3.0..=96.).contains(&r.h)
        || !(4.0..=600.).contains(&r.w)
        || r.x < 0.
        || r.y < 0.
        || r.right() > page.width
        || r.bottom() > page.height
        || page
            .images
            .iter()
            .any(|area| area.intersection_area(&r) > 0.)
        || page
            .links
            .iter()
            .any(|link| link.rect.intersection_area(&r) > 0.)
        || page
            .words
            .iter()
            .enumerate()
            .any(|(i, w)| i != index && w.bbox.intersection_area(&r) > 0.)
    {
        return None;
    }
    Some(index)
}

pub(super) enum Outcome {
    NoPixels,
    Observed,
}

pub(super) fn check(
    source: &PdfPage<'_>,
    page: &mut PageInput,
    index: usize,
    reader: &mut Paddle,
) -> Result<Outcome> {
    let (width, height, display) = super::page_geometry(source);
    if !display.verified_bounds
        || (width, height) != (page.width, page.height)
        || page.pdf_to_view != Some(display.matrix())
    {
        return Ok(Outcome::NoPixels);
    }
    let w = &page.words[index];
    let r = w.bbox;
    let (dx, dy) = (0.24 * r.h, 0.19 * r.h);
    let frame = Rect::new(r.x - dx, r.y - dy, r.w + 2. * dx, r.h + 2. * dy);
    let Some((pixels, window)) =
        pictures::PageWindows::new(source).mark_crop(page.width, page.height, frame)
    else {
        return Ok(Outcome::NoPixels);
    };
    let (lines, observation) = reader.observe(&pixels, || Ok(()))?;
    let ([line], [optical], Some([])) = (
        lines.lines.as_slice(),
        observation.words.as_slice(),
        observation.rejected.as_deref(),
    ) else {
        return Ok(Outcome::Observed);
    };
    let [x, y, width, height] = optical.rect;
    let (across, down) = (pixels.width() as f32, pixels.height() as f32);
    if line.text != optical.text
        || !lines.findings.is_empty()
        || !(0.99..=1.).contains(&line.score)
        || !(0.99..=1.).contains(&optical.score)
        || optical.turn != 0
        || x < 0.
        || y < 0.
        || width <= 0.
        || height <= 0.
        || x + width > across + 0.01
        || y + height > down + 0.01
    {
        return Ok(Outcome::Observed);
    }
    let Some(byte) = LigatureReading::replacement(&w.text, &optical.text) else {
        return Ok(Outcome::Observed);
    };
    let (sx, sy) = (window.w / across, window.h / down);
    let mapped = Rect::new(
        window.x + x * sx,
        window.y + y * sy,
        width * sx,
        height * sy,
    );
    if page
        .words
        .iter()
        .enumerate()
        .any(|(i, w)| i != index && w.bbox.intersection_area(&mapped) > 0.)
    {
        return Ok(Outcome::Observed);
    }
    let slot = u32::try_from(index)?;
    let reading = LigatureReading {
        slot,
        original: w.text.clone(),
        observed: optical.text.clone(),
        byte: byte as u32,
        reader: lines.engine,
        window,
        optical: mapped,
        confidence: line.score.min(optical.score),
    };
    let mut candidate = w.clone();
    candidate.text.clone_from(&reading.observed);
    candidate.origin = Origin::Ocr;
    candidate.confidence = reading.confidence;
    if reading.matches(slot, &candidate) {
        page.words[index] = candidate;
        page.ligature = Some(reading);
    }
    Ok(Outcome::Observed)
}
