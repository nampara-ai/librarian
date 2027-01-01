//! Source-only comparisons for weak OCR and damaged native numbers, including raw projects
//! with no clean edition. No candidate is a decision or a saved reading.
mod stroke;

use super::{Engine, Project, ProjectError, engine, host, render};
use crate::{ocr::OcrWord, parse};
use anyhow::{Context, Result, ensure};
use image::{DynamicImage, Rgb, RgbImage, imageops};
use librarian_core::{
    layout::{Origin, PageInput, Rect},
    studio::Reason,
};
use serde::Serialize;
use std::{collections::BTreeSet, path::Path};

const LIMIT: usize = 32;
const PAD: u32 = 14;

pub struct NumberCheck {
    pub page: u32,
    /// Zero-based original page slots. Empty selects suspect native numbers, disputed values and weak OCR.
    pub words: Vec<u32>,
    pub from_word: u32,
    pub reader: Option<Engine>,
    pub include_reading: bool,
}

#[derive(Serialize)]
pub struct NumberReport {
    schema: &'static str,
    pub revision: String,
    pub source_blake3: String,
    pub page: u32,
    pub plan_only: bool,
    pub reader: Option<Engine>,
    pub next_word: Option<u32>,
    pub checks: Vec<NumberEvidence>,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Agreement {
    Planned,
    Crowded,
    Unavailable,
    Inconclusive,
    MatchesOcr,
    MatchesNative,
    Different,
    Disagreement,
}

#[derive(Serialize)]
pub struct NumberEvidence {
    /// Original, page-local addresses only. No private text in a plan.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dispute: Option<librarian_core::records::DisputedNumber>,
    pub word: u32,
    /// Original layout box of the selected slot.
    pub bbox: Rect,
    /// OCR ink, including the second owner of a joined figure.
    pub scan_bbox: Rect,
    /// Required span for both scales, including any damaged native sign.
    pub target_bbox: Rect,
    pub origin: Origin,
    /// Native extraction confidence does not measure a font's encoding.
    pub confidence: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
    pub status: Agreement,
    pub readings: Vec<Reading>,
}

#[derive(Serialize)]
pub struct Reading {
    pub dpi: u32,
    /// The actual pixel window projected back into displayed-page points.
    pub bbox: Rect,
    pub count: usize,
    /// Original page coordinates of a single upright numeric observation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token_bbox: Option<Rect>,
    /// Sufficient overlap with the scan position for a token comparison.
    pub aligned: bool,
    /// A separate horizontal mark precedes the unsigned reading.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub possible_missing_sign: bool,
    pub confidence: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<Vec<String>>,
}

impl NumberEvidence {
    fn continuation(&self) -> Option<u32> {
        self.dispute.as_ref()?.continuation
    }
    pub fn source_text<'a>(&self, page: &'a PageInput) -> Result<std::borrow::Cow<'a, str>> {
        let first = page
            .words
            .get(self.word as usize)
            .context("Missing source word")?
            .text
            .as_str();
        if let Some(next) = self.continuation() {
            Ok(format!(
                "{first}{}",
                page.words
                    .get(next as usize)
                    .context("Missing second owner")?
                    .text
            )
            .into())
        } else {
            Ok(first.into())
        }
    }
}

// Only go halfway to a neighboring live word. When a neighboring sign
// could belong to this amount, abstain instead of cutting it away.
fn strip(page: &PageInput, check: &NumberEvidence) -> Option<Rect> {
    let slot = check.word;
    let word = &page.words[slot as usize];
    let b = check.target_bbox;
    if word.rotated
        || word.quarter_turns != 0
        || !b.finite()
        || b.w <= 0.
        || b.h <= 0.
        || b.x < 0.
        || b.y < 0.
        || b.right() > page.width
        || b.bottom() > page.height
    {
        return None;
    }
    let pad = (0.75 * b.h).max(2.);
    let dy = (0.15 * b.h).min(2.);
    let (mut x, mut right) = (b.x - pad, b.right() + pad);
    let (mut y, mut bottom) = (b.y - dy, b.bottom() + dy);
    for (i, w) in page.words.iter().enumerate() {
        if i == slot as usize
            || check.continuation().is_some_and(|next| i == next as usize)
            || w.excluded.is_some()
        {
            continue;
        }
        let v = w.scan_bounds();
        if !v.finite() {
            return None;
        }
        // Use the original padding for this test. A third word must
        // not hide the sign just by visiting this loop first.
        if v.overlap_y(&b) > 0.
            && v.right() >= b.x - pad
            && v.x <= b.right() + pad
            && matches!(
                w.text.trim(),
                "-" | "−" | "–" | "—" | "+" | "(" | ")" | "﹣" | "－"
            )
        {
            return None;
        }
        if v.bottom() <= y || v.y >= bottom || v.right() <= x || v.x >= right {
            continue;
        }
        if v.right() <= b.x {
            x = x.max((b.x + v.right()) * 0.5);
        } else if v.x >= b.right() {
            right = right.min((v.x + b.right()) * 0.5);
        } else if v.bottom() <= b.y {
            y = y.max((b.y + v.bottom()) * 0.5);
        } else if v.y >= b.bottom() {
            bottom = bottom.min((b.bottom() + v.y) * 0.5);
        } else {
            return None;
        }
    }
    Some(Rect::from_edges(
        x.max(0.),
        y.max(0.),
        right.min(page.width),
        bottom.min(page.height),
    ))
}

