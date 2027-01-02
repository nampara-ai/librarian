//! Fast deterministic parsing: crack the file, extract positioned words with
//! font evidence plus everything drawn on the page, and rebuild layout without
//! model calls.
#[cfg(feature = "chart-evidence")]
pub(crate) mod chart_scene;
mod clip;
mod color_boxes;
pub(crate) mod contrast;
mod currency;
mod decoding;
mod face;
mod facsimile;
mod figures;
mod forms;
mod frames;
mod glyphs;
mod grouping;
mod headings;
mod identifiers;
mod illustrations;
mod ink;
mod layers;
mod leftward;
mod level;
mod mathematics;
mod mixed;
mod operators;
mod overprint;
mod paint;

/// Only a typed, inconclusive check qualifies. Never inspect an
/// exception's wording to decide whether to retain the private PDF.
pub(crate) fn inconclusive_cover(error: &anyhow::Error) -> bool {
    error.is::<paint::Inconclusive>()
        || error.is::<paint::NoInk>()
        || matches!(
            error.downcast_ref::<crate::studio::JobIssue>(),
            Some(crate::studio::JobIssue::CoverBudget(_))
        )
}
mod pale_overlap;
mod pictures;
mod proof;
pub(crate) mod raster;
mod redlines;
mod refinement;
mod residual;
mod residue;
mod reverse_ink;
mod rows;
mod sampling;
mod scans;
mod shapes;
mod sheets;
pub(crate) use decoding::{protected as retains_native_word, studio_candidates};
pub(crate) use sheets::whole as recover_mapping;
mod spacing;
mod strokes;
mod supplementary;
pub(crate) mod symbols;
mod tabular;
mod transcript;
pub(crate) mod usage;
pub(crate) use forms::check_source_annotations;
pub(crate) use frames::tiff_frames;
pub use frames::{FrameGeometry, ImageLocations, image_locations};
pub(crate) use layers::confirm as confirm_optical;
pub(crate) use pictures::{
    MAX_HEIGHT as IMAGE_HEIGHT, PageWindows, crop_pixels, crop_region, crop_region_with_origin,
    render_page, render_target, target_width as image_width, try_render_crop,
};
pub(crate) use refinement::{structure_for_studio, structure_skip};
pub(crate) use scans::{read_page_from_ink, recognize as read_visible_sheet};

use crate::{
    hands::Stock,
    inference,
    structure::{Structure, transcripts},
};
use anyhow::{Context, Result, bail};
use librarian_core::layout::{
    self, Document, DocumentInput, Exclusion, Font, Link, Marks, Origin, OutlineItem, PageInput,
    Rect, ScriptRun, Word,
};
pub use pdfium_render::prelude::Pdfium;
use pdfium_render::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct Timing {
    pub open_ms: f64,
    pub extract_ms: f64,
    pub layout_ms: f64,
}

pub struct Parsed {
    pub input: DocumentInput,
    pub document: Document,
    /// Pages read by local OCR, one-based.
    pub ocr_pages: Vec<u32>,
    /// One-based pages rebuilt entirely from a fresh rendering.
    pub scanned_layers: Vec<u32>,
    /// One-based pages whose trial OCR did not replace damaged native text.
    pub mapping_retained: Vec<u32>,
    /// One-based pages with known work skipped during requested OCR.
    /// They may still have native text or other successful readings.
    pub unread_pages: Vec<u32>,
    pub structure_pages: Vec<u32>,
    /// Distinct pages on which each local reader was invoked.
    pub engines: std::collections::BTreeMap<String, u32>,
    pub timing: Timing,
}

/// Resolve the same PDFium file for loading and checkpoint identity.
pub fn pdfium_engine(library_root: &Path) -> Result<PathBuf> {
    crate::studio::bundled_asset(
        &crate::studio::engines_path(library_root)?,
        "pdfium",
        &Pdfium::pdfium_platform_library_name().to_string_lossy(),
    )
}

/// Bind PDFium: an explicit library path, the managed engine folder, or the
/// engines folder bundled beside the executable.
pub fn pdfium(library_root: &Path, explicit: Option<&Path>) -> Result<Pdfium> {
    let path: PathBuf = match explicit {
        Some(path) => path.to_owned(),
        None => pdfium_engine(library_root)?,
    };
    crate::assets::bind_pdfium(&path)
        .with_context(|| format!("Cannot load PDFium from {}", path.display()))
}

pub fn supported(path: &Path) -> bool {
    crate::extract::format(path) == "pdf"
}

/// The local engine that reads raster regions, including on mixed pages.
pub enum Reader {
    Paddle(Box<crate::ocr::Paddle>),
    /// The Tesseract program on PATH, with the configured language.
    Tesseract(String),
}

impl Reader {
    /// The engine to use: the bundled one when its files are installed in the
    /// workspace, otherwise Tesseract when the program is installed. `prefer`
    /// is `paddle` or `tesseract`; any other value means no reading.
    pub fn find(library_root: &Path, prefer: &str, language: &str) -> Option<Self> {
        let tesseract = || {
            crate::ocr::tesseract_languages()
                .ok()
                .filter(|languages| crate::ocr::tesseract_language(language, languages).is_ok())
                // Retain the configured spelling for reader cache identity.
                .map(|_| Reader::Tesseract(language.to_owned()))
        };
        match prefer {
            "paddle" => crate::ocr::Paddle::load(&library_root.join("engines"))
                .ok()
                .map(|engine| Reader::Paddle(Box::new(engine)))
                .or_else(tesseract),
            "tesseract" => tesseract(),
            _ => None,
        }
    }
    /// A missing bundled reader permits the configured system fallback. A
    /// declared installation that failed validation must surface its error
    /// to the file's caller, including in a batch with no output directory.
    pub fn for_batch(library_root: &Path, language: &str) -> Result<Option<Self>> {
        let engines = library_root.join("engines");
        if !crate::assets::missing(&engines, &["onnxruntime", "det", "rec"]).is_empty() {
            return Ok(Self::find(library_root, "tesseract", language));
        }
        let engine = crate::ocr::Paddle::load(&engines).context(
            "Cannot load the installed Paddle OCR reader. Repair or reimport the engine files.",
        )?;
        Ok(Some(Self::Paddle(Box::new(engine))))
    }

    pub fn enable_multilingual(&mut self) -> Result<()> {
        let Reader::Paddle(engine) = self else {
            anyhow::bail!("Multilingual OCR requires the bundled Paddle engine")
        };
        crate::ocr::recovery::check()?;
        engine.multilingual = true;
        Ok(())
    }
    pub fn consult(&mut self, vision: crate::ocr::Vision) -> Result<()> {
        match self {
            Reader::Paddle(engine) => engine.consult(vision),
            Reader::Tesseract(_) => anyhow::bail!(
                "Careful reading needs the bundled OCR engine; run librarian engines install --careful"
            ),
        }
        Ok(())
    }

    pub fn name(&self) -> &'static str {
        match self {
            Reader::Paddle(_) => "the bundled OCR engine",
            Reader::Tesseract(_) => "Tesseract",
        }
    }
}

impl ReadRaster for Box<dyn ReadRaster + Send> {
    fn inspect_missing_lines(&self) -> bool {
        // Paired scans assign the first page to the boxed companion.
        // Preserve that reader's policy for isolated line checks.
        (**self).inspect_missing_lines()
    }

    fn local_probe(&mut self) -> Option<&mut crate::ocr::Paddle> {
        (**self).local_probe()
    }
    fn multilingual(&self) -> bool {
        (**self).multilingual()
    }

    fn observe(&mut self, image: &image::DynamicImage) -> Result<crate::ocr::Observation> {
        (**self).observe(image)
    }
}

type Recruit = Box<dyn Fn(usize) -> Result<Box<dyn ReadRaster + Send>> + Send + Sync>;

enum Hand<'a> {
    Lent(&'a mut (dyn ReadRaster + Send)),
    Own(Box<dyn ReadRaster + Send>),
}

impl Hand<'_> {
    fn reader(&mut self) -> &mut (dyn ReadRaster + Send) {
        match self {
            Hand::Lent(reader) => *reader,
            Hand::Own(reader) => &mut **reader,
        }
    }
}

pub(crate) trait ReadRaster {
    /// Opt in to isolated line checks after a full-page observation.
    fn inspect_missing_lines(&self) -> bool {
        false
    }
    fn local_probe(&mut self) -> Option<&mut crate::ocr::Paddle> {
        None
    }
    fn multilingual(&self) -> bool {
        false
    }

    fn crew(&mut self) -> Option<(Recruit, &mut (dyn ReadRaster + Send))> {
        None
    }

    /// A second reader with the same settings for whole-page scanning.
    /// Engines with shared state remain on the PDF thread.
    fn companion(&mut self) -> Result<Option<Box<dyn ReadRaster + Send>>> {
        Ok(None)
    }

    fn observe(&mut self, image: &image::DynamicImage) -> Result<crate::ocr::Observation>;
    fn read(&mut self, image: &image::DynamicImage) -> Result<Vec<crate::ocr::OcrWord>> {
        Ok(self.observe(image)?.words)
    }
}

impl ReadRaster for Reader {
    fn local_probe(&mut self) -> Option<&mut crate::ocr::Paddle> {
        match self {
            Reader::Paddle(engine) => Some(engine),
            Reader::Tesseract(_) => None,
        }
    }
    fn multilingual(&self) -> bool {
        matches!(self, Reader::Paddle(engine) if engine.multilingual)
    }

    fn crew(&mut self) -> Option<(Recruit, &mut (dyn ReadRaster + Send))> {
        let recruit: Recruit = match self {
            Reader::Paddle(engine) => {
                let multilingual = engine.multilingual;
                let engines = engine.engines().to_owned();
                // If a Careful reader cannot be duplicated, keep this job
                // on the original reader. A parallel hand must never
                // silently drop the requested consultation.
                let vision = engine
                    .vision()
                    .map(crate::ocr::Vision::again)
                    .transpose()
                    .ok()?;
                Box::new(move |threads| {
                    let mut engine = crate::ocr::Paddle::staffed(&engines, threads)?;
                    engine.multilingual = multilingual;
                    if let Some(vision) = &vision {
                        engine.consult(vision.again()?);
                    }
                    Ok(Box::new(Reader::Paddle(Box::new(engine))))
                })
            }
            Reader::Tesseract(language) => {
                let language = language.clone();
                Box::new(move |_| Ok(Box::new(Reader::Tesseract(language.clone()))))
            }
        };
        Some((recruit, self))
    }

    fn observe(&mut self, image: &image::DynamicImage) -> Result<crate::ocr::Observation> {
        match self {
            Reader::Paddle(engine) => {
                let mut primary = engine.observe(image, || Ok(()))?.1;
                if engine.multilingual {
                    crate::ocr::recovery::refine(image, &mut primary);
                }
                Ok(primary)
            }
            Reader::Tesseract(language) => {
                let file = tempfile::Builder::new().suffix(".png").tempfile()?;
                image.save_with_format(file.path(), image::ImageFormat::Png)?;
                crate::ocr::tesseract_words(file.path(), language).map(Into::into)
            }
        }
    }
}

pub(crate) fn ocr_font(fonts: &mut Vec<Font>) -> u32 {
    let font = fonts.len() as u32;
    fonts.push(Font {
        name: "ocr".into(),
        ..Default::default()
    });
    font
}

pub(crate) fn ocr_faces(fonts: &mut Vec<Font>) -> u32 {
    let font = fonts.len() as u32;
    fonts.extend(ink::faces());
    font
}

pub(crate) fn raster_document(
    image: &image::DynamicImage,
    format: &str,
    asset: &str,
    reader: Option<&mut Reader>,
) -> Result<(DocumentInput, Document)> {
    let mut input = DocumentInput {
        format: format.into(),
        ..Default::default()
    };
    let font = ocr_font(&mut input.fonts);
    let (width, height) = (image.width() as f32, image.height() as f32);
    let bbox = Rect::new(0., 0., width, height);
    let mut page = PageInput {
        number: 1,
        width,
        height,
        images: vec![bbox],
        ..Default::default()
    };
    // Keep source-pixel coordinates in the map. Bound OCR work on very large
    // images and enlarge low-resolution type for the recognizer.
    let longest = width.max(height);
    let scale = (2400. / longest).min(2.);
    let resized = image.resize_exact(
        (width * scale).round().max(1.) as u32,
        (height * scale).round().max(1.) as u32,
        image::imageops::FilterType::Triangle,
    );
    raster::read_region(&mut page, bbox, Some(&resized), reader, font, false, |_| {
        Ok(Some(asset.to_owned()))
    })?;
    input.pages.push(page);
    let document = reconstruct(&input)?;
    Ok((input, document))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Routed,
    Every,
}

pub struct Modelled {
    engines: PathBuf,
    readers: Stock<Structure>,
    scope: Scope,
    vision: Option<crate::ocr::Vision>,
}

fn structure_image(source: &PdfPage<'_>, width: f32) -> Result<image::DynamicImage> {
    let config = PdfRenderConfig::new()
        .set_target_width((width * 2.0).clamp(200.0, 3000.0) as i32)
        .set_maximum_height(4200);
    Ok(source.render_with_config(&config)?.as_image()?)
}

fn measured_tables(document: &Document, number: u32) -> Vec<Rect> {
    document
        .elements
        .iter()
        .filter(|e| {
            e.page == number && e.evidence == layout::Evidence::Layout && e.tabulates_figures()
        })
        .map(|e| e.bbox)
        .collect()
}

impl Modelled {
    pub fn load(engines: PathBuf, scope: Scope) -> Result<Self> {
        let ready = Structure::load(&engines, inference::threads())?;
        Ok(Self::with_reader(engines, scope, ready))
    }

    /// Check the installed models eagerly and defer unused table sessions
    /// in a per-document CLI worker. Setup still uses the full load path.
    pub fn for_batch(engines: PathBuf, scope: Scope) -> Result<Self> {
        let ready = Structure::for_pages(&engines, inference::threads())?;
        Ok(Self::with_reader(engines, scope, ready))
    }

    fn with_reader(engines: PathBuf, scope: Scope, ready: Structure) -> Self {
        let readers = Stock::default();
        readers.put(ready);
        Self {
            engines,
            readers,
            scope,
            vision: None,
        }
    }

    pub fn consult(&mut self, vision: crate::ocr::Vision) {
        self.vision = Some(vision);
    }

