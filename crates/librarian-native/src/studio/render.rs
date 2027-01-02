use super::{
    Project,
    plates::{Render, png},
    storage,
};
use crate::parse;
use anyhow::{Context, Result, ensure};

use librarian_core::{
    layout::Role,
    studio::{self, Edition},
};
use pdfium_render::prelude::*;
use std::{collections::HashMap, fs, io::Seek, path::Path};

/// Displaced native PDF positions to inspect, independently of unread images.
/// A page can have both weak and missing support at different positions.
#[derive(Default, serde::Serialize)]
pub struct RecoveryPages {
    pub missing: Vec<u32>,
    pub weak: Vec<u32>,
    pub unmeasured: Vec<u32>,
}

/// Information from the writer, returned only after the edition is committed.
pub struct PublishedEdition {
    pub images: usize,
    /// BLAKE3 of the bytes submitted for receipt.json, before publication.
    pub receipt_blake3: String,
}

pub struct ExportOptions {
    pub edition: Edition,
    pub reuse_page: bool,
    pub sensitive_copy: bool,
    pub text_only: bool,
}

/// Current source page, local model verification or image region. A region may be blank.
/// Saving starts before the commit. Only the final receipt confirms success.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum PublicationStep {
    CheckPaint { page: u32, pages: usize },
    CheckInk { page: u32, pages: usize },
    CheckingModel,
    Images { region: usize, regions: usize },
    Saving,
}

impl std::fmt::Display for PublicationStep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CheckPaint { page, pages } => {
                write!(f, "Checking for covered text · page {page}/{pages}")
            }
            Self::CheckInk { page, pages } => {
                write!(f, "Checking OCR against print · page {page}/{pages}")
            }
            Self::CheckingModel => f.write_str("Verifying local model"),
            Self::Images { region, regions } => {
                write!(f, "Preparing image region {region}/{regions}")
            }
            Self::Saving => f.write_str("Saving and verifying edition"),
        }
    }
}

/// One serial session's last PDF block frame. Never stored in a Project.
#[derive(Default)]
pub struct PreviewCache(Option<CachedFrame>);

struct CachedFrame {
    key: blake3::Hash,
    image: image::DynamicImage,
}

impl Drop for CachedFrame {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        match &mut self.image {
            image::DynamicImage::ImageRgba8(buf) => buf.as_flat_samples_mut().samples.zeroize(),
            image::DynamicImage::ImageRgb8(buf) => buf.as_flat_samples_mut().samples.zeroize(),
            _ => {}
        }
    }
}

/// Reasons to inspect the original before releasing a copy. A missing
/// finding does not certify that the text or the page is safe to disclose.
#[derive(Clone, Copy, Debug, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PublicationReason {
    BlankTextPreview,
    CoveredText,
    RedactionAnnotation,
    IncompleteOverlaySurvey,
    MissingOverlaySurvey,
}

impl PublicationReason {
    pub fn label(self) -> &'static str {
        match self {
            Self::BlankTextPreview => "text on a blank preview",
            Self::CoveredText => "covered text",
            Self::RedactionAnnotation => "redaction annotation",
            Self::IncompleteOverlaySurvey => "incomplete annotation check",
            Self::MissingOverlaySurvey => "missing annotation check",
        }
    }
}

#[derive(Debug, serde::Serialize)]
pub struct PublicationHold {
    pub page: u32,
    pub reasons: Vec<PublicationReason>,
}

// Use the same rules in the gate and the report. Delay word and
// annotation scans so a yes/no query can stop on the first match.
fn reasons(
    page: &librarian_core::layout::PageInput,
) -> impl Iterator<Item = PublicationReason> + '_ {
    use PublicationReason::*;
    use librarian_core::layout::OverlayKind;
    let survey = page.overlays.as_ref();
    [
        BlankTextPreview,
        MissingOverlaySurvey,
        IncompleteOverlaySurvey,
        RedactionAnnotation,
        CoveredText,
    ]
    .into_iter()
    .filter(move |reason| match reason {
        BlankTextPreview => page.blank_text_preview,
        MissingOverlaySurvey => survey.is_none(),
        IncompleteOverlaySurvey => survey.is_some_and(|s| !s.complete),
        RedactionAnnotation => survey.is_some_and(|s| {
            s.items
                .iter()
                .any(|item| item.kind == OverlayKind::Redaction)
        }),
        CoveredText => page.has_covered_text(),
    })
}

pub(crate) fn sensitive(page: &librarian_core::layout::PageInput) -> bool {
    reasons(page).next().is_some()
}

pub(super) fn publication_hold(
    page: &librarian_core::layout::PageInput,
) -> Option<PublicationHold> {
    let reasons: Vec<_> = reasons(page).collect();
    (!reasons.is_empty()).then_some(PublicationHold {
        page: page.number,
        reasons,
    })
}

pub(super) fn publication_holds(
    pages: &[librarian_core::layout::PageInput],
) -> Vec<PublicationHold> {
    pages.iter().filter_map(publication_hold).collect()
}

// A content digest alone cannot distinguish a replacement with identical bytes.
#[cfg(unix)]
pub(super) fn file_stamp(file: &fs::File) -> Option<[u64; 5]> {
    use std::os::unix::fs::MetadataExt;
    let m = file.metadata().ok()?;
    Some([
        m.dev(),
        m.ino(),
        m.size(),
        m.ctime() as u64,
        m.ctime_nsec() as u64,
    ])
}

#[cfg(not(unix))]
pub(super) fn file_stamp(_: &fs::File) -> Option<[u64; 5]> {
    None // No portable stable file identity: render without retaining pixels.
}

pub struct Preview {
    pub png: Vec<u8>,
    pub info: PreviewInfo,
}

/// Pixel coordinates start at the top left of the full rendered frame.
/// For an attached image the frame is the entire, possibly resized, PNG.
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct PreviewInfo {
    pub width_px: u32,
    pub height_px: u32,
    pub frame_width_px: u32,
    pub frame_height_px: u32,
    pub x_px: u32,
    pub y_px: u32,
    pub page_width_pt: f32,
    pub page_height_pt: f32,
    /// Display-space pixel edges in page points. None for an image asset.
    pub source_rect: Option<librarian_core::layout::Rect>,
    /// A text block was requested but only the whole source page could be shown.
    pub whole_page_fallback: bool,
}