// The reader sees white padding around the rendered crop. Back-project
// its measured ink, not the bounds of the request or the padded bitmap.
fn number(words: &[OcrWord], area: Rect, width: u32, height: u32) -> Option<Rect> {
    let [word] = words else {
        return None;
    };
    if word.turn != 0
        || word.text.contains(char::is_whitespace)
        || !word.text.chars().any(char::is_numeric)
        || width == 0
        || height == 0
    {
        return None;
    }
    let [x, y, w, h] = word.ink.unwrap_or(word.rect);
    let (sx, sy) = (area.w / width as f32, area.h / height as f32);
    let r = Rect::new(
        area.x + (x - PAD as f32) * sx,
        area.y + (y - PAD as f32) * sy,
        w * sx,
        h * sy,
    );
    (r.finite() && r.w > 0. && r.h > 0. && area.contains_center(&r)).then_some(r)
}

fn same_position(ink: Rect, target: Rect) -> bool {
    // Require a majority on both horizontal intervals. A single digit
    // in a wide field or a merged neighbor must not count as agreement.
    ink.overlap_x(&target) * 2. > ink.w.max(target.w)
        && ink.overlap_y(&target) * 2. > ink.h.min(target.h)
        && target.contains_center(&ink)
}

fn compare(
    origin: Origin,
    source: &str,
    readings: &[Option<String>],
    check_sign: bool,
) -> Agreement {
    let [first, second] = readings else {
        return Agreement::Unavailable;
    };
    let (Some(a), Some(b)) = (first.as_deref(), second.as_deref()) else {
        return Agreement::Inconclusive;
    };
    if a != b {
        Agreement::Disagreement
    } else if check_sign {
        Agreement::Inconclusive
    } else if a == source && origin == Origin::Native {
        Agreement::MatchesNative
    } else if a == source {
        Agreement::MatchesOcr
    } else {
        Agreement::Different
    }
}

// A digit can occupy most of a disputed span even if the reader lost
// the sign. Require ink to reach the first and last nominal character
// centers of the damaged span. This is a veto, not glyph recognition.
fn covers_sign_edges(ink: Rect, check: &NumberEvidence, page: &PageInput) -> bool {
    let Some(dispute) = &check.dispute else {
        return true;
    };
    if !matches!(
        dispute.hold.reason,
        librarian_core::records::AmountReason::SignConflict { .. }
    ) {
        return true;
    }
    let Some(word) = page.words.get(dispute.hold.source_word as usize) else {
        return false;
    };
    let span = dispute.source_bbox;
    let slots = word.text.chars().count().max(2);
    let inset = span.w / (2. * slots as f32);
    ink.x <= span.x + inset && ink.right() >= span.right() - inset
}

// Inspect only the disputed position, without the line reader's
// extra context or padding. No extra PDF rendering or OCR call.
fn leading_stroke(image: &RgbImage, area: Rect, target: Rect) -> bool {
    let local = Rect::new(target.x - area.x, target.y - area.y, target.w, target.h);
    let Some((x, y, w, h)) =
        parse::crop_pixels(image.width(), image.height(), area.w, area.h, local)
    else {
        return false;
    };
    stroke::leading(w, h, |u, v| {
        image.get_pixel(x + u, y + v).0.iter().all(|&n| n < 128)
    })
}

fn unsigned(text: &str) -> bool {
    text.as_bytes().first().is_some_and(u8::is_ascii_digit)
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b','))
}

