//! Opt-in visual checks for conflicting native decimal digits. The proposed
//! character is review evidence. Never feed it back into the parser.
#[path = "witness/amounts.rs"]
pub mod amounts;
use super::{page_geometry, unpainted};
use anyhow::{Context, Result, ensure};
use librarian_core::layout::Rect;
use pdfium_render::prelude::*;
use serde::Serialize;
use std::{collections::BTreeMap, fmt::Write, path::Path};

const COLS: usize = 12;
const ROWS: usize = 16;
const MAX_DIGITS: usize = 20_000;
const MAX_FINDINGS: usize = 100_000;

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum DigitMode {
    Native,
    PrivateUse,
    Shifted,
}

#[derive(Serialize)]
pub struct Finding {
    pub page: u32,
    pub index: usize,
    pub x: f32,
    pub y: f32,
    pub bbox: Rect,
    pub original: char,
    pub proposed: char,
    pub support: usize,
}

/// Review evidence for a repeated visual disagreement that did not
/// qualify as a finding. Font names group votes and may alias subsets.
#[derive(Serialize)]
pub struct MixedDigit {
    original: char,
    alternative: char,
    total: usize,
    original_support: usize,
    alternative_support: usize,
    original_index: usize,
    alternative_index: usize,
    width_vetoes: usize,
}

#[derive(Default, Serialize)]
pub struct Coverage {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mixed_digits: Vec<MixedDigit>,
    pub page: u32,
    pub native_digits: usize,
    pub private_use: usize,
    /// Additional graphic ASCII characters inspected in shifted mode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_ascii: Option<usize>,
    pub sampled: usize,
    pub decisive: usize,
    pub flagged: usize,
    pub skipped: Option<&'static str>,
}

#[derive(Default, Serialize)]
pub struct Audit {
    pub pages: Vec<Coverage>,
    pub findings: Vec<Finding>,
}

struct Raster {
    width: usize,
    height: usize,
    stride: usize,
    pixels: Vec<u8>,
    sx: f32,
    sy: f32,
}

impl Raster {
    fn render(page: &PdfPage<'_>, width: f32, height: f32) -> Result<Self> {
        ensure!(
            width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0,
            "Invalid audit page dimensions"
        );
        let scale = 4.0_f32.min(3600.0 / width.max(height));
        let config = PdfRenderConfig::new()
            .set_fixed_size(
                (width * scale).round().clamp(1.0, 3600.0) as i32,
                (height * scale).round().clamp(1.0, 3600.0) as i32,
            )
            .set_format(PdfBitmapFormat::Gray)
            .set_reverse_byte_order(false)
            .use_grayscale_rendering(true)
            .limit_render_image_cache_size(true);
        let image = page.render_with_config(&config)?;
        let w = image.width() as usize;
        let h = image.height() as usize;
        let pixels = image.as_raw_bytes();
        ensure!(
            image.format()? == PdfBitmapFormat::Gray
                && w > 0
                && h > 0
                && pixels.len().is_multiple_of(h)
                && pixels.len() / h >= w,
            "Invalid grayscale audit raster"
        );
        Ok(Self {
            width: w,
            height: h,
            stride: pixels.len() / h,
            pixels,
            sx: w as f32 / width,
            sy: h as f32 / height,
        })
    }