    fn transcribe(
        &self,
        usage: &usage::Usage,
        pdf: &PdfDocument<'_>,
        input: &mut DocumentInput,
        tilts: &HashMap<usize, f32>,
        progress: &mut impl FnMut(usize, usize) -> Result<()>,
    ) -> Result<()> {
        let Some(vision) = &self.vision else {
            return Ok(());
        };
        let total = input.pages.len();
        for (index, page) in input.pages.iter_mut().enumerate() {
            let strips = transcripts::strips(page);
            if strips.is_empty() {
                continue;
            }
            progress(index, total)?;
            let config = PdfRenderConfig::new().set_target_width(transcripts::width(page));
            let source = pdf.pages().get(index as i32)?;
            let drawn = source.render_with_config(&config);
            let mut image = drawn
                .and_then(|bitmap| bitmap.as_image())
                .with_context(|| {
                    format!(
                        "Cannot render page {} for careful table reading",
                        page.number
                    )
                })?;
            if let Some(&degrees) = tilts.get(&index) {
                image = level::straightened(&image, degrees);
            }
            usage.on_page(page.number, || {
                transcripts::read(vision, page, &image, strips)
            })?;
        }
        Ok(())
    }

    fn wants(&self, page: &PageInput, document: &Document) -> bool {
        self.scope == Scope::Every
            || !page.images.is_empty()
            || document
                .elements
                .iter()
                .any(|e| e.page == page.number && e.role == layout::Role::Table)
    }

    fn read(
        &mut self,
        usage: &usage::Usage,
        pdf: &PdfDocument<'_>,
        input: &mut DocumentInput,
        document: &Document,
        tilts: &HashMap<usize, f32>,
        progress: &mut impl FnMut(usize, usize) -> Result<()>,
    ) -> Result<Vec<u32>> {
        let total = input.pages.len();
        let mut wanted: Vec<(usize, &mut PageInput)> = input.pages.iter_mut().enumerate().collect();
        wanted.retain(|(_, page)| {
            let sideways = page.words.iter().filter(|w| w.quarter_turns != 0).count();
            !page.words.is_empty() && sideways * 2 <= page.words.len() && self.wants(page, document)
        });
        let count = wanted.len();
        let jobs = wanted.into_iter().map(|(index, page)| {
            progress(index, total)?;
            let source = pdf.pages().get(index as i32)?;
            // The route has already selected this page. Skipping it would
            // certify an incomplete structure pass as eligible for reuse.
            let mut image = structure_image(&source, page.width).with_context(|| {
                format!("Cannot render page {} for structure analysis", page.number)
            })?;
            if let Some(&degrees) = tilts.get(&index) {
                image = level::straightened(&image, degrees);
            }
            let measured = measured_tables(document, page.number);
            Ok(Some((page, image, measured)))
        });
        self.readers.share(
            jobs,
            || {
                let threads = inference::threads();
                let share = threads / inference::hands().clamp(1, count.max(1));
                Structure::for_pages(&self.engines, share)
            },
            |reader, (page, image, measured)| {
                usage.on_page(page.number, || reader.read(&image, page, &measured))?;
                Ok(page.number)
            },
        )
    }
}

pub struct Engines<'a, R = Reader> {
    pub reader: Option<&'a mut R>,
    pub modelled: Option<&'a mut Modelled>,
    pub drawing: Option<&'a mut dyn FnMut(bool)>,
}

impl<R> Default for Engines<'_, R> {
    fn default() -> Self {
        Self {
            reader: None,
            modelled: None,
            drawing: None,
        }
    }
}

pub fn parse(pdfium: &Pdfium, path: &Path) -> Result<Parsed> {
    parse_retaining(pdfium, path, Engines::default(), None, |_, _| Ok(()))
}

type SaveCrop<'a> = &'a mut dyn FnMut(&image::DynamicImage) -> Result<String>;

pub fn drawn(path: &Path) -> bool {
    supported(path) || frames::FORMATS.contains(&crate::extract::format(path).as_str())
}

pub fn readable(path: &Path) -> bool {
    drawn(path) || crate::office::supported(&crate::extract::format(path))
}

fn office(path: &Path) -> Result<Parsed> {
    let started = Instant::now();
    let document =
        crate::office::parse(path).with_context(|| format!("Cannot open {}", path.display()))?;
    Ok(Parsed {
        input: DocumentInput {
            format: document.format.clone(),
            ..Default::default()
        },
        document,
        ocr_pages: Vec::new(),
        scanned_layers: Vec::new(),
        mapping_retained: Vec::new(),
        unread_pages: Vec::new(),
        structure_pages: Vec::new(),
        engines: Default::default(),
        timing: Timing {
            extract_ms: started.elapsed().as_secs_f64() * 1e3,
            ..Default::default()
        },
    })
}

pub fn parse_file(
    pdfium: impl FnOnce() -> Result<Pdfium>,
    path: &Path,
    engines: Engines<'_>,
    progress: impl FnMut(usize, usize) -> Result<()>,
) -> Result<Parsed> {
    parse_file_with_routing(pdfium, path, engines, false, progress)
}

/// Selective OCR leaves small illustrations on text-rich sheets for review.
pub fn parse_file_with_routing(
    pdfium: impl FnOnce() -> Result<Pdfium>,
    path: &Path,
    engines: Engines<'_>,
    selective: bool,
    progress: impl FnMut(usize, usize) -> Result<()>,
) -> Result<Parsed> {
    let ocr = if selective {
        Some(OcrSelection::Selective)
    } else {
        engines.reader.is_some().then_some(OcrSelection::All)
    };
    parse_file_with_coverage(pdfium, path, engines, ocr, progress)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum OcrSelection {
    All,
    Selective,
    /// Standard reading except on image pages with fully invisible text.
    ScanLayers,
}

/// Keep the operator's requested pass separate from the available engines.
/// This also handles a reduced retry, in which no engines are supplied.
pub fn parse_file_with_coverage(
    pdfium: impl FnOnce() -> Result<Pdfium>,
    path: &Path,
    engines: Engines<'_>,
    ocr: Option<OcrSelection>,
    progress: impl FnMut(usize, usize) -> Result<()>,
) -> Result<Parsed> {
    if drawn(path) {
        let pdf = supported(path);
        let (file, lost) = if pdf {
            (std::fs::File::open(path)?, Vec::new())
        } else {
            let bound =
                frames::bound(path).with_context(|| format!("Cannot open {}", path.display()))?;
            (bound.file, bound.lost)
        };
        let mut parsed = parse_open(
            &pdfium()?,
            path,
            file,
            engines,
            None,
            progress,
            ocr.map_or(RasterPass::Legacy, RasterPass::Requested),
        )?;
        if !pdf {
            parsed.input.format = crate::extract::format(path);
            parsed.document.format.clone_from(&parsed.input.format);
        }
        if !lost.is_empty() {
            for (page, reason) in lost {
                // The binder inserted an empty page to preserve frame numbering.
                // None of its synthetic geometry is evidence about the source.
                let number = page as u32 + 1;
                let sheet = parsed
                    .input
                    .pages
                    .get_mut(page)
                    .context("Missing source frame")?;
                let route = parsed
                    .document
                    .routing
                    .get_mut(page)
                    .context("Missing frame route")?;
                anyhow::ensure!(
                    sheet.number == number && route.page == number && sheet.words.is_empty(),
                    "Cannot reconcile lost source frame {number}"
                );
                sheet.unopened = true;
                sheet.residue = None;
                route.tier = layout::Tier::Review;
                route.reasons = vec![reason];
                if ocr.is_some() {
                    parsed.unread_pages.push(number);
                }
            }
            parsed.unread_pages.sort_unstable();
            parsed.unread_pages.dedup();
            sync_tiers(&mut parsed.document);
        }
        Ok(parsed)
    } else {
        office(path)
    }
}

pub fn settled<T>(path: &Path, read: impl FnOnce(&str) -> Result<T>) -> Result<T> {
    let original = path
        .metadata()
        .with_context(|| format!("Cannot open {}", path.display()))?;
    anyhow::ensure!(original.is_file(), "Expected a regular document");
    let digest = crate::export::file_digest(path)?;
    let value = read(&digest)?;
    let after = path.metadata()?;
    #[cfg(unix)]
    let unchanged = {
        use std::os::unix::fs::MetadataExt;
        original.dev() == after.dev()
            && original.ino() == after.ino()
            && original.ctime() == after.ctime()
            && original.ctime_nsec() == after.ctime_nsec()
    };
    #[cfg(not(unix))]
    let unchanged = crate::export::file_digest(path)? == digest;
    anyhow::ensure!(
        unchanged
            && original.len() == after.len()
            && original.modified().ok() == after.modified().ok(),
        "{} changed during parsing. Retry the file.",
        path.display()
    );
    Ok(value)
}

pub(crate) fn parse_retaining(
    pdfium: &Pdfium,
    path: &Path,
    engines: Engines<'_>,
    save_crop: Option<SaveCrop<'_>>,
    progress: impl FnMut(usize, usize) -> Result<()>,
) -> Result<Parsed> {
    anyhow::ensure!(supported(path), "{} is not a PDF file", path.display());
    parse_open(
        pdfium,
        path,
        std::fs::File::open(path)?,
        engines,
        save_crop,
        progress,
        RasterPass::Legacy,
    )
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum RasterPass {
    Legacy,
    Requested(OcrSelection),
    Studio { only_missing: bool },
    Pixels,
}

// Legacy and selective parsing must report the same regions they would
// send to an installed reader. Studio uses the same placement geometry but
// can also retain regions without reading them.
fn regions_for(
    page: &PageInput,
    pass: RasterPass,
    selective: bool,
    reading: bool,
) -> Vec<(Rect, bool)> {
    let legacy = pass == RasterPass::Legacy;
    let only_missing = pass == RasterPass::Studio { only_missing: true };
    let mut regions: Vec<_> = raster::placements(page, !legacy, legacy && reading)
        .into_iter()
        .map(|rect| {
            let selected = if selective {
                raster::select(page, rect)
            } else {
                !only_missing || page.needs_reading(rect)
            };
            (rect, reading && selected)
        })
        .collect();
    if selective && reading {
        raster::include_scan_strips(page, &mut regions);
    }
    regions
}

/// One-based page numbers with known work for a requested but unavailable
/// OCR reader. A page can also have native text. Do not infer broken fonts
/// that would require a live reader to diagnose.
fn pending_ocr(input: &DocumentInput, selective: bool) -> Vec<u32> {
    let broken = decoding::broken_fonts(input);
    input
        .pages
        .iter()
        .filter(|page| {
            let regions = regions_for(page, RasterPass::Legacy, selective, true);
            regions.iter().any(|(_, selected)| *selected)
                || !decoding::unreadable(page, &broken).is_empty()
                || glyphs::nominate(page, &broken).is_some()
                || (selective && transcript::suspect(page, &regions))
        })
        .map(|page| page.number)
        .collect()
}

pub(crate) fn pixel_page(pdf: &PdfDocument<'_>, index: usize) -> Result<PageInput> {
    let page = pdf.pages().get(index as i32)?;
    let (width, height, display) = page_geometry(&page);
    let sheet = Rect::new(0., 0., width, height);
    anyhow::ensure!(
        sheet.finite() && width > 0. && height > 0.,
        "Invalid scan dimensions on page {}",
        index + 1
    );
    Ok(PageInput {
        number: index as u32 + 1,
        pdf_to_view: Some(display.matrix()),
        width,
        height,
        images: vec![sheet],
        overlays: Some(pdf_overlays(&page, display, width, OverlayScope::All)),
        ..Default::default()
    })
}

fn pixel_input(pdf: &PdfDocument<'_>, pages: usize) -> Result<DocumentInput> {
    let mut input = DocumentInput {
        format: "pdf-pixels".into(),
        ..Default::default()
    };
    // Index explicitly: a failed page load must not truncate the scan.
    for index in 0..pages {
        input.pages.push(pixel_page(pdf, index)?);
    }
    Ok(input)
}

fn reset_substitute_faces(pdfium: &Pdfium) {
    let sheet = include_bytes!("parse/faces.pdf");
    if let Ok(pdf) = pdfium.load_pdf_from_byte_slice(sheet, None)
        && let Ok(page) = pdf.pages().get(0)
    {
        let _ = page.render_with_config(&PdfRenderConfig::new().set_target_width(32));
    }
}

pub(crate) fn parse_open<R: ReadRaster>(
    pdfium: &Pdfium,
    path: &Path,
    input: std::fs::File,
    engines: Engines<'_, R>,
    mut save_crop: Option<SaveCrop<'_>>,
    mut progress: impl FnMut(usize, usize) -> Result<()>,
    pass: RasterPass,
) -> Result<Parsed> {
    let Engines {
        mut reader,
        modelled,
        mut drawing,
    } = engines;
    let started = Instant::now();
    reset_substitute_faces(pdfium);
    let pdf = pdfium.load_pdf_from_reader(input, None).map_err(|error| {
        let reason = match error {
            PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
                "it is password-protected; supply an unlocked copy"
            }
            PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::FormatError) => {
                "it is damaged or not a PDF"
            }
            PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::SecurityError) => {
                "it uses an unsupported security scheme"
            }
            _ => "the PDF engine could not read it",
        };
        anyhow::anyhow!("Cannot open {}: {reason}", path.display())
    })?;
    let opened = started.elapsed();
    let pages = pdf.pages().len() as usize;
    progress(0, pages)?;
    let requested = matches!(pass, RasterPass::Requested(_));
    let selective = pass == RasterPass::Requested(OcrSelection::Selective);
    let scan_layers = pass == RasterPass::Requested(OcrSelection::ScanLayers);
    let mut scanned_layers = Vec::new();
    let pass = if requested { RasterPass::Legacy } else { pass };
    let mut repeated = Vec::new();
    let mut input = if pass == RasterPass::Pixels {
        anyhow::ensure!(pages > 0, "Cannot scan a PDF with no pages");
        pixel_input(&pdf, pages)?
    } else {
        // Mining precedes OCR and may itself need several renderings.
        // Keep the progress counter at zero until a page is complete.
        let mut last = Instant::now();
        let mut mined = mine_pdf(&pdf, pass != RasterPass::Legacy, &mut repeated, &mut || {
            if last.elapsed().as_millis() >= 100 {
                progress(0, pages)?;
                last = Instant::now();
            }
            Ok(())
        })?;
        if scan_layers {
            scanned_layers =
                layers::replace(&pdf, &mut mined.pages, &mut repeated, reader.is_some())?;
        }
        if let Some(drawing) = drawing.as_deref_mut() {
            residue::look(&pdf, &mut mined, drawing);
        }
        mined
    };
    // Check the original geometry before ink and structure passes change it.
    let mut unread_pages = if requested && reader.is_none() {
        pending_ocr(&input, selective)
    } else {
        Vec::new()
    };
    if requested {
        unread_pages.extend(input.pages.iter().filter(|p| p.unopened).map(|p| p.number));
    }
    let usage = usage::Usage::default();
    let mut tilts: HashMap<usize, f32> = HashMap::new();
    let mut mapping_retained = Vec::new();
    let read = if pass == RasterPass::Pixels {
        let scanner = reader.context("Scan requires an OCR reader")?;
        scans::read(&usage, &pdf, &mut input, scanner, &mut progress)?
    } else {
        let legacy = pass == RasterPass::Legacy;
        let broken = match reader.as_deref_mut() {
            Some(reader) if legacy => broken_fonts(&usage, &pdf, &input, reader)?,
            Some(_) if save_crop.is_none() => layout::decoding::broken_native_fonts(&input),
            _ => Vec::new(),
        };
        let (reading, cropping) = (reader.is_some(), save_crop.is_some());
        let check_scripts = legacy && reader.as_deref().is_some_and(ReadRaster::multilingual);
        let mut gaps = Vec::new();
        let DocumentInput {
            pages: sheets,
            fonts,
            ..
        } = &mut input;
        let mut font = None;
        let mut recovery_font = None;
        let mut plans = sheets.iter_mut().enumerate().map(|(index, page)| {
            if index > 0 {
                progress(index, pages)?;
            }
            let mut unreadable = if legacy && reading {
                decoding::unreadable(page, &broken)
            } else {
                Vec::new()
            };
            if requested
                && reading
                && !cropping
                && let Some(i) = glyphs::nominate(page, &broken)
                && (unreadable.is_empty() || unreadable.as_slice() == [i])
            {
                // One lost glyph in a long word can trip the whole-page
                // decoding threshold. Keep the native slot on a miss.
                unreadable.clear();
                let w = &page.words[i];
                gaps.push((index, i, w.bbox, w.font, w.text.clone()));
            }
            let regions = if scanned_layers.binary_search(&page.number).is_ok() {
                vec![(Rect::new(0., 0., page.width, page.height), true)]
            } else {
                regions_for(page, pass, selective, reading)
            };
            // Keep Studio's image placements and their receipts intact.
            // Only a damaged page with no placement gets a whole-page pass.
            if !legacy && reading && !cropping && regions.is_empty() {
                unreadable = decoding::studio_candidates(page, &broken);
            }
            let retry = selective
                && reading
                && !cropping
                && unreadable.is_empty()
                && transcript::suspect(page, &regions);
            let faces = if check_scripts && !retry {
                mixed::nominate(page)
            } else {
                None
            };
            // Workers disable optional drawing on retry. A bad appearance
            // stream must not prevent recovery of the original transcript.
            if legacy
                && !cropping
                && (!reading || selective)
                && !retry
                && unreadable.is_empty()
                && !regions.iter().any(|(_, selected)| *selected)
                && let Some(tell) = drawing.as_deref_mut()
                && ink::flat_layer(page)
            {
                tell(true);
                let drawn = pdf.pages().get(index as i32).and_then(|source| {
                    let bitmap = source.render_with_config(
                        &PdfRenderConfig::new()
                            .set_target_width(((page.width * 200. / 72.) as i32).clamp(900, 1800))
                            .set_maximum_height(2400)
                            .limit_render_image_cache_size(true),
                    )?;
                    bitmap.as_image()
                });
                tell(false);
                if let Ok(image) = drawn {
                    let first = *font.get_or_insert_with(|| ocr_faces(fonts));
                    ink::layer(page, &image, first);
                }
            }
            if faces.is_none() && unreadable.is_empty() && regions.is_empty() {
                return Ok(None);
            }
            let read = faces.is_some()
                || retry
                || !unreadable.is_empty()
                || regions.iter().any(|(_, selected)| *selected);
            let image = if read || cropping {
                let source = pdf.pages().get(index as i32);
                let drawn = source
                    .map_err(anyhow::Error::from)
                    .and_then(|source| render_page(&source, page.width));
                if legacy { drawn.ok() } else { Some(drawn?) }
            } else {
                None
            };
            if requested && read && image.is_none() {
                unread_pages.push(page.number);
            }
            // The page replacement pass records ink style using a family
            // of optical faces. Normal Studio regions use a single face.
            let font = if !legacy && !unreadable.is_empty() {
                *recovery_font.get_or_insert_with(|| ocr_faces(fonts))
            } else if read {
                *font.get_or_insert_with(|| {
                    if legacy {
                        ocr_faces(fonts)
                    } else {
                        ocr_font(fonts)
                    }
                })
            } else {
                0
            };
            let sheet = sheets::Sheet {
                faces,
                retry,
                index,
                page,
                image,
                unreadable,
                regions,
                font,
                pass,
            };
            // A page with unselected regions (or a failed render) still
            // records their locations. Without pixels there is nothing
            // to send to an OCR engine and no tilt or reading to report.
            if legacy && !cropping && sheet.image.is_none() {
                sheets::read(sheet, None::<&mut R>, None)?;
                return Ok(None);
            }
            Ok(Some(sheet))
        });
        let crew = reader
            .as_deref_mut()
            .filter(|_| legacy && !cropping)
            .and_then(ReadRaster::crew);
        let done = if let Some((recruit, first)) = crew {
            let readers = Stock::default();
            readers.put(Hand::Lent(first));
            let structure = modelled.as_deref().map(|m| &m.readers);
            readers.share(
                plans,
                || {
                    // Both stages share the same budget for extra readers. Keep
                    // warm structures until a second OCR reader is actually needed.
                    if let Some(pool) = structure {
                        pool.release_spare();
                    }
                    recruit(inference::share()).map(Hand::Own)
                },
                |hand, sheet| {
                    usage.on_page(sheet.page.number, || {
                        sheets::read(sheet, Some(hand.reader()), None)
                    })
                },
            )?
        } else {
            let mut done = Vec::new();
            while let Some(plan) = plans.next().transpose()? {
                if let Some(sheet) = plan {
                    let save = save_crop.as_mut().map(|save| &mut **save as SaveCrop<'_>);
                    done.push(usage.on_page(sheet.page.number, || {
                        sheets::read(sheet, reader.as_deref_mut(), save)
                    })?);
                }
            }
            done
        };
        tilts.extend(done.iter().filter_map(|r| Some((r.index, r.tilt?))));
        mapping_retained.extend(done.iter().filter_map(|r| r.mapping_retained));
        mapping_retained.sort_unstable();
        let mut seen: Vec<_> = done.iter().filter_map(|r| r.read).collect();
        // Return to the original page after workers release their handles.
        // Never read a transformed or superseded slot by its old coordinates.
        if !gaps.is_empty() {
            let mut probe = reader.and_then(ReadRaster::local_probe);
            for (index, i, bounds, face, original) in gaps {
                let page = &mut input.pages[index];
                if tilts.contains_key(&index) || glyphs::nominate(page, &broken) != Some(i) {
                    continue;
                }
                let w = &page.words[i];
                if w.text != original || w.bbox != bounds || w.font != face {
                    continue;
                }
                let (Some(engine), Ok(source)) =
                    (probe.as_deref_mut(), pdf.pages().get(index as i32))
                else {
                    unread_pages.push(page.number);
                    continue;
                };
                match usage.on_page(page.number, || glyphs::check(&source, page, i, engine))? {
                    glyphs::Outcome::NoPixels => unread_pages.push(page.number),
                    glyphs::Outcome::Observed => seen.push(page.number),
                }
            }
            seen.sort_unstable();
            seen.dedup();
        }
        seen
    };
    unread_pages.sort_unstable();
    unread_pages.dedup();
    if modelled.is_none() {
        overprint::apply(&mut input.pages, std::mem::take(&mut repeated), &tilts);
    }
    let extracted = started.elapsed();
    let mut document = reconstruct(&input)?;
    let mut structure_pages = Vec::new();
    if let Some(modelled) = modelled {
        structure_pages =
            modelled.read(&usage, &pdf, &mut input, &document, &tilts, &mut progress)?;
        // Selection and model inference use all the original words.
        // Comparison against a vision transcript needs that same evidence
        // throughout. Leave those imports uncollapsed.
        if !structure_pages.is_empty() && modelled.vision.is_some() {
            document = crate::structure::checked_readings(&mut input, |pages| {
                modelled.transcribe(&usage, &pdf, pages, &tilts, &mut progress)
            })?;
        } else {
            let adjusted = overprint::apply(&mut input.pages, repeated, &tilts);
            if adjusted || !structure_pages.is_empty() {
                document = reconstruct(&input)?;
            }
        }
    }
    if let Some(save) = save_crop.filter(|_| pass != RasterPass::Pixels) {
        pictures::retain(&pdf, &input, &mut document, save)?;
    }
    layers::confirm(&input.pages, &scanned_layers, &read)?;
    let finished = started.elapsed();
    Ok(Parsed {
        input,
        document,
        ocr_pages: read,
        scanned_layers,
        mapping_retained,
        unread_pages,
        structure_pages,
        engines: usage.counts(pages as u32),
        timing: Timing {
            open_ms: opened.as_secs_f64() * 1e3,
            extract_ms: (extracted - opened).as_secs_f64() * 1e3,
            layout_ms: (finished - extracted).as_secs_f64() * 1e3,
        },
    })
}