// Keep the two scales independent. A missing or empty frame must never
// shift an observation to the next amount. Plaintext stays local here
// unless the caller explicitly asks for it in the report.
fn read_group(
    windows: &parse::PageWindows<'_, '_>,
    page: &PageInput,
    reader: &mut engine::Session<'_>,
    checks: &mut [NumberEvidence],
    areas: &[Option<Rect>],
    include_reading: bool,
) -> Result<()> {
    let mut observations = vec![Vec::new(); checks.len()];
    for dpi in [200, 400] {
        let mut images = Vec::new();
        let mut pending = Vec::new();
        for (i, area) in areas.iter().enumerate() {
            host::check()?;
            let Some(area) = *area else { continue };
            if dpi == 400 && checks[i].readings.is_empty() {
                continue;
            }
            let Some((image, bbox)) = windows.number_crop(page.width, page.height, area, dpi)
            else {
                continue;
            };
            // Test the printed pixels before adding a border. Single-line
            // OCR can invent a word on a solid white or covered area.
            let image = image.into_rgb8();
            let mut pixels = image.pixels();
            let Some(first) = pixels.next() else { continue };
            if pixels.all(|pixel| pixel == first) {
                continue;
            }
            let mut padded = RgbImage::from_pixel(
                image.width() + 2 * PAD,
                image.height() + 2 * PAD,
                Rgb([255; 3]),
            );
            imageops::replace(&mut padded, &image, PAD.into(), PAD.into());
            let mark = leading_stroke(&image, bbox, checks[i].target_bbox);
            pending.push((i, bbox, image.width(), image.height(), mark));
            images.push(DynamicImage::ImageRgb8(padded));
        }
        if pending.is_empty() {
            continue;
        }
        host::check()?;
        let rows = reader.read_lines(&images)?;
        ensure!(
            rows.len() == pending.len(),
            "Unexpected number of OCR outputs"
        );
        for ((i, bbox, width, height, mark), words) in pending.into_iter().zip(rows) {
            let check = &mut checks[i];
            let token_bbox = number(&words, bbox, width, height);
            let aligned = token_bbox.is_some_and(|r| {
                same_position(r, check.target_bbox) && covers_sign_edges(r, check, page)
            });
            check.readings.push(Reading {
                token_bbox,
                aligned,
                possible_missing_sign: aligned && mark && unsigned(&words[0].text),
                dpi,
                bbox,
                count: words.len(),
                confidence: aligned.then(|| words[0].score),
                text: include_reading.then(|| words.iter().map(|w| w.text.clone()).collect()),
            });
            observations[i].push(aligned.then(|| words[0].text.clone()));
        }
    }
    for ((check, area), readings) in checks.iter_mut().zip(areas).zip(observations) {
        check.status = if area.is_some() {
            compare(
                check.origin,
                &check.source_text(page)?,
                &readings,
                check.readings.iter().any(|r| r.possible_missing_sign),
            )
        } else {
            Agreement::Crowded
        };
    }
    Ok(())
}

impl Project {
    /// Recheck after the comparison has been on screen. The result
    /// selects a source slot in this revision, never replacement text.
    pub fn confirm_number(&self, report: &NumberReport, page: u32, index: usize) -> Result<u32> {
        ensure!(
            !report.plan_only
                && report.page == page
                && report.revision == self.version.revision
                && report.source_blake3 == self.version.source_blake3,
            ProjectError::Stale
        );
        let slot = report
            .checks
            .get(index)
            .context("Choose an available comparison")?
            .word;
        self.verified_source()?;
        self.with_current(false, || Ok(slot))
    }