// Place changes the destination without setting `edited`. Split and Join
// redistribute the original slots, so use those for every text role, including
// running matter. Page words already include the PDF-to-display transform.
fn text_source_bounds(
    page: &librarian_core::layout::PageInput,
    block: &studio::Block,
) -> Option<librarian_core::layout::Rect> {
    use librarian_core::layout::Rect;

    let e = &block.element;
    let slots = e.words.iter().chain(e.cells.iter().flat_map(|c| &c.words));
    let mut bounds: Option<Rect> = None;
    for &slot in slots
        .filter(|&&id| Some(id) != block.marker)
        .chain(block.marker.iter())
    {
        // A marker alone cannot locate the body of an unsourced list item.
        if Some(slot) == block.marker && bounds.is_none() {
            return None;
        }
        let word = page.words.get(slot as usize)?;
        if word.excluded.is_some() {
            continue;
        }
        let r = word.bbox;
        if !r.finite() || !r.right().is_finite() || !r.bottom().is_finite() {
            return None;
        }
        let visible = Rect::from_edges(
            r.x.max(0.),
            r.y.max(0.),
            r.right().min(page.width),
            r.bottom().min(page.height),
        );
        if visible.w <= 0. || visible.h <= 0. {
            return None;
        }
        bounds = Some(bounds.map_or(visible, |b| b.union(&visible)));
    }
    bounds
}

pub(super) struct ReviewFiles<'a> {
    pub parent: Option<&'a super::CleanParent>,
    pub mark_revision: &'a str,
    pub audit: &'a [u8],
    pub patch: &'a [u8],
    pub page: Option<u32>,
    pub recommended: usize,
}

#[derive(Default)]
struct CropPlan {
    regions: usize,
    needs_page: bool,
}

// Keep potential direct crops on the local renderer. Even a one-pixel
// change in a publication would make its recorded digest misleading.
fn may_use_window(project: &Project, number: u32, counts: &HashMap<u32, CropPlan>) -> bool {
    let index = number.saturating_sub(1) as usize;
    let Some(page) = project.map.input.pages.get(index) else {
        return false;
    };
    counts
        .get(&number)
        .is_some_and(|plan| plan.regions == 1 && !plan.needs_page)
        && !page.images.is_empty()
        && page
            .overlays
            .as_ref()
            .is_some_and(|o| o.complete && o.items.is_empty())
        && page.rules.is_empty()
        && page.fills.is_empty()
        && page.drawings.is_empty()
        && page.links.is_empty()
        && project
            .map
            .coverage
            .get(index)
            .is_some_and(|c| c.native == 0)
}

// The order follows the edition. Several crops can share one page, and a
// user can place a page after another one and then return to the first.
struct Ahead {
    helper: super::layers::worker::Images,
    runs: std::collections::VecDeque<u32>,
}
impl Ahead {
    fn next(
        &mut self,
        project: &Project,
        counts: &HashMap<u32, CropPlan>,
        number: u32,
        width: f32,
    ) -> Result<Option<image::DynamicImage>> {
        ensure!(
            self.runs.pop_front() == Some(number),
            "Unexpected publication order"
        );
        let page = self.helper.take(number, width)?;
        if page.is_none()
            && let Some(&next) = self.runs.front()
            && !may_use_window(project, next, counts)
        {
            let index = next
                .checked_sub(1)
                .context("Invalid next publication page")?;
            let item = project
                .map
                .input
                .pages
                .get(index as usize)
                .context("Missing next publication page")?;
            self.helper.prefetch(next, item.width)?;
        }
        Ok(page)
    }
    fn finish(self) -> Result<()> {
        ensure!(self.runs.is_empty(), "Unfinished image pages");
        self.helper.finish()
    }
}

// Hold the inspected descriptor until PDFium has released its reader.
// Checking only a later digest can miss an in-place change and restoration.
#[must_use = "finish the render before accepting its output"]
pub(super) struct VerifiedPdf<'a> {
    pub(super) document: PdfDocument<'a>,
    inspection: Option<crate::export::Inspection<'a>>,
}
impl VerifiedPdf<'_> {
    pub(super) fn finish(self) -> Result<()> {
        drop(self.document);
        if let Some(inspection) = self.inspection {
            inspection.finish()?;
        }
        Ok(())
    }
}

// Only reuse a page rendered from this export's verified PDF stream.
struct Pages<'a> {
    engine: &'a std::cell::OnceCell<Pdfium>,
    library: &'a Path,
    document: Option<VerifiedPdf<'a>>,
    source_path: &'a Path,
    source: Option<&'a [u8]>,
    ahead: Option<Ahead>,
    current: Option<(u32, image::DynamicImage)>,
    reuse_page: bool,
    crop_counts: HashMap<u32, CropPlan>,
    work: super::proof::ImageWork,
}

impl Pages<'_> {
    fn crop(
        &mut self,
        project: &Project,
        number: u32,
        area: librarian_core::layout::Rect,
        support: Option<&mut super::surface::Content>,
    ) -> Result<image::DynamicImage> {
        let index = number.checked_sub(1).context("Page numbers start at one")?;
        let page = project
            .map
            .input
            .pages
            .get(index as usize)
            .context("Page outside this PDF")?;
        if self
            .current
            .as_ref()
            .is_none_or(|(cached, _)| *cached != number)
        {
            self.current = None;
            let remote = match self.ahead.as_mut() {
                Some(queue) => queue.next(project, &self.crop_counts, number, page.width)?,
                None => None,
            };
            let image = if let Some(image) = remote {
                self.work.helper_renders += 1;
                image
            } else {
                if self.document.is_none() {
                    let engine = self.engine;
                    if engine.get().is_none() {
                        let _ = engine.set(parse::pdfium(self.library, None)?);
                    }
                    let engine = engine.get().context("Missing PDF renderer")?;
                    self.document =
                        Some(project.open_render(engine, self.source_path, self.source)?);
                }
                let pdf = self.document.as_ref().context("Missing source document")?;
                let source = pdf.document.pages().get(i32::try_from(index)?)?;
                if support.as_ref().is_none_or(|s| !s.needs_context())
                    && may_use_window(project, number, &self.crop_counts)
                    && let Some(crop) =
                        parse::try_render_crop(&source, page.width, page.height, area)
                {
                    self.work.direct_crops += 1;
                    return Ok(crop);
                }
                parse::render_page(&source, page.width)?
            };
            self.current = Some((number, image));
            self.work.page_renders += 1;
        } else {
            self.work.reused_crops += 1;
        }
        let image = &self.current.as_ref().context("Missing source page")?.1;
        let crop = parse::crop_region_with_origin(image, page.width, page.height, area).map(
            |(crop, x, y)| {
                if let Some(s) = support {
                    s.observe(image, x, y + crop.height(), crop.width());
                }
                crop
            },
        );
        if !self.reuse_page {
            self.current = None;
        }
        crop.context("Crop outside the source page")
    }
}