// Keep route, summary and totals consistent when an input problem is
// discovered during conversion of the source to PDF.
fn sync_tiers(document: &mut Document) {
    let totals = &mut document.stats.tiers;
    totals.clear();
    for (route, summary) in document.routing.iter().zip(&mut document.pages) {
        debug_assert_eq!(route.page, summary.number);
        summary.tier = route.tier;
        *totals.entry(route.tier.name().to_owned()).or_default() += 1;
    }
}

fn broken_fonts(
    usage: &usage::Usage,
    pdf: &PdfDocument<'_>,
    input: &DocumentInput,
    reader: &mut (impl ReadRaster + ?Sized),
) -> Result<Vec<bool>> {
    let mut broken = decoding::broken_fonts(input);
    let mut suspects = proof::suspects(input, &broken);
    suspects.sort_by_key(|(_, index)| *index);
    for group in suspects.chunk_by(|a, b| a.1 == b.1) {
        let index = group[0].1;
        let page = &input.pages[index];
        let Ok(image) = render_page(&pdf.pages().get(index as i32)?, page.width) else {
            continue;
        };
        for (font, _) in group {
            broken[*font as usize] =
                usage.on_page(page.number, || proof::wrong(page, *font, &image, reader))?;
        }
    }
    Ok(broken)
}

pub(crate) fn reconstruct(input: &DocumentInput) -> Result<Document> {
    let document = layout::reconstruct(input);
    if !document.stats.accounted() {
        bail!(
            "Layout accounting failed: {} words unassigned, {} duplicated, {} of {} characters represented",
            document.stats.unassigned_words,
            document.stats.duplicated_words,
            document.stats.chars_out + document.stats.hyphens_removed as u64,
            document.stats.chars_in
        );
    }
    Ok(document)
}

fn font_flags(name: &str, character: &PdfPageTextChar<'_>) -> Font {
    let base = name.split_once('+').map_or(name, |(_, rest)| rest);
    let lower = base.to_ascii_lowercase();
    // TeX fonts encode style in the name: cmbx10, sfbx0900, cmti10, cmtt9.
    let tex = ["cm", "sf", "ec", "lm", "tc"]
        .iter()
        .find_map(|p| lower.strip_prefix(p))
        .filter(|rest| rest.chars().any(|c| c.is_ascii_digit()) && rest.len() <= 12)
        .map(|rest| {
            rest.trim_end_matches(|c: char| c.is_ascii_digit())
                .to_owned()
        });
    let tex_is = |styles: &[&str]| tex.as_deref().is_some_and(|t| styles.contains(&t));
    let heavy = [
        "bold",
        "semibold",
        "demibold",
        "black",
        "heavy",
        "extrabold",
        "-medi",
        "-bd",
        "-demi",
    ]
    .iter()
    .any(|w| lower.contains(w))
        || tex_is(&["bx", "b", "bxti", "bxsl", "ssbx", "bsy", "mib"]);
    let weight_bold = matches!(
        character.font_weight(),
        Some(
            PdfFontWeight::Weight600
                | PdfFontWeight::Weight700Bold
                | PdfFontWeight::Weight800
                | PdfFontWeight::Weight900
        )
    );
    Font {
        name: base.to_owned(),
        bold: heavy || weight_bold || character.font_is_bold_reenforced(),
        italic: lower.contains("italic")
            || lower.contains("oblique")
            || lower.ends_with("-it")
            || tex_is(&["ti", "sl", "bxti", "bxsl", "ssi", "u"])
            || (tex.is_none() && character.font_is_italic()),
        mono: character.font_is_fixed_pitch()
            || tex_is(&["tt", "tti", "sltt", "tcsc", "itt"])
            || ["mono", "courier", "consol", "menlo"]
                .iter()
                .any(|w| lower.replace("monotype", "").contains(w)),
    }
}