    // Use only ink inside the PDFium glyph rectangle. Normalize its actual
    // occupied region, retaining aspect as a separate measurement.
    fn shape(&self, rect: Rect) -> Option<Shape> {
        let (x0, y0) = (
            (rect.x * self.sx).floor() as usize,
            (rect.y * self.sy).floor() as usize,
        );
        let (x1, y1) = (
            (rect.right() * self.sx).ceil() as usize,
            (rect.bottom() * self.sy).ceil() as usize,
        );
        let w = x1.checked_sub(x0)?;
        let h = y1.checked_sub(y0)?;
        if x1 > self.width
            || y1 > self.height
            || !(4..=130).contains(&w)
            || !(12..=160).contains(&h)
        {
            return None;
        }
        let pixel = |x: usize, y: usize| self.pixels[y * self.stride + x];
        let mut dark = 255;
        let mut light = 0;
        for y in y0..y1 {
            for x in x0..x1 {
                let v = pixel(x, y);
                dark = dark.min(v);
                light = light.max(v);
            }
        }
        if light - dark < 80 || light < 155 {
            return None;
        }
        let threshold = dark + (light - dark) / 2;
        let (mut left, mut top, mut right, mut bottom) = (x1, y1, x0, y0);
        for y in y0..y1 {
            for x in x0..x1 {
                if pixel(x, y) < threshold {
                    left = left.min(x);
                    top = top.min(y);
                    right = right.max(x + 1);
                    bottom = bottom.max(y + 1);
                }
            }
        }
        let ink_w = right.checked_sub(left)?;
        let ink_h = bottom.checked_sub(top)?;
        if ink_w < 3 || ink_h < 10 || ink_h * 3 < h * 2 || ink_w * 2 < w || ink_w > ink_h {
            return None;
        }
        let mut cells = [0.0; COLS * ROWS];
        // Supersample into the same small grid for references and candidates.
        let mut total = 0.;
        for iy in 0..ROWS * 3 {
            let y = top + (2 * iy + 1) * ink_h / (6 * ROWS);
            for ix in 0..COLS * 3 {
                let x = left + (2 * ix + 1) * ink_w / (6 * COLS);
                let value = f32::from(light - pixel(x, y)) / f32::from(light - dark) / 9.;
                cells[(iy / 3) * COLS + ix / 3] += value;
                total += value;
            }
        }
        let density = total / (COLS * ROWS) as f32;
        (0.10..0.74).contains(&density).then_some(Shape {
            cells,
            aspect: ink_w as f32 / ink_h as f32,
        })
    }
}

struct Shape {
    cells: [f32; COLS * ROWS],
    aspect: f32,
}

impl Shape {
    fn distance(&self, other: &Self) -> f32 {
        let mut error = 0.;
        let mut energy = 0.;
        for (&a, &b) in self.cells.iter().zip(&other.cells) {
            error += (a - b) * (a - b);
            energy += a * a + b * b;
        }
        error / energy + 0.4 * (self.aspect - other.aspect).powi(2)
    }
}

struct Specimens(Vec<(usize, Shape)>);

impl Specimens {
    // Render standard PDF faces in a small independent document. Reference
    // labels come exclusively from this literal sequence, never from a source.
    fn new(pdfium: &Pdfium) -> Result<Self> {
        let faces = [
            "Helvetica",
            "Helvetica-Bold",
            "Times-Roman",
            "Times-Bold",
            "Courier",
            "Courier-Bold",
            "Helvetica-Oblique",
            "Times-Italic",
            "Courier-Oblique",
            "Courier-BoldOblique",
            "Helvetica-BoldOblique",
            "Times-BoldItalic",
        ];
        let mut fonts = String::new();
        let mut content = String::new();
        for (i, face) in faces.iter().enumerate() {
            write!(fonts, "/F{i} <</Type/Font/Subtype/Type1/BaseFont/{face}>>")?;
            writeln!(
                content,
                "BT /F{i} 14 Tf 8 {} Td (0123456789) Tj ET",
                i * 22 + 8
            )?;
        }
        let mut pdf = String::from("%PDF-1.4\n");
        let mut refs = String::from("xref\n0 5\n0000000000 65535 f \n");
        for (i,body) in [
            "<</Type/Catalog/Pages 2 0 R>>".to_string(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
            format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 120 270]/Resources<</Font<<{fonts}>>>>/Contents 4 0 R>>"),
            format!("<</Length {}>>\nstream\n{content}endstream",content.len())
        ].iter().enumerate(){
            writeln!(refs,"{:010} 00000 n ",pdf.len())?;
            writeln!(pdf,"{} 0 obj\n{body}\nendobj",i+1)?;
        }
        let start = pdf.len();
        writeln!(
            pdf,
            "{refs}trailer\n<</Size 5/Root 1 0 R>>\nstartxref\n{start}\n%%EOF"
        )?;
        let doc = pdfium.load_pdf_from_byte_slice(pdf.as_bytes(), None)?;
        let page = doc.pages().get(0)?;
        let (width, height, display) = page_geometry(&page);
        let image = Raster::render(&page, width, height)?;
        let text = page.text()?;
        let mut shapes = Vec::new();
        let mut counts = [0; 10];
        for c in text.chars().iter() {
            if let Some(n) = c.unicode_char().and_then(|x| x.to_digit(10)) {
                let b = c.tight_bounds()?;
                let x = b.left().value;
                let y = b.top().value;
                let (x, y) = display.point(x, y);
                let rect = Rect::from_edges(x, y, x + b.width().value, y + b.height().value);
                if let Some(shape) = image.shape(rect) {
                    shapes.push((n as usize, shape));
                    counts[n as usize] += 1;
                }
            }
        }
        ensure!(
            counts.iter().all(|&n| n >= 4),
            "Incomplete PDFium reference sheet"
        );
        Ok(Self(shapes))
    }

