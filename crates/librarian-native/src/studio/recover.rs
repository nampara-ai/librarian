//! Private, review-only OCR of the visible PDF. No source text, links,
//! native objects, annotation bodies or project history in this package.
use super::{Engine, engine, host, storage};
use crate::parse;
use anyhow::{Context, Result, ensure};
use image::DynamicImage;
use librarian_core::{
    layout::{self, DocumentInput, PageInput, Rect},
    studio::PageReader,
};
use pdfium_render::prelude::*;
use schemars::JsonSchema;
use serde::Serialize;
use std::{collections::BTreeSet, path::Path};
use tempfile::TempDir;

const MAX_PAGES: u32 = 65_536;
const MARKER: &str = ".librarian-private-recovery";
const NOTICE: &[u8] =
    b"Private recovery for comparison with the original PDF. Every page requires review.\n";

#[derive(Serialize, JsonSchema)]
enum ManifestSchema {
    #[serde(rename = "librarian.private-recovery.v1")]
    V1,
}

#[derive(Serialize, JsonSchema)]
enum EvidenceSchema {
    #[serde(rename = "librarian.private-recovery.words.v1")]
    V1,
}

#[derive(Serialize, JsonSchema)]
enum SummarySchema {
    #[serde(rename = "librarian.private-recovery.summary.v1")]
    V1,
}