fn check_pale_text(
    page: &PdfPage<'_>,
    width: f32,
    height: f32,
    words: &mut [Word],
    pale: &[usize],
) -> bool {
    use image::GenericImageView;
    if pale.is_empty() || width <= 0.0 || height <= 0.0 {
        return false;
    }
    let Ok(render) = page.render_with_config(
        &PdfRenderConfig::new()
            .set_target_width(((width * 1.5) as i32).clamp(640, 1080))
            .set_reverse_byte_order(true)
            .limit_render_image_cache_size(true)
            .set_maximum_height(1600),
    ) else {
        return false;
    };
    let Ok(image) = render.as_image() else {
        return false;
    };
    let (sx, sy) = (image.width() as f32 / width, image.height() as f32 / height);
    let mut budget = 2 * u64::from(image.width()) * u64::from(image.height());
    let mut suppressed = false;
    for &index in pale {
        let word = &mut words[index];
        let rect = word.bbox;
        let (x, y) = ((rect.x * sx).floor() as u32, (rect.y * sy).floor() as u32);
        let (right, bottom) = (
            ((rect.right() * sx).ceil() as u32).min(image.width()),
            ((rect.bottom() * sy).ceil() as u32).min(image.height()),
        );
        if right <= x || bottom <= y {
            continue;
        }
        let area = u64::from(right - x) * u64::from(bottom - y);
        if area > budget {
            continue;
        }
        budget -= area;
        let (left, top) = (x.saturating_sub(2), y.saturating_sub(2));
        let (far, low) = (
            (right + 2).min(image.width()),
            (bottom + 2).min(image.height()),
        );
        let blank = |i: u32, j: u32| image.get_pixel(i, j).0[..3].iter().all(|v| *v >= 252);
        let rows: Vec<u32> = (top..low)
            .filter(|&j| (left..far).any(|i| blank(i, j)))
            .collect();
        let inked = rows.chunk_by(|a, b| a + 1 == *b).any(|band| {
            (x..right)
                .filter(|&i| band.iter().any(|&j| blank(i, j)))
                .any(|i| {
                    let mut within = band.iter().filter(|j| (y..bottom).contains(*j));
                    within.any(|&j| !blank(i, j))
                })
        });
        let edge = (top..low)
            .flat_map(|j| (left..far).map(move |i| (i, j)))
            .filter(|(i, j)| !((x..right).contains(i) && (y..bottom).contains(j)));
        let (mut pale, mut ring) = (0u32, 0u32);
        for (i, j) in edge {
            ring += 1;
            pale += u32::from(blank(i, j));
        }
        if area >= 4 && !inked && pale * 2 >= ring {
            word.excluded = Some(Exclusion::NoContrast);
            suppressed = true;
        }
    }
    // The preview already exists for the pale-ink check. If that entire
    // image is white, even the ordinary dark words could disagree with it.
    // Preserve the exclusion and send the page to review.
    suppressed
        && words.iter().any(|w| !w.hidden && w.excluded.is_none())
        && image
            .pixels()
            .all(|(_, _, p)| p.0[..3].iter().all(|v| *v >= 252))
}

fn writing_angle(character: &PdfPageTextChar<'_>, matrix: Option<PdfMatrix>) -> f32 {
    let upright = character.angle_degrees().unwrap_or(0.0);
    let askew = |angle: f32| (angle / 90.0 - (angle / 90.0).round()).abs() * 90.0;
    if askew(upright) <= 5.0 {
        return upright;
    }
    matrix
        .or_else(|| character.matrix().ok())
        .map_or(upright, |m| {
            let along = (-m.b().atan2(m.a())).to_degrees().rem_euclid(360.0);
            if askew(along) <= 5.0 { along } else { upright }
        })
}

fn unpainted(mode: Option<PdfPageTextRenderMode>) -> bool {
    matches!(
        mode,
        Some(PdfPageTextRenderMode::Invisible | PdfPageTextRenderMode::InvisibleClipping)
    )
}

struct Pending {
    text: String,
    first_index: usize,
    end_index: usize,
    small_digit_end: Option<usize>,
    bbox: Rect,
    /// Right edge of the last glyph's advance box.
    cell_right: f32,
    cell: Rect,
    baseline: f32,
    font: u32,
    size: f32,
    hyphen: bool,
    hidden: bool,
    clipped: bool,
    rotated: bool,
    quarter_turns: u32,
    runs: Vec<(u32, f32, f32)>,
}

impl Pending {
    fn base(&self) -> (f32, f32) {
        let initial = match self.runs[..] {
            [(_, first, _), (1, second, _), ..] => {
                second <= 0.65 * first
                    && self.text.starts_with(char::is_uppercase)
                    && self.text[1..].starts_with(char::is_alphabetic)
            }
            _ => false,
        };
        self.runs
            .iter()
            .skip(usize::from(initial))
            .map(|run| (run.1, run.2))
            .reduce(|a, b| if b.0 > a.0 { b } else { a })
            .unwrap_or((self.size, self.baseline))
    }

    fn scripts(&self) -> Vec<ScriptRun> {
        if self.hidden || self.rotated || self.runs.len() < 2 {
            return Vec::new();
        }
        let end = |index: usize| {
            self.runs
                .get(index + 1)
                .map_or(self.text.len() as u32, |r| r.0)
        };
        let (size, baseline) = self.base();
        self.runs
            .iter()
            .enumerate()
            .filter(|(_, run)| run.1 <= 0.82 * size)
            .filter_map(|(index, run)| {
                let rise = (baseline - run.2) / size;
                let raised = (0.15..=0.75).contains(&rise);
                let lowered = (-0.5..=-0.06).contains(&rise);
                (raised || lowered).then_some(ScriptRun {
                    start: run.0,
                    end: end(index),
                    lowered,
                })
            })
            .collect()
    }
}

// Keep a measured trailing reference distinct from an ordinary date or
// amount when Studio builds a new project. This sets inline style only.
// Leading and mixed runs still belong to damaged-source inspection.
fn raised_tail(word: &Pending, runs: &[ScriptRun]) -> bool {
    let [tail] = runs else {
        return false;
    };
    if tail.lowered
        || tail.start == 0
        || tail.end as usize != word.text.len()
        || word.clipped
        || word.text.contains(char::REPLACEMENT_CHARACTER)
    {
        return false;
    }
    let Some((base, mark)) = word.text.split_at_checked(tail.start as usize) else {
        return false;
    };
    if !base.contains(char::is_alphanumeric) || mark.is_empty() || mark.chars().count() > 10 {
        return false;
    }
    let enclosed = mark
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .or_else(|| mark.strip_prefix('[').and_then(|s| s.strip_suffix(']')));
    if let Some(inner) = enclosed {
        return (1..=3).contains(&inner.chars().count())
            && inner.chars().all(char::is_alphanumeric);
    }
    let digits = mark.trim_start_matches(['†', '‡', '*', '~', ',']);
    mark.chars().all(|c| matches!(c, '†' | '‡' | '*' | '~'))
        || digits.split(',').all(|refno| {
            (1..=4).contains(&refno.len()) && refno.bytes().all(|b| b.is_ascii_digit())
        })
}

// Some embedded faces return the ink bounds instead of the advance for
// an initial capital. Only discount that bearing when the smaller letters
// follow in the same printed word. Never look across a masked character.
fn inset_capital(
    p: &Pending,
    chars: &PdfPageTextChars<'_>,
    current: &PdfPageTextChar<'_>,
    display: Display,
    size: f32,
    stop: usize,
) -> Option<()> {
    if !matches!(p.text.as_bytes(), [b'A'..=b'Z'])
        || !display.upright
        || p.hidden
        || p.clipped
        || p.rotated
        || p.end_index != current.index()
        || p.first_index + 1 != p.end_index
        || p.end_index + 1 >= stop
        || p.end_index + 1 >= chars.len()
        || !p.size.is_finite()
        || !(0.6..=0.85).contains(&(size / p.size))
        || (p.cell_right - p.bbox.right()).abs() > 0.01 * p.size
        || (p.cell.x - p.bbox.x).abs() > 0.01 * p.size
    {
        return None;
    }
    let initial = chars.get(p.first_index).ok()?;
    let (x, y) = initial.origin().ok()?;
    let (x, y) = display.point(x.value, y.value);
    let bearing = p.bbox.x - x;
    let face = initial.font_name();
    if initial.is_generated().ok()?
        || !p.text.starts_with(initial.unicode_char()?)
        || face.is_empty()
        || !(0.03..=0.12).contains(&(bearing / p.size))
    {
        return None;
    }
    let mut right = p.cell_right + bearing;
    let next = chars.get(p.end_index + 1).ok()?;
    for ch in [current, &next] {
        let m = ch.matrix().ok()?;
        let level = ch.unscaled_font_size().value.abs() * m.c().hypot(m.d());
        let (a, b) = ch.origin().ok()?;
        let (left, base) = display.point(a.value, b.value);
        if !(ch.unicode_char()?.is_ascii_lowercase()
            && m.a() > 0.
            && m.d() > 0.
            && m.b().abs() <= 0.03 * m.a())
            || ch.is_generated().ok()?
            || ch.font_name() != face
            || unpainted(Some(ch.render_mode().ok()?))
            || clip::away(ch, ch.tight_bounds().ok()?)
            || !((level - size).abs() <= 0.035 * size
                && (base - y).abs() <= 0.03 * size
                && (left - right).abs() <= 0.025 * p.size)
        {
            return None;
        }
        right = display
            .point(ch.loose_bounds().ok()?.right().value, b.value)
            .0;
    }
    // A positioning instruction can express a real space with no
    // character slot. Require the measured origins to agree independently
    // with two advances from the same embedded font. An ASCII lookup
    // may not name that glyph in a remapped subset. It can veto the
    // geometric repair but must never create or replace a character.
    let object = initial.text_object().ok()?;
    let font = object.font();
    if !font.is_embedded().ok()?
        || current.text_object().ok()?.font().token() != font.token()
        || next.text_object().ok()?.font().token() != font.token()
    {
        return None;
    }
    let glyphs = font.glyphs();
    let mut left = x;
    for (letter, following) in [(&initial, current), (current, &next)] {
        let m = letter.matrix().ok()?;
        let h = letter.unscaled_font_size().value.abs() * m.a();
        let code = letter.unicode_char()?;
        if !(code.is_ascii_alphabetic()
            && h > 0.
            && h.is_finite()
            && m.b().abs() <= 0.01 * m.a()
            && m.c().abs() <= 0.01 * m.d())
        {
            return None;
        }
        let width = glyphs
            .get(u16::from(code as u8))
            .ok()?
            .width_at_font_size(PdfPoints::new(h))
            .value;
        let (a, b) = following.origin().ok()?;
        let right = display.point(a.value, b.value).0;
        if !(width > 0. && (right - left - width).abs() <= 0.002 * h) {
            return None;
        }
        left = right;
    }
    Some(())
}

// Only remeasure tokens ending in a size drop. Require two stable runs in
// contiguous PDFium order; neither the ink bottom nor a fallback size is evidence.
fn raised_digits(p: &Pending, chars: &PdfPageTextChars<'_>, display: Display) -> Option<u32> {
    let end = p.small_digit_end?;
    if p.hidden
        || p.rotated
        || !display.upright
        || p.text
            .contains(['/', '⁄', '∕', char::REPLACEMENT_CHARACTER])
        || end.checked_sub(p.first_index)? != p.text.chars().count()
    {
        return None;
    }
    let mut previous: Option<(f32, f32)> = None;
    let mut base = None;
    let mut raised = None;
    let mut base_count = 0;
    for (index, (byte, c)) in (p.first_index..end).zip(p.text.char_indices()) {
        let ch = chars.get(index).ok()?;
        if ch.unicode_char()? != c
            || ch.is_generated().ok()?
            || matches!(
                ch.render_mode().ok()?,
                PdfPageTextRenderMode::Invisible | PdfPageTextRenderMode::InvisibleClipping
            )
        {
            return None;
        }
        let m = ch.matrix().ok()?;
        let h = ch.unscaled_font_size().value * m.c().hypot(m.d());
        let (x, y) = ch.origin().ok()?;
        let (x, y) = display.point(x.value, y.value);
        if !(m.a().is_finite()
            && m.a() > 0.0
            && m.d() > 0.0
            && m.b().abs() <= 0.001 * m.a()
            && m.c().abs() <= 0.001 * m.d()
            && h.is_finite()
            && h > 0.0
            && x.is_finite()
            && y.is_finite())
        {
            return None;
        }
        let (size, baseline) = *base.get_or_insert((h, y));
        let cell = ch.loose_bounds().ok()?;
        if let Some((last_x, right)) = previous
            && !(x > last_x && (cell.left().value - right).abs() <= 0.15 * size)
        {
            return None;
        }
        previous = Some((x, cell.right().value));
        let stable = |height: f32, origin: f32| {
            (h - height).abs() <= 0.06 * height && (y - origin).abs() <= 0.05 * height
        };
        if raised.is_none() && stable(size, baseline) {
            base_count += 1;
            continue;
        }
        if base_count < 2
            || !c.is_ascii_digit()
            || !(0.4..=0.8).contains(&(h / size))
            || !(0.2..=0.65).contains(&((baseline - y) / size))
        {
            return None;
        }
        let (_, height, baseline) = *raised.get_or_insert((byte, h, y));
        if !stable(height, baseline) {
            return None;
        }
    }
    u32::try_from(raised?.0).ok()
}

/// A typeset fraction can put a raised digit directly after the whole
/// number and a PDFium-generated space before the lowered denominator.
fn read_stacked_fraction(
    pending: &mut Pending,
    chars: &PdfPageTextChars<'_>,
    slash: &PdfPageTextChar<'_>,
    slash_box: Rect,
    to_rect: &impl Fn(PdfRect) -> Rect,
    stop: usize,
) -> Option<(usize, u32)> {
    let index = slash.index();
    if pending.end_index != index || pending.clipped {
        return None;
    }
    let height = slash_box.h;
    let digit = |c: char, upper: bool| {
        c.to_digit(10).or_else(|| {
            let digits = if upper {
                "⁰¹²³⁴⁵⁶⁷⁸⁹"
            } else {
                "₀₁₂₃₄₅₆₇₈₉"
            };
            digits.chars().position(|d| d == c).map(|n| n as u32)
        })
    };
    // Each run must consist of small, adjacent digits at one height.
    let aligned = |rect: Rect, run: Option<Rect>| {
        rect.h > 0.0
            && rect.h <= 0.9 * height
            && rect.overlap_y(&slash_box) > 0.0
            && run.is_none_or(|r| (rect.cy() - r.cy()).abs() <= 0.14 * height)
    };
    let mut numerator = Vec::new();
    let mut raw_len = 0;
    let mut upper: Option<Rect> = None;
    for (source, pos) in pending.text.chars().rev().zip((0..index).rev()) {
        let Some(value) = digit(source, true) else {
            break;
        };
        let ch = chars.get(pos).ok()?;
        let measured = ch.tight_bounds().ok()?;
        if pos < pending.first_index
            || ch.unicode_char() != Some(source)
            || unpainted(ch.render_mode().ok()) != pending.hidden
            || clip::away(&ch, measured)
        {
            return None;
        }
        let r = to_rect(measured);
        let next = upper.unwrap_or(slash_box);
        if !aligned(r, upper) || r.cx() >= next.cx() || next.x - r.right() > 0.4 * height {
            break;
        }
        numerator.push(char::from_digit(value, 10)?);
        raw_len += source.len_utf8();
        upper = Some(r);
    }
    let upper = upper?;
    // Never use an omitted slot as a denominator, even when the
    // glyph immediately before it looks like a fraction slash.
    let mut pos = index + 1;
    if pos >= stop {
        return None;
    }
    let next = chars.get(pos).ok()?;
    if next.unicode_char() == Some(' ') && next.is_generated().unwrap_or(false) {
        pos += 1;
    }
    let mut denominator = String::new();
    let mut lower: Option<Rect> = None;
    let mut bounds = slash_box;
    let mut right = 0.0;
    while pos < stop {
        let ch = chars.get(pos).ok()?;
        let Some(value) = ch.unicode_char().and_then(|c| digit(c, false)) else {
            break;
        };
        let glyph_box = ch.tight_bounds().ok()?;
        let r = to_rect(glyph_box);
        let before = lower.unwrap_or(slash_box);
        if unpainted(ch.render_mode().ok()) != pending.hidden || clip::away(&ch, glyph_box) {
            // Never normalize a fraction from only a visible prefix of
            // the denominator. Leave the original slots for normal reading.
            return None;
        }
        if !aligned(r, lower)
            || r.cy() - upper.cy() < 0.18 * height
            || r.cx() <= before.cx()
            || r.x - before.right() > 0.4 * height
        {
            break;
        }
        denominator.push(char::from_digit(value, 10)?);
        bounds = bounds.union(&r);
        right = ch
            .loose_bounds()
            .ok()
            .map_or(r.right(), |b| to_rect(b).right());
        lower = Some(r);
        pos += 1;
    }
    lower?;
    if pos == stop {
        return None;
    }
    pending.text.truncate(pending.text.len() - raw_len);
    if pending.text.ends_with(|c: char| c.is_ascii_digit()) {
        pending.text.push(' ');
    }
    pending.text.extend(numerator.into_iter().rev());
    pending.text.push('/');
    pending.text.push_str(&denominator);
    pending.bbox = pending.bbox.union(&bounds);
    pending.cell_right = right;
    Some((pos, denominator.len() as u32))
}