    // Grid normalization can stretch a thin stroke into a different digit.
    // Require the rendered ink and the original tight bounds to agree
    // before withholding a native conflict. Give each reference a generous
    // width range (up to a 3:2 stretch at the same height).
    fn width_conflict(&self, original: char, proposed: usize, ink: f32, rect: Rect) -> bool {
        let Some(native) = original.to_digit(10).map(|n| n as usize) else {
            return false;
        };
        if native == proposed || rect.h <= 0. || rect.w <= 0. {
            return false;
        }
        let fits = |digit, ratio: f32| {
            self.0.iter().any(|(n, shape)| {
                *n == digit && ratio.max(shape.aspect) <= 1.5 * ratio.min(shape.aspect)
            })
        };
        [ink, rect.w / rect.h]
            .into_iter()
            .all(|ratio| fits(native, ratio) && !fits(proposed, ratio))
    }

    fn read(&self, sample: &Shape) -> Option<usize> {
        let mut errors = [f32::INFINITY; 10];
        for (n, shape) in &self.0 {
            errors[*n] = errors[*n].min(sample.distance(shape));
        }
        let (best, &cost) = errors
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(b.1))?;
        errors[best] = f32::INFINITY;
        let runner_up = errors.into_iter().fold(f32::INFINITY, f32::min);
        (cost <= 0.18 && runner_up - cost >= 0.03 && runner_up > cost * 1.35).then_some(best)
    }
}

struct Observation {
    rect: Rect,
    index: usize,
    original: char,
    proposed: usize,
    width_conflict: bool,
    font: String,
}

fn private(c: char) -> bool {
    matches!(c as u32, 0xe000..=0xf8ff | 0xf0000..=0xffffd | 0x100000..=0x10fffd)
}

// A private-use glyph carries no assertion that it is a number. Require
// a neighboring digit-like glyph in the same physical run. A singleton
// also needs a neighbor whose native and visual readings agree.
fn neighbors(a: &Observation, b: &Observation) -> bool {
    let h = a.rect.h.max(b.rect.h);
    let gap = b.rect.x - a.rect.right();
    a.index.checked_add(1) == Some(b.index)
        && a.font == b.font
        && (a.rect.cy() - b.rect.cy()).abs() <= h * 0.3
        && a.rect.h.min(b.rect.h) >= 0.55 * h
        && (-0.15 * h..=0.55 * h).contains(&gap)
}

// In a shifted subset a printed d has raw scalar base + d. Require one
// unambiguous run per font, four distinct values and repeated observations
// for at least two of them. No code name, document or specific base is known.
// Withheld observations stay in the denominator. Dropping them
// entirely could promote a different proposal for the same font.
#[derive(Default)]
struct Tally {
    total: usize,
    support: [usize; 10],
    first: [Option<usize>; 10],
}

type Votes = BTreeMap<(String, char), Tally>;