/// Implicit discovery must never collect the private Markdown or an
/// in-progress PDF snapshot. Also refuse to put other editions inside.
pub fn is_private_folder(folder: &Path) -> Result<bool> {
    match folder.join(MARKER).symlink_metadata() {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn private_stage(output: &Path) -> Result<TempDir> {
    let dir = storage::stage(output)?;
    storage::member(&dir, &dir.path().join(MARKER), NOTICE)?;
    Ok(dir)
}

const PAGE_BYTES: usize = 4 << 20;
const TOTAL_BYTES: usize = 128 << 20;

#[derive(Serialize, JsonSchema)]
struct Manifest {
    schema: ManifestSchema,
    source_bytes: u64,
    source_blake3: String,
    totals: Totals,
    /// Older packages have only the machine-readable page inventory.
    #[serde(skip_serializing_if = "Option::is_none")]
    review_index: Option<Member>,
    pages: Vec<Row>,
}

/// Text-free job summary. The package remains private even if every page read.
#[derive(Serialize, JsonSchema)]
pub struct Totals {
    schema: SummarySchema,
    pub requires_review: bool,
    pub page_count: u32,
    pub requested: u32,
    pub recognized: u32,
    pub partial: u32,
    /// Subsets of requested pages and partial readings respectively.
    pub empty_retries: u32,
    pub retry_fragments: u32,
    pub white_render: u32,
    pub no_text: u32,
    pub held: u32,
    pub failed: u32,
}

#[derive(Serialize, JsonSchema)]
struct Row {
    page: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    after_empty_detection: Option<crate::ocr::EmptyRetry>,
    #[serde(flatten)]
    outcome: Outcome,
}

#[derive(Serialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
enum Outcome {
    NotRequested,
    Held {
        reasons: BTreeSet<Hold>,
    },
    Failed {
        stage: Failure,
        #[serde(skip_serializing_if = "Option::is_none")]
        accounting: Option<Discrepancy>,
    },
    WhiteRender {
        pixels: [u32; 2],
    },
    NoText {
        pixels: [u32; 2],
        reader: PageReader,
        rejected_strips: Option<usize>,
    },
    Partial {
        pixels: [u32; 2],
        reader: PageReader,
        words: usize,
        omitted_widgets: usize,
        dropped_words: usize,
        rejected_strips: Option<usize>,
        markdown: Member,
        evidence: Member,
    },
    Recognized {
        pixels: [u32; 2],
        reader: PageReader,
        words: usize,
        rejected_strips: Option<usize>,
        markdown: Member,
        evidence: Member,
    },
}

#[derive(Serialize, JsonSchema, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
enum Hold {
    UnverifiedGeometry,
    IncompleteSurvey,
    HiddenAnnotation,
    Redaction,
    Form,
    NoOutsideReading,
    AppearanceMismatch,
    MaskBudget,
    Overlay,
    OutputLimit,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Failure {
    OpenPage,
    Render,
    ReaderUnavailable,
    Ocr,
    Accounting,
}

/// Keep an accounting failure distinct from an empty observation without
/// logging original strings, annotation bodies or excluded text.
#[derive(Serialize, JsonSchema)]
#[serde(tag = "check", rename_all = "snake_case")]
enum Discrepancy {
    OpticalPage {
        regions: usize,
        words: usize,
    },
    Word {
        index: usize,
        words: usize,
        page_size: [f32; 2],
        bounds: Option<Rect>,
        excluded: bool,
    },
    Layout {
        unassigned_words: u32,
        duplicated_words: u32,
        input_characters: u64,
        represented_characters: u64,
    },
    EmptyMarkdown {
        words: usize,
        elements: u32,
    },
}

fn failed(stage: Failure) -> Outcome {
    Outcome::Failed {
        stage,
        accounting: None,
    }
}

fn inconsistent(check: Discrepancy) -> Outcome {
    Outcome::Failed {
        stage: Failure::Accounting,
        accounting: Some(check),
    }
}

#[derive(Serialize, JsonSchema)]
struct Member {
    file: String,
    bytes: usize,
    blake3: String,
}

#[derive(Serialize, JsonSchema)]
struct Evidence<'a> {
    schema: EvidenceSchema,
    page: u32,
    width: f32,
    height: f32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    omissions: Vec<Rect>,
    words: Vec<Reading<'a>>,
}

#[derive(Serialize, JsonSchema)]
struct Reading<'a> {
    text: &'a str,
    bbox: Rect,
    confidence: Option<f32>,
}

pub fn schemas() -> serde_json::Value {
    serde_json::json!({
        "summary": schemars::schema_for!(Totals),
        "manifest": schemars::schema_for!(Manifest),
        "evidence": schemars::schema_for!(Evidence),
    })
}

// A widget can cover print that would otherwise be sent to the recognizer.
// Never use a field's text or treat hidden, NoView or absent values as free space.
#[derive(Default, PartialEq)]
struct Survey {
    holds: BTreeSet<Hold>,
    fields: Vec<Field>,
}

// A control can cross a page edge. For a private partial reading, omit
// the full visible intersection. The ordinary form reader still requires
// the entire field to fit. Both surveys below must yield the same clipped
// display rectangle and the same verified page transform.
#[derive(PartialEq)]
struct Field {
    view: Rect,
    corners: [(f32, f32); 4],
}

fn field(sheet: Option<PdfRect>, note: &PdfPageAnnotation<'_>, view: Rect) -> Option<Field> {
    let page = sheet?;
    let bounds = note.bounds().ok()?;
    let clipped = |a: f32, b: f32, lo: f32, hi: f32| {
        let start = a.min(b).max(lo);
        let end = a.max(b).min(hi);
        ([a, b, lo, hi].into_iter().all(f32::is_finite) && start < end).then_some((start, end))
    };
    let (l, r) = clipped(
        bounds.left().value,
        bounds.right().value,
        page.left().value,
        page.right().value,
    )?;
    let (b, t) = clipped(
        bounds.bottom().value,
        bounds.top().value,
        page.bottom().value,
        page.top().value,
    )?;
    Some(Field {
        view,
        corners: [(l, b), (l, t), (r, b), (r, t)],
    })
}

impl Field {
    // The survey uses the library's page matrix. Ask the renderer separately
    // where the clipped PDF corners land under the very same bitmap settings.
    // Allow integer rounding only. The mask adds a further four pixels.
    fn agrees(
        &self,
        page: &PdfPage<'_>,
        config: &PdfRenderConfig,
        bounds: (u32, u32, u32, u32),
    ) -> bool {
        let (x, y, w, h) = bounds;
        let mut limits = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
        for (a, b) in self.corners {
            let Ok((u, v)) = page.points_to_pixels(PdfPoints::new(a), PdfPoints::new(b), config)
            else {
                return false;
            };
            limits = [
                limits[0].min(u),
                limits[1].min(v),
                limits[2].max(u),
                limits[3].max(v),
            ];
        }
        limits
            .into_iter()
            .zip([x, y, x + w, y + h])
            .all(|(actual, expect)| actual.abs_diff(expect as i32) <= 1)
    }
}

fn inspect(pdf: &PdfDocument<'_>, page: &PdfPage<'_>, probe: &PageInput) -> Result<Survey> {
    use PdfFormType as F;
    use PdfPageAnnotationType as A;
    let mut result = Survey::default();
    let holds = &mut result.holds;
    let form = pdf.form().map(|f| f.form_type());
    if matches!(form, Some(F::XfaFull | F::XfaForeground)) {
        holds.insert(Hold::Form);
    }
    let (survey, same) = parse::original_overlays(page, probe, parse::OverlayScope::All);
    if !same
        || !probe
            .pdf_to_view
            .is_some_and(|m| m.into_iter().all(f32::is_finite))
    {
        holds.insert(Hold::UnverifiedGeometry);
    }
    let notes = page.annotations();
    if !survey.complete
        || probe.overlays.as_ref() != Some(&survey)
        || notes.len() > layout::MAX_ANNOTATION_SLOTS
    {
        holds.insert(Hold::IncompleteSurvey);
        // Keep the known reasons even when another slot could not be read.
        for item in survey
            .items
            .iter()
            .chain(probe.overlays.iter().flat_map(|s| &s.items))
        {
            if item.kind == layout::OverlayKind::Redaction {
                holds.insert(Hold::Redaction);
            }
            if item.hidden && !item.kind.is_field() {
                holds.insert(Hold::HiddenAnnotation);
            }
        }
    }
    let sheet = page.boundaries().bounding().ok().map(|b| b.bounds);
    // Links are absent from the ordinary overlay list, so key by physical
    // annotation slot. Check their visibility without opening destinations.
    for i in 0..notes.len().min(layout::MAX_ANNOTATION_SLOTS) {
        host::check()?;
        let Ok(note) = notes.get(i) else {
            holds.insert(Hold::IncompleteSurvey);
            continue;
        };
        let kind = note.annotation_type();
        if kind == A::Widget {
            let view = survey
                .items
                .binary_search_by_key(&(i as u32), |o| o.index)
                .ok()
                .map(|slot| &survey.items[slot])
                .filter(|item| item.kind.is_field())
                .and_then(|item| item.bbox);
            if form != Some(F::Acrobat)
                || !note.is_rotatable()
                || !note.is_zoomable()
                || note.is_invisible_if_unsupported()
                || result.fields.len() >= 256
            {
                holds.insert(Hold::Form);
            } else if let Some(mask) = view.and_then(|v| field(sheet, &note, v)) {
                result.fields.push(mask);
            } else {
                holds.insert(Hold::UnverifiedGeometry);
            }
            continue;
        }
        if note.is_hidden()
            || note.is_printable_but_not_viewable()
            || note.is_invisible_if_unsupported()
        {
            holds.insert(Hold::HiddenAnnotation);
        }
        match kind {
            A::Link => {}
            A::Redacted => {
                holds.insert(Hold::Redaction);
            }
            A::Unknown => {
                holds.insert(Hold::IncompleteSurvey);
            }
            A::XfaWidget => {
                holds.insert(Hold::Form);
            }
            _ => {
                holds.insert(Hold::Overlay);
            }
        }
    }
    if holds.is_empty() && result.fields.len() != survey.items.len() {
        holds.insert(Hold::IncompleteSurvey);
    }
    Ok(result)
}

// Blank the full widget footprints before any image reaches a reader. Keep
// the outward-snapped edges in display coordinates for the word filter and
// for anyone inspecting the omissions in the private evidence package.
fn cover_fields(
    frame: &mut image::RgbaImage,
    page: &PageInput,
    fields: &[Field],
    source: &PdfPage<'_>,
    config: &PdfRenderConfig,
) -> Result<Vec<Rect>, Hold> {
    let (fw, fh) = frame.dimensions();
    let mut budget = u64::from(fw) * u64::from(fh) * 4;
    let mut distinct = BTreeSet::new();
    let mut covered = Vec::with_capacity(fields.len());
    for field in fields {
        let bounds = parse::crop_pixels(fw, fh, page.width, page.height, field.view)
            .ok_or(Hold::UnverifiedGeometry)?;
        if !field.agrees(source, config, bounds) {
            return Err(Hold::UnverifiedGeometry);
        }
        let (x, y, w, h) = bounds;
        let (left, top) = (x.saturating_sub(4), y.saturating_sub(4));
        let (right, bottom) = ((x + w + 4).min(fw), (y + h + 4).min(fh));
        if distinct.insert((left, top, right, bottom)) {
            budget = budget
                .checked_sub(u64::from(right - left) * u64::from(bottom - top))
                .ok_or(Hold::MaskBudget)?;
            for row in top..bottom {
                let start = ((row * fw + left) * 4) as usize;
                let end = ((row * fw + right) * 4) as usize;
                frame.as_mut()[start..end].fill(255);
            }
        }
        let (sx, sy) = (page.width / fw as f32, page.height / fh as f32);
        let mask = Rect::from_edges(
            left as f32 * sx,
            top as f32 * sy,
            (right as f32 * sx).min(page.width),
            (bottom as f32 * sy).min(page.height),
        );
        if !mask.finite() || mask.w <= 0. || mask.h <= 0. {
            return Err(Hold::UnverifiedGeometry);
        }
        covered.push(mask);
    }
    Ok(covered)
}

fn outside(b: Rect, masks: &[Rect]) -> bool {
    b.finite()
        && b.w > 0.
        && b.h > 0.
        && masks
            .iter()
            .all(|m| b.x > m.right() || b.right() < m.x || b.y > m.bottom() || b.bottom() < m.y)
}

// The normal scan pipeline can tighten a word to an ink box, losing the
// original extent of the engine's proposal. Screen both at the point of
// observation. Only use full-page observations, never offset subcrops.
struct VisibleReader<'a, 'session> {
    reader: &'a mut engine::Session<'session>,
    retry: &'a mut Option<crate::ocr::EmptyRetry>,
    pixels: [u32; 2],
    scale: [f32; 2],
    masks: &'a [Rect],
    dropped: usize,
}
impl parse::ReadRaster for VisibleReader<'_, '_> {
    fn inspect_missing_lines(&self) -> bool {
        self.masks.is_empty() && self.reader.inspect_missing_lines()
    }

    fn observe(&mut self, image: &DynamicImage) -> Result<crate::ocr::Observation> {
        if self.masks.is_empty() && self.reader.inspect_missing_lines() {
            // Preserve ordinary Vision reads of smaller follow-up crops.
            return self.reader.observe(image);
        }
        ensure!(
            [image.width(), image.height()] == self.pixels,
            "Cannot check an offset image against form areas"
        );
        let mut reading = self.reader.observe_visible(image, self.retry)?;
        if self.masks.is_empty() {
            return Ok(reading);
        }
        let count = reading.words.len();
        ensure!(
            count.saturating_mul(self.masks.len()) <= 8_000_000,
            "Too many form intersections"
        );
        let [sx, sy] = self.scale;
        let visible =
            |[x, y, w, h]: [f32; 4]| outside(Rect::new(x / sx, y / sy, w / sx, h / sy), self.masks);
        reading
            .words
            .retain(|word| visible(word.rect) && word.ink.is_none_or(visible));
        self.dropped += count - reading.words.len();
        Ok(reading)
    }
}

// A gap could hide a negation or a column label. Never join words across
// omitted fields. Give each surviving OCR word its own literal line.
fn fragments(page: u32, fields: usize, retried: bool, words: &[Reading<'_>]) -> Option<String> {
    use std::fmt::Write;
    let mut output = format!("## Page {page} · Partial reading\n\n");
    if fields != 0 {
        write!(output, "{fields} form areas omitted. ").ok()?;
    }
    if retried {
        output.push_str(
            "The first scan found no text regions. A closer scan suggested these words. ",
        );
    }
    output.push_str(
        "Check each word against the original. Left and top positions are in points.\n\n",
    );
    for w in words {
        write!(output, "    {:8.2} {:8.2}    ", w.bbox.x, w.bbox.y).ok()?;
        for c in w.text.chars() {
            output.push(if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') {
                ' '
            } else {
                c
            });
        }
        output.push('\n');
        if output.len() > PAGE_BYTES {
            return None;
        }
    }
    Some(output)
}

fn frame_config(width: f32, printing: bool) -> PdfRenderConfig {
    PdfRenderConfig::new()
        .set_target_width(parse::image_width(width))
        .set_maximum_height(parse::IMAGE_HEIGHT)
        .clear_before_rendering(true)
        .set_clear_color(PdfColor::WHITE)
        .use_print_quality(printing)
        .render_annotations(true)
        .render_form_data(true)
}

fn visible_frame(page: &PdfPage<'_>, config: &PdfRenderConfig) -> Result<image::RgbaImage> {
    let mut image = page.render_with_config(config)?.as_image()?.into_rgba8();
    ensure!(
        (1..=2600).contains(&image.width())
            && (1..=parse::IMAGE_HEIGHT as u32).contains(&image.height()),
        "Invalid page render"
    );
    // Removing alpha during grayscale conversion would expose transparent RGB.
    for pixel in image.pixels_mut() {
        let a = u32::from(pixel[3]);
        if a != 255 {
            for v in &mut pixel.0[..3] {
                *v = ((u32::from(*v) * a + 255 * (255 - a) + 127) / 255) as u8;
            }
            pixel[3] = 255;
        }
    }
    Ok(image)
}

fn member(out: &TempDir, file: String, data: &[u8]) -> Result<Member> {
    storage::member(out, &out.path().join(&file), data)?;
    Ok(Member {
        file,
        bytes: data.len(),
        blake3: blake3::hash(data).to_hex().to_string(),
    })
}

/// A human directory of the private files. Use only counts, fixed messages
/// and physical page numbers. Neither OCR strings nor PDF destinations
/// belong here, including for pages with incomplete readings.
fn review_index(totals: &Totals, pages: &[Row]) -> Result<String> {
    use std::fmt::Write as _;

    let mut text = String::from(
        "Private OCR review\n\
         ==================\n\
         Compare every reading with the original PDF before using it.\n\
         Page numbers count from the first PDF page, including covers.\n\
         Check the PDF even where this list shows a white image or no text.\n\n",
    );
    writeln!(
        text,
        "Requested {} of {} pages",
        totals.requested, totals.page_count
    )?;
    writeln!(
        text,
        "Readings {}   Fragments {}   Held {}   Failed {}",
        totals.recognized, totals.partial, totals.held, totals.failed
    )?;
    writeln!(
        text,
        "White images {}   No text detected {}\n",
        totals.white_render, totals.no_text
    )?;
    text.push_str(
        "Open the listed .md files for text and the matching .words.json\n\
         files for positions. Read fragments separately. Missing words can\n\
         change the meaning. Some readers report rejected image strips.\n\
         These may contain text or other marks. Keep the folder private.\n\n",
    );
    for row in pages {
        let page = row.page;
        if page.is_multiple_of(256) {
            host::check()?;
        }
        write!(text, "Page {page}    ")?;
        match &row.outcome {
            Outcome::NotRequested => text.push_str("Not requested"),
            Outcome::WhiteRender { .. } => text.push_str("White image"),
            Outcome::NoText { .. } => text.push_str("No text detected"),
            Outcome::Held { reasons } => {
                text.push_str("Held");
                for reason in reasons {
                    let label = match reason {
                        Hold::UnverifiedGeometry => "uncertain page coordinates",
                        Hold::IncompleteSurvey => "incomplete page inspection",
                        Hold::HiddenAnnotation => "hidden annotation",
                        Hold::Redaction => "redaction mark",
                        Hold::Form => "form on page",
                        Hold::NoOutsideReading => "no reading outside form areas",
                        Hold::AppearanceMismatch => "page views disagree",
                        Hold::MaskBudget => "form masking limit",
                        Hold::Overlay => "overlay on page",
                        Hold::OutputLimit => "output limit",
                    };
                    write!(text, " / {label}")?;
                }
            }
            Outcome::Failed { stage, .. } => {
                let label = match stage {
                    Failure::OpenPage => "opening the page",
                    Failure::Render => "drawing the page",
                    Failure::ReaderUnavailable => "starting the local reader",
                    Failure::Ocr => "reading the image",
                    Failure::Accounting => "checking the reading against the page",
                };
                write!(text, "Failed while {label}")?;
            }
            Outcome::Partial {
                omitted_widgets,
                dropped_words,
                ..
            } => write!(
                text,
                "Fragments    page-{page:06}.md    Omitted form controls {omitted_widgets}, dropped words {dropped_words}"
            )?,
            Outcome::Recognized { .. } => write!(text, "Reading    page-{page:06}.md")?,
        }
        let rejected = match &row.outcome {
            Outcome::Recognized {
                rejected_strips, ..
            }
            | Outcome::Partial {
                rejected_strips, ..
            }
            | Outcome::NoText {
                rejected_strips, ..
            } => *rejected_strips,
            _ => None,
        };
        if let Some(n) = rejected.filter(|&count| count > 0) {
            write!(text, "    Rejected image strips {n}")?;
        }
        if row.after_empty_detection.is_some() {
            text.push_str("    Retried after empty detection");
        }
        text.push('\n');
    }
    text.push_str(
        "\nInspect held and failed pages in the original PDF. See recovery.json\n\
         for the full record. Use a new private folder for any retry.\n",
    );
    Ok(text)
}

fn held(reason: Hold) -> Outcome {
    Outcome::Held {
        reasons: BTreeSet::from([reason]),
    }
}

fn read_page(
    survey: &PdfDocument<'_>,
    pdf: &PdfDocument<'_>,
    number: u32,
    reader: Option<&mut engine::Session<'_>>,
    out: &TempDir,
    remaining: &mut usize,
    retry: &mut Option<crate::ocr::EmptyRetry>,
) -> Result<Outcome> {
    if *remaining == 0 {
        return Ok(held(Hold::OutputLimit));
    }
    let index = (number - 1) as usize;
    let Ok(mut sheet) = parse::pixel_page(survey, index) else {
        return Ok(failed(Failure::OpenPage));
    };
    let Ok(original) = pdf.pages().get(index as i32) else {
        return Ok(failed(Failure::OpenPage));
    };

    let inspected = inspect(pdf, &original, &sheet)?;
    if !inspected.holds.is_empty() {
        return Ok(Outcome::Held {
            reasons: inspected.holds,
        });
    }
    let display = frame_config(sheet.width, false);
    let Ok(mut frame) = visible_frame(&original, &display) else {
        return Ok(failed(Failure::Render));
    };
    host::check()?;
    let pixels = [frame.width(), frame.height()];
    let omissions = match cover_fields(&mut frame, &sheet, &inspected.fields, &original, &display) {
        Ok(mask) => mask,
        Err(reason) => return Ok(held(reason)),
    };
    drop(original);
    if !omissions.is_empty() {
        // Two independent handles, the normal screen and print views, all
        // appearances enabled in both. Compare only outside the omissions.
        let Ok(check) = survey.pages().get(index as i32) else {
            return Ok(held(Hold::IncompleteSurvey));
        };
        let mut second = inspect(survey, &check, &sheet)?;
        if second != inspected {
            second.holds.insert(Hold::IncompleteSurvey);
            return Ok(Outcome::Held {
                reasons: second.holds,
            });
        }
        let print = frame_config(sheet.width, true);
        let Ok(mut printed) = visible_frame(&check, &print) else {
            return Ok(held(Hold::Form));
        };
        if printed.dimensions() != frame.dimensions() {
            return Ok(held(Hold::AppearanceMismatch));
        }
        let masked = match cover_fields(&mut printed, &sheet, &second.fields, &check, &print) {
            Ok(mask) => mask,
            Err(reason) => return Ok(held(reason)),
        };
        if masked != omissions || printed != frame {
            return Ok(held(Hold::AppearanceMismatch));
        }
    }
    host::check()?;
    if frame.as_raw().iter().all(|&v| v == 255) {
        return Ok(if omissions.is_empty() {
            Outcome::WhiteRender { pixels }
        } else {
            held(Hold::NoOutsideReading)
        });
    }
    let image = DynamicImage::ImageRgba8(frame);

    // Isolate each page for layout. Keep the physical page number in every
    // external address, independent of errors and skipped pages before it.
    let Some(reader) = reader else {
        return Ok(failed(Failure::ReaderUnavailable));
    };
    // A per-page error can happen before the first observation, e.g. a
    // crop mismatch. Only a known startup failure disables later attempts.
    if reader.ensure_started().is_err() {
        host::check()?;
        return Ok(failed(Failure::ReaderUnavailable));
    }
    let mut input = DocumentInput {
        format: "pdf-pixels".into(),
        ..Default::default()
    };
    let font = parse::ocr_font(&mut input.fonts);
    sheet.number = 1;
    let mut guarded = VisibleReader {
        reader: &mut *reader,
        retry,
        pixels,
        scale: [
            pixels[0] as f32 / sheet.width,
            pixels[1] as f32 / sheet.height,
        ],
        masks: &omissions,
        dropped: 0,
    };
    let result = parse::read_visible_sheet(&mut sheet, image, &mut guarded, font);
    let dropped = guarded.dropped;
    host::check()?;
    let Some(used) = reader.used() else {
        return Ok(failed(Failure::Ocr));
    };
    if result.is_err() {
        return Ok(failed(Failure::Ocr));
    }
    if parse::confirm_optical(std::slice::from_ref(&sheet), &[1], &[1]).is_err() {
        return Ok(inconsistent(Discrepancy::OpticalPage {
            regions: sheet.raster_regions.len(),
            words: sheet.words.len(),
        }));
    }
    let rejected_strips = sheet.raster_regions[0]
        .rejected_strips
        .as_ref()
        .map(Vec::len);
    let reader = PageReader {
        page: number,
        reader: used.recorded()?,
        languages: used.languages(),
    };
    let total = sheet.words.len();
    if !omissions.is_empty() {
        if total.saturating_mul(omissions.len()) > 8_000_000 {
            return Ok(held(Hold::OutputLimit));
        }
        sheet
            .words
            .retain(|w| outside(w.scan_bounds(), &omissions) && outside(w.bbox, &omissions));
        if sheet.words.is_empty() {
            return Ok(held(Hold::NoOutsideReading));
        }
    }
    if sheet.words.is_empty() {
        return Ok(Outcome::NoText {
            pixels,
            reader,
            rejected_strips,
        });
    }

    input.pages.push(sheet);
    let page = &input.pages[0];
    let mut words = Vec::with_capacity(page.words.len());
    for (index, word) in page.words.iter().enumerate() {
        let bbox = word.scan_bounds();
        if !bbox.finite()
            || bbox.w <= 0.
            || bbox.h <= 0.
            || bbox.x < 0.
            || bbox.y < 0.
            || bbox.x + bbox.w > page.width + 0.01
            || bbox.y + bbox.h > page.height + 0.01
            || word.excluded.is_some()
        {
            return Ok(inconsistent(Discrepancy::Word {
                index,
                words: page.words.len(),
                page_size: [page.width, page.height],
                bounds: bbox.finite().then_some(bbox),
                excluded: word.excluded.is_some(),
            }));
        }
        words.push(Reading {
            text: &word.text,
            bbox,
            confidence: word.recorded_confidence(),
        });
    }
    let omitted_widgets = omissions.len();
    let lines = if omitted_widgets != 0 || retry.is_some() {
        let Some(lines) = fragments(number, omitted_widgets, retry.is_some(), &words) else {
            return Ok(held(Hold::OutputLimit));
        };
        Some(lines)
    } else {
        None
    };
    let json = serde_json::to_vec(&Evidence {
        schema: EvidenceSchema::V1,
        page: number,
        width: page.width,
        height: page.height,
        omissions,
        words,
    })?;
    if json.len() > PAGE_BYTES.min(*remaining) {
        return Ok(held(Hold::OutputLimit));
    }
    if let Some(text) = lines {
        let size = json.len().saturating_add(text.len());
        if size > PAGE_BYTES.min(*remaining) {
            return Ok(held(Hold::OutputLimit));
        }
        *remaining -= size;
        host::check()?;
        return Ok(Outcome::Partial {
            pixels,
            reader,
            words: page.words.len(),
            omitted_widgets,
            dropped_words: dropped + (total - page.words.len()),
            rejected_strips,
            markdown: member(out, format!("page-{number:06}.md"), text.as_bytes())?,
            evidence: member(out, format!("page-{number:06}.words.json"), &json)?,
        });
    }
    let document = layout::reconstruct(&input);
    let stats = &document.stats;
    if !stats.accounted() {
        return Ok(inconsistent(Discrepancy::Layout {
            unassigned_words: stats.unassigned_words,
            duplicated_words: stats.duplicated_words,
            input_characters: stats.chars_in,
            represented_characters: stats.chars_out + u64::from(stats.hyphens_removed),
        }));
    }
    let options = layout::RenderOptions {
        furniture: true,
        link_labels: true,
        ..layout::RenderOptions::plain()
    };
    let text = layout::markdown_with_pages(&document, options, &input.pages);
    if text.trim().is_empty() {
        return Ok(inconsistent(Discrepancy::EmptyMarkdown {
            words: page.words.len(),
            elements: stats.elements,
        }));
    }
    let size = json.len().saturating_add(text.len());
    if size > PAGE_BYTES.min(*remaining) {
        return Ok(held(Hold::OutputLimit));
    }
    *remaining -= size;
    host::check()?;
    Ok(Outcome::Recognized {
        pixels,
        reader,
        words: page.words.len(),
        rejected_strips,
        markdown: member(out, format!("page-{number:06}.md"), text.as_bytes())?,
        evidence: member(out, format!("page-{number:06}.words.json"), &json)?,
    })
}

/// Produce a new, private package for comparison with the original. An OCR
/// result never authorizes publication or replaces a project or a transcript.
pub fn read(
    root: &Path,
    source: &Path,
    output: &Path,
    choice: Engine,
    requested: &[u32],
    progress: impl FnMut(u32, u32, u32) -> Result<()>,
) -> Result<Totals> {
    host::check()?;
    ensure!(parse::supported(source), "Choose a PDF");
    check_output(output)?;
    let scratch = private_stage(output)?;
    let (bytes, digest) = storage::copy_source(source, &scratch)?;
    Snapshot::new(scratch, bytes, digest).read(root, output, choice, None, requested, progress)
}

fn check_output(output: &Path) -> Result<()> {
    ensure!(
        !output
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("librarian")),
        "Choose a separate recovery folder outside any project"
    );

    Ok(())
}