// Report the active edition's block and cell text, not historical
// extraction findings. A corrected or removed block can clear a warning.
// Count each page once, including when several words in a table are lost.
pub(super) fn replacement_character_pages(map: &studio::SourceMap, edition: Edition) -> Vec<u32> {
    affected_pages(map, edition, |b| {
        let element = &b.element;
        element.text.contains(char::REPLACEMENT_CHARACTER)
            || element
                .cells
                .iter()
                .any(|cell| cell.text.contains(char::REPLACEMENT_CHARACTER))
    })
}

fn affected_pages(
    map: &studio::SourceMap,
    edition: Edition,
    contains: impl Fn(&studio::Block) -> bool,
) -> Vec<u32> {
    let mut pages = std::collections::BTreeSet::new();
    for block in &map.blocks {
        let element = &block.element;
        if block.removed
            || element.role == Role::Picture
            || !(block.visible()
                || (edition == Edition::Transcript && block.layer == studio::Layer::Running))
            || pages.contains(&element.page)
        {
            continue;
        }
        if contains(block) {
            pages.insert(element.page);
        }
    }
    pages.into_iter().collect()
}

impl Project {
    /// Render a question from original page slots, even if its block moved.
    /// Neither a proposed reading nor its coordinates can supply the image.
    pub fn question_image(
        &self,
        library: &Path,
        sheet: &super::ReviewSheet,
        index: usize,
    ) -> Result<image::GrayImage> {
        self.question_print(library, sheet, index, false)
            .map(|v| v.0)
    }

    /// Return nearby ink and the half-open horizontal pixel range of the
    /// selected original words. This is the position the operator is
    /// checking, even when a proposed addition lies outside it.
    pub fn question_context(
        &self,
        library: &Path,
        sheet: &super::ReviewSheet,
        index: usize,
    ) -> Result<(image::GrayImage, std::ops::Range<u32>)> {
        self.question_print(library, sheet, index, true)
    }

    fn question_print(
        &self,
        library: &Path,
        sheet: &super::ReviewSheet,
        index: usize,
        context: bool,
    ) -> Result<(image::GrayImage, std::ops::Range<u32>)> {
        self.check_sheet(sheet)?;
        let q = sheet
            .questions
            .get(index)
            .context("Question outside this review")?;
        let number = q.page.checked_sub(1).context("Page numbers start at one")?;
        let page = self
            .map
            .input
            .pages
            .get(number as usize)
            .filter(|p| p.number == q.page)
            .context("Question outside this PDF")?;
        ensure!(!sensitive(page), "This page requires private inspection.");
        let owner = self
            .map
            .blocks
            .iter()
            .find(|b| b.visible() && b.element.page == q.page && b.element.id == q.block)
            .context("The original word location is unavailable.")?;
        ensure!(
            !q.words.is_empty()
                && q.words.len() <= 128
                && page.width.is_finite()
                && page.height.is_finite()
                && page.width > 0.
                && page.height > 0.,
            "No bounded source location. Inspect the full page."
        );
        let mut region: Option<librarian_core::layout::Rect> = None;
        for slot in &q.words {
            let word = page
                .words
                .get(*slot as usize)
                .filter(|w| w.excluded.is_none() && owner.element.words.contains(slot))
                .context("Question no longer belongs to this block.")?;
            let r = word.bbox;
            ensure!(
                r.finite()
                    && r.w > 0.
                    && r.h > 0.
                    && r.right().is_finite()
                    && r.bottom().is_finite()
                    && r.right() > 0.
                    && r.bottom() > 0.
                    && r.x < page.width
                    && r.y < page.height,
                "Missing word geometry. Inspect the full page."
            );
            region = Some(region.map_or(r, |prev| prev.union(&r)));
        }
        let rect = region.context("Missing source location")?;
        // Include punctuation and a little paper around a line. Do not use
        // edited bounds or fall back silently to a whole page.
        let area = if context {
            // Enough room to see a detached locator and its neighbors.
            // Never take a proposed string or its boxes as the source.
            let x = (8. * rect.h).clamp(36., 120.);
            let y = (0.6 * rect.h).clamp(4., 12.);
            librarian_core::layout::Rect::new(
                rect.x - x,
                rect.y - y,
                rect.w + 2. * x,
                rect.h + 2. * y,
            )
        } else {
            rect.grow((rect.h * 0.2).clamp(1., 6.))
        };
        self.with_current(false, || {
            let engine = parse::pdfium(library, None)?;
            let source_path = self.dir.join("source.pdf");
            let pdf = self.open_render(&engine, &source_path, None)?;
            let (crop, frame) = {
                let source = pdf.document.pages().get(i32::try_from(number)?)?;
                if let Some(window) =
                    parse::PageWindows::new(&source).source_crop(page.width, page.height, area)
                {
                    window
                } else {
                    let image = parse::render_page(&source, page.width)?;
                    let (crop, x, y) =
                        parse::crop_region_with_origin(&image, page.width, page.height, area)
                            .context("Question lies outside the original page.")?;
                    let sx = page.width / image.width() as f32;
                    let sy = page.height / image.height() as f32;
                    let frame = librarian_core::layout::Rect::new(
                        x as f32 * sx,
                        y as f32 * sy,
                        crop.width() as f32 * sx,
                        crop.height() as f32 * sy,
                    );
                    (crop, frame)
                }
            };
            pdf.finish()?;
            let pixel = |x: f32| ((x - frame.x) / frame.w).clamp(0., 1.) * crop.width() as f32;
            let focus = pixel(rect.x).floor() as u32..pixel(rect.right()).ceil() as u32;
            ensure!(
                !context || !focus.is_empty(),
                "Question lies outside the original page."
            );
            Ok((crop.into_luma8(), focus))
        })
    }