fn shifted_bases(votes: &Votes) -> BTreeMap<&str, i32> {
    let mut runs = BTreeMap::<(&str, i32), (usize, usize)>::new();
    for ((font, original), tally) in votes {
        let total = tally.total;
        for (digit, &support) in tally.support.iter().enumerate() {
            if support * 5 >= total * 4 {
                let base = *original as i32 - digit as i32;
                let counts = runs.entry((font, base)).or_default();
                counts.0 += 1;
                counts.1 += usize::from(support >= 2);
            }
        }
    }
    let mut unique = BTreeMap::new();
    for ((font, base), (distinct, repeated)) in runs {
        if distinct >= 4 && repeated >= 2 {
            unique
                .entry(font)
                .and_modify(|v| *v = None)
                .or_insert(Some(base));
        }
    }
    unique
        .into_iter()
        .filter_map(|(font, base)| base.filter(|&b| b != '0' as i32).map(|b| (font, b)))
        .collect()
}

// Require multiple distinct observations of the same conflict. Font names
// can alias different subsets, so each proposed digit must also stand on
// its own ink. Never spread a finding to an unexamined glyph.
fn corroborate_with_review(
    readings: Vec<Observation>,
    page: u32,
    shifted: bool,
    review: Option<&mut Vec<MixedDigit>>,
) -> Vec<Finding> {
    let mut votes = Votes::new();
    let mut places = BTreeMap::new();
    for item in &readings {
        *places
            .entry((item.rect.x.to_bits(), item.rect.y.to_bits()))
            .or_insert(0usize) += 1;
    }
    let unique = |r: &Observation| places[&(r.rect.x.to_bits(), r.rect.y.to_bits())] == 1;
    for item in readings.iter().filter(|r| unique(r)) {
        let tally = votes.entry((item.font.clone(), item.original)).or_default();
        tally.total += 1;
        if !item.width_conflict {
            tally.support[item.proposed] += 1;
            tally.first[item.proposed].get_or_insert(item.index);
        }
    }
    if let Some(review) = review {
        for ((_, original), tally) in &votes {
            let Some(native) = original.to_digit(10).map(|n| n as usize) else {
                continue;
            };
            let Some(original_index) = tally.first[native] else {
                continue;
            };
            // A unique alternative has more votes than every other
            // reading, including the decoded digit, yet falls short of
            // 4/5. Show both examples without changing either vote.
            for (digit, &support) in tally.support.iter().enumerate() {
                if digit == native
                    || support < 2
                    || support * 5 >= tally.total * 4
                    || tally
                        .support
                        .iter()
                        .enumerate()
                        .any(|(d, &n)| d != digit && n >= support)
                {
                    continue;
                }
                let Some(alternative_index) = tally.first[digit] else {
                    continue;
                };
                review.push(MixedDigit {
                    original: *original,
                    alternative: (b'0' + digit as u8) as char,
                    total: tally.total,
                    original_support: tally.support[native],
                    alternative_support: support,
                    original_index,
                    alternative_index,
                    width_vetoes: tally.total - tally.support.iter().sum::<usize>(),
                });
            }
        }
    }
    let bases = shifted.then(|| shifted_bases(&votes));
    // Repeated letter shapes in private-use prose can closely resemble 0
    // and 8. Without a readable adjacent digit require independent evidence
    // that this glyph occurs in a run of at least three distinct numerals.
    let mut numeric = std::collections::BTreeSet::new();
    for run in readings.chunk_by(|a, b| unique(a) && unique(b) && neighbors(a, b)) {
        if !run.iter().any(|r| private(r.original)) {
            continue;
        }
        let distinct = run.iter().fold(0u16, |mask, r| mask | (1 << r.proposed));
        if distinct.count_ones() >= 3 {
            for r in run.iter().filter(|r| private(r.original)) {
                numeric.insert((r.font.clone(), r.original, r.proposed));
            }
        }
    }
    let mut context = BTreeMap::<usize, bool>::new();
    for pair in readings.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if unique(a) && unique(b) && neighbors(a, b) {
            for (r, w) in [(a, b), (b, a)] {
                if private(r.original) {
                    let confirmed = w.original == char::from(b'0' + w.proposed as u8);
                    *context.entry(r.index).or_default() |= confirmed;
                }
            }
        }
    }
    let mut result = Vec::new();
    for r in readings.into_iter().filter(unique) {
        if r.width_conflict {
            continue;
        }
        let tally = &votes[&(r.font.clone(), r.original)];
        let support = tally.support[r.proposed];
        let proposed = (b'0' + r.proposed as u8) as char;
        let supported = if let Some(bases) = &bases {
            bases.get(r.font.as_str()) == Some(&(r.original as i32 - r.proposed as i32))
        } else if private(r.original) {
            context.get(&r.index).is_some_and(|&anchor| {
                anchor || (support >= 2 && numeric.contains(&(r.font, r.original, r.proposed)))
            })
        } else {
            support >= 2
        };
        if r.original != proposed && supported && support * 5 >= tally.total * 4 {
            result.push(Finding {
                page,
                index: r.index,
                x: r.rect.x + r.rect.w / 2.,
                y: r.rect.y + r.rect.h / 2.,
                bbox: r.rect,
                original: r.original,
                proposed,
                support,
            });
        }
    }
    result
}