/// Maps unrotated page user space to the displayed page with a top-left origin.
#[derive(Clone, Copy)]
struct Display {
    verified_bounds: bool,
    upright: bool,
    rotation: u8,
    left: f32,
    bottom: f32,
    right: f32,
    top: f32,
    height: f32,
}

impl Display {
    fn point(&self, x: f32, y: f32) -> (f32, f32) {
        let (dx, dy) = match self.rotation {
            1 => (y - self.bottom, self.right - x),
            2 => (self.right - x, self.top - y),
            3 => (self.top - y, x - self.left),
            _ => (x - self.left, y - self.bottom),
        };
        (dx, self.height - dy)
    }

    fn matrix(&self) -> [f32; 6] {
        let (e, f) = self.point(0., 0.);
        let [a, b, c, d] = match self.rotation {
            1 => [0., 1., 1., 0.],
            2 => [-1., 0., 0., 1.],
            3 => [0., -1., -1., 0.],
            _ => [1., 0., 0., -1.],
        };
        [a, b, c, d, e, f]
    }

    fn rect(&self, corners: [(f32, f32); 4]) -> Rect {
        let points = corners.map(|(x, y)| self.point(x, y));
        let left = points.iter().map(|p| p.0).fold(f32::MAX, f32::min);
        let right = points.iter().map(|p| p.0).fold(f32::MIN, f32::max);
        let top = points.iter().map(|p| p.1).fold(f32::MAX, f32::min);
        let bottom = points.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        Rect::from_edges(left, top, right, bottom)
    }
}

#[derive(Default)]
struct Drawn {
    // A background painted after text can obscure it. Keep these separate
    // from small boxes used for table and paragraph reconstruction.
    overpaint: Vec<Rect>,
    saw_text: bool,
    only_overpaint: bool,
    images: Vec<Rect>,
    rules: Vec<Rect>,
    layout_only: std::collections::HashSet<[u32; 3]>,
    reverse_bars: Vec<(usize, Rect)>,
    segmented_bars: Vec<(usize, Rect)>,
    fills: Vec<Rect>,
    drawings: Vec<Rect>,
    outlined: Vec<Rect>,
    colors: color_boxes::Paint,
    object_path: [u32; 9],
    tints: Vec<(Rect, Option<u32>)>,
    paths: usize,
}

// Exclude ambiguous strokes even when a second path has identical
// bounds. Key by coordinates because form extraction can remove rules.
fn rule_key(r: &Rect) -> [u32; 3] {
    [r.x.to_bits(), r.y.to_bits(), r.w.to_bits()]
}

// A horizontal layout rule is stored at its center, while the visible
// rectangle still needs its full height for the image check.
fn horizontal_rule(rect: Rect) -> Rect {
    Rect::new(rect.x, rect.cy(), rect.w, 0.0)
}

fn tint(c: &PdfColor) -> bool {
    let [r, g, b] = [c.red(), c.green(), c.blue()].map(f32::from);
    let (low, high) = (r.min(g).min(b), r.max(g).max(b));
    let light = 0.299 * r + 0.587 * g + 0.114 * b;
    c.alpha() > 0 && high >= 200.0 && high - low >= 0.25 * high && light >= 150.0
}

const PATH_BUDGET: usize = 6000;
const SEGMENT_BUDGET: u32 = 400;
const CONTOUR_BUDGET: u32 = 20_000;

fn apply(chain: &[PdfMatrix], x: f32, y: f32) -> (f32, f32) {
    let mut point = (PdfPoints::new(x), PdfPoints::new(y));
    for matrix in chain.iter().rev() {
        point = matrix.apply_to_points(point.0, point.1);
    }
    (point.0.value, point.1.value)
}