    /// Set a publication limit independently of OCR and audit work. Callers
    /// opting into two must dispatch ink_worker_if_requested before startup.
    pub fn with_image_workers(mut self, workers: u8) -> Result<Self> {
        ensure!(
            (1..=2).contains(&workers),
            "Choose one or two image renderers"
        );
        self.parallel_images = workers == 2;
        Ok(self)
    }

    /// Bytes come from ink_snapshot after checking this project's source
    /// digest. Streaming is bound to both the original handle and the path.
    pub(super) fn open_render<'a>(
        &self,
        engine: &'a Pdfium,
        path: &'a Path,
        snapshot: Option<&'a [u8]>,
    ) -> Result<VerifiedPdf<'a>> {
        match snapshot {
            Some(bytes) => Ok(VerifiedPdf {
                document: engine.load_pdf_from_byte_slice(bytes, None)?,
                inspection: None,
            }),
            None => {
                let (inspection, reader) = crate::export::Inspection::open(
                    path,
                    &self.version.source_blake3,
                    super::host::check,
                )?;
                Ok(VerifiedPdf {
                    document: engine.load_pdf_from_reader(reader, None)?,
                    inspection: Some(inspection),
                })
            }
        }
    }

    pub(super) fn pdf<'a>(&self, engine: &'a Pdfium) -> Result<PdfDocument<'a>> {
        let file = self.verified_source()?;
        Ok(engine.load_pdf_from_reader(file, None)?)
    }

    pub(super) fn verified_source(&self) -> Result<fs::File> {
        let mut file = storage::regular(&self.dir.join("source.pdf"))?;
        ensure!(
            crate::export::stream_digest(&mut file)? == self.version.source_blake3,
            "Source changed before rendering"
        );
        file.rewind()?;
        Ok(file)
    }

    fn frame_key(&self, library: &Path, page: u32, width: u32, stamp: [u64; 5]) -> blake3::Hash {
        let mut key = blake3::Hasher::new();
        for field in [
            self.dir.as_os_str().as_encoded_bytes(),
            library.as_os_str().as_encoded_bytes(),
            self.base_digest().as_bytes(),
            self.version.source_blake3.as_bytes(),
            self.version.revision.as_bytes(),
        ] {
            key.update(&field.len().to_le_bytes());
            key.update(field);
        }
        for value in stamp {
            key.update(&value.to_le_bytes());
        }
        key.update(&page.to_le_bytes());
        key.update(&width.to_le_bytes());
        key.finalize()
    }

    pub const IMAGE_LIMIT: u64 = 64 * 1024 * 1024;

    pub fn import_image(&self, path: &Path) -> Result<String> {
        let source = storage::regular(path)?;
        let size = source.metadata()?.len();
        self.stage_image(std::io::BufReader::new(source), size)
    }

    pub fn import_image_bytes(&self, bytes: Vec<u8>) -> Result<String> {
        let size = bytes.len() as u64;
        self.stage_image(std::io::Cursor::new(bytes), size)
    }

    fn stage_image(&self, source: impl std::io::BufRead + Seek, size: u64) -> Result<String> {
        ensure!(
            size <= Self::IMAGE_LIMIT,
            "Choose an image smaller than 64 MiB"
        );
        let mut image = image::ImageReader::new(source).with_guessed_format()?;
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(128 * 1024 * 1024);
        limits.max_image_width = Some(12_000);
        limits.max_image_height = Some(12_000);
        image.limits(limits);
        let bytes = png(&image.decode()?)?;
        ensure!(
            bytes.len() as u64 <= Self::IMAGE_LIMIT,
            "The decoded PNG exceeds 64 MiB"
        );
        self.publish_png(&bytes)
    }

    pub fn preview(
        &self,
        library: &Path,
        page: u32,
        width: u32,
        block: Option<&str>,
    ) -> Result<Vec<u8>> {
        Ok(self.preview_with_info(library, page, width, block)?.png)
    }

    pub fn preview_with_info(
        &self,
        library: &Path,
        page: u32,
        width: u32,
        block: Option<&str>,
    ) -> Result<Preview> {
        self.preview_in_session(library, page, width, block, None)
    }

    pub fn preview_in_session(
        &self,
        library: &Path,
        page: u32,
        width: u32,
        block: Option<&str>,
        mut cache: Option<&mut PreviewCache>,
    ) -> Result<Preview> {
        // Take before validation. Only a successful request can restore the frame.
        let mut previous = cache.as_mut().and_then(|slot| slot.0.take());
        let index = page.checked_sub(1).context("Page numbers start at one")? as usize;
        let p = self
            .map
            .input
            .pages
            .get(index)
            .context("Page outside this PDF")?;
        let item = block
            .map(|id| {
                self.map
                    .blocks
                    .iter()
                    .find(|b| !b.removed && b.element.page == page && b.element.id == id)
                    .context("This page does not contain the selected block")
            })
            .transpose()?;
        ensure!(
            (100..=4096).contains(&width),
            "Use a preview width between 100 and 4096 pixels"
        );
        ensure!(
            p.width.is_finite() && p.height.is_finite() && p.width > 0. && p.height > 0.,
            "Invalid page dimensions"
        );
        let asset = item.and_then(|b| b.element.image_asset.as_ref());
        let owned;
        let frame = if let Some(asset) = asset {
            drop(previous.take());
            let bytes = self.asset_bytes(asset)?;
            let mut reader = image::ImageReader::with_format(
                std::io::Cursor::new(bytes),
                image::ImageFormat::Png,
            );
            let mut limits = image::Limits::default();
            limits.max_alloc = Some(128 * 1024 * 1024);
            limits.max_image_width = Some(12_000);
            limits.max_image_height = Some(12_000);
            reader.limits(limits);
            let original = reader.decode()?;
            owned = if original.width() <= width && original.height() <= 5500 {
                original
            } else {
                original.thumbnail(width, 5500)
            };
            &owned
        } else {
            let engine = parse::pdfium(library, None)?;
            let file = self.verified_source()?;
            let key = if cache.is_some() && item.is_some() && !sensitive(p) {
                file_stamp(&file).map(|stamp| self.frame_key(library, page, width, stamp))
            } else {
                None
            };
            previous = previous.filter(|entry| Some(entry.key) == key);
            if let Some(hit) = &previous {
                &hit.image
            } else {
                let monitor = key.and_then(|_| file.try_clone().ok());
                let pdf = engine.load_pdf_from_reader(file, None)?;
                let source = pdf.pages().get(i32::try_from(index)?)?;
                owned = source
                    .render_with_config(
                        &PdfRenderConfig::new()
                            .set_target_width(width as i32)
                            .set_maximum_height(5500),
                    )?
                    .as_image()?;
                let capacity = match &owned {
                    image::DynamicImage::ImageRgba8(buf) => buf.as_raw().capacity(),
                    image::DynamicImage::ImageRgb8(buf) => buf.as_raw().capacity(),
                    _ => usize::MAX,
                };
                if let Some(key) = key
                    && capacity <= 16 * 1024 * 1024 - std::mem::size_of::<PreviewCache>()
                    && let Some(stamp) = monitor.as_ref().and_then(file_stamp)
                    && key == self.frame_key(library, page, width, stamp)
                {
                    &previous.insert(CachedFrame { key, image: owned }).image
                } else {
                    &owned
                }
            }
        };
        let (frame_width_px, frame_height_px) = (frame.width(), frame.height());
        ensure!(frame_width_px > 0 && frame_height_px > 0, "Empty preview");
        let crop = match (item, asset) {
            (Some(b), None) if b.element.role == Role::Picture => {
                let rect = b.crop.unwrap_or(b.element.bbox);
                Some(
                    parse::crop_region_with_origin(frame, p.width, p.height, rect)
                        .context("Block lies outside the source")?,
                )
            }
            (Some(b), None) => text_source_bounds(p, b)
                .and_then(|rect| parse::crop_region_with_origin(frame, p.width, p.height, rect)),
            _ => None,
        };
        let whole_page_fallback = item.is_some() && asset.is_none() && crop.is_none();
        let (image, x_px, y_px) = crop
            .as_ref()
            .map_or((frame, 0, 0), |(image, x, y)| (image, *x, *y));
        let (width_px, height_px) = (image.width(), image.height());
        // PageInput and PDFium's frame are both in display orientation. Map
        // each axis separately after pixel rounding and the render height cap.
        let source_rect = asset.is_none().then(|| {
            let x = |px| (f64::from(px) / f64::from(frame_width_px) * f64::from(p.width)) as f32;
            let y = |px| (f64::from(px) / f64::from(frame_height_px) * f64::from(p.height)) as f32;
            librarian_core::layout::Rect::from_edges(
                x(x_px),
                y(y_px),
                x(x_px + width_px),
                y(y_px + height_px),
            )
        });
        let png = png(image)?;
        if let Some(slot) = cache {
            slot.0 = previous;
        }
        Ok(Preview {
            png,
            info: PreviewInfo {
                width_px,
                height_px,
                frame_width_px,
                frame_height_px,
                x_px,
                y_px,
                page_width_pt: p.width,
                page_height_pt: p.height,
                source_rect,
                whole_page_fallback,
            },
        })
    }

    /// Visible edited tables where source reference positions remain uncertain.
    pub fn uncertain_reference_pages(&self, edition: Edition) -> Vec<u32> {
        affected_pages(&self.map, edition, |b| {
            self.map.needs_table_reference_check(b)
        })
    }

    /// Source pages whose visible blocks descend from range-free ink edits.
    pub fn legacy_mark_pages(&self, edition: Edition) -> Vec<u32> {
        affected_pages(&self.map, edition, studio::Block::has_legacy_ink)
    }

    /// PDF page numbers with U+FFFD in active text or table cells.
    pub fn replacement_character_pages(&self, edition: Edition) -> Vec<u32> {
        replacement_character_pages(&self.map, edition)
    }

    /// Recompute from the active cells, never from a previous revision's findings.
    pub fn amount_review(&self) -> Vec<librarian_core::records::AmountReview> {
        librarian_core::records::amount_review(&self.map, None)
    }

    /// Recompute even for older projects without per-page recovery findings.
    pub fn recovery_pages(&self) -> RecoveryPages {
        let mut report = RecoveryPages::default();
        let input = &self.map.input;
        for (p, r) in input
            .pages
            .iter()
            .zip(librarian_core::layout::decoding::recovery_review(input))
        {
            let Some(r) = r else { continue };
            if let Some(gaps) = r.coverage {
                if !gaps.missing.is_empty() {
                    report.missing.push(p.number);
                }
                if !gaps.weak.is_empty() {
                    report.weak.push(p.number);
                }
            } else {
                report.unmeasured.push(p.number);
            }
        }
        report
    }

    /// Pages with at least one unread placement that still needs local OCR.
    /// A page-sized scan under an adequate text layer is tracked separately in the receipt.
    pub fn pending_ocr_pages(&self) -> Vec<u32> {
        self.map
            .input
            .pages
            .iter()
            .filter(|page| {
                page.raster_regions.iter().any(|r| {
                    r.status == librarian_core::layout::RasterStatus::Unread
                        && page.needs_reading(r.bbox)
                })
            })
            .map(|p| p.number)
            .collect()
    }

    fn text_coverage(&self, edition: Edition) -> serde_json::Value {
        let mut present = std::collections::BTreeSet::new();
        let mut pictures = Vec::new();
        for b in &self.map.blocks {
            if b.removed
                || !(b.visible()
                    || (edition == Edition::Transcript && b.layer == studio::Layer::Running))
            {
                continue;
            }
            let e = &b.element;
            if e.role == Role::Picture {
                pictures.push(&e.id);
            }
            if (e.role != Role::Picture && !e.text.trim().is_empty())
                || e.cells.iter().any(|c| !c.text.trim().is_empty())
            {
                present.insert(e.page);
            }
        }
        // Report presence, even for hidden items or missing geometry. A field
        // or annotation says nothing about its state or rendered appearance.
        use librarian_core::layout::OverlayKind;
        let mut widgets = Vec::new();
        let mut annotations = Vec::new();
        let mut signatures = Vec::new();
        let mut redactions = Vec::new();
        let mut incomplete = Vec::new();
        let mut unexamined = Vec::new();
        for page in &self.map.input.pages {
            let Some(survey) = &page.overlays else {
                unexamined.push(page.number);
                continue;
            };
            if !survey.complete {
                incomplete.push(page.number);
            }
            let mut field = false;
            let mut annotation = false;
            let mut signature = false;
            let mut redaction = false;
            for item in &survey.items {
                let is_field = item.kind.is_field();
                field |= is_field;
                annotation |= !is_field;
                signature |= item.kind == OverlayKind::Signature;
                redaction |= item.kind == OverlayKind::Redaction;
            }
            if field {
                widgets.push(page.number);
            }
            if annotation {
                annotations.push(page.number);
            }
            if signature {
                signatures.push(page.number);
            }
            if redaction {
                redactions.push(page.number);
            }
        }
        serde_json::json!({
            "pictures_omitted_from_text": pictures,
            "pages_without_text": self.map.coverage.iter().map(|c|c.page).filter(|n|!present.contains(n)).collect::<Vec<_>>(),
            "unexamined_raster_pages": self.map.coverage.iter().filter(|c|c.unexamined_regions>0).map(|c|c.page).collect::<Vec<_>>(),
            "pages_needing_ocr": self.pending_ocr_pages(),
            "recovery_pages": self.recovery_pages(),
            "amount_review": self.amount_review(),
            "replacement_character_pages": self.replacement_character_pages(edition),
            "legacy_mark_pages": self.legacy_mark_pages(edition),
            "uncertain_reference_pages": self.uncertain_reference_pages(edition),
            "form_widget_pages": widgets,
            "annotation_pages": annotations,
            "signature_field_pages": signatures,
            "redaction_annotation_pages": redactions,
            "redaction_word_overlap_pages": self.map.findings.iter().filter(|f| f.reason==studio::Reason::RedactionOverlap).map(|f|f.page).collect::<Vec<_>>(),
            "incomplete_redaction_check_pages": self.map.findings.iter().filter(|f| f.reason==studio::Reason::RedactionCheckIncomplete).map(|f|f.page).collect::<Vec<_>>(),
            "blank_text_previews": self.map.input.pages.iter().filter(|p| p.blank_text_preview).map(|p|p.number).collect::<Vec<_>>(),
            "print_checks": self.map.input.print_checks(),
            "incomplete_overlay_pages": incomplete,
            "unexamined_overlay_pages": unexamined
        })
    }

    /// Review before release. Raw projects, interactive views and acknowledged
    /// working copies can all contain sensitive or visually covered text.
    pub fn sensitive_pages(&self) -> Vec<u32> {
        self.map
            .input
            .pages
            .iter()
            .filter(|p| sensitive(p))
            .map(|p| p.number)
            .collect()
    }

    /// Private project advisories, separate from reading conflicts.
    pub fn publication_holds(&self) -> Vec<PublicationHold> {
        publication_holds(&self.map.input.pages)
    }

    pub fn check_publication(&self, sensitive_copy: bool) -> Result<()> {
        self.check_publication_at(None, sensitive_copy, |_| Ok(()))
    }

    pub fn check_publication_at(
        &self,
        library: Option<&Path>,
        sensitive_copy: bool,
        tick: impl FnMut(u32) -> Result<()>,
    ) -> Result<()> {
        self.check_publication_policy(sensitive_copy)?;
        self.check_layers(library, tick)
    }

    /// Apply the same checks as publication before requesting a service or reread.
    pub fn check_publication_with_progress(
        &self,
        library: Option<&Path>,
        sensitive_copy: bool,
        progress: impl FnMut(PublicationStep) -> Result<()>,
    ) -> Result<()> {
        self.check_publication_policy(sensitive_copy)?;
        self.publication_checks(library, progress).map(|_| ())
    }

    pub(super) fn check_publication_policy(&self, sensitive_copy: bool) -> Result<()> {
        self.check_readings()?;
        if !sensitive_copy {
            let pages = self.sensitive_pages();
            if let Some(page) = self
                .map
                .input
                .pages
                .iter()
                .find(|page| page.blank_text_preview)
            {
                anyhow::bail!(
                    "Page {} has a text layer but its preview was blank. Publishing can expose words that are invisible in the PDF. Check the original in another local viewer. Review all flagged pages in studio inspect before making an internal copy with studio export --sensitive-copy.",
                    page.number
                );
            }
            ensure!(
                pages.is_empty(),
                "Review {} page(s) for redaction marks, covered text or missing annotation checks. Affected pages include {:?}. Outputs can reveal hidden material. For an internal working copy only, repeat with --sensitive-copy.",
                pages.len(),
                &pages[..pages.len().min(10)]
            );
        }
        Ok(())
    }

    /// Derive a reading copy from this revision. None skips image publication.
    pub fn publish(
        &self,
        library: Option<&Path>,
        out: &Path,
        edition: Edition,
        reuse_page: bool,
        sensitive_copy: bool,
    ) -> Result<usize> {
        self.export_with(
            library,
            out,
            ExportOptions {
                edition,
                reuse_page,
                sensitive_copy,
                text_only: library.is_none(),
            },
            None,
            &mut super::proof::Meter::start(),
            |_| Ok(()),
        )
        .map(|saved| saved.images)
    }

    /// Use the supplied PDF engine for source checks even for a text-only edition.
    pub fn publish_with_progress(
        &self,
        library: &Path,
        out: &Path,
        options: ExportOptions,
        progress: impl FnMut(PublicationStep) -> Result<()>,
    ) -> Result<usize> {
        self.publish_edition(library, out, options, progress)
            .map(|saved| saved.images)
    }

    /// Return the receipt digest without reopening a mutable output path.
    pub fn publish_edition(
        &self,
        library: &Path,
        out: &Path,
        options: ExportOptions,
        progress: impl FnMut(PublicationStep) -> Result<()>,
    ) -> Result<PublishedEdition> {
        self.export_with(
            Some(library),
            out,
            options,
            None,
            &mut super::proof::Meter::start(),
            progress,
        )
    }

    pub fn export(&self, library: &Path, out: &Path, edition: Edition) -> Result<usize> {
        self.export_caching(library, out, edition, true)
    }

    pub fn export_caching(
        &self,
        library: &Path,
        out: &Path,
        edition: Edition,
        reuse_page: bool,
    ) -> Result<usize> {
        self.publish(Some(library), out, edition, reuse_page, false)
    }

    /// Structural Markdown, without image assets. Embedded OCR still requires PDFium.
    pub fn export_text(&self, out: &Path, edition: Edition) -> Result<()> {
        self.publish(None, out, edition, false, false)?;
        Ok(())
    }

    pub(super) fn export_with(
        &self,
        library: Option<&Path>,
        out: &Path,
        options: ExportOptions,
        proof: Option<ReviewFiles<'_>>,
        meter: &mut super::proof::Meter,
        mut progress: impl FnMut(PublicationStep) -> Result<()>,
    ) -> Result<PublishedEdition> {
        let ExportOptions {
            edition,
            reuse_page,
            sensitive_copy,
            text_only,
        } = options;
        self.check_publication_with_progress(library, sensitive_copy, &mut progress)?;
        meter.stages.source_check = meter.clock.lap();
        let library = library.filter(|_| !text_only);
        let stage = storage::stage(out)?;
        let dir = stage.path();
        let assets = dir.join("assets");
        let mut paths = HashMap::new();
        let mut derivatives = std::collections::BTreeMap::new();
        let mut blank = std::collections::BTreeSet::new();
        let mut symbols = std::collections::BTreeMap::new();
        let mut cell_paths = HashMap::new();
        let mut published = Vec::new();
        if edition == Edition::Reading && library.is_some() {
            for b in self
                .map
                .blocks
                .iter()
                .filter(|b| b.visible() && b.element.role == Role::Table)
            {
                super::host::check()?;
                let page = &self.map.input.pages[b.element.page as usize - 1];
                let cells = studio::table_art::symbols(page, b);
                if !cells.is_empty() {
                    symbols.insert(b.element.id.as_str(), cells);
                }
            }
        }
        let mut pictures = self
            .map
            .blocks
            .iter()
            .filter(|b| {
                b.visible()
                    && (b.element.role == Role::Picture
                        || symbols.contains_key(b.element.id.as_str()))
            })
            .peekable();
        if let Some(library) = library
            && pictures.peek().is_some()
        {
            fs::create_dir(&assets)?;
            let engine = std::cell::OnceCell::new();
            let captions = super::captions::Captions::new(&self.map.blocks);
            let mut crop_counts = HashMap::<u32, CropPlan>::new();
            let mut regions = 0;
            let mut runs = std::collections::VecDeque::new();
            for b in pictures.clone() {
                super::host::check()?;
                let e = &b.element;
                let count = symbols
                    .get(e.id.as_str())
                    .map_or(usize::from(e.image_asset.is_none()), Vec::len);
                let plan = crop_counts.entry(e.page).or_default();
                plan.regions += count;
                if self.parallel_images && reuse_page && count > 0 && runs.back() != Some(&e.page) {
                    runs.push_back(e.page);
                    // A caption check can require pixels below the source
                    // rectangle. This forces a whole page even for a single
                    // picture. Never move a possible direct crop to a worker.
                    if plan.regions == 1
                        && e.role == Role::Picture
                        && let Some(crop) = b.crop
                    {
                        let page = &self.map.input.pages[e.page as usize - 1];
                        plan.needs_page = (crop.x <= 0.
                            && crop.y <= 0.
                            && crop.right() >= page.width
                            && crop.bottom() >= page.height)
                            || (edition == Edition::Reading
                                && b.uses_automatic_crop()
                                && captions
                                    .content(b, page, crop)
                                    .is_some_and(|c| c.needs_context()));
                    }
                }
                regions += symbols.get(e.id.as_str()).map_or(1, Vec::len);
            }
            // The serial path continues to stream. The two renderers must
            // see exactly the same verified, bounded source bytes.
            let opened = std::time::Instant::now();
            let snapshot = if runs
                .iter()
                .skip(1)
                .any(|&n| !may_use_window(self, n, &crop_counts))
            {
                self.ink_snapshot()?
            } else {
                None
            };
            let ahead = match &snapshot {
                Some(bytes) => Some(Ahead {
                    helper: super::layers::worker::Images::start(
                        library,
                        std::sync::Arc::clone(bytes),
                    )?,
                    runs,
                }),
                None => None,
            };
            let source_path = self.dir.join("source.pdf");
            let mut pages = Pages {
                source_path: &source_path,
                crop_counts,
                ahead,
                source: snapshot.as_ref().map(|bytes| bytes.as_slice()),
                work: super::proof::ImageWork {
                    crop_us: opened.elapsed().as_micros(),
                    ..Default::default()
                },
                engine: &engine,
                library,
                document: None,
                current: None,
                reuse_page,
            };
            let mut region = 0;
            let mut next_region = || -> Result<()> {
                super::host::check()?;
                region += 1;
                progress(PublicationStep::Images { region, regions })
            };
            let installation = storage::write_assets(
                &stage,
                self.parallel_images && regions > 1,
                |write| {
                    for b in pictures {
                        let e = &b.element;
                        if let Some(cells) = symbols.get(e.id.as_str()) {
                            for &studio::table_art::Symbol { row, col, crop } in cells {
                                next_region()?;
                                let started = std::time::Instant::now();
                                let area = pages.crop(self, e.page, crop, None)?;
                                pages.work.crop_us += started.elapsed().as_micros();
                                let started = std::time::Instant::now();
                                let plate = Render {
                                    trim: None,
                                    inspect: true,
                                }
                                .encode(area)?;
                                pages.work.encode_us += started.elapsed().as_micros();
                                if plate.detail.likely_blank {
                                    continue;
                                }
                                let name = format!("{}.cell.{row}.{col}.png", e.id);
                                write(&assets.join(&name), &plate.bytes)?;
                                let path = format!("assets/{name}");
                                published.push(serde_json::json!({"block":e.id,"page":e.page,"row":row,"col":col,"path":path,"crop":crop,"png_blake3":plate.detail.png_blake3}));
                                cell_paths.insert((e.id.as_str(), row, col), path);
                            }
                            continue;
                        }
                        next_region()?;
                        let bytes = if let Some(hash) = &e.image_asset {
                            self.asset_bytes(hash)?
                        } else {
                            let page = &self.map.input.pages[e.page as usize - 1];
                            let crop = b.crop.context("Missing image source rectangle")?;
                            let reading = edition == Edition::Reading && b.uses_automatic_crop();
                            let mut render = Render {
                                trim: if reading {
                                    captions.content(b, page, crop)
                                } else {
                                    None
                                },
                                inspect: reading
                                    && e.text.is_empty()
                                    && page.words.is_empty()
                                    && crop.area() >= page.width * page.height * 0.95,
                            };
                            let started = std::time::Instant::now();
                            let area = pages
                                .crop(self, e.page, crop, render.trim.as_mut())
                                .map_err(|error| {
                                    // A stopped renderer says nothing about the validity of the crop.
                                    if matches!(
                                        error.downcast_ref::<super::JobIssue>(),
                                        Some(
                                            super::JobIssue::Cancelled(_)
                                                | super::JobIssue::Progress
                                        )
                                    ) {
                                        error
                                    } else {
                                        error.context(format!(
                                            "Check the source crop on block {}",
                                            e.id
                                        ))
                                    }
                                })?;
                            pages.work.crop_us += started.elapsed().as_micros();
                            let started = std::time::Instant::now();
                            let plate = render.encode(area)?;
                            pages.work.encode_us += started.elapsed().as_micros();
                            if plate.detail.likely_blank {
                                blank.insert(e.id.as_str());
                            }
                            derivatives.insert(e.id.as_str(), plate.detail);
                            plate.bytes
                        };
                        let name = format!("{}.png", e.id);
                        write(&assets.join(&name), &bytes)?;
                        paths.insert(e.id.as_str(), format!("assets/{name}"));
                    }
                    Ok(())
                },
            )?;
            pages.work.install_us = installation;
            if let Some(queue) = pages.ahead.take() {
                queue.finish()?;
                self.verified_source()?;
            }
            if let Some(document) = pages.document {
                document.finish()?;
            }
            meter.images = pages.work;
        }
        meter.stages.illustrations = meter.clock.lap();
        super::host::check()?;
        progress(PublicationStep::Saving)?;
        let include = |b: &studio::Block| !blank.contains(b.element.id.as_str());
        let text = studio::text_markdown(&self.map, edition, include);
        storage::member(&stage, &dir.join("text.md"), text.as_bytes())?;
        let image_count = paths.len() + cell_paths.len();
        let mut receipt = serde_json::json!({"source_blake3":self.version.source_blake3,"revision":self.version.revision,
            "sequence":self.version.sequence,"images":image_count,"text_blake3":blake3::hash(text.as_bytes()).to_hex().to_string()});
        if library.is_some() {
            if !published.is_empty() {
                receipt["table_symbols"] = serde_json::to_value(published)?;
            }
            let md = studio::markdown_with_cells(
                &self.map,
                edition,
                |b| paths.get(b.element.id.as_str()).cloned(),
                include,
                |b, row, col| cell_paths.get(&(b.element.id.as_str(), row, col)).cloned(),
            );
            storage::member(&stage, &dir.join("edition.md"), md.as_bytes())?;
            receipt["markdown_blake3"] = blake3::hash(md.as_bytes()).to_hex().to_string().into();
        }
        if edition == Edition::Reading {
            receipt["line_end_hyphens_removed"] =
                serde_json::to_value(studio::line_joins(&self.map))?;
        }
        receipt["hyphen_changes"] =
            serde_json::to_value(studio::hyphen_changes(&self.map, edition, include))?;
        receipt["coverage"] = self.text_coverage(edition);
        receipt["sensitive_copy"] = sensitive_copy.into();
        receipt["coverage"]["sensitive_pages"] = serde_json::to_value(self.sensitive_pages())?;
        if edition == Edition::Reading && !derivatives.is_empty() {
            receipt["source_crop_method"] = serde_json::json!("linked-paper-v2");
        }
        receipt["source_crops"] = serde_json::to_value(&derivatives)?;
        receipt["likely_blank_images_retained_in_assets"] = serde_json::to_value(&blank)?;
        receipt["edition"] = if edition == Edition::Transcript {
            "transcript"
        } else {
            "reading"
        }
        .into();
        let expected_marks = proof.as_ref().map(|r| r.mark_revision);
        let parent = proof.as_ref().and_then(|r| r.parent);
        if let Some(snapshot) = parent {
            receipt["parent_revision"] = snapshot.version.revision.clone().into();
        }
        if let Some(ReviewFiles {
            parent: _,
            mark_revision,
            audit,
            patch,
            page,
            recommended,
        }) = proof
        {
            receipt["mark_revision"] = mark_revision.into();
            receipt["base_revision"] = self.version.revision.clone().into();
            receipt["proposed_changes"] = recommended.into();
            receipt["review_ranges"] = true.into();
            receipt["selection_scope"] = "all".into();
            receipt["applied_to_project"] = false.into();
            receipt["model_page"] = serde_json::json!(page);
            ensure!(
                audit.len() as u64 <= super::review::REVIEW_LIMIT,
                "Review exceeds the supported size. Clean a smaller selection"
            );
            storage::member(&stage, &dir.join("review.json"), audit)?;
            storage::member(&stage, &dir.join("changes.patch.json"), patch)?;
            receipt["review_blake3"] = blake3::hash(audit).to_hex().to_string().into();
            receipt["patch_blake3"] = blake3::hash(patch).to_hex().to_string().into();
        }
        meter.stages.writing = meter.clock.lap();
        super::verify::inventory(dir, &mut receipt, self.base_digest())?;
        meter.stages.inventory = meter.clock.lap();
        let receipt = serde_json::to_vec_pretty(&receipt)?;
        ensure!(
            receipt.len() as u64 <= super::review::RECEIPT_LIMIT,
            "Edition receipt exceeds the supported size"
        );
        let receipt_blake3 = blake3::hash(&receipt).to_hex().to_string();
        storage::seal(&stage, "receipt.json", &receipt, assets.is_dir())?;
        // Always lock the parent before the child. Release both after the
        // final directory rename. Neither lock spans OCR or inference.
        let _parent = match (parent, expected_marks) {
            (Some(parent), Some(expected)) => Some(parent.lock(expected)?),
            _ => None,
        };
        // Keep the last bookmark check and publication under the same lock.
        // An operator can verify a word while the model is still running.
        self.with_current(false, || {
            if let Some(expected) = expected_marks {
                ensure!(
                    self.marks_for(&[])?.1 == expected,
                    "Review marks changed. Run cleanup again."
                );
            }
            storage::finish(stage, out)
        })?;
        meter.stages.commit = meter.clock.lap();
        Ok(PublishedEdition {
            images: image_count,
            receipt_blake3,
        })
    }
}