// A tiny negative rotation may round to a full turn in PDFium.
fn horizontal_text(angle: f32, allow_full_turn: bool) -> bool {
    angle.abs() < 1. || (allow_full_turn && (angle.abs() - 360.).abs() < 1.)
}

fn digit_upright(angle: f32, mode: DigitMode, cells: bool) -> bool {
    horizontal_text(angle, cells || mode == DigitMode::Native)
}

fn inspect(
    page: &PdfPage<'_>,
    samples: &Specimens,
    coverage: &mut Coverage,
    mode: DigitMode,
    cells: bool,
) -> Result<Vec<Finding>> {
    let (width, height, display) = page_geometry(page);
    if !display.upright {
        coverage.skipped = Some("page_rotation");
        return Ok(Vec::new());
    }
    let text = page.text()?;
    let chars = text.chars();
    if chars.len() > 150_000 {
        coverage.skipped = Some("text_limit");
        return Ok(Vec::new());
    }
    let mut image = None;
    let mut observations = Vec::new();
    for c in chars.iter() {
        let Some(original) = c.unicode_char() else {
            continue;
        };
        if original.is_ascii_digit() {
            coverage.native_digits += 1;
        } else if mode == DigitMode::Shifted && original.is_ascii_graphic() {
            *coverage.other_ascii.get_or_insert(0) += 1;
        } else if mode == DigitMode::PrivateUse && private(original) {
            coverage.private_use += 1;
        } else {
            continue;
        }
        if coverage.native_digits + coverage.private_use + coverage.other_ascii.unwrap_or(0)
            > MAX_DIGITS
        {
            coverage.skipped = Some("digit_limit");
            return Ok(Vec::new());
        }
        if !matches!(c.is_generated(), Ok(false))
            || unpainted(&c)
            || !c
                .angle_degrees()
                .is_ok_and(|a| digit_upright(a, mode, cells))
        {
            continue;
        }
        let Ok(b) = c.tight_bounds() else { continue };
        let (x, y) = display.point(b.left().value, b.top().value);
        let rect = Rect::from_edges(x, y, x + b.width().value, y + b.height().value);
        if !rect.finite() || x < 0. || y < 0. || rect.right() > width || rect.bottom() > height {
            continue;
        }
        if image.is_none() {
            image = Some(Raster::render(page, width, height)?);
        }
        let Some(shape) = image.as_ref().and_then(|img| img.shape(rect)) else {
            continue;
        };
        coverage.sampled += 1;
        let Some(proposed) = samples.read(&shape) else {
            continue;
        };
        let font = c.font_name();
        if font.is_empty() || font.len() > 256 {
            continue;
        }
        coverage.decisive += 1;
        observations.push(Observation {
            rect,
            index: c.index(),
            original,
            proposed,
            // The cell reader uses native disagreements as a veto. Keep
            // all of its evidence, even on a narrow or tilted glyph.
            width_conflict: !cells
                && mode == DigitMode::Native
                && samples.width_conflict(original, proposed, shape.aspect, rect),
            font,
        });
    }
    Ok(corroborate_with_review(
        observations,
        coverage.page,
        mode == DigitMode::Shifted,
        (!cells && mode == DigitMode::Native).then_some(&mut coverage.mixed_digits),
    ))
}