fn walk<'a>(
    objects: impl Iterator<Item = PdfPageObject<'a>>,
    chain: &mut Vec<PdfMatrix>,
    display: &Display,
    page_area: f32,
    drawn: &mut Drawn,
    depth: usize,
) {
    for (ordinal, object) in objects.enumerate() {
        drawn.object_path[depth] = ordinal as u32;
        // Bounds are reported in the parent's space.
        let bounds = |chain: &[PdfMatrix]| -> Option<Rect> {
            let quad = object.bounds().ok()?.to_rect();
            let corners = [
                (quad.left().value, quad.bottom().value),
                (quad.right().value, quad.bottom().value),
                (quad.right().value, quad.top().value),
                (quad.left().value, quad.top().value),
            ]
            .map(|(x, y)| apply(chain, x, y));
            let rect = display.rect(corners);
            rect.finite().then_some(rect)
        };
        match &object {
            PdfPageObject::Text(_) => drawn.saw_text = true,
            PdfPageObject::Image(_) if !drawn.only_overpaint => {
                if let Some(rect) = bounds(chain) {
                    drawn.images.push(rect);
                }
            }
            PdfPageObject::Shading(_) if !drawn.only_overpaint => {
                if let Some(rect) = bounds(chain) {
                    drawn.drawings.push(rect);
                }
            }
            PdfPageObject::XObjectForm(form) => {
                if depth < 8
                    && let Ok(matrix) = object.matrix()
                {
                    chain.push(matrix);
                    walk(form.iter(), chain, display, page_area, drawn, depth + 1);
                    chain.pop();
                }
            }
            PdfPageObject::Path(path) => {
                if drawn.only_overpaint && !drawn.saw_text {
                    continue;
                }
                let Some(rect) = bounds(chain) else {
                    continue;
                };
                let stroke = path.is_stroked().ok();
                let filled = !matches!(path.fill_mode(), Ok(PdfPathFillMode::None) | Err(_));
                if filled && paint::invisible_fill(&object, stroke) {
                    continue;
                }
                drawn.paths += 1;
                let stroked = stroke.unwrap_or(false);
                if drawn.saw_text && filled && rect.w > 0. && rect.h > 0. {
                    drawn.overpaint.push(rect);
                }
                if drawn.only_overpaint {
                    continue;
                }
                if !stroked && !filled {
                    continue; // A clipping or invisible path draws nothing.
                }
                // Work in page coordinates only. A chart can carry the
                // other panel's dashed keys behind a disjoint clip. Such
                // keys cannot strike or underline the text here. Keep all
                // overpaint candidates above for independent verification.
                if depth == 0
                    && ((rect.h <= 1.5 && rect.w >= 4.) || (rect.w <= 1.5 && rect.h >= 4.))
                    && paint::outside_clip(&object, *display, rect)
                {
                    continue;
                }
                if rect.h <= 1.5 && rect.w >= 4.0 {
                    let rule = horizontal_rule(rect);
                    drawn.rules.push(rule);
                    let shape = if drawn.paths <= PATH_BUDGET {
                        strokes::bar(&object, path, chain, display, rect, filled, stroked)
                    } else {
                        None
                    };
                    if !matches!(shape, Some(strokes::Bar::Ink)) {
                        drawn.layout_only.insert(rule_key(&rule));
                        if depth == 0 {
                            match shape {
                                Some(strokes::Bar::Light) => {
                                    drawn.reverse_bars.push((ordinal, rect))
                                }
                                Some(strokes::Bar::Segmented) => {
                                    drawn.segmented_bars.push((ordinal, rect))
                                }
                                _ => {}
                            }
                        }
                    }
                    continue;
                }
                if rect.w <= 1.5 && rect.h >= 4.0 {
                    drawn.rules.push(Rect::new(rect.cx(), rect.y, 0.0, rect.h));
                    continue;
                }
                let segments = path.segments();
                if filled
                    && rect.w >= 2.5 * rect.h
                    && (40..=CONTOUR_BUDGET).contains(&segments.len())
                    && segments
                        .iter()
                        .filter(|s| s.segment_type() == PdfPathSegmentType::MoveTo)
                        .nth(3)
                        .is_some()
                {
                    drawn.outlined.push(rect);
                }
                if drawn.paths > PATH_BUDGET || segments.len() > SEGMENT_BUDGET {
                    drawn.colors.incomplete();
                    drawn.drawings.push(rect);
                    continue;
                }
                let Ok(own) = object.matrix() else {
                    continue;
                };
                chain.push(own);
                let mut lines: Vec<Rect> = Vec::new();
                let mut curved = false;
                let mut start: Option<(f32, f32)> = None;
                let mut cursor: Option<(f32, f32)> = None;
                let mut edge = |from: (f32, f32), to: (f32, f32), curved: &mut bool| {
                    let (dx, dy) = ((to.0 - from.0).abs(), (to.1 - from.1).abs());
                    if dy <= 0.6 && dx >= 4.0 {
                        lines.push(Rect::new(from.0.min(to.0), (from.1 + to.1) / 2.0, dx, 0.0));
                    } else if dx <= 0.6 && dy >= 4.0 {
                        lines.push(Rect::new((from.0 + to.0) / 2.0, from.1.min(to.1), 0.0, dy));
                    } else if dx > 0.6 && dy > 0.6 {
                        *curved = true;
                    }
                };
                let mut contours = color_boxes::Path::default();
                let maybe_rectangles = filled && !stroked && segments.len().is_multiple_of(5);
                for segment in segments.iter() {
                    let raw = (segment.x().value, segment.y().value);
                    let user = apply(chain, raw.0, raw.1);
                    let point = display.point(user.0, user.1);
                    let kind = segment.segment_type();
                    let close = segment.is_close();
                    if maybe_rectangles {
                        contours.push(point, kind == PdfPathSegmentType::MoveTo, close);
                    }
                    match kind {
                        PdfPathSegmentType::MoveTo => {
                            start = Some(point);
                            cursor = Some(point);
                        }
                        PdfPathSegmentType::LineTo => {
                            if let Some(from) = cursor {
                                edge(from, point, &mut curved);
                            }
                            cursor = Some(point);
                        }
                        PdfPathSegmentType::BezierTo => {
                            curved = true;
                            cursor = Some(point);
                        }
                        _ => {}
                    }
                    if close && let (Some(from), Some(to)) = (cursor, start) {
                        edge(from, to, &mut curved);
                        cursor = start;
                    }
                }
                chain.pop();
                if curved {
                    drawn.drawings.push(rect);
                } else if stroked {
                    if lines.iter().any(|r| r.w > 0.) && !strokes::solid(&object) {
                        drawn
                            .layout_only
                            .extend(lines.iter().filter(|r| r.w > 0.).map(rule_key));
                    }
                    drawn.rules.extend(lines);
                } else if rect.area() < 0.9 * page_area {
                    // A filled box: shading behind cells or a callout.
                    drawn.fills.push(rect);
                    if let Ok(c) = object.fill_color() {
                        if tint(&c) {
                            let slot = (depth == 0 && maybe_rectangles && segments.len() == 5)
                                .then_some(drawn.object_path[0]);
                            drawn.tints.push((rect, slot));
                        }
                        if maybe_rectangles {
                            drawn
                                .colors
                                .accept(contours, rect, &c, &drawn.object_path, depth + 1);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn outline(pdf: &PdfDocument<'_>, heights: &[f32]) -> Vec<OutlineItem> {
    let mut items = Vec::new();
    // pdfium-render visits each handle once in preorder. parent() on that
    // handle supplies just the immediate parent. Remember its depth, even
    // when an untitled group or one without a local target is omitted below.
    let mut levels = HashMap::new();
    for bookmark in pdf.bookmarks().iter().take(5000) {
        let level = bookmark
            .parent()
            .and_then(|parent| levels.get(&parent).copied())
            .unwrap_or(0u8)
            .saturating_add(1);
        levels.insert(bookmark.clone(), level);
        let Some(title) = bookmark.title() else {
            continue;
        };
        let title = title.trim().to_owned();
        if title.is_empty() {
            continue;
        }
        let target = |destination: &PdfDestination<'_>| -> Option<(u32, Option<f32>)> {
            let page = destination.page_index().ok()? as u32;
            let y = match destination.view_settings() {
                Ok(PdfDestinationViewSettings::SpecificCoordinatesAndZoom(_, Some(y), _))
                | Ok(PdfDestinationViewSettings::FitPageHorizontallyToWindow(Some(y))) => {
                    heights.get(page as usize).map(|height| height - y.value)
                }
                _ => None,
            };
            Some((page, y))
        };
        let resolved = bookmark
            .destination()
            .as_ref()
            .and_then(target)
            .or_else(|| {
                let action = bookmark.action()?;
                let local = action.as_local_destination_action()?;
                let destination = local.destination().ok()?;
                target(&destination)
            });
        let Some((page, y)) = resolved else {
            continue;
        };
        items.push(OutlineItem {
            level,
            title,
            page: page + 1,
            y,
        });
    }
    items
}

fn markup(page: &PdfPage<'_>, display: Display, studio: bool) -> Vec<(Rect, Marks)> {
    use PdfPageAnnotationType as A;
    let annotations = page.annotations();
    let mut found = Vec::new();
    for index in 0..annotations.len().min(layout::MAX_ANNOTATION_SLOTS) {
        let Ok(note) = annotations.get(index) else {
            continue;
        };
        let mut marks = Marks::default();
        match note.annotation_type() {
            A::Highlight => marks.highlight = true,
            A::Underline | A::Squiggly => marks.underline = true,
            A::Strikeout => marks.strikeout = true,
            _ => continue,
        }
        if note.is_hidden() || (studio && note.is_printable_but_not_viewable()) {
            continue;
        }
        for quad in note.attachment_points().iter() {
            if studio && found.len() >= layout::MAX_ANNOTATION_SLOTS {
                return found;
            }
            let area = display.rect([
                (quad.x1().value, quad.y1().value),
                (quad.x2().value, quad.y2().value),
                (quad.x3().value, quad.y3().value),
                (quad.x4().value, quad.y4().value),
            ]);
            if area.finite() {
                found.push((area, marks));
            }
        }
    }
    found
}

#[derive(Clone, Copy)]
pub(crate) enum OverlayScope {
    All,
    Redactions,
}

// The appearance is what an operator can compare to the rest of the page.
// Never read raw annotation contents, control values or signature payloads.
fn pdf_overlays(
    page: &PdfPage<'_>,
    display: Display,
    width: f32,
    scope: OverlayScope,
) -> librarian_core::layout::Overlays {
    use PdfFormFieldType as F;
    use PdfPageAnnotationType as A;
    use librarian_core::layout::{MAX_ANNOTATION_SLOTS, MAX_OVERLAY_ITEMS};
    use librarian_core::layout::{OverlayKind as Kind, Overlays, PageOverlay};
    let annotations = page.annotations();
    let count = annotations.len();
    let mut survey = Overlays {
        complete: count <= MAX_ANNOTATION_SLOTS,
        items: Vec::new(),
    };
    for index in 0..count.min(MAX_ANNOTATION_SLOTS) {
        let Ok(a) = annotations.get(index) else {
            survey.complete = false;
            continue;
        };
        let subtype = a.annotation_type();
        if let OverlayScope::Redactions = scope {
            // Check every subtype, including hidden slots. Only redaction
            // geometry belongs to this audit. A popup can be outside the
            // crop box without obscuring the disposition of a redaction.
            match subtype {
                A::Redacted => {}
                A::Unknown => {
                    survey.complete = false;
                    continue;
                }
                _ => continue,
            }
        }
        let kind = match subtype {
            A::Link => continue, // Surveyed by the link reader.
            A::Text | A::Popup => Kind::Note,
            A::FileAttachment => Kind::Attachment,
            A::Redacted => Kind::Redaction,
            A::Widget | A::XfaWidget => match a.as_form_field().map(|f| f.field_type()) {
                Some(F::Checkbox) => Kind::Checkbox,
                Some(F::RadioButton) => Kind::Radio,
                Some(F::Text) => Kind::TextField,
                Some(F::ComboBox | F::ListBox) => Kind::Choice,
                Some(F::Signature) => Kind::Signature,
                _ => Kind::Widget,
            },
            A::FreeText
            | A::Line
            | A::Square
            | A::Circle
            | A::Polygon
            | A::Polyline
            | A::Highlight
            | A::Underline
            | A::Squiggly
            | A::Strikeout
            | A::Stamp
            | A::Caret
            | A::Ink => Kind::Markup,
            _ => Kind::Other,
        };
        if survey.items.len() == MAX_OVERLAY_ITEMS {
            survey.complete = false;
            break;
        }
        let hidden = a.is_hidden() || a.is_printable_but_not_viewable();
        let bbox = a.bounds().ok().and_then(|r| {
            let (x0, y0, x1, y1) = (
                r.left().value,
                r.bottom().value,
                r.right().value,
                r.top().value,
            );
            if ![x0, y0, x1, y1].into_iter().all(f32::is_finite) {
                return None;
            }
            let r = display.rect([(x0, y0), (x1, y0), (x1, y1), (x0, y1)]);
            let clipped = Rect::from_edges(
                r.x.max(0.),
                r.y.max(0.),
                r.right().min(width),
                r.bottom().min(display.height),
            );
            (clipped.finite() && clipped.w > 0. && clipped.h > 0.).then_some(clipped)
        });
        if bbox.is_none() && !hidden {
            survey.complete = false;
        }
        survey.items.push(PageOverlay {
            index: index as u32,
            kind,
            hidden,
            bbox,
        });
    }
    survey
}

/// Guard a common PDF failure mode: text is still selectable, but a solid
/// vector fill obscures it. Retain the original words for inspection. This
/// cannot establish that a document is redacted or suitable for disclosure.
fn covered_slots(
    page: &PdfPage<'_>,
    number: u32,
    (width, height): (f32, f32),
    words: &[Word],
    fills: &[Rect],
    eligible: impl Fn(usize, &Word) -> bool,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<Vec<usize>> {
    const MAX_PAIRS: usize = 16_000_000;
    if fills.is_empty() || width <= 0. || height <= 0. {
        return Ok(Vec::new());
    }
    let mut boxes: Vec<_> = fills
        .iter()
        .filter(|r| r.finite() && r.h > 0. && r.w > 0.)
        .collect();
    if words.len().saturating_mul(boxes.len()) > MAX_PAIRS {
        // A filled path can contribute the same rectangle both as
        // background and as later paint. Charge each distinct area once.
        boxes.sort_unstable_by_key(|b| [b.x, b.y, b.w, b.h].map(f32::to_bits));
        boxes.dedup_by_key(|b| [b.x, b.y, b.w, b.h].map(f32::to_bits));
    }
    // An enclosed word stops at its first containing fill. Charge
    // only attempted pairs and discard the entire page on exhaustion.
    let mut remaining = MAX_PAIRS;
    let mut covered = Vec::new();
    for (i, word) in words.iter().enumerate() {
        if i.is_multiple_of(4096) {
            check()?;
        }
        let r = word.bbox;
        let eligible_word = r.area() > 0. && eligible(i, word);
        if !eligible_word {
            continue;
        }
        for b in &boxes {
            remaining = remaining
                .checked_sub(1)
                .ok_or(crate::studio::JobIssue::CoverBudget(number))?;
            if remaining.is_multiple_of(16_384) {
                check()?;
            }
            if b.x <= r.x && b.y <= r.y && b.right() >= r.right() && b.bottom() >= r.bottom() {
                covered.push(i);
                break;
            }
        }
    }
    if covered.is_empty() {
        return Ok(Vec::new());
    }
    let preview = page
        .render_with_config(
            &PdfRenderConfig::new()
                .set_target_width(((width * 2.5).ceil() as i32).clamp(720, 2200))
                .set_maximum_height(3200)
                .limit_render_image_cache_size(true),
        )?
        .as_image()?;
    let (sx, sy) = (
        preview.width() as f32 / width,
        preview.height() as f32 / height,
    );
    use image::GenericImageView;
    let mut blocked = Vec::new();
    let mut budget = 32_000_000u64;
    for i in covered {
        let word = &words[i];
        let r = word.bbox;
        if r.x < 0. || r.y < 0. || r.right() > width || r.bottom() > height {
            continue;
        }
        let (x, y) = ((r.x * sx).floor() as u32, (r.y * sy).floor() as u32);
        let right = ((r.right() * sx).ceil() as u32).min(preview.width());
        let bottom = ((r.bottom() * sy).ceil() as u32).min(preview.height());
        if right <= x || bottom <= y || u64::from(right - x) * u64::from(bottom - y) < 12 {
            continue;
        }
        budget = budget
            .checked_sub(u64::from(right - x) * u64::from(bottom - y))
            .with_context(|| crate::studio::JobIssue::CoverBudget(number))?;
        let sample = preview.get_pixel(x, y).0;
        let uniform = (y..bottom).all(|v| {
            (x..right).all(|u| {
                let color = preview.get_pixel(u, v).0;
                (0..3).all(|j| color[j].abs_diff(sample[j]) <= 6)
            })
        });
        // An inaccurate OCR rectangle often lies entirely on white paper.
        // For hidden text, act only on a distinctly dark, uniform surface.
        if uniform && (!word.hidden || sample[..3].iter().all(|&v| v <= 48)) {
            blocked.push(i);
        }
    }
    Ok(blocked)
}

// A project may have been imported before Studio checked late backgrounds.
// Revisit the source, independent of the layout's list of cell fills. No
// stored projection or edit is rewritten as a result of this check.
pub(crate) fn check_overpaint(
    page: &PdfPage<'_>,
    input: &PageInput,
    eligible: impl Fn(usize, &Word) -> bool,
    mut check: impl FnMut() -> Result<()>,
) -> Result<()> {
    overpaint_candidates(page, input, eligible, &mut check).map(|_| ())
}

pub(crate) fn overpaint_candidates(
    page: &PdfPage<'_>,
    input: &PageInput,
    eligible: impl Fn(usize, &Word) -> bool,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<Vec<Rect>> {
    let (width, height, display) = page_geometry(page);
    let mut drawn = Drawn {
        only_overpaint: true,
        ..Default::default()
    };
    walk(
        page.objects().iter(),
        &mut Vec::new(),
        &display,
        width * height,
        &mut drawn,
        0,
    );
    let direct = paint::inspect(page, display, input.number, check)?;
    if drawn.overpaint.is_empty() && direct.is_empty() {
        return Ok(drawn.overpaint);
    }
    if (input.width, input.height) != (width, height)
        || (!direct.is_empty() && input.pdf_to_view.is_none())
        || input
            .pdf_to_view
            .is_some_and(|stored| stored != display.matrix())
    {
        bail!(
            "The page geometry on page {} no longer matches the original. Import the PDF into a new project.",
            input.number
        );
    }
    let hidden = covered_slots(
        page,
        input.number,
        (width, height),
        &input.words,
        &drawn.overpaint,
        &eligible,
        check,
    )?;
    if !hidden.is_empty() || direct.iter().any(|r| r.unaccounted(input, &eligible)) {
        bail!(
            "Page {} contains a reading obscured by a later fill. Inspect the PDF and import it into a new project before using this reading.",
            input.number
        );
    }
    Ok(drawn.overpaint)
}

// A sparse title sheet cannot establish an OCR layer by word count. Check
// individual image placements, not the bounding union of unrelated tiles.
fn recognize_sparse_layer(page: &PdfPage<'_>, input: &mut PageInput) -> Result<()> {
    let sheet = Rect::new(0., 0., input.width, input.height);
    if !(1..=7).contains(&input.words.len())
        || !input
            .words
            .iter()
            .all(|w| w.hidden && matches!(w.origin, Origin::Native))
        || !sheet.area().is_finite()
        || sheet.w < 1.
        || sheet.h < 1.
    {
        return Ok(());
    }
    let mut preview = None;
    // Isolated letters and digits may be a single stroke. Require independent
    // multi-stroke support on the same line, regardless of source word order.
    let mut anchors = Vec::new();
    let mut singles = Vec::new();
    for (index, word) in input.words.iter_mut().enumerate() {
        let r = word.bbox;
        if word.excluded.is_some()
            || !r.finite()
            || r.w <= 0.
            || r.h <= 0.
            || r.x < 0.
            || r.y < 0.
            || r.right() > sheet.w
            || r.bottom() > sheet.h
            || !input.images.iter().any(|image| {
                image.intersection_area(&sheet) >= 0.9 * sheet.area()
                    && image.x <= r.x
                    && image.y <= r.y
                    && image.right() >= r.right()
                    && image.bottom() >= r.bottom()
            })
        {
            continue;
        }
        let pixels = match &preview {
            Some(pixels) => pixels,
            None => preview.insert(
                page.render_with_config(
                    &PdfRenderConfig::new()
                        .set_target_width((sheet.w * 2.5).ceil().min(2048.) as i32)
                        .set_maximum_height(2048)
                        .limit_render_image_cache_size(true),
                )?
                .as_image()?
                .into_luma8(),
            ),
        };
        let single = word.text.chars().count() == 1 && word.text.starts_with(char::is_alphanumeric);
        if text_like_ink(pixels, sheet, r, false) {
            word.origin = Origin::OcrLayer;
            anchors.push((word.line, r));
        } else if single && text_like_ink(pixels, sheet, r, true) {
            singles.push(index);
        }
    }
    for index in singles {
        let word = &mut input.words[index];
        let r = word.bbox;
        if anchors.iter().any(|(line, a)| {
            let gap = (r.x - a.right()).max(a.x - r.right());
            *line == word.line
                && (0.0..=a.h * 1.5).contains(&gap)
                && a.overlap_y(&r) >= 0.6 * a.h.min(r.h)
        }) {
            word.origin = Origin::OcrLayer;
        }
    }
    Ok(())
}

// Look for separated strokes across several scan lines inside the word.
// Contrast alone can be the edge of a solid rectangle or a stray speck.
fn text_like_ink(pixels: &image::GrayImage, sheet: Rect, r: Rect, single: bool) -> bool {
    let sx = pixels.width() as f32 / sheet.w;
    let sy = pixels.height() as f32 / sheet.h;
    let left = (r.x * sx).floor() as u32;
    let top = (r.y * sy).floor() as u32;
    let right = ((r.right() * sx).ceil() as u32).min(pixels.width());
    let bottom = ((r.bottom() * sy).ceil() as u32).min(pixels.height());
    let width = right.saturating_sub(left);
    let height = bottom.saturating_sub(top);
    if width < 4 || height < 4 {
        return false;
    }
    let mut ink = 0;
    let mut stroke_rows = 0;
    let mut isolated_rows = 0;
    for y in top..bottom {
        let mut runs = 0;
        let mut dark = false;
        for x in left..right {
            let value = pixels.get_pixel(x, y).0[0];
            if value < 144 {
                ink += 1;
                if !dark {
                    runs += 1;
                    dark = true;
                }
            } else if value > 192 {
                dark = false;
            }
        }
        if single && runs > 0 {
            // Check both sides of the stroke, beyond the tight PDF box.
            // An edge of a larger fill is insufficient.
            let inset = width.div_ceil(2);
            if right + inset < pixels.width()
                && left >= inset
                && pixels.get_pixel(left - inset, y).0[0] > 192
                && pixels.get_pixel(right + inset, y).0[0] > 192
            {
                isolated_rows += 1;
            }
        }
        if runs >= 2 {
            stroke_rows += 1;
        }
    }
    let area = width * height;
    let shape = if single {
        isolated_rows * 2 >= height
    } else {
        stroke_rows >= 2 && stroke_rows * 6 >= height
    };
    shape && ink * 50 >= area && ink * 3 <= area * 2
}

pub fn pdf_input(pdf: &PdfDocument<'_>) -> Result<DocumentInput> {
    let mut repeated = Vec::new();
    let mut input = mine_pdf(pdf, false, &mut repeated, &mut || Ok(()))?;
    overprint::apply(&mut input.pages, repeated, &HashMap::new());
    Ok(input)
}

fn page_links(page: &PdfPage<'_>, display: Display) -> Vec<Link> {
    let mut links = Vec::new();
    for link in page.links().iter().take(2000) {
        let Ok(rect) = link.rect() else {
            continue;
        };
        let rect = display.rect([
            (rect.left().value, rect.bottom().value),
            (rect.right().value, rect.bottom().value),
            (rect.right().value, rect.top().value),
            (rect.left().value, rect.top().value),
        ]);
        let uri = link
            .action()
            .and_then(|a| a.as_uri_action().and_then(|u| u.uri().ok()));
        let target = link
            .destination()
            .and_then(|d| d.page_index().ok())
            .or_else(|| {
                let action = link.action()?;
                let local = action.as_local_destination_action()?;
                local.destination().ok()?.page_index().ok()
            })
            .map(|p| p as u32 + 1);
        if rect.finite() && (uri.is_some() || target.is_some()) {
            links.push(Link {
                rect,
                uri,
                page: target,
            });
        }
    }
    links
}

fn page_geometry(page: &PdfPage<'_>) -> (f32, f32, Display) {
    let (width, height) = (page.width().value, page.height().value);
    let page_rotation = page.rotation();
    let rotation_known = page_rotation.is_ok();
    let rotation = match page_rotation {
        Ok(PdfPageRenderRotation::Degrees90) => 1,
        Ok(PdfPageRenderRotation::Degrees180) => 2,
        Ok(PdfPageRenderRotation::Degrees270) => 3,
        _ => 0,
    };
    let bounds = page.boundaries().bounding();
    let verified_bounds = rotation_known && bounds.is_ok();
    let user = bounds
        .map(|b| b.bounds)
        .unwrap_or_else(|_| page.page_size());
    let display = Display {
        verified_bounds,
        upright: rotation_known && rotation == 0,
        rotation,
        left: user.left().value,
        bottom: user.bottom().value,
        right: user.right().value,
        top: user.top().value,
        height,
    };
    (width, height, display)
}

/// The form reader checks the current page and its display transform with
/// the same annotation rules as the original Studio import.
pub(crate) fn original_overlays(
    page: &PdfPage<'_>,
    p: &PageInput,
    scope: OverlayScope,
) -> (librarian_core::layout::Overlays, bool) {
    let (width, height, display) = page_geometry(page);
    // Fallback dimensions can be useful to open the page. They do not
    // establish the coordinate frame for an annotation or slot report.
    let same = display.verified_bounds
        && (width, height) == (p.width, p.height)
        && p.pdf_to_view == Some(display.matrix());
    (pdf_overlays(page, display, width, scope), same)
}

fn unopened(pdf: &PdfDocument<'_>, index: PdfPageIndex) -> PageInput {
    let size = pdf.pages().page_size(index);
    let (width, height) = size.map_or((612.0, 792.0), |size| {
        (size.width().value, size.height().value)
    });
    PageInput {
        number: index as u32 + 1,
        width,
        height,
        unopened: true,
        ..PageInput::default()
    }
}

fn mine_pdf(
    pdf: &PdfDocument<'_>,
    studio: bool,
    repeated: &mut Vec<overprint::Proof>,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<DocumentInput> {
    let mut fonts: Vec<Font> = Vec::new();
    let mut font_index = HashMap::new();
    let mut catalogs = tabular::Catalogs::default();
    let mut math = mathematics::Catalog::default();
    let mut reverse_crops = 64;
    let mut segment_crops = 64;
    let mut faces: Vec<Option<face::Face>> = Vec::new();
    let mut pages = Vec::new();
    let mut measurements = Vec::new();
    for index in 0..pdf.pages().len() {
        check()?;
        let Ok(mut page) = pdf.pages().get(index) else {
            anyhow::ensure!(
                studio,
                "Cannot inspect annotations on page {}",
                index as u32 + 1
            );
            pages.push(unopened(pdf, index));
            continue;
        };
        let (mut width, mut height, mut display) = page_geometry(&page);
        let links = page_links(&page, display);
        let marked = markup(&page, display, studio);
        let mut form = forms::Form::default();
        let mut retry_clipped = None;
        let mut own = usize::MAX;
        let number = index as u32 + 1;
        if !studio {
            match forms::survey(&page, display, number, check) {
                Ok(found) => form = found,
                Err(err) => {
                    let Some(run) = err.downcast_ref::<paint::NoInk>() else {
                        return Err(err);
                    };
                    if pdf.pages().len() != 1 || !page.annotations().is_empty() {
                        return Err(err);
                    }
                    retry_clipped = Some(run.0);
                }
            }
            if form.drawn {
                own = page.objects().len();
                page.flatten()?;
                drop(page);
                page = pdf.pages().get(index)?;
                (width, height, display) = page_geometry(&page);
            }
        }
        let rotation = display.rotation;
        // Text positions are reported in page user space; the visible page may
        // be an offset or rotated window onto it.
        let to_rect = |r: PdfRect| {
            display.rect([
                (r.left().value, r.bottom().value),
                (r.right().value, r.bottom().value),
                (r.right().value, r.top().value),
                (r.left().value, r.top().value),
            ])
        };
        let mut words = Vec::new();
        let mut cells: Vec<spacing::Cell> = Vec::new();
        let mut ranges = Vec::new();
        let mut pale = Vec::new();
        let mut marks: Vec<leftward::Mark> = Vec::new();
        let (mut text_chars, mut bad_chars, mut line) = (0u32, 0u32, 0u32);
        let (text, clip_reading, verified_count) = if let Some(trigger) = retry_clipped {
            let (checked, n, count) =
                paint::visible_text(&page, display, number, trigger, check)
                    .with_context(|| format!("Cannot complete the cover check on page {number}"))?;
            (checked, Some(n), Some(count))
        } else {
            let Ok(text) = page.text() else {
                pages.push(unopened(pdf, index));
                continue;
            };
            (text, None, None)
        };
        // Clipped character slots refer to the exact restored PDFium view.
        // A changed count invalidates every omission, including at the tail.
        if verified_count.is_some_and(|n| usize::try_from(text.len()).ok() != Some(n)) {
            return Err(paint::Inconclusive.into());
        }
        let chars = text.chars();
        if verified_count.is_some_and(|n| chars.len() != n) {
            return Err(paint::Inconclusive.into());
        }
        let mut current: Option<Pending> = None;
        let mut measured_runs = Vec::new();
        let mut flush = |current: &mut Option<Pending>, words: &mut Vec<Word>, line: u32| {
            if let Some(mut p) = current.take() {
                ranges.push(p.first_index..p.end_index);
                cells.push(spacing::Cell {
                    bounds: p.cell,
                    first: p.first_index,
                });
                if !studio && p.runs.len() > 1 && !p.rotated {
                    (p.size, p.baseline) = p.base();
                }
                let mut scripts = p.scripts();
                // Keep a potential leading footnote apart until the font
                // is known broken. A trailing mark has its own print run.
                if studio && !scripts.is_empty() {
                    let runs = &scripts;
                    if runs.first().is_some_and(|s| {
                        s.start == 0 && !s.lowered && (s.end as usize) < p.text.len()
                    }) {
                        measured_runs.push(grouping::Prefix {
                            slot: words.len(),
                            text: p.text.clone(),
                            bounds: p.bbox,
                            runs: std::mem::take(&mut scripts),
                        });
                    } else if !display.upright || !raised_tail(&p, &scripts) {
                        scripts.clear();
                    }
                }
                words.push(Word {
                    native_measurements: None,
                    digit_source: None,
                    tabular_digits: Vec::new(),
                    currency_signs: Vec::new(),
                    math_sign: None,
                    ink_font: None,
                    superscript_start: raised_digits(&p, &chars, display),
                    scripts,
                    marks: Marks::default(),
                    text: p.text,
                    // Outside the clip is not evidence of a hidden OCR layer.
                    // Keep the original slot but never promote it as a scan.
                    excluded: p.clipped.then_some(Exclusion::Invisible),
                    bbox: p.bbox,
                    font: p.font,
                    size: p.size,
                    line,
                    baseline: p.baseline,
                    hyphen: p.hyphen,
                    scan_top: None,
                    contrasting_ink: None,
                    hidden: p.hidden && !p.clipped,
                    rotated: p.rotated,
                    quarter_turns: p.quarter_turns,
                    leftward: false,
                    corroborated: false,
                    origin: Origin::Native,
                    confidence: 1.0,
                    reread: false,
                });
            }
        };
        let mut glyphs = tabular::Glyphs::default();
        let mut unlabelled = face::Unlabelled::default();
        let mut tabular_digits = Vec::new();
        let mut consumed_until = 0;
        let mut shifted = None;
        let masked = clip_reading
            .as_ref()
            .map_or(&[][..], |m| m.characters.as_slice());
        let mut cuts = masked.iter().map(|&i| i as usize).peekable();
        let mut visited = 0;
        for character in chars.iter() {
            let at = character.index();
            if at.is_multiple_of(1024) {
                check()?;
            }
            if !masked.is_empty() && at != visited {
                return Err(paint::Inconclusive.into());
            }
            visited += 1;
            if cuts.next_if_eq(&at).is_some() {
                flush(&mut current, &mut words, line);
                continue;
            }
            let stop = cuts.peek().copied().unwrap_or(usize::MAX);
            if character.index() < consumed_until {
                continue;
            }
            let raw = character.unicode_value();
            let mut c = if let Some(c) = char::from_u32(raw) {
                c
            } else if at + 1 < stop
                && let Some(c) = supplementary::same_glyph(&chars, &character, raw)
            {
                consumed_until = character.index() + 2;
                c
            } else {
                '\0'
            };
            // Some subset fonts map a painted glyph to a control code. A
            // real CR/LF inserted by PDFium has no ink. Keep the bounds of a
            // printed but undecodable glyph so a local reread can address it.
            // U+0002 is PDFium's end-of-line hyphen marker.
            if (c.is_control() && c != '\u{2}') || c == char::REPLACEMENT_CHARACTER {
                let printed = matches!(character.is_generated(), Ok(false))
                    && !unpainted(character.render_mode().ok())
                    && character.tight_bounds().is_ok_and(|bounds| {
                        let r = to_rect(bounds);
                        r.finite() && r.w > 0.05 && r.h > 0.05
                    });
                if printed {
                    c = char::REPLACEMENT_CHARACTER;
                } else if !c.is_whitespace() {
                    text_chars += 1;
                    bad_chars += 1;
                    continue;
                }
            }
            if symbols::private(c)
                && let Some(known) = symbols::decoded(&character.font_name(), c)
            {
                c = known;
            }
            if clip_reading.is_none() && matches!(c, '\u{231}' | '\u{22c}') {
                let shifted = *shifted.get_or_insert_with(|| {
                    let whole = text.all();
                    let blanks = whole.chars().filter(|c| *c == '\u{231}').count();
                    let inkless = character
                        .tight_bounds()
                        .is_ok_and(|bounds| to_rect(bounds).h <= 0.05);
                    blanks * 40 >= whole.chars().count() || inkless
                });
                if shifted {
                    c = if c == '\u{231}' { ' ' } else { '-' };
                }
            }
            if c == '\n' || c == '\r' {
                flush(&mut current, &mut words, line);
                if c == '\n' {
                    line += 1;
                }
                continue;
            }
            if c.is_whitespace() {
                flush(&mut current, &mut words, line);
                if !studio {
                    marks.push(leftward::Mark {
                        text: c,
                        index: character.index(),
                        word: 0,
                    });
                }
                continue;
            }
            text_chars += 1;
            if c == char::REPLACEMENT_CHARACTER {
                bad_chars += 1;
            }
            // PDFium replaces every line-end hyphen with a marker, whether it is
            // a word break or part of a compound; only U+00AD is truly soft.
            let marker = c == '\u{2}';
            let soft = c == '\u{ad}';
            let Ok(bounds) = character.tight_bounds() else {
                continue;
            };
            let bbox = to_rect(bounds);
            if !bbox.finite() {
                continue;
            }
            let mode = character.render_mode().ok();
            let hidden = unpainted(mode);
            // Adjacent operators can use the same style and render mode but
            // different clipping paths. Don't inherit visibility from a prefix.
            let clipped = clip::away(&character, bounds);
            if current
                .as_ref()
                .is_some_and(|p| p.hidden != hidden || p.clipped != clipped)
            {
                flush(&mut current, &mut words, line);
            }
            if c == '⁄'
                && let Some(p) = current.as_mut().filter(|p| !p.rotated)
                && let Some((end, digits)) =
                    read_stacked_fraction(p, &chars, &character, bbox, &to_rect, stop)
            {
                consumed_until = end;
                p.end_index = end;
                text_chars += digits;
                // The slash sits on the normal text baseline. A standalone
                // fraction otherwise inherits the small, raised numerator.
                p.size = character.scaled_font_size().value;
                p.baseline = match character.origin() {
                    Ok((x, y)) if rotation == 0 => display.point(x.value, y.value).1,
                    _ => bbox.bottom(),
                };
                continue;
            }
            // PDFium emits no line break after a line-end hyphen, so a word can
            // silently wrap ("four-" / "day"). A glyph below the word and back
            // to its left starts a new line.
            if current
                .as_ref()
                .is_some_and(|p| !p.rotated && bbox.cy() > p.bbox.bottom() && bbox.x < p.bbox.x)
            {
                flush(&mut current, &mut words, line);
                line += 1;
            }
            // Font scale along the glyph's y axis is a vector. Using only
            // d collapses text at 90° and gives a negative size at 180°.
            // Only reuse successful observations of this character. The next
            // glyph can have a different matrix, clipping and render mode.
            let matrix = character.matrix().ok();
            let size = matrix.map_or_else(
                || character.scaled_font_size().value.abs(),
                |m| character.unscaled_font_size().value.abs() * m.c().hypot(m.d()),
            );
            let elsewhere = |p: &Pending| {
                (bbox.y - p.bbox.bottom()).max(p.bbox.y - bbox.bottom()) > size.max(1.0)
            };
            // A plot label can follow a tick in the PDF stream while sitting
            // several lines above it. Close the word before recording its box
            // so the editable map and Markdown agree about the two objects.
            if current.as_ref().is_some_and(|p| !p.rotated && elsewhere(p)) {
                flush(&mut current, &mut words, line);
                line += 1;
            }
            // Some files carry no space characters at all. The advance boxes
            // of neighbouring letters touch; a clear gap between them is a
            // word space the file left implicit.
            let cell = character.loose_bounds().map(&to_rect).ok();
            if let (Some(p), Some(cell)) = (current.as_ref(), cell.as_ref())
                && !p.rotated
                && cell.overlap_y(&p.bbox) > 0.0
                && ((cell.x - p.cell_right > 0.1 * size.max(1.0)
                    && (cell.x - p.cell_right > 0.1 * p.size
                        || inset_capital(p, &chars, &character, display, size, stop).is_none()))
                    // A producer may paint the rightmost placeholder first,
                    // then move back several columns without a space. The
                    // new glyph must clear both the entire accumulated
                    // advance and the printed ink by more than an em.
                    || {
                        let em = p.size.max(size).max(1.0);
                        p.cell.x - cell.right() > em && p.bbox.x - bbox.right() > em
                    })
            {
                flush(&mut current, &mut words, line);
            }
            let cell_right = cell.map_or(bbox.right(), |c| c.right());
            let glyph = if soft || marker { '-' } else { c };
            let foot = match character.origin() {
                Ok((x, y)) if rotation == 0 => display.point(x.value, y.value).1,
                _ => bbox.bottom(),
            };
            if !studio {
                marks.push(leftward::Mark {
                    text: glyph,
                    index: character.index(),
                    word: words.len(),
                });
            }
            let mut font_of = || {
                let character = &character;
                let slanted = !studio
                    && matrix.or_else(|| character.matrix().ok()).is_some_and(|m| {
                        let lean = m.c() / m.d();
                        m.b().abs() <= 0.02 * m.a().abs() && (0.12..=0.45).contains(&lean)
                    });
                let traced = !studio
                    && mode.or_else(|| character.render_mode().ok())
                        == Some(PdfPageTextRenderMode::FilledThenStroked);
                let mut measured = None;
                let look = (!studio).then(|| {
                    let weight = character.font_weight();
                    if matches!(weight, None | Some(PdfFontWeight::Custom(0))) {
                        measured = unlabelled.get(character);
                    }
                    (
                        character.font_is_italic(),
                        weight.map(|w| std::mem::discriminant(&w)),
                    )
                });
                let mut key = (character.font_name(), slanted, traced, look, 0_i8);
                if let Some(sample) = measured
                    && let Some(&id) = font_index.get(&key)
                    && let Some(first) = faces[id as usize]
                {
                    key.4 = sample.contrast(first);
                }
                match font_index.get(&key) {
                    Some(id) => *id,
                    None => {
                        let id = fonts.len() as u32;
                        let mut font = font_flags(&key.0, character);
                        font.italic |= slanted;
                        font.bold |= traced;
                        fonts.push(font);
                        faces.push(
                            measured
                                .or_else(|| (!studio).then(|| face::measure(character)).flatten()),
                        );
                        font_index.insert(key, id);
                        id
                    }
                }
            };
            // Capture the destination after every word boundary decision.
            // A skipped PDF character or a decoded surrogate pair means
            // source indices need not advance with Unicode scalars.
            if !hidden
                && !clipped
                && display.upright
                && let Some(reading) = glyphs.read(
                    &mut catalogs,
                    &character,
                    c,
                    current.as_ref().map_or(0, |p| p.text.len()),
                    bounds,
                    bbox,
                )
            {
                tabular_digits.push((words.len(), reading));
            }
            match current.as_mut() {
                // A style change inside a word keeps the word whole; the first
                // glyph describes it.
                Some(p) => {
                    p.small_digit_end = (glyph.is_ascii_digit() && size <= 0.8 * p.size)
                        .then(|| character.index() + 1);
                    if p.runs.last().is_none_or(|(_, height, level)| {
                        (size - height).abs() > 0.06 * height
                            || (foot - level).abs() > 0.05 * height
                    }) {
                        p.runs.push((p.text.len() as u32, size, foot));
                    }
                    if !studio && glyph.is_alphanumeric() && !p.text.contains(char::is_alphanumeric)
                    {
                        p.font = font_of();
                    }
                    p.text.push(glyph);
                    p.end_index = consumed_until.max(character.index() + 1);
                    p.cell_right = cell_right;
                    p.cell = p.cell.union(&cell.unwrap_or(bbox));
                    p.bbox = p.bbox.union(&bbox);
                    p.hyphen = soft;
                }
                None => {
                    if !hidden
                        && !clipped
                        && character
                            .fill_color()
                            .is_ok_and(|c| c.red().min(c.green()).min(c.blue()) >= 252)
                    {
                        pale.push(words.len());
                    }
                    let font = font_of();
                    let baseline = foot;
                    let angle = (writing_angle(&character, matrix) + 90.0 * f32::from(rotation))
                        .rem_euclid(360.0);
                    let rotated = angle > 5.0 && angle < 355.0;
                    let cardinal = (angle / 90.0).round();
                    let quarter_turns = if (angle - cardinal * 90.0).abs() <= 5.0 {
                        cardinal as u32 % 4
                    } else {
                        0
                    };
                    current = Some(Pending {
                        text: glyph.to_string(),
                        first_index: character.index(),
                        end_index: consumed_until.max(character.index() + 1),
                        small_digit_end: None,
                        bbox,
                        cell_right,
                        cell: cell.unwrap_or(bbox),
                        baseline,
                        font,
                        size,
                        hyphen: soft,
                        hidden,
                        clipped,
                        rotated,
                        quarter_turns,
                        runs: vec![(0, size, foot)],
                    });
                }
            }
        }
        if !masked.is_empty() && (visited != chars.len() || cuts.next().is_some()) {
            return Err(paint::Inconclusive.into());
        }
        flush(&mut current, &mut words, line);

        let blank_text_preview = check_pale_text(&page, width, height, &mut words, &pale);
        pale_overlap::inspect(&page, &chars, &mut words, &ranges, &pale, check)?;
        tabular::bind(&mut words, tabular_digits);
        if !studio {
            if leftward::present(&marks) {
                leftward::rebuild(&page, display, &chars, &marks, &mut words, &mut cells);
                ranges.clear();
            }
            // Treat a cut between adjacent words as a hard boundary,
            // including any whitespace synthesized beside it.
            let mut separated = std::collections::HashSet::new();
            if !masked.is_empty() {
                for pair in cells.windows(2) {
                    let (a, b) = (pair[0].first as u32, pair[1].first as u32);
                    let pos = masked.partition_point(|&i| i < a.min(b));
                    if masked.get(pos).is_some_and(|&i| i <= a.max(b)) {
                        separated.insert(pair[1].first);
                    }
                }
            }
            spacing::mend(&mut words, &cells, &mut ranges, |first| {
                if !masked.is_empty()
                    && (separated.contains(&first)
                        || first
                            .checked_sub(1)
                            .is_some_and(|i| masked.binary_search(&(i as u32)).is_ok()))
                {
                    return true;
                }
                let blank = first.checked_sub(1).and_then(|at| chars.get(at).ok());
                blank.is_some_and(|c| {
                    c.unicode_char().is_some_and(char::is_whitespace)
                        && matches!(c.is_generated(), Ok(false))
                })
            });
        }
        // Spacing may have joined adjacent slots. Do not bind pre-join
        // ranges to different words if a form later adds new slots.
        if !studio && words.len() != ranges.len() {
            ranges.clear();
        }
        forms::readings(&mut form, &words);
        forms::fill(&form, &mut words, || {
            fonts.push(Font {
                name: "field".into(),
                ..Font::default()
            });
            faces.push(None);
            fonts.len() as u32 - 1
        });
        let mut drawn = Drawn::default();
        let mut chain = Vec::new();
        walk(
            page.objects().iter().take(own),
            &mut chain,
            &display,
            width * height,
            &mut drawn,
            0,
        );
        let mut added = Drawn::default();
        if form.drawn {
            walk(
                page.objects().iter().skip(own),
                &mut chain,
                &display,
                width * height,
                &mut added,
                0,
            );
        }
        drawn.images.append(&mut added.images);
        drawn.drawings.append(&mut added.drawings);
        drawn.outlined.append(&mut added.outlined);
        added.fills.append(&mut added.rules);
        added
            .fills
            .append(&mut forms::unframe(&form, &mut drawn.rules));
        let mut covered_text = Vec::new();
        let mut overlays = studio.then(|| pdf_overlays(&page, display, width, OverlayScope::All));
        // Both readers retain the source slots. A filled path may cover
        // only part of a text object (for example three fields in a row),
        // so the object-level check cannot stand in for the pixel check.
        let mut covers = drawn.overpaint;
        covers.extend_from_slice(&drawn.fills);
        if let Some(survey) = &mut overlays {
            let mut remaining = 2_000_000;
            for run in paint::inspect(&page, display, number, check)? {
                let evidence =
                    run.exclude(&page, number, &chars, &mut words, &ranges, &mut remaining)?;
                survey.complete &= !evidence.slots.is_empty();
                covered_text.push(evidence);
            }
            covered_text.sort_by_key(|r| r.object);
            // Annotation rectangles are only candidates. Require the actual
            // page pixels to be uniform before excluding a covered word.
            covers.extend(
                survey
                    .items
                    .iter()
                    .filter(|a| {
                        !a.hidden
                            && matches!(
                                a.kind,
                                librarian_core::layout::OverlayKind::Redaction
                                    | librarian_core::layout::OverlayKind::Markup
                            )
                    })
                    .filter_map(|a| a.bbox),
            );
        }
        for i in covered_slots(
            &page,
            number,
            (width, height),
            &words,
            &covers,
            |_, w| w.excluded.is_none(),
            check,
        )? {
            words[i].excluded = Some(Exclusion::Covered);
        }
        let (color_boxes, rendered_boxes, paint_observations) =
            drawn.colors.finish(&page, display, &words);
        let tints = color_boxes::text_tints(drawn.tints, &paint_observations);
        let mut input = PageInput {
            regions: None,
            number,
            pdf_to_view: Some(display.matrix()),
            width,
            height,
            words,
            images: drawn.images,
            index_letters: vec![],
            ligature: None,
            covered_text,
            raster_regions: vec![],
            scan_frame: None,
            recovery_rejected_strips: None,
            list_markers: vec![],
            markers_checked: false,
            overlays,
            omitted_printable_widgets: (form.omitted_widgets > 0).then_some(form.omitted_widgets),
            omitted_clipped_runs: clip_reading.as_ref().map(|c| c.objects.len() as u32),
            clip_reading,
            rules: drawn.rules,
            fills: drawn.fills,
            drawings: drawn.drawings,
            color_boxes,
            rendered_boxes,
            paint_observations,
            outlined: drawn.outlined,
            residue: None,
            frames: added.fills,
            unopened: false,
            blank_text_preview,
            links,
            text_chars,
            bad_chars,
        };
        if studio {
            recognize_sparse_layer(&page, &mut input)?;
            input.screen_invisible();
        }
        // Form frames are already gone. Both readers consult only the
        // continuous, painted rules here. Restore the full layout evidence
        // before recording the raw input or reconstructing a table.
        let windows = PageWindows::new(&page);
        if display.upright {
            reverse_ink::check_segments(
                &windows,
                &input,
                &drawn.segmented_bars,
                &mut drawn.layout_only,
                &mut segment_crops,
            )?;
        }
        let layout_rules = (!drawn.layout_only.is_empty()).then(|| {
            let marks = input
                .rules
                .iter()
                .filter(|r| !drawn.layout_only.contains(&rule_key(r)))
                .copied()
                .collect();
            std::mem::replace(&mut input.rules, marks)
        });
        let mut checked_marks = true;
        if studio {
            // Keep Studio's original slots, links and overpaint indices intact.
            // Apply the same geometric evidence to whole words only. Use
            // the same comparison budget as the redline boundary pass.
            let features = input
                .rules
                .iter()
                .filter(|r| r.h <= 1.5 && r.w >= 3.)
                .count()
                .saturating_mul(2)
                .saturating_add(tints.len())
                .saturating_add(marked.len());
            checked_marks = features.saturating_mul(input.words.len()) <= 2_000_000;
            if features > 0 && checked_marks {
                layout::mark_words(&mut input, &tints, &marked);
            }
        } else {
            let mark = |p: &mut PageInput| layout::mark_words(p, &tints, &marked);
            if !redlines::try_mark(&mut input, &mut ranges, &chars, to_rect, mark) {
                mark(&mut input);
            }
        }
        if display.upright {
            strokes::observe(&mut input, &ranges, &chars, to_rect, &marked);
        }
        if let Some(rules) = layout_rules {
            input.rules = rules;
        }
        if display.upright && checked_marks && !pale.is_empty() {
            reverse_ink::observe(
                &windows,
                &mut input,
                &drawn.reverse_bars,
                &ranges,
                &chars,
                to_rect,
                &mut reverse_crops,
            )?;
        }
        tabular::apply(&mut input.words, &mut input.bad_chars);
        for word in &mut input.words {
            if word.superscript_start.is_some()
                && (word.excluded.is_some()
                    || word.hidden
                    || fonts[word.font as usize].mono
                    || input.links.iter().any(|link| {
                        word.bbox.x < link.rect.right()
                            && word.bbox.right() > link.rect.x
                            && word.bbox.overlap_y(&link.rect) > 0.0
                    }))
            {
                word.superscript_start = None;
            }
        }
        if display.upright && checked_marks {
            math.restore(&windows, &mut input, &fonts, &chars, &ranges, to_rect);
        }
        overprint::observe(&input, &chars, &ranges, repeated);
        grouping::Positions {
            runs: measured_runs,
            ranges: &ranges,
            chars: &chars,
            display,
        }
        .collect(&input, pages.len(), to_rect, &mut measurements);
        pages.push(input);
    }
    let mut usage = vec![0; fonts.len()];
    for word in pages.iter().flat_map(|page| &page.words) {
        if let Some(count) = usage.get_mut(word.font as usize) {
            // Do not let a longer UTF-8 representation change the
            // relative usage of fonts in the original file.
            *count += word
                .math_sign
                .as_ref()
                .and_then(|r| char::from_u32(r.original))
                .map_or(word.text.len(), char::len_utf8);
        }
    }
    face::judge(&mut fonts, &faces, &usage);
    let heights: Vec<f32> = pages.iter().map(|p| p.height).collect();
    let mut input = DocumentInput {
        format: "pdf".to_owned(),
        fonts,
        outline: outline(pdf, &heights),
        pages,
    };
    if !input.pages.iter().any(|p| p.clip_reading.is_some()) {
        operators::restore(&mut input);
    }
    grouping::apply(&mut input, measurements);
    Ok(input)
}