    pub fn check_numbers(
        &self,
        root: &Path,
        options: NumberCheck,
        mut progress: impl FnMut(usize, usize) -> Result<()>,
    ) -> Result<NumberReport> {
        ensure!(
            self.map.input.format == "pdf" || self.pixels_only(),
            "Number checks require a PDF"
        );
        let index = options
            .page
            .checked_sub(1)
            .context("Page numbers start at one")? as usize;
        let page = self
            .map
            .input
            .pages
            .get(index)
            .filter(|p| p.number == options.page)
            .context("Page outside this PDF")?;
        ensure!(
            !render::sensitive(page),
            "This page has a publication hold. Inspect the original PDF."
        );
        ensure!(
            options.reader.is_some() || !options.include_reading,
            "A plan contains no private readings"
        );
        let wanted: BTreeSet<_> = options.words.iter().copied().collect();
        ensure!(
            wanted.len() == options.words.len()
                && wanted.len() <= LIMIT
                && (wanted.is_empty() || options.from_word == 0),
            "Choose up to 32 distinct word positions or a starting word"
        );
        let flagged: BTreeSet<u32> = self
            .map
            .findings
            .iter()
            .filter(|f| f.page == options.page && f.reason == Reason::LowConfidence)
            .flat_map(|f| f.words.iter().copied())
            .collect();
        // Recompute on retained input so older projects work even when
        // their saved findings predate suspect-number detection.
        let native = librarian_core::layout::decoding::damaged_numbers(page);
        let mut disputes = librarian_core::records::disputed_numbers(&self.map, options.page)
            .map_err(anyhow::Error::msg)?;
        let continuations: BTreeSet<_> = disputes.values().filter_map(|d| d.continuation).collect();
        ensure!(
            wanted.is_disjoint(&continuations),
            "Select the first word of the disputed number to check both parts"
        );
        let mut selected = BTreeSet::new();
        for block in self
            .map
            .blocks
            .iter()
            .filter(|b| b.element.page == options.page && b.visible())
        {
            for i in block.unedited_source_slots() {
                let suspect = native.binary_search(&i).is_ok();
                let word = page.words.get(i as usize).context("Missing source word")?;
                let lookalike =
                    librarian_core::layout::decoding::numeric_lookalike_at(page, i as usize);
                let selected_slot = if wanted.is_empty() {
                    i >= options.from_word
                        && (flagged.contains(&i)
                            || suspect
                            || disputes.contains_key(&i)
                            || lookalike)
                } else {
                    wanted.contains(&i)
                };
                if !selected_slot || continuations.contains(&i) {
                    continue;
                }
                // A broken alphabet can decode almost every word as a mix
                // of digits and symbols. Prioritize numeric shapes that the
                // page reader preserves. The other suspect slots still
                // belong to the mapping finding and explicit word checks.
                if wanted.is_empty() && suspect && !parse::retains_native_word(word) {
                    continue;
                }
                if (word.origin == Origin::Ocr || suspect)
                    && !word.hidden
                    && word.excluded.is_none()
                    && !word.lacks_visible_support()
                    && !word.repeated_paint()
                    && (lookalike || word.text.chars().any(char::is_numeric))
                {
                    selected.insert(i);
                }
            }
        }
        ensure!(
            wanted.is_empty() || selected == wanted,
            "Select OCR numbers or flagged native numbers in visible, unedited blocks or cells on this page"
        );
        let next_word = selected.iter().nth(LIMIT).copied();
        let mut report = NumberReport {
            schema: "librarian.number_check.v1",
            revision: self.version.revision.clone(),
            source_blake3: self.version.source_blake3.clone(),
            page: options.page,
            plan_only: options.reader.is_none(),
            reader: None,
            next_word,
            checks: Vec::new(),
        };
        for word in selected.into_iter().take(LIMIT) {
            let w = &page.words[word as usize];
            let dispute = disputes.remove(&word);
            let mut scan_bbox = w.scan_bounds();
            let mut confidence = w.recorded_confidence().filter(|_| w.origin == Origin::Ocr);
            if let Some(next) = dispute.as_ref().and_then(|d| d.continuation) {
                let second = page
                    .words
                    .get(next as usize)
                    .context("Missing second owner")?;
                ensure!(
                    !second.lacks_visible_support() && !second.repeated_paint(),
                    "Unreadable second owner"
                );
                scan_bbox = scan_bbox.union(&second.scan_bounds());
                confidence = confidence
                    .zip(second.recorded_confidence())
                    .map(|(a, b)| a.min(b));
            }
            let target_bbox = dispute
                .as_ref()
                .map_or(scan_bbox, |d| scan_bbox.union(&d.source_bbox));
            let mut check = NumberEvidence {
                dispute,
                scan_bbox,
                target_bbox,
                word,
                bbox: w.bbox,
                origin: w.origin,
                confidence,
                current: None,
                status: Agreement::Planned,
                readings: Vec::new(),
            };
            if options.include_reading {
                check.current = Some(check.source_text(page)?.into_owned());
            }
            report.checks.push(check);
        }
        if let Some(choice) = options.reader
            && !report.checks.is_empty()
        {
            let engine = parse::pdfium(root, None)?;
            let pdf = self.pdf(&engine)?;
            ensure!(
                pdf.pages().len() as usize == self.map.input.pages.len(),
                ProjectError::Stale
            );
            let sheet = pdf.pages().get(i32::try_from(index)?)?;
            ensure!(
                (sheet.width().value - page.width).abs() < 0.1
                    && (sheet.height().value - page.height).abs() < 0.1,
                "Original page dimensions differ from the source map"
            );
            let windows = parse::PageWindows::new(&sheet);
            let mut reader = engine::Session::new(root, choice);
            let total = report.checks.len();
            let limit = if matches!(choice, Engine::Tesseract | Engine::TesseractWith(_)) {
                crate::ocr::LINE_BATCH
            } else {
                1
            };
            let mut done = 0;
            while done < total {
                host::check()?;
                progress(done, total)?;
                let mut areas = Vec::with_capacity(limit);
                for check in report.checks[done..].iter().take(limit) {
                    let area = strip(page, check);
                    // Keep abnormally large crops on the single-image path.
                    if area.is_some_and(|r| r.w > 288. || r.h > 54.) {
                        if areas.is_empty() {
                            areas.push(area);
                        }
                        break;
                    }
                    areas.push(area);
                }
                let end = done + areas.len();
                read_group(
                    &windows,
                    page,
                    &mut reader,
                    &mut report.checks[done..end],
                    &areas,
                    options.include_reading,
                )?;
                done = end;
            }
            report.reader = reader.used();
            progress(total, total)?;
            self.verified_source()?;
        }
        host::check()?;
        self.with_current(false, || Ok(report))
    }
}