/// Audit the original PDF in the requested digit mode. Coordinates are in
/// displayed points measured from the top left. No OCR is required.
pub fn audit(pdfium: &Pdfium, path: &Path, page: Option<u32>, mode: DigitMode) -> Result<Audit> {
    let samples = Specimens::new(pdfium)?;
    let pdf = pdfium
        .load_pdf_from_file(path, None)
        .context("Cannot open PDF for digit audit")?;
    let count = pdf.pages().len() as u32;
    ensure!(
        count > 0 && page.is_none_or(|p| p >= 1 && p <= count),
        "Select a page from 1 to {count}"
    );
    let mut report = Audit::default();
    for number in page.unwrap_or(1)..=page.unwrap_or(count) {
        let mut coverage = Coverage {
            page: number,
            ..Default::default()
        };
        let pdf_page = pdf.pages().get((number - 1) as i32)?;
        let findings = inspect(&pdf_page, &samples, &mut coverage, mode, false)
            .with_context(|| format!("Cannot audit page {number}"))?;
        ensure!(
            report.findings.len() + findings.len() <= MAX_FINDINGS,
            "Too many findings. Audit one page at a time."
        );
        coverage.flagged = findings.len();
        report.pages.push(coverage);
        report.findings.extend(findings);
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corroborate(readings: Vec<Observation>, page: u32, shifted: bool) -> Vec<Finding> {
        corroborate_with_review(readings, page, shifted, None)
    }

    fn read(i: usize, proposed: usize) -> Observation {
        let x = i as f32 * 10.0;
        Observation {
            rect: Rect::from_edges(x, 11., x + 5., 19.),
            index: i,
            original: '6',
            proposed,
            width_conflict: false,
            font: String::from("Example"),
        }
    }

    #[test]
    fn split_votes_show_both_samples_and_preserve_the_cutoff() {
        let mut review = Vec::new();
        let split = |n: usize| {
            (0..n)
                .map(|i| read(i, if i == 3 { 6 } else { 7 }))
                .collect()
        };
        assert!(corroborate_with_review(split(4), 1, false, Some(&mut review)).is_empty());
        assert_eq!(review.len(), 1);
        let mixed = &review[0];
        assert_eq!((mixed.original, mixed.alternative), ('6', '7'));
        assert_eq!((mixed.original_index, mixed.alternative_index), (3, 0));
        assert_eq!(
            (
                mixed.original_support,
                mixed.alternative_support,
                mixed.total
            ),
            (1, 3, 4)
        );
        review.clear();
        assert_eq!(
            corroborate_with_review(split(5), 1, false, Some(&mut review)).len(),
            4
        );
        let mut veto: Vec<Observation> = split(4);
        veto[3].width_conflict = true;
        assert!(corroborate_with_review(veto, 1, false, Some(&mut review)).is_empty());
        assert!(review.is_empty());
    }

    #[test]
    fn near_full_turn_preserves_the_standalone_mode_boundary() {
        let angle = 360.000_03;
        assert!(digit_upright(angle, DigitMode::Native, false));
        for mode in [DigitMode::PrivateUse, DigitMode::Shifted] {
            assert!(!digit_upright(angle, mode, false));
            assert!(digit_upright(angle, mode, true));
            assert!(digit_upright(0., mode, false));
        }
        assert!(!digit_upright(361., DigitMode::Native, false));
    }

    #[test]
    fn width_veto_requires_both_views_and_respects_boundary() {
        let shape = |aspect| Shape {
            cells: [0.5; COLS * ROWS],
            aspect,
        };
        let samples = Specimens(vec![(1, shape(0.3)), (7, shape(0.75))]);
        let rect = |w| Rect::from_edges(0., 0., w, 10.);
        assert!(samples.width_conflict('1', 7, 0.3, rect(3.)));
        assert!(!samples.width_conflict('1', 7, 0.75, rect(3.)));
        assert!(!samples.width_conflict('1', 7, 0.3, rect(7.5)));
        assert!(!samples.width_conflict('1', 7, 0.3, rect(5.)));
        assert!(!samples.width_conflict('1', 7, 0.1, rect(3.)));
    }

    #[test]
    fn vetoed_votes_stay_in_the_denominator_and_out_of_the_results() {
        let proposals = |n| {
            (0..n)
                .map(|i| Observation {
                    width_conflict: i == 0,
                    ..read(i, 7)
                })
                .collect()
        };
        assert!(corroborate(proposals(4), 1, false).is_empty());
        let accepted = corroborate(proposals(5), 1, false);
        assert_eq!(accepted.len(), 4);
        assert!(accepted.iter().all(|f| f.index != 0 && f.support == 4));
    }

    #[test]
    fn a_shift_needs_distinct_values_repetition_and_unique_base() {
        let series = |base: u8, start: usize| {
            (0..6).map(move |i| Observation {
                original: char::from(base + (i % 4) as u8),
                ..read(start + i, i % 4)
            })
        };
        assert!(corroborate(series(38, 1).take(5).collect(), 1, true).is_empty());
        let hits = corroborate(series(38, 1).collect(), 1, true);
        assert_eq!(hits.len(), 6);
        assert_eq!(
            (hits[2].original, hits[2].proposed, hits[2].support),
            ('(', '2', 1)
        );
        assert!(corroborate(series(38, 1).chain(series(48, 8)).collect(), 1, true).is_empty());
        assert!(corroborate(series(38, 1).chain(series(60, 8)).collect(), 1, true).is_empty());
    }

    #[test]
    fn repeated_location_is_not_a_second_witness() {
        assert!(corroborate(vec![read(1, 0), read(1, 0), read(2, 0)], 3, false).is_empty());
        let mut other = read(2, 0);
        other.font = String::from("Other");
        assert!(corroborate(vec![read(1, 0), other], 3, false).is_empty());
    }

    #[test]
    fn keep_the_actual_locations_and_abstain_on_conflict() {
        assert!(corroborate(vec![read(1, 0), read(2, 0), read(3, 6)], 1, false).is_empty());
        let hits = corroborate(vec![read(1, 0), read(2, 0)], 3, false);
        assert_eq!(hits.len(), 2);
        assert_eq!(
            (hits[1].page, hits[1].x, hits[1].y, hits[1].support),
            (3, 22.5, 15., 2)
        );
        assert!(corroborate(vec![read(1, 6), read(2, 6)], 1, false).is_empty());
    }

    #[test]
    fn private_symbols_need_local_numeric_evidence() {
        let unmapped = || Observation {
            original: '\u{e020}',
            rect: Rect::new(12., 11., 5., 8.),
            ..read(1, 2)
        };
        assert!(corroborate(vec![unmapped()], 1, false).is_empty());
        assert!(corroborate(vec![unmapped(), read(2, 7)], 1, false).is_empty());
        assert!(corroborate(vec![unmapped(), read(8, 6)], 1, false).is_empty());
        let hits = corroborate(vec![unmapped(), read(2, 6)], 1, false);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].proposed, '2');
    }

    #[test]
    fn a_blank_crop_and_a_tie_have_no_answer() {
        let image = Raster {
            width: 20,
            height: 40,
            stride: 20,
            pixels: vec![255; 800],
            sx: 1.,
            sy: 1.,
        };
        assert!(image.shape(Rect::from_edges(2., 2., 15., 30.)).is_none());
        let sample = || Shape {
            cells: [0.5; COLS * ROWS],
            aspect: 0.6,
        };
        let templates = Specimens(vec![(0, sample()), (8, sample())]);
        assert!(templates.read(&sample()).is_none());
    }
}