/// Single-use private copy. A live path can name a different PDF by
/// the time the first reader is finished. Never reopen that path.
pub struct Snapshot {
    scratch: TempDir,
    source_bytes: u64,
    source_blake3: String,
}

impl Snapshot {
    pub(super) fn new(scratch: TempDir, source_bytes: u64, source_blake3: String) -> Self {
        Self {
            scratch,
            source_bytes,
            source_blake3,
        }
    }

    /// Render only the staged file. The output never includes this file,
    /// any native text or any part of an unsuccessful project.
    pub fn read(
        self,
        root: &Path,
        output: &Path,
        choice: Engine,
        library: Option<&Path>,
        requested: &[u32],
        mut progress: impl FnMut(u32, u32, u32) -> Result<()>,
    ) -> Result<Totals> {
        host::check()?;
        check_output(output)?;
        let Self {
            scratch,
            source_bytes,
            source_blake3,
        } = self;
        if !is_private_folder(scratch.path())? {
            storage::member(&scratch, &scratch.path().join(MARKER), NOTICE)?;
        }
        let pdfium = parse::pdfium(root, library)?;
        let path = scratch.path().join("source.pdf");
        // PDFium needs independent offsets. Check each actual input and
        // retain both identities until after the last page has rendered.
        let open = || -> Result<_> {
            let (identity, reader) =
                crate::export::Inspection::open(&path, &source_blake3, host::check)?;
            ensure!(
                reader.metadata()?.len() == source_bytes,
                "Staged PDF size changed"
            );
            let pdf = pdfium
                .load_pdf_from_reader(reader, None)
                .context("Cannot open this PDF for visible recovery")?;
            Ok((identity, pdf))
        };
        let (survey_id, survey) = open()?;
        let (render_id, pdf) = open()?;
        let page_count = u32::try_from(pdf.pages().len())?;
        ensure!(
            (1..=MAX_PAGES).contains(&page_count) && survey.pages().len() == pdf.pages().len(),
            "Visible recovery needs a stable page count between 1 and {MAX_PAGES}"
        );
        let selected: BTreeSet<_> = requested.iter().copied().collect();
        ensure!(
            selected.len() == requested.len()
                && selected.iter().all(|p| (1..=page_count).contains(p)),
            "Choose distinct PDF pages between 1 and {page_count}"
        );
        let total = if selected.is_empty() {
            page_count
        } else {
            selected.len() as u32
        };
        let mut totals = Totals {
            schema: SummarySchema::V1,
            requires_review: true,
            page_count,
            requested: total,
            recognized: 0,
            partial: 0,
            no_text: 0,
            empty_retries: 0,
            retry_fragments: 0,
            white_render: 0,
            failed: 0,
            held: 0,
        };
        let out = private_stage(output)?;
        let mut reader = Some(engine::Session::new(root, choice));
        let mut pages = Vec::new();
        let mut remaining = TOTAL_BYTES;
        let mut done = 0;
        for page in 1..=page_count {
            host::check()?;
            let mut after_empty_detection = None;
            let outcome = if selected.is_empty() || selected.contains(&page) {
                let outcome = read_page(
                    &survey,
                    &pdf,
                    page,
                    reader.as_mut(),
                    &out,
                    &mut remaining,
                    &mut after_empty_detection,
                )?;
                host::check()?;
                match &outcome {
                    Outcome::Recognized { .. } => totals.recognized += 1,
                    Outcome::Partial { .. } => totals.partial += 1,
                    Outcome::WhiteRender { .. } => totals.white_render += 1,
                    Outcome::NoText { .. } => totals.no_text += 1,
                    Outcome::Held { .. } => totals.held += 1,
                    Outcome::Failed { stage, .. } => {
                        totals.failed += 1;
                        match stage {
                            Failure::ReaderUnavailable => reader = None,
                            Failure::Ocr => reader = Some(engine::Session::new(root, choice)),
                            _ => {}
                        }
                    }
                    Outcome::NotRequested => unreachable!(),
                }
                done += 1;
                progress(page, done, total)?;
                outcome
            } else {
                Outcome::NotRequested
            };
            if after_empty_detection.is_some() {
                totals.empty_retries += 1;
                if matches!(&outcome, Outcome::Partial { .. }) {
                    totals.retry_fragments += 1;
                }
            }
            pages.push(Row {
                page,
                after_empty_detection,
                outcome,
            });
        }
        drop(reader);
        drop(pdf);
        drop(survey);
        host::check()?;
        survey_id.finish()?;
        render_id.finish()?;
        host::check()?;
        scratch.close()?;
        let index = member(
            &out,
            "REVIEW.txt".to_owned(),
            review_index(&totals, &pages)?.as_bytes(),
        )?;
        host::check()?;
        let manifest = Manifest {
            schema: ManifestSchema::V1,
            review_index: Some(index),
            source_bytes,
            source_blake3,
            totals,
            pages,
        };
        host::check()?;
        storage::seal(
            &out,
            "recovery.json",
            &serde_json::to_vec_pretty(&manifest)?,
            false,
        )?;
        storage::finish_checked(out, output, host::check)?;
        Ok(manifest.totals)
    }
}
