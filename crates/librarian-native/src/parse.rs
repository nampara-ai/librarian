//! Fast deterministic parsing: crack the file, extract positioned words with
//! font evidence plus everything drawn on the page, and rebuild layout without
//! model calls.
mod accents;
mod blackout;
mod cipher;
mod clip;
mod codepage;
mod covers;
mod decoding;
mod downward;
mod earlier;
mod face;
mod facsimile;
mod figures;
pub(crate) mod fluency;
mod forms;
mod frames;
mod halo;
mod illustrations;
mod indic;
mod ink;
pub mod invoice;
mod keyed;
mod leftward;
mod letters;
mod level;
mod linked;
mod notation;
mod omitted;
mod operators;
mod outlines;
mod paint;
mod pictures;
mod proof;
pub(crate) mod raster;
mod refinement;
mod residue;
mod rows;
mod scans;
pub mod scene;
mod shapes;
mod sheets;
mod signatures;
mod spacing;
mod standby;
mod supplementary;
pub(crate) mod symbols;
mod tabular;
mod thai;
mod transcript;
mod twice;
mod type1;
pub(crate) use decoding::Alphabets;
pub(crate) use forms::check_source_annotations;
pub(crate) use frames::tiff_frames;
pub(crate) use pictures::{crop_region, crop_region_with_origin, render_page, try_render_crop};
pub(crate) use refinement::{structure_for_studio, structure_skip};
pub(crate) use scans::read_page_from_ink;
pub use standby::Standby;

use crate::{
    hands::Stock,
    inference,
    structure::{Structure, transcripts},
};
use anyhow::{Context, Result, bail};
use librarian_charts::Frame;
use librarian_core::layout::{
    self, Document, DocumentInput, Exclusion, Font, Link, Marks, Origin, OutlineItem, PageInput,
    Rect, ScriptRun, Tag, Upright, Word,
};
use librarian_tags::{Owner, Tagged};
pub use pdfium_render::prelude::Pdfium;
use pdfium_render::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    cell::LazyCell,
    collections::HashMap,
    path::{Path, PathBuf},
    time::Instant,
};
use unicode_normalization::char::{compose, is_combining_mark};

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
    /// One-based pages with known work skipped during requested OCR.
    /// They may still have native text or other successful readings.
    pub unread_pages: Vec<u32>,
    pub structure_pages: Vec<u32>,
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

/// Where the text recognizer is, for the check of restored fonts.
static ENGINES: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Bind PDFium: an explicit library path, the managed engine folder, or the
/// engines folder bundled beside the executable.
pub fn pdfium(library_root: &Path, explicit: Option<&Path>) -> Result<Pdfium> {
    let _ = ENGINES.set(library_root.join("engines"));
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
                .filter(|languages| !languages.is_empty())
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
    fn observe(&mut self, image: &image::DynamicImage) -> Result<crate::ocr::Observation> {
        (**self).observe(image)
    }

    fn glance(&mut self, image: &image::DynamicImage) -> Result<Vec<crate::ocr::OcrWord>> {
        (**self).glance(image)
    }

    fn alphabets(&self) -> Option<Alphabets> {
        (**self).alphabets()
    }

    fn missed(&mut self) -> Vec<[f32; 4]> {
        (**self).missed()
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

    fn glance(&mut self, image: &image::DynamicImage) -> Result<Vec<crate::ocr::OcrWord>> {
        self.read(image)
    }

    /// Give back the memory of the models. The next picture loads them again.
    fn rest(&mut self) {}

    /// The scripts that it can read.
    fn alphabets(&self) -> Option<Alphabets> {
        None
    }

    /// The places of the lines that it left out of its last reading.
    fn missed(&mut self) -> Vec<[f32; 4]> {
        Vec::new()
    }
}

impl ReadRaster for Reader {
    fn crew(&mut self) -> Option<(Recruit, &mut (dyn ReadRaster + Send))> {
        let recruit: Recruit = match self {
            Reader::Paddle(engine) => {
                let multilingual = engine.multilingual;
                let engines = engine.engines().to_owned();
                let vision = engine.vision().map(crate::ocr::Vision::again);
                let vision = vision.and_then(Result::ok);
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
                let primary = engine.observe(image, || Ok(()))?.1;
                if engine.multilingual
                    && let Some(words) = crate::ocr::recovery::read(image, &primary.words)
                {
                    // The substitute reading did not use the same detector.
                    engine.missed();
                    return Ok(words.into());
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

    fn glance(&mut self, image: &image::DynamicImage) -> Result<Vec<crate::ocr::OcrWord>> {
        match self {
            Reader::Paddle(engine) => engine.glance(image),
            Reader::Tesseract(_) => self.read(image),
        }
    }

    fn alphabets(&self) -> Option<Alphabets> {
        match self {
            Reader::Paddle(engine) => {
                Some(Alphabets::of(engine.letters().iter().map(String::as_str)))
            }
            Reader::Tesseract(_) => None,
        }
    }

    fn missed(&mut self) -> Vec<[f32; 4]> {
        match self {
            Reader::Paddle(engine) => engine.missed(),
            Reader::Tesseract(_) => Vec::new(),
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

fn ocr_faces(fonts: &mut Vec<Font>) -> u32 {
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
    /// The pages whose words come from OCR.
    Scanned,
    Routed,
    Every,
}

pub const UNLOADED: &str =
    "The page structure models could not be loaded. Run `librarian engines install --structure`";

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
        let modelled = Self::standby(engines, scope);
        let first = Structure::load(&modelled.engines, inference::threads())?;
        modelled.readers.put(first);
        Ok(modelled)
    }

    /// The installed models, loaded for the first page that wants them.
    pub fn find(engines: PathBuf, scope: Scope) -> Result<Self> {
        for folder in crate::assets::STRUCTURE {
            crate::assets::pinned(&engines, folder).context(UNLOADED)?;
        }
        Ok(Self::standby(engines, scope))
    }

    fn standby(engines: PathBuf, scope: Scope) -> Self {
        Self {
            engines,
            readers: Stock::default(),
            scope,
            vision: None,
        }
    }

    pub fn consult(&mut self, vision: crate::ocr::Vision) {
        self.vision = Some(vision);
    }

    fn transcribe(
        &self,
        pdf: &PdfDocument<'_>,
        input: &mut DocumentInput,
        document: &Document,
        tilts: &HashMap<usize, f32>,
        progress: &mut impl FnMut(usize, usize) -> Result<()>,
    ) -> Result<()> {
        let Some(vision) = &self.vision else {
            return Ok(());
        };
        let total = input.pages.len();
        for (index, page) in input.pages.iter_mut().enumerate() {
            let found: Vec<Rect> = crate::structure::tables(document, page.number).collect();
            let strips = transcripts::strips(page, &found);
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
            crate::used::page(page.number);
            transcripts::read(vision, page, &image, &found, strips)?;
        }
        Ok(())
    }

    fn wants(&self, page: &PageInput, document: &Document) -> bool {
        match self.scope {
            Scope::Every => true,
            Scope::Scanned => {
                let read = page.words.iter().filter(|w| w.origin == Origin::Ocr);
                read.count() * 2 > page.words.len()
            }
            Scope::Routed => {
                !page.images.is_empty()
                    || document
                        .elements
                        .iter()
                        .any(|e| e.page == page.number && e.role == layout::Role::Table)
            }
        }
    }

    fn read(
        &mut self,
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
            !page.words.is_empty()
                && (sideways * 2 <= page.words.len() || Upright::of(page).is_some())
                && self.wants(page, document)
        });
        let count = wanted.len();
        let jobs = wanted.into_iter().map(|(index, page)| {
            progress(index, total)?;
            let source = pdf.pages().get(index as i32)?;
            let Ok(mut image) = structure_image(&source, page.width) else {
                return Ok(None);
            };
            if let Some(&degrees) = tilts.get(&index) {
                image = level::straightened(&image, degrees);
            }
            let measured = measured_tables(document, page.number);
            Ok(Some((page, image, measured)))
        });
        let done = self.readers.share(
            jobs,
            || {
                let threads = inference::threads();
                let share = threads / inference::hands().clamp(1, count.max(1));
                Structure::load(&self.engines, share).context(UNLOADED)
            },
            |reader, (page, image, mut measured)| {
                crate::used::page(page.number);
                if let Some(mut view) = Upright::of(page) {
                    let image = match view.turns {
                        1 => image.rotate270(),
                        2 => image.rotate180(),
                        _ => image.rotate90(),
                    };
                    for bbox in &mut measured {
                        *bbox = view.place(*bbox);
                    }
                    reader.read(&image, &mut view.page, &measured)?;
                    page.regions = view.regions();
                } else {
                    reader.read(&image, page, &measured)?;
                }
                Ok(page.number)
            },
        );
        if inference::lean() {
            self.readers.clear();
        }
        done
    }
}

pub struct Engines<'a, R = Reader> {
    pub reader: Option<&'a mut R>,
    pub modelled: Option<&'a mut Modelled>,
    pub drawing: Option<&'a mut dyn FnMut(bool)>,
    pub keep: Option<Keep<'a>>,
    pub attach: Option<Attach<'a>>,
    pub redlines: bool,
}

impl<R> Default for Engines<'_, R> {
    fn default() -> Self {
        Self {
            reader: None,
            modelled: None,
            drawing: None,
            keep: None,
            attach: None,
            redlines: false,
        }
    }
}

pub fn parse(pdfium: &Pdfium, path: &Path) -> Result<Parsed> {
    parse_retaining(pdfium, path, Engines::default(), None, |_, _| Ok(()))
}

/// The words of a scan with what the judge of bold and italic type sees of
/// them. The trees are fitted to these values (`tools/train/faces`).
pub fn face_traits(
    pdfium: &Pdfium,
    path: &Path,
    pages: &[PageInput],
) -> Result<Vec<Vec<ink::Seen>>> {
    let pdf = pdfium.load_pdf_from_file(path, None)?;
    let see = |(at, page): (usize, &PageInput)| {
        let image = render_page(&pdf.pages().get(at as i32)?, page.width)?;
        Ok(ink::seen(page, &image))
    };
    pages.iter().enumerate().map(see).collect()
}

pub type Keep<'a> = &'a mut dyn FnMut(u32, &str, &[u8]) -> Result<String>;
pub type Attach<'a> = &'a mut dyn FnMut(&str, &[u8]) -> Result<String>;
type SaveCrop<'a> = &'a mut dyn FnMut(&image::DynamicImage) -> Result<String>;

pub fn drawn(path: &Path) -> bool {
    supported(path) || frames::FORMATS.contains(&crate::extract::format(path).as_str())
}

pub fn readable(path: &Path) -> bool {
    let format = crate::extract::format(path);
    drawn(path) || crate::office::supported(&format) || format == "xml" && invoice::begins(path)
}

pub fn collection(path: &Path) -> bool {
    crate::office::COLLECTIONS.contains(&crate::extract::format(path).as_str())
}

fn office(
    path: &Path,
    keep: Option<Keep<'_>>,
    attach: Option<Attach<'_>>,
    redlines: bool,
) -> Result<Parsed> {
    let started = Instant::now();
    let mut document = crate::office::parse(path, attach, redlines)
        .with_context(|| format!("Cannot open {}", path.display()))?;
    crate::office::pictures(path, &mut document, keep)?;
    Ok(Parsed {
        input: DocumentInput {
            format: document.format.clone(),
            ..Default::default()
        },
        document,
        ocr_pages: Vec::new(),
        unread_pages: Vec::new(),
        structure_pages: Vec::new(),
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
    let ocr = engines.reader.is_some().then_some(OcrSelection::All);
    read_file(pdfium, path, engines, ocr, progress)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum OcrSelection {
    All,
    Selective,
}

/// As `parse_file`, with an engine that can start at the first picture it has to
/// read. The pass that was asked for is separate from the engines at hand, so
/// that the pages are known that a missing engine would have read. Selective OCR
/// leaves small illustrations on text-rich sheets for review.
pub fn parse_file_with_coverage(
    pdfium: impl FnOnce() -> Result<Pdfium>,
    path: &Path,
    engines: Engines<'_, Standby>,
    ocr: Option<OcrSelection>,
    progress: impl FnMut(usize, usize) -> Result<()>,
) -> Result<Parsed> {
    read_file(pdfium, path, engines, ocr, progress)
}

fn read_file<R: ReadRaster>(
    pdfium: impl FnOnce() -> Result<Pdfium>,
    path: &Path,
    engines: Engines<'_, R>,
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
        for (page, reason) in lost {
            if ocr.is_some() {
                parsed.unread_pages.push(page as u32 + 1);
            }
            parsed.document.doubt(page, reason);
        }
        parsed.unread_pages.sort_unstable();
        parsed.unread_pages.dedup();
        Ok(parsed)
    } else {
        office(path, engines.keep, engines.attach, engines.redlines)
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
    raster::placements(page, !legacy, legacy && reading)
        .into_iter()
        .map(|rect| {
            let selected = if selective {
                raster::select(page, rect)
            } else {
                !only_missing || page.needs_reading(rect)
            };
            (rect, reading && selected)
        })
        .collect()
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
                || (selective && transcript::suspect(page, &regions))
        })
        .map(|page| page.number)
        .collect()
}

fn pixel_page(pdf: &PdfDocument<'_>, index: usize) -> Result<PageInput> {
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
        keep,
        attach,
        redlines: _,
    } = engines;
    let started = Instant::now();
    reset_substitute_faces(pdfium);
    let again = input.try_clone();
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
    let form = pdf.form().is_some();
    let whole = again.as_ref().ok().and_then(|file| file.try_clone().ok());
    let opened = started.elapsed();
    let pages = pdf.pages().len() as usize;
    progress(0, pages)?;
    let requested = matches!(pass, RasterPass::Requested(_));
    let selective = pass == RasterPass::Requested(OcrSelection::Selective);
    let pass = if requested { RasterPass::Legacy } else { pass };
    let mut input = if pass == RasterPass::Pixels {
        anyhow::ensure!(pages > 0, "Cannot scan a PDF with no pages");
        pixel_input(&pdf, pages)?
    } else {
        let studio = pass != RasterPass::Legacy;
        let tagged = again.ok().filter(|_| !studio);
        let tagged = tagged.and_then(|file| Tagged::open(pdfium, file));
        // Mining precedes OCR and may itself need several renderings.
        // Keep the progress counter at zero until a page is complete.
        let mut last = Instant::now();
        let mut mined = mine_pdf(&pdf, studio, tagged.as_ref(), &mut || {
            if last.elapsed().as_millis() >= 100 {
                progress(0, pages)?;
                last = Instant::now();
            }
            Ok(())
        })?;
        if let Some(drawing) = drawing.as_deref_mut() {
            residue::look(&pdf, &mut mined, drawing);
        }
        mined
    };
    let mut unread_pages = Vec::new();
    if requested {
        unread_pages.extend(input.pages.iter().filter(|p| p.unopened).map(|p| p.number));
    }
    let mut tilts: HashMap<usize, f32> = HashMap::new();
    let counts: Vec<usize> = input.pages.iter().map(|page| page.words.len()).collect();
    let read = if pass == RasterPass::Pixels {
        let scanner = reader
            .as_deref_mut()
            .context("Scan requires an OCR reader")?;
        scans::read(&pdf, &mut input, scanner, &mut progress)?
    } else {
        notation::separate(&mut input);
        twice::separate(&mut input);
        let legacy = pass == RasterPass::Legacy;
        let mut margins = if legacy {
            fluency::margins(&input)
        } else {
            Vec::new()
        };
        codepage::mend(&mut input, &mut margins);
        // The passes over ink and structure change the geometry that is asked for here.
        if requested && reader.is_none() {
            unread_pages.extend(pending_ocr(&input, selective));
        }
        let mut foreign: Vec<bool> = margins.into_iter().map(fluency::foreign).collect();
        let alphabets = reader
            .as_deref()
            .filter(|_| legacy && decoding::distant(&input))
            .and_then(ReadRaster::alphabets);
        let garbled = foreign.clone();
        let broken = match reader.as_deref_mut() {
            Some(reader) if legacy => {
                broken_fonts(&pdf, &input, alphabets.as_ref(), &mut foreign, reader)?
            }
            _ => Vec::new(),
        };
        let (reading, cropping) = (reader.is_some(), save_crop.is_some());
        let DocumentInput {
            pages: sheets,
            fonts,
            ..
        } = &mut input;
        let mut font = None;
        let mut plans = sheets.iter_mut().enumerate().map(|(index, page)| {
            if index > 0 {
                progress(index, pages)?;
            }
            let sensible = |word: &&Word| {
                let garbled = garbled.get(word.font as usize) == Some(&true);
                decoding::plain(word) && !garbled
            };
            let strange = |known: &Alphabets| known.beyond(page.words.iter().filter(sensible));
            let unreadable = if legacy && reading && !alphabets.as_ref().is_some_and(strange) {
                decoding::unreadable(page, &broken)
            } else {
                Vec::new()
            };
            let regions = regions_for(page, pass, selective, reading);
            let retry = selective
                && reading
                && !cropping
                && unreadable.is_empty()
                && transcript::suspect(page, &regions);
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
            if unreadable.is_empty() && regions.is_empty() {
                return Ok(None);
            }
            let read =
                retry || !unreadable.is_empty() || regions.iter().any(|(_, selected)| *selected);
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
            let font = if read {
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
                |hand, sheet| sheets::read(sheet, Some(hand.reader()), None),
            )?
        } else {
            let mut done = Vec::new();
            while let Some(plan) = plans.next().transpose()? {
                if let Some(sheet) = plan {
                    let save = save_crop.as_mut().map(|save| &mut **save as SaveCrop<'_>);
                    done.push(sheets::read(sheet, reader.as_deref_mut(), save)?);
                }
            }
            done
        };
        fluency::doubt(&mut input, &foreign);
        tilts.extend(done.iter().filter_map(|r| Some((r.index, r.tilt?))));
        done.iter().filter_map(|r| r.read).collect()
    };
    scene::again(&mut input.pages, &input.fonts, &counts);
    unread_pages.sort_unstable();
    unread_pages.dedup();
    let extracted = started.elapsed();
    let mut document = reconstruct(&input)?;
    let mut structure_pages = Vec::new();
    if let Some(modelled) = modelled {
        if let Some(reader) = reader.filter(|_| inference::lean() || !inference::roomy()) {
            reader.rest();
        }
        structure_pages = modelled.read(&pdf, &mut input, &document, &tilts, &mut progress)?;
        if !structure_pages.is_empty() {
            document = if modelled.vision.is_some() {
                crate::structure::checked_readings(&mut input, |pages, before| {
                    modelled.transcribe(&pdf, pages, before, &tilts, &mut progress)
                })?
            } else {
                reconstruct(&input)?
            };
        }
    }
    if layout::sums::settle(&mut input, &document) {
        document = reconstruct(&input)?;
    }
    if let Some(save) = save_crop.filter(|_| pass != RasterPass::Pixels) {
        pictures::retain(&pdf, &input, &mut document, save)?;
    }
    if let Some(keep) = keep {
        pictures::export(&pdf, &input, &mut document, &tilts, &mut progress, keep)?;
    }
    let (left, invoice) = enclosed(&pdf, whole.as_ref(), &input, attach)?;
    let mut reasons = Vec::new();
    if let Some(mut invoice) = invoice {
        reasons.extend(invoice.compare(&input.pages));
        document.invoice = Some(Box::new(invoice));
    }
    reasons.extend((left > 0).then(|| unread(left)));
    for reason in reasons {
        doubted(&mut document, 0, reason);
    }
    if let Some(file) = whole.filter(|_| pass == RasterPass::Legacy) {
        if form {
            document.signatures = signatures::check(pdfium, &file);
        }
        for (page, reason) in layout::signature::findings(&document.signatures) {
            doubted(&mut document, page as usize - 1, reason);
        }
        document.earlier = earlier::states(pdfium, &file);
        for (page, words) in layout::hidden_before(&document.earlier) {
            if let Some(route) = document.routing.get_mut(page as usize - 1) {
                route.reasons.push(format!(
                    "the file still holds an earlier state of this page, with {words} word(s) that are no longer shown"
                ));
            }
        }
    }
    let finished = started.elapsed();
    Ok(Parsed {
        input,
        document,
        ocr_pages: read,
        unread_pages,
        structure_pages,
        timing: Timing {
            open_ms: opened.as_secs_f64() * 1e3,
            extract_ms: (extracted - opened).as_secs_f64() * 1e3,
            layout_ms: (finished - extracted).as_secs_f64() * 1e3,
        },
    })
}

/// Send a page to a person, unless a stronger reading is due anyway.
fn doubted(document: &mut Document, page: usize, reason: String) {
    match document.routing.get_mut(page) {
        Some(route) if matches!(route.tier, layout::Tier::Ocr | layout::Tier::Vision) => {
            route.reasons.push(reason);
        }
        _ => document.doubt(page, reason),
    }
}

pub fn unread(count: usize) -> String {
    format!("the file holds {count} other file(s), which are not read")
}

fn enclosed(
    pdf: &PdfDocument<'_>,
    whole: Option<&std::fs::File>,
    input: &DocumentInput,
    mut attach: Option<Attach<'_>>,
) -> Result<(usize, Option<layout::invoice::Invoice>)> {
    use std::io::{Read, Seek};
    let mut unread = input.pages.iter().map(|page| page.enclosed as usize).sum();
    let mut stated = None;
    let keep = attach.is_some();
    let mut take = |name: String, data: Option<Vec<u8>>| -> Result<()> {
        let xml = stated.is_none() && name.to_lowercase().ends_with(".xml");
        let read = data.as_ref().filter(|_| xml);
        let read = read
            .and_then(|data| invoice::read(&name, data))
            .map(|r| r.invoice);
        match (attach.as_mut(), data) {
            (Some(attach), Some(data)) => drop(attach(&name, &data)?),
            _ => unread += usize::from(read.is_none()),
        }
        stated = stated.take().or(read);
        Ok(())
    };
    let mut bytes = Vec::new();
    if let Some(mut file) = whole {
        file.rewind()?;
        file.read_to_end(&mut bytes)?;
    }
    let mut linked = linked::files(&bytes);
    let listed = pdf.attachments();
    for file in listed.iter() {
        let name = file.name();
        let wanted = keep || !linked.is_empty() || name.to_lowercase().ends_with(".xml");
        let data = wanted.then(|| file.save_to_bytes().ok()).flatten();
        linked.retain(|(title, content)| match (content, &data) {
            (Some(content), Some(data)) => content != data,
            _ => *title != name,
        });
        take(name, data)?;
    }
    for (name, data) in linked {
        take(name, data)?;
    }
    Ok((unread, stated))
}

fn broken_fonts(
    pdf: &PdfDocument<'_>,
    input: &DocumentInput,
    alphabets: Option<&Alphabets>,
    foreign: &mut [bool],
    reader: &mut (impl ReadRaster + ?Sized),
) -> Result<Vec<bool>> {
    let mut broken = decoding::broken_fonts(input);
    let mut suspects = proof::suspects(input, &broken, foreign);
    if let Some(known) = alphabets {
        suspects.retain(|(font, index)| {
            let words = input.pages[*index].words.iter();
            foreign.get(*font as usize) == Some(&true)
                || !known.beyond(words.filter(|w| w.font == *font && decoding::plain(w)))
        });
    }
    suspects.sort_by_key(|(_, index)| *index);
    for group in suspects.chunk_by(|a, b| a.1 == b.1) {
        let index = group[0].1;
        let page = &input.pages[index];
        let Ok(image) = render_page(&pdf.pages().get(index as i32)?, page.width) else {
            continue;
        };
        for (font, _) in group {
            match proof::judge(page, *font, &image, reader)? {
                proof::Verdict::Wrong => broken[*font as usize] = true,
                proof::Verdict::Sound => {
                    if let Some(foreign) = foreign.get_mut(*font as usize) {
                        *foreign = false;
                    }
                }
                proof::Verdict::Open => {}
            }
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
        restored: None,
    }
}

fn check_pale_text(
    page: &PdfPage<'_>,
    width: f32,
    height: f32,
    words: &mut [Word],
    pale: &[usize],
) {
    if pale.is_empty() || width <= 0.0 || height <= 0.0 {
        return;
    }
    let Ok(render) = page.render_with_config(
        &PdfRenderConfig::new()
            .set_target_width(((width * 1.5) as i32).clamp(640, 1080))
            .set_reverse_byte_order(true)
            .limit_render_image_cache_size(true)
            .set_maximum_height(1600),
    ) else {
        return;
    };
    let Ok(image) = render.as_image() else {
        return;
    };
    let (sx, sy) = (image.width() as f32 / width, image.height() as f32 / height);
    let mut budget = 2 * u64::from(image.width()) * u64::from(image.height());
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
        use image::GenericImageView;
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
        }
    }
}

fn writing_angle(character: &PdfPageTextChar<'_>) -> f32 {
    let upright = character.angle_degrees().unwrap_or(0.0);
    let askew = |angle: f32| (angle / 90.0 - (angle / 90.0).round()).abs() * 90.0;
    if askew(upright) <= 5.0 {
        return upright;
    }
    character.matrix().map_or(upright, |m| {
        let along = (-m.b().atan2(m.a())).to_degrees().rem_euclid(360.0);
        if askew(along) <= 5.0 { along } else { upright }
    })
}

/// Whether a stroke is drawn over the next character and not over the one before.
fn strikes_next(chars: &PdfPageTextChars<'_>, index: usize) -> bool {
    let sides = |at: usize| {
        let bounds = chars.get(at).ok()?.tight_bounds().ok()?;
        Some((bounds.left().value, bounds.right().value))
    };
    let Some((left, right)) = sides(index) else {
        return false;
    };
    let middle = (left + right) / 2.0;
    let over = |at: usize| sides(at).is_some_and(|(left, right)| left < middle && middle < right);
    over(index + 1) && !index.checked_sub(1).is_some_and(over)
}

/// Whether a blank lies inside the ligature before it, and the next letter follows
/// that at once. Some programs write one there, and it parts "confi" and "dential".
fn inside_ligature(chars: &PdfPageTextChars<'_>, index: usize) -> bool {
    let cell = |at: usize| {
        let character = chars.get(at).ok()?;
        let bounds = character.loose_bounds().ok()?;
        let sides = [bounds.left(), bounds.bottom(), bounds.right(), bounds.top()];
        Some((character.unicode_char()?, sides.map(|side| side.value)))
    };
    let found = || {
        let (last, whole) = cell(index.checked_sub(1)?)?;
        // One glyph for several letters gives each of them the same place.
        let single = ('\u{fb00}'..='\u{fb06}').contains(&last);
        if !single && cell(index.checked_sub(2)?)?.1 != whole {
            return None;
        }
        let (_, blank) = cell(index)?;
        let (next, after) = cell(index + 1)?;
        let em = (whole[2] - whole[0]).min(whole[3] - whole[1]);
        let within = (0..2).all(|side| blank[side] >= whole[side] - 0.03 * em)
            && (2..4).all(|side| blank[side] <= whole[side] + 0.03 * em);
        let painted = (blank[2] - blank[0]).max(blank[3] - blank[1]) > 0.0;
        let gap = (0..2).map(|side| {
            let apart = (after[side] - whole[side + 2]).max(whole[side] - after[side + 2]);
            apart.max(0.0)
        });
        let follows = gap.fold(0.0, f32::max) <= 0.05 * em;
        Some(last.is_alphabetic() && next.is_alphabetic() && within && painted && follows)
    };
    found().unwrap_or(false)
}

/// Whether a digit stands next to a character, with or without blanks between.
fn beside_number(chars: &PdfPageTextChars<'_>, at: usize) -> bool {
    const REACH: usize = 3;
    let read = |at: usize| chars.get(at).ok()?.unicode_char();
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    let printed = |c: &char| !c.is_whitespace();
    let before = (at.saturating_sub(REACH)..at).rev().filter_map(read);
    let after = (at + 1..=at + REACH).filter_map(read);
    digit({ before }.find(printed)) || digit({ after }.find(printed))
}

/// Whether Thai letters are near. Pictures of other fonts have the same private codes.
fn beside_thai(chars: &PdfPageTextChars<'_>, at: usize) -> bool {
    const REACH: usize = 3;
    let read = |at: usize| chars.get(at).ok()?.unicode_char();
    let mut near = (at.saturating_sub(REACH)..=at + REACH).filter_map(read);
    near.any(|c| ('\u{e01}'..='\u{e5b}').contains(&c))
}

/// The name of a typeface without that of the subset and the style.
fn family(name: &str) -> &str {
    let name = match name.split_once('+') {
        Some((tag, name)) if tag.len() == 6 => name,
        _ => name,
    };
    name.split(['-', ',']).next().unwrap_or(name)
}

/// Ideographs, kana and the signs set among them.
fn unspaced(c: char) -> bool {
    matches!(u32::from(c), 0x3000..=0x30FF | 0x3400..=0x9FFF | 0xF900..=0xFAFF | 0xFF01..=0xFF60)
}

/// Whether the letters around this one advance against its writing angle. A
/// negative font size and a negative horizontal scale cancel out on the page,
/// but not in the angle, which then says that upright text stands on its head.
/// Letters read from right to left always advance against it and are no evidence.
fn advances_against(
    angle: f32,
    character: &PdfPageTextChar<'_>,
    chars: &PdfPageTextChars<'_>,
    display: Display,
    size: f32,
) -> bool {
    let place = |c: &PdfPageTextChar<'_>| {
        let (x, y) = c.origin().ok()?;
        Some(display.point(x.value, y.value))
    };
    let sort = |c: &PdfPageTextChar<'_>| {
        let c = c.unicode_char()?;
        let leftward = librarian_core::layout::bidi::kind(c).right_to_left();
        Some((c.is_alphanumeric(), leftward))
    };
    let (sin, cos) = angle.to_radians().sin_cos();
    let Some((here, own)) = place(character).zip(sort(character)) else {
        return false;
    };
    let step = |index: Option<usize>| {
        let next = chars.get(index?).ok()?;
        let (there, other) = place(&next).zip(sort(&next))?;
        if own.1 || other.1 || !(own.0 || other.0) {
            return None;
        }
        let (dx, dy) = (there.0 - here.0, there.1 - here.1);
        let length = dx.hypot(dy);
        let along = (dx * cos + dy * sin) / length;
        ((0.05 * size..=4.0 * size).contains(&length) && along.abs() > 0.9).then_some(along)
    };
    let index = character.index();
    let ahead = step(index.checked_add(1));
    let along = ahead.or_else(|| step(index.checked_sub(1)).map(|back| -back));
    along.is_some_and(|along| along < 0.0)
}

fn unpainted(c: &PdfPageTextChar<'_>) -> bool {
    matches!(
        c.render_mode(),
        Ok(PdfPageTextRenderMode::Invisible | PdfPageTextRenderMode::InvisibleClipping)
    )
}

struct Pending {
    beneath: Option<usize>,
    text: String,
    /// What was corrected in its characters.
    mend: cipher::Mend,
    first_index: usize,
    end_index: usize,
    small_digit_end: Option<usize>,
    bbox: Rect,
    /// Right edge of the last glyph's advance box.
    cell_right: f32,
    cell: Rect,
    baseline: f32,
    font: u32,
    /// The font of its last ideograph or kana.
    last: u32,
    size: f32,
    hyphen: bool,
    hidden: bool,
    clipped: bool,
    rotated: bool,
    quarter_turns: u32,
    large: bool,
    angle: f32,
    ink: Option<[u8; 3]>,
    runs: Vec<(u32, f32, f32)>,
    /// From where to where each run reaches.
    reach: Vec<(f32, f32)>,
}

impl Pending {
    fn compose(&mut self) {
        let starts = self.runs.iter().map(|run| run.0 as usize);
        let ends = starts.clone().skip(1).chain([self.text.len()]);
        let parts = starts.zip(ends).map(|(from, to)| &self.text[from..to]);
        let whole: Vec<Option<String>> = parts.clone().map(accents::composed).collect();
        if whole.iter().all(Option::is_none) {
            return;
        }
        let mut text = String::new();
        let mut starts = Vec::new();
        for (part, whole) in parts.zip(&whole) {
            starts.push(text.len() as u32);
            text.push_str(whole.as_deref().unwrap_or(part));
        }
        self.text = text;
        for (run, start) in self.runs.iter_mut().zip(starts) {
            run.0 = start;
        }
    }

    fn base(&self) -> (f32, f32) {
        let initial = match self.runs[..] {
            [(_, first, line), (1, second, level), ..] => {
                // The mark of a single letter hangs under the line, a word does not.
                second <= 0.65 * first
                    && level <= line + 0.06 * first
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
        // The last run that belongs to a letter of the line, and whether it is lowered.
        let mut outer: Option<(f32, f32, bool)> = None;
        let mut found = Vec::new();
        for (index, run) in self.runs.iter().enumerate() {
            let side = |size: f32, baseline: f32| {
                let rise = (baseline - run.2) / size;
                let raised = (0.15..=0.75).contains(&rise);
                // Browsers set marks at five sixths, Word at up to nine tenths of a small
                // letter; a size like that is a mark only well off the line.
                let most = if rise.abs() >= 0.15 { 0.9 } else { 0.82 };
                let side = raised || (-0.5..=-0.06).contains(&rise);
                (side && run.1 <= most * size).then_some(!raised)
            };
            let inner = outer.and_then(|outer| side(outer.0, outer.1));
            let lowered = match inner {
                Some(_) => outer.map(|outer| outer.2),
                None => side(size, baseline),
            };
            if inner.is_none() {
                outer = lowered.map(|lowered| (run.1, run.2, lowered));
            }
            found.extend(lowered.map(|lowered| ScriptRun {
                start: run.0,
                end: end(index),
                lowered,
                inner: inner.map(|lowered| !lowered),
                behind: inner.is_none()
                    && found.last().is_some_and(|last: &ScriptRun| {
                        last.end == run.0
                            && last.inner.is_none()
                            && last.lowered != lowered
                            && self.reach[index].0 >= self.reach[index - 1].1 - 0.06 * size
                    }),
            }));
        }
        found
    }
}

/// The form of a phi of this height in a font of formulas. The fonts of TeX call the
/// upright letter "phi" and the round one "phi1"; to Unicode the names mean the opposite.
fn phi(height: f32) -> char {
    if height >= 0.78 { 'ϕ' } else { 'φ' }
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
) -> Option<(usize, u32)> {
    let index = slash.index();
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
        let r = to_rect(ch.tight_bounds().ok()?);
        let next = upper.unwrap_or(slash_box);
        if ch.unicode_char() != Some(source)
            || !aligned(r, upper)
            || r.cx() >= next.cx()
            || next.x - r.right() > 0.4 * height
        {
            break;
        }
        numerator.push(char::from_digit(value, 10)?);
        raw_len += source.len_utf8();
        upper = Some(r);
    }
    let upper = upper?;
    let mut pos = index + 1;
    let next = chars.get(pos).ok()?;
    if next.unicode_char() == Some(' ') && next.is_generated().unwrap_or(false) {
        pos += 1;
    }
    let mut denominator = String::new();
    let mut lower: Option<Rect> = None;
    let mut bounds = slash_box;
    let mut right = 0.0;
    while let Ok(ch) = chars.get(pos) {
        let Some(value) = ch.unicode_char().and_then(|c| digit(c, false)) else {
            break;
        };
        let r = to_rect(ch.tight_bounds().ok()?);
        let before = lower.unwrap_or(slash_box);
        if unpainted(&ch) != pending.hidden
            || !aligned(r, lower)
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
    seals: Vec<u32>,
    rules: Vec<Rect>,
    fills: Vec<Rect>,
    tones: Vec<u32>,
    drawings: Vec<Rect>,
    outlined: Vec<Rect>,
    tints: Vec<Rect>,
    paths: usize,
    sketch: scene::Sketch,
}

/// The same number for the same stored picture (FNV-1a).
fn seal(image: &PdfPageImageObject<'_>) -> u32 {
    let data = image.get_raw_image_data().unwrap_or_default();
    let mixed = data.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });
    (mixed ^ (mixed >> 32)) as u32
}

fn tint(object: &PdfPageObject<'_>) -> bool {
    object.fill_color().is_ok_and(|c| {
        let [r, g, b] = [c.red(), c.green(), c.blue()].map(f32::from);
        let (low, high) = (r.min(g).min(b), r.max(g).max(b));
        let light = 0.299 * r + 0.587 * g + 0.114 * b;
        c.alpha() > 0 && high >= 200.0 && high - low >= 0.25 * high && light >= 150.0
    })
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

/// The part of a box that a clipping window leaves visible.
fn within(rect: Rect, window: Option<Frame>) -> Option<Rect> {
    const EDGE: f32 = 0.5;
    let Some(window) = window else {
        return Some(rect);
    };
    let seen = window.meet(&Frame::new(rect.x, rect.y, rect.right(), rect.bottom()));
    (seen.w() >= -EDGE && seen.h() >= -EDGE)
        .then(|| Rect::new(seen.x0, seen.y0, seen.w().max(0.0), seen.h().max(0.0)))
}

#[test]
fn only_the_visible_part_of_a_drawing_counts() {
    let window = Some(Frame::new(100.0, 100.0, 300.0, 200.0));
    let seen = |x, y, w, h| within(Rect::new(x, y, w, h), window);
    // A page-wide fill cut down to a cell, a line on the edge, a line that runs on.
    let cell = seen(0.0, 0.0, 612.0, 792.0).unwrap();
    assert_eq!(
        (cell.x, cell.y, cell.w, cell.h),
        (100.0, 100.0, 200.0, 100.0)
    );
    assert!(seen(100.0, 200.3, 200.0, 0.0).is_some());
    assert_eq!(seen(50.0, 150.0, 100.0, 0.0).unwrap().w, 50.0);
    assert!(seen(100.0, 262.0, 130.0, 33.0).is_none());
}

fn walk<'a>(
    objects: impl Iterator<Item = PdfPageObject<'a>>,
    chain: &mut Vec<PdfMatrix>,
    display: &Display,
    page_area: f32,
    drawn: &mut Drawn,
    around: Option<Frame>,
    depth: usize,
) {
    for object in objects {
        if matches!(object, PdfPageObject::Text(_)) {
            drawn.saw_text = true;
            continue;
        }
        // What lies outside of its clipping window is not on the page.
        let Some(window) = scene::Sketch::window(&object, chain, display, around) else {
            continue;
        };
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
            rect.finite().then(|| within(rect, window)).flatten()
        };
        match &object {
            PdfPageObject::Image(image) if !drawn.only_overpaint => {
                if let Some(rect) = bounds(chain) {
                    drawn.images.push(rect);
                    drawn.seals.push(seal(image));
                }
            }
            PdfPageObject::Shading(_) if !drawn.only_overpaint => {
                if let Some(rect) = bounds(chain) {
                    drawn.drawings.push(rect);
                }
                drawn.sketch.shade(&object, chain, display, window);
            }
            PdfPageObject::XObjectForm(form) => {
                if depth < 8
                    && let Ok(matrix) = object.matrix()
                {
                    chain.push(matrix);
                    let inner = form.iter();
                    walk(inner, chain, display, page_area, drawn, window, depth + 1);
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
                drawn.paths += 1;
                let stroked = path.is_stroked().unwrap_or(false);
                let filled = !matches!(path.fill_mode(), Ok(PdfPathFillMode::None) | Err(_));
                if drawn.saw_text && filled && rect.w > 0. && rect.h > 0. {
                    drawn.overpaint.push(rect);
                }
                if drawn.only_overpaint {
                    continue;
                }
                if !stroked && !filled {
                    continue; // A clipping or invisible path draws nothing.
                }
                drawn
                    .sketch
                    .add(&object, path, (filled, stroked), chain, display, window);
                if rect.h <= 1.8 && rect.w >= 2.8 {
                    drawn.rules.push(Rect::new(rect.x, rect.cy(), rect.w, 0.0));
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
                        .count()
                        >= 4
                {
                    drawn.outlined.push(rect);
                }
                if drawn.paths > PATH_BUDGET || segments.len() > SEGMENT_BUDGET {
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
                for segment in segments.iter() {
                    let raw = (segment.x().value, segment.y().value);
                    let user = apply(chain, raw.0, raw.1);
                    let point = display.point(user.0, user.1);
                    match segment.segment_type() {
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
                    if segment.is_close()
                        && let (Some(from), Some(to)) = (cursor, start)
                    {
                        edge(from, to, &mut curved);
                        cursor = start;
                    }
                }
                chain.pop();
                if curved {
                    drawn.drawings.push(rect);
                } else if stroked {
                    let lines = lines.into_iter().filter_map(|line| within(line, window));
                    drawn.rules.extend(lines);
                } else if rect.area() < 0.9 * page_area {
                    // A filled box: shading behind cells or a callout.
                    drawn.fills.push(rect);
                    let [r, g, b] = object
                        .fill_color()
                        .ok()
                        .and_then(scene::ink)
                        .unwrap_or([255; 3])
                        .map(u32::from);
                    drawn.tones.push(r << 16 | g << 8 | b);
                    if tint(&object) {
                        drawn.tints.push(rect);
                    }
                }
            }
            _ => {}
        }
    }
}

fn outline(pdf: &PdfDocument<'_>, heights: &[f32]) -> Vec<OutlineItem> {
    const MAX_ITEMS: usize = 5000;
    const MAX_DEPTH: u8 = 16;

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

    // PdfBookmark::parent() in pdfium-render stores only a single hop (None for
    // the grandparent), which flattened every bookmark of depth >= 3 to level 2.
    // Walk first_child / next_sibling explicitly to preserve the full tree depth.
    let mut items = Vec::new();
    let mut visited = 0usize;
    let mut stack: Vec<(PdfBookmark<'_>, u8)> = Vec::new();
    if let Some(root) = pdf.bookmarks().root() {
        stack.push((root, 1));
    }
    while let Some((bookmark, depth)) = stack.pop() {
        if visited >= MAX_ITEMS * 2 || items.len() >= MAX_ITEMS {
            break;
        }
        visited += 1;
        // Push next sibling before first child so pre-order document order is preserved.
        if let Some(sibling) = bookmark.next_sibling() {
            stack.push((sibling, depth));
        }
        if depth < MAX_DEPTH
            && let Some(child) = bookmark.first_child()
        {
            stack.push((child, depth + 1));
        }
        let Some(title) = bookmark.title() else {
            continue;
        };
        let title = title.trim().to_owned();
        if title.is_empty() {
            continue;
        }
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
            level: depth,
            title,
            page: page + 1,
            y,
        });
    }
    items
}

fn markup(page: &PdfPage<'_>, display: Display, enclosed: &mut u32) -> Vec<(Rect, Marks)> {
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
            A::FileAttachment => {
                *enclosed += 1;
                continue;
            }
            _ => continue,
        }
        if note.is_hidden() {
            continue;
        }
        for quad in note.attachment_points().iter() {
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
    width: f32,
    height: f32,
    words: &[Word],
    fills: &[Rect],
    eligible: impl Fn(usize, &Word) -> bool,
) -> Result<Vec<usize>> {
    if fills.is_empty() || width <= 0. || height <= 0. {
        return Ok(Vec::new());
    }
    let mut boxes: Vec<_> = fills
        .iter()
        .filter(|r| r.finite() && r.h > 0. && r.w > 0.)
        .collect();
    if words.len().saturating_mul(boxes.len()) > 16_000_000 {
        // A filled path can contribute the same rectangle both as
        // background and as later paint. Charge each distinct area once.
        boxes.sort_unstable_by_key(|b| [b.x, b.y, b.w, b.h].map(f32::to_bits));
        boxes.dedup_by_key(|b| [b.x, b.y, b.w, b.h].map(f32::to_bits));
    }
    // Count only boxes we may actually test. Most private OCR words
    // can be out of scope on a page retained in a child project.
    let readings = words
        .iter()
        .enumerate()
        .filter(|(i, w)| w.bbox.area() > 0. && eligible(*i, w));
    if words.len().saturating_mul(boxes.len()) > 16_000_000 {
        anyhow::ensure!(
            readings.clone().count().saturating_mul(boxes.len()) <= 16_000_000,
            crate::studio::JobIssue::CoverBudget(number)
        );
    }
    let covered: Vec<_> = readings
        .filter_map(|(i, w)| {
            let r = w.bbox;
            boxes
                .iter()
                .any(|b| {
                    b.x <= r.x && b.y <= r.y && b.right() >= r.right() && b.bottom() >= r.bottom()
                })
                .then_some(i)
        })
        .collect();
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
        None,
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
        width,
        height,
        &input.words,
        &drawn.overpaint,
        &eligible,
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
    mine_pdf(pdf, false, None, &mut || Ok(()))
}

/// The same with the structure that the author declared and with the shapes of
/// every page, for work on the chart reader.
pub fn pdf_drawing(pdfium: &Pdfium, path: &Path) -> Result<DocumentInput> {
    let tagged = Tagged::open(pdfium, std::fs::File::open(path)?);
    let pdf = pdfium.load_pdf_from_file(path, None)?;
    mine_with(&pdf, false, tagged.as_ref(), scene::Hold::All, &mut || {
        Ok(())
    })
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

/// Put the author's structure tags on the words of a page. The tree is read
/// from a second view of the page, so its characters must be the same ones.
fn declared(
    tagged: Option<&Tagged>,
    index: u32,
    chars: &PdfPageTextChars<'_>,
    cells: &[spacing::Cell],
    words: &mut [Word],
) -> Vec<Tag> {
    let Some(sheet) = tagged.and_then(|tagged| tagged.page(index)) else {
        return Vec::new();
    };
    if words.len() != cells.len() {
        return Vec::new();
    }
    let mut owners = Vec::with_capacity(words.len());
    for cell in cells {
        let Some((letter, owner)) = sheet.chars.get(cell.first) else {
            return Vec::new();
        };
        let here = chars.get(cell.first).ok().and_then(|c| c.unicode_char());
        if here.unwrap_or('\0') != *letter {
            return Vec::new();
        }
        owners.push(match owner {
            Owner::Node(node) => Some(*node),
            Owner::Artifact | Owner::None => None,
        });
    }
    for (word, owner) in words.iter_mut().zip(owners) {
        word.tag = owner;
    }
    let tag = |node: librarian_tags::Node| Tag {
        kind: node.kind,
        parent: node.parent,
        rowspan: node.rowspan,
        colspan: node.colspan,
    };
    sheet.nodes.into_iter().map(tag).collect()
}

fn mine_pdf(
    pdf: &PdfDocument<'_>,
    studio: bool,
    tagged: Option<&Tagged>,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<DocumentInput> {
    mine_with(pdf, studio, tagged, scene::Hold::default(), check)
}

fn mine_with(
    pdf: &PdfDocument<'_>,
    studio: bool,
    tagged: Option<&Tagged>,
    mut hold: scene::Hold,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<DocumentInput> {
    let mut fonts: Vec<Font> = Vec::new();
    let mut font_index = HashMap::new();
    let mut catalogs = tabular::Catalogs::default();
    let mut faces: Vec<Option<face::Face>> = Vec::new();
    let mut heavy = HashMap::new();
    let mut cipher = cipher::Cipher::default();
    let mut proofreader = crate::ocr::Proofreader::at(ENGINES.get());
    let mut restored: HashMap<u32, cipher::Mend> = HashMap::new();
    let mut pages = Vec::new();
    for index in 0..pdf.pages().len() {
        check()?;
        let Ok(mut page) = pdf.pages().get(index) else {
            pages.push(unopened(pdf, index));
            continue;
        };
        let (mut width, mut height, mut display) = page_geometry(&page);
        let links = page_links(&page, display);
        let mut enclosed = 0;
        let mut marked = if studio {
            Vec::new()
        } else {
            markup(&page, display, &mut enclosed)
        };
        let mut covers = covers::Covers::default();
        if !studio {
            covers.notes(&page, display, width, height);
            marked.retain(|(area, _)| !covers.blackened(area));
        }
        let mut form = forms::Form::default();
        let mut own = usize::MAX;
        let mut buried = Vec::new();
        let number = index as u32 + 1;
        crate::used::page(number);
        crate::used::mark(crate::used::PDFIUM);
        if !studio {
            let sound;
            (buried, sound) = paint::hidden(&page, display, number, check)?;
            if !sound {
                drop(page);
                page = pdf.pages().get(index)?;
            }
            form = forms::survey(&page, display, number)?;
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
        if !studio {
            let hidden: Vec<Rect> = buried.iter().map(paint::CoveredRun::place).collect();
            covers.survey(&mut page, display, &hidden);
        }
        let Ok(text) = page.text() else {
            pages.push(unopened(pdf, index));
            continue;
        };
        let mut beneath: Vec<(usize, usize)> = Vec::new();
        let mut severed: Vec<usize> = Vec::new();
        let chars = text.chars();
        if !studio {
            let ink = |spot: cipher::Spot| {
                let [left, low, right, high] = spot.area;
                let area = to_rect(PdfRect::new_from_values(low, left, high, right));
                let turns = display.rotation + spot.turns;
                pictures::cells(&page, (width, height), area, cipher::SIDE, turns)
            };
            cipher.survey(&chars, ink, |lines| proofreader.read(lines));
        }
        let mut current: Option<Pending> = None;
        // The gaps between letters without a blank, with the line of each.
        let mut gaps: Vec<(u32, f32)> = Vec::new();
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
                if p.mend.any() {
                    *restored.entry(p.font).or_default() += p.mend;
                }
                let raised = raised_digits(&p, &chars, display);
                if !studio && raised.is_none() {
                    p.compose();
                }
                beneath.extend(p.beneath.map(|cover| (words.len(), cover)));
                words.push(Word {
                    tabular_digits: Vec::new(),
                    ink_font: None,
                    superscript_start: raised,
                    scripts: if studio { Vec::new() } else { p.scripts() },
                    marks: Marks::default(),
                    text: p.text,
                    excluded: None,
                    bbox: p.bbox,
                    font: p.font,
                    size: p.size,
                    line,
                    baseline: p.baseline,
                    hyphen: p.hyphen,
                    hidden: p.hidden || p.clipped,
                    rotated: p.rotated,
                    quarter_turns: p.quarter_turns,
                    leftward: false,
                    corroborated: false,
                    doubts: Vec::new(),
                    misread: None,
                    origin: Origin::Native,
                    confidence: 1.0,
                    reread: false,
                    tag: None,
                    ink: p.ink,
                    angle: p.angle,
                });
            }
        };
        let some = |wanted: fn(char) -> bool| {
            let mut signs = chars.iter().filter_map(|c| c.unicode_char());
            !studio && signs.any(wanted)
        };
        let accents = match some(accents::mark) {
            true => accents::joined(
                chars.iter().map(|c| {
                    let bounds = c.tight_bounds().ok().map(&to_rect);
                    let read = match cipher.at(c.index()) {
                        Some(better) => better.text.chars().next(),
                        None => {
                            let own = c.unicode_char();
                            let drawn = own.and_then(|own| letters::drawn(&c.font_name(), own));
                            drawn.or(own)
                        }
                    };
                    let bounds = bounds.filter(|r| r.finite() && r.w > 0.0);
                    (c.index(), read.unwrap_or('\0'), bounds)
                }),
                |index| {
                    let letter = chars.get(index);
                    letter.is_ok_and(|letter| layout::math::formula_font(&cipher.title(&letter)))
                },
            ),
            false => HashMap::new(),
        };
        let mut spoken = match some(indic::leads) {
            true => indic::spoken(chars.iter().map(|c| indic::Glyph {
                index: c.index(),
                text: match cipher.at(c.index()) {
                    Some(better) => better.text.into(),
                    None => c.unicode_char().into_iter().collect(),
                },
                bounds: c.tight_bounds().ok().map(&to_rect),
            })),
            false => HashMap::new(),
        };
        if some(|c| thai::mark(symbols::thai(c).unwrap_or(c))) {
            spoken.extend(thai::spoken(chars.iter().map(|c| {
                let own = c.unicode_char().unwrap_or('\0');
                let better = cipher.at(c.index());
                let read = better.and_then(|better| better.text.chars().next());
                let level = c.origin().map(|(x, y)| {
                    let point = PdfRect::new_from_values(y.value, x.value, y.value, x.value);
                    to_rect(point).y
                });
                thai::Glyph {
                    index: c.index(),
                    text: read.unwrap_or(symbols::thai(own).unwrap_or(own)),
                    bounds: c.tight_bounds().ok().map(&to_rect),
                    level: level.unwrap_or_default(),
                }
            })));
        }
        let mut after_accent = false;
        let mut struck = false;
        let mut bars = Vec::new();
        let mut digits = tabular::Digits::default();
        let mut tabular_digits = Vec::new();
        let mut consumed_until = 0;
        let mut shifted = None;
        let mut painted = halo::Halo::default();
        for character in chars.iter() {
            if character.index() < consumed_until {
                continue;
            }
            let raw = character.unicode_value();
            let mut second = None;
            let mut c = if let Some(c) = char::from_u32(raw) {
                c
            } else if let Some(c) = supplementary::same_glyph(&chars, &character, raw) {
                consumed_until = character.index() + 2;
                if supplementary::again(&chars, &character) {
                    continue;
                }
                c
            } else if let Some((c, bounds)) = supplementary::two_boxes(&chars, &character, raw) {
                consumed_until = character.index() + 2;
                second = Some(to_rect(bounds));
                c
            } else {
                '\0'
            };
            let font_name = LazyCell::new(|| cipher.title(&character));
            let mut tail = "";
            let mut mend = cipher::Mend::default();
            if let Some(better) = cipher.at(character.index()) {
                let mut text = better.text.chars();
                c = text.next().unwrap_or(c);
                tail = text.as_str();
                mend = better.into();
            } else if cipher.blank(character.index()) {
                c = ' ';
            } else if !studio && c.is_whitespace() && cipher.hides(character.index()) {
                c = char::REPLACEMENT_CHARACTER;
            } else if c.is_ascii_alphanumeric() {
                c = letters::drawn(&font_name, c).unwrap_or(c);
            } else if let Some(sign) = symbols::equation(&font_name, c) {
                if sign == symbols::BAR {
                    let bounds = character.tight_bounds().ok().map(&to_rect);
                    let bar = bounds.filter(|r| r.finite() && r.w > 0.0);
                    bars.extend(bar.map(|r| match r.w < r.h {
                        true => Rect::new(r.cx(), r.y, 0.0, r.h),
                        false => Rect::new(r.x, r.cy(), r.w, 0.0),
                    }));
                    text_chars += 1;
                    continue;
                }
                c = sign;
            }
            if let Some(text) = spoken.get(&character.index()) {
                let mut text = text.chars();
                let Some(first) = text.next() else {
                    // It is read behind the letter that is drawn after it.
                    text_chars += 1;
                    continue;
                };
                (c, tail) = (first, text.as_str());
            }
            // A generated blank behind such an accent only shows that it was
            // drawn out of turn.
            if std::mem::take(&mut after_accent)
                && c == ' '
                && matches!(character.is_generated(), Ok(true))
            {
                continue;
            }
            let mut accent = None;
            match accents.get(&character.index()) {
                Some(accents::Part::Accent) => {
                    text_chars += 1;
                    after_accent = true;
                    continue;
                }
                Some(accents::Part::Letter(whole, mark, bounds)) => {
                    c = *whole;
                    tail = if mark.is_empty() { tail } else { mark };
                    accent = Some(*bounds);
                }
                None => {}
            }
            // TeX strikes a sign out before it draws it, and sets the foot of `↦`
            // before its arrow.
            if c == '\u{338}' && strikes_next(&chars, character.index()) {
                text_chars += 1;
                struck = true;
                continue;
            }
            if struck && !c.is_whitespace() {
                struck = false;
                match compose(c, '\u{338}') {
                    Some(whole) => c = whole,
                    None => tail = "\u{338}",
                }
            }
            if c == '→' && current.as_ref().is_some_and(|p| p.text.ends_with('↦')) {
                text_chars += 1;
                continue;
            }
            // Mac OS gave the code of the old currency sign to the euro sign. PDF
            // files from there still name the old sign and draw the new one.
            if c == '¤' && beside_number(&chars, character.index()) {
                c = '€';
            }
            if let Some(known) = symbols::thai(c)
                && beside_thai(&chars, character.index())
            {
                c = known;
            }
            if let Some(picture) = cipher.picture(character.index(), c) {
                c = picture;
            }
            // Some subset fonts map a painted glyph to a control code. A
            // real CR/LF inserted by PDFium has no ink. Keep the bounds of a
            // printed but undecodable glyph so a local reread can address it.
            // U+0002 is PDFium's end-of-line hyphen marker.
            if (c.is_control() && c != '\u{2}') || c == char::REPLACEMENT_CHARACTER {
                let printed = matches!(character.is_generated(), Ok(false))
                    && !unpainted(&character)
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
            if ('\u{e000}'..='\u{f8ff}').contains(&c)
                && let Some(known) = symbols::decoded(&font_name, c)
            {
                c = known;
            }
            if matches!(c, '\u{231}' | '\u{22c}') {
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
                if matches!(character.is_generated(), Ok(false))
                    && inside_ligature(&chars, character.index())
                {
                    continue;
                }
                flush(&mut current, &mut words, line);
                if !studio {
                    marks.push(leftward::Mark {
                        text: c,
                        sign: None,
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
            // The typefaces of Bijoy have a letter under its code.
            let soft =
                c == '\u{ad}' && (studio || keyed::named(&font_name) != Some(keyed::Keys::Bijoy));
            let Ok(bounds) = character.tight_bounds() else {
                continue;
            };
            let away = covers.away(&character);
            let bbox = away.back(to_rect(bounds));
            if !bbox.finite() {
                continue;
            }
            let height = bbox.h;
            let bbox = accent.map_or(bbox, |accent| bbox.union(&accent));
            let bbox = second.map_or(bbox, |second| bbox.union(&second));
            // Font scale along the glyph's y axis is a vector. Using only
            // d collapses text at 90° and gives a negative size at 180°.
            let size = character.matrix().map_or_else(
                |_| character.scaled_font_size().value.abs(),
                |m| character.unscaled_font_size().value.abs() * m.c().hypot(m.d()),
            );
            let hidden = unpainted(&character);
            let single =
                !studio && !hidden && !librarian_core::layout::bidi::kind(c).right_to_left();
            let origin = character.origin().ok();
            let origin = origin.map(|(x, y)| away.origin((x.value, y.value)));
            let under = (!forms::boxed(c))
                .then(|| covers.over(&character, &bbox, hidden))
                .flatten();
            let copy = origin.filter(|_| single).map(|origin| halo::Copy {
                text: c,
                index: character.index(),
                origin,
                size,
                bbox,
                under,
                moved: away.moved(),
            });
            let ink = |index: usize| {
                let color = chars.get(index).ok()?.fill_color().ok()?;
                Some([color.red(), color.green(), color.blue()])
            };
            if let Some(at) = copy.as_ref().and_then(|copy| painted.first(copy, ink)) {
                // The colour seen is that of the later copy.
                text_chars -= 1;
                bad_chars -= u32::from(c == char::REPLACEMENT_CHARACTER);
                let ink = ink(character.index());
                match (words.get_mut(at), current.as_mut()) {
                    (Some(word), _) => word.ink = ink.or(word.ink),
                    (None, Some(p)) => p.ink = ink.or(p.ink),
                    _ => {}
                }
                continue;
            }
            if current.as_ref().is_some_and(|p| p.hidden != hidden) {
                flush(&mut current, &mut words, line);
            }
            // A sign that grows with its formula belongs to no word.
            let grows = symbols::large(&font_name);
            let c = if grows { symbols::grown(c) } else { c };
            let large = c == '√' || grows;
            if large || current.as_ref().is_some_and(|p| p.large) {
                flush(&mut current, &mut words, line);
            }
            if c == '⁄'
                && let Some(p) = current.as_mut().filter(|p| !p.rotated)
                && let Some((end, digits)) =
                    read_stacked_fraction(p, &chars, &character, bbox, &to_rect)
            {
                consumed_until = end;
                p.end_index = end;
                text_chars += digits;
                // The slash sits on the normal text baseline. A standalone
                // fraction otherwise inherits the small, raised numerator.
                p.size = character.scaled_font_size().value;
                p.baseline = match character.origin() {
                    Ok((x, y)) => display.point(x.value, y.value).1,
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
            let elsewhere = |p: &Pending| {
                (bbox.y - p.bbox.bottom()).max(p.bbox.y - bbox.bottom()) > size.max(1.0)
            };
            // The parts of a fraction and the limits of a sum follow each other in
            // the file and stand one over the other on the page, each on its own line.
            // An accent that is a glyph of its own shares the line of its letter.
            let level = character.origin().ok();
            let level = level.map(|(x, y)| display.point(x.value, y.value).1);
            let stacked = |p: &Pending| {
                level.is_none_or(|level| (level - p.baseline).abs() > 0.1 * size.max(1.0))
                    && bbox.overlap_x(&p.bbox) > 0.0
                    && bbox.overlap_y(&p.bbox) == 0.0
                    && p.bbox.h >= 0.35 * p.size.max(1.0)
                    && bbox.h >= 0.35 * size.max(1.0)
            };
            // A plot label can follow a tick in the PDF stream while sitting
            // several lines above it. Close the word before recording its box
            // so the editable map and Markdown agree about the two objects.
            if current
                .as_ref()
                .is_some_and(|p| !p.rotated && (elsewhere(p) || (!studio && stacked(p))))
            {
                flush(&mut current, &mut words, line);
                line += 1;
            }
            // Some files carry no space characters at all. The advance boxes
            // of neighbouring letters touch; a clear gap between them is a
            // word space the file left implicit.
            let cell = character.loose_bounds().map(&to_rect).ok();
            let cell = cell.map(|cell| away.back(cell));
            if let (Some(p), Some(cell)) = (current.as_ref(), cell.as_ref())
                && !p.rotated
                && cell.overlap_y(&p.bbox) > 0.0
            {
                let gap = (cell.x - p.cell_right) / size.max(1.0);
                // The dots that lead to a number stand apart in any type.
                if c.is_alphabetic() && p.text.ends_with(char::is_alphabetic) {
                    gaps.push((line, gap));
                }
                // No word begins with a comma or a closing bracket. Behind a slanted or a
                // raised letter such a mark stands further off.
                let closing = matches!(c, ',' | '.' | ')' | ']' | '}') && !p.text.ends_with('.');
                if gap > if closing { 0.25 } else { 0.1 } {
                    flush(&mut current, &mut words, line);
                }
            }
            // A word that lies partly under a box is cut there. The end of a line
            // and a gap have been looked for before, so that the two parts belong
            // to one word.
            if current.as_ref().is_some_and(|p| p.beneath != under) {
                severed.push(words.len() + 1);
                flush(&mut current, &mut words, line);
            }
            let cell_right = cell.map_or(bbox.right(), |c| c.right());
            let glyph = match c {
                _ if soft || marker => '-',
                'φ' | 'ϕ' if layout::math::formula_font(&font_name) => {
                    phi(height / size.max(1.0))
                }
                _ => c,
            };
            let foot = match origin {
                Some((x, y)) => display.point(x, y).1,
                _ => bbox.bottom(),
            };
            if let Some(copy) = copy {
                painted.add(copy, words.len());
            }
            if !studio && under.is_none() {
                marks.push(leftward::Mark {
                    text: glyph,
                    sign: cipher.sign(character.index(), glyph),
                    index: character.index(),
                    word: words.len(),
                });
            }
            let slanted = !studio
                && character.matrix().is_ok_and(|m| {
                    let lean = m.c() / m.d();
                    m.b().abs() <= 0.02 * m.a().abs() && (0.12..=0.45).contains(&lean)
                });
            let mut font_of = |character: &PdfPageTextChar<'_>, fonts: &mut Vec<Font>| {
                let traced = !studio
                    && matches!(
                        character.render_mode(),
                        Ok(PdfPageTextRenderMode::FilledThenStroked)
                    );
                let look = (!studio).then(|| {
                    let weight = character.font_weight();
                    (
                        character.font_is_italic(),
                        weight.map(|w| std::mem::discriminant(&w)),
                    )
                });
                // Different fonts of a file can share one name.
                let own = cipher.face_at(character.index());
                let key = ((cipher.title(character), slanted, traced, look), own);
                match font_index.get(&key) {
                    Some(id) => *id,
                    None => {
                        let face = (!studio).then(|| face::measure(character)).flatten();
                        let known = font_index.iter().filter(|((other, _), id)| {
                            *other == key.0 && face::alike(&faces[**id as usize], &face)
                        });
                        let twin = known.map(|(_, id)| *id).min();
                        if let Some(id) = twin {
                            font_index.insert(key, id);
                            return id;
                        }
                        let id = fonts.len() as u32;
                        let mut font = font_flags(&key.0.0, character);
                        font.italic |= slanted;
                        font.bold |= traced;
                        fonts.push(font);
                        faces.push(face);
                        font_index.insert(key, id);
                        id
                    }
                }
            };
            // Scripts without spaces have no word to keep whole. The weights of two
            // typefaces do not compare, so that after a letter of another one the
            // neighbour decides.
            let own = (!studio && unspaced(glyph)).then(|| font_of(&character, &mut fonts));
            if let (Some(own), Some(p)) = (own, current.as_ref())
                && !p.rotated
                && p.text.ends_with(unspaced)
            {
                let font = |id: u32| &fonts[id as usize];
                let related = family(&font(own).name) == family(&font(p.font).name);
                let before = font(if related { p.font } else { p.last });
                if (font(own).bold, font(own).italic) != (before.bold, before.italic) {
                    flush(&mut current, &mut words, line);
                }
            }
            // Capture the destination after every word boundary decision.
            // A skipped PDF character or a decoded surrogate pair means
            // source indices need not advance with Unicode scalars. Letters whose
            // marks are still to be joined would move the place.
            if !hidden
                && display.upright
                && current
                    .as_ref()
                    .is_none_or(|p| accents::composed(&p.text).is_none())
                && let Some(reading) = digits.read(
                    &mut catalogs,
                    &character,
                    c,
                    current.as_ref().map_or(0, |p| p.text.len()),
                    &to_rect,
                )
            {
                tabular_digits.push((words.len(), reading));
            }
            match current.as_mut() {
                // A style change inside a word keeps the word whole; the first
                // letter or digit describes it, or the first behind a small number.
                Some(p) => {
                    p.last = own.unwrap_or(p.last);
                    let first = !p.text.contains(char::is_alphanumeric)
                        || p.runs.iter().all(|run| run.1 <= 0.82 * size);
                    p.small_digit_end = (glyph.is_ascii_digit() && size <= 0.8 * p.size)
                        .then(|| character.index() + 1);
                    if p.runs.last().is_none_or(|(_, height, level)| {
                        (size - height).abs() > 0.06 * height
                            || (foot - level).abs() > 0.05 * height
                    }) {
                        p.runs.push((p.text.len() as u32, size, foot));
                        p.reach.push((bbox.x, bbox.right()));
                    } else if let Some(reach) = p.reach.last_mut() {
                        reach.1 = reach.1.max(bbox.right());
                    }
                    if !studio && glyph.is_alphanumeric() && first {
                        p.font = font_of(&character, &mut fonts);
                    }
                    p.text.push(glyph);
                    p.end_index = consumed_until.max(character.index() + 1);
                    p.text.push_str(tail);
                    p.mend += mend;
                    // A combining mark stands over the letter and does not end it.
                    p.cell_right = match is_combining_mark(c) {
                        true => p.cell_right.max(cell_right),
                        false => cell_right,
                    };
                    p.cell = p.cell.union(&cell.unwrap_or(bbox));
                    p.bbox = p.bbox.union(&bbox);
                    p.hyphen = soft;
                }
                None => {
                    let ink = character
                        .fill_color()
                        .ok()
                        .map(|c| [c.red(), c.green(), c.blue()]);
                    if !hidden && ink.is_some_and(|c| c.into_iter().all(|v| v >= 252)) {
                        pale.push(words.len());
                    }
                    let font = font_of(&character, &mut fonts);
                    let baseline = foot;
                    let mut angle =
                        (writing_angle(&character) + 90.0 * f32::from(rotation)).rem_euclid(360.0);
                    if (5.0..=355.0).contains(&angle)
                        && advances_against(angle, &character, &chars, display, size)
                    {
                        angle = (angle + 180.0).rem_euclid(360.0);
                    }
                    let rotated = angle > 5.0 && angle < 355.0;
                    let cardinal = (angle / 90.0).round();
                    let quarter_turns = if (angle - cardinal * 90.0).abs() <= 5.0 {
                        cardinal as u32 % 4
                    } else {
                        0
                    };
                    current = Some(Pending {
                        text: format!("{glyph}{tail}"),
                        mend,
                        first_index: character.index(),
                        end_index: consumed_until.max(character.index() + 1),
                        small_digit_end: None,
                        bbox,
                        cell_right,
                        cell: cell.unwrap_or(bbox),
                        baseline,
                        font,
                        last: font,
                        size,
                        hyphen: soft,
                        hidden,
                        clipped: !hidden && clip::away(&character),
                        beneath: under,
                        rotated,
                        quarter_turns,
                        large,
                        angle: if rotated { angle } else { 0.0 },
                        ink,
                        runs: vec![(0, size, foot)],
                        reach: vec![(bbox.x, bbox.right())],
                    });
                }
            }
        }
        flush(&mut current, &mut words, line);

        covers.settle(&page);
        let mut mixed = painted.mixed + covers.confirm(&page, width, height, &mut words, &beneath);
        let mut overdrawn = 0;
        if !buried.is_empty() {
            let found = paint::words_of(&buried, &page, display, &chars, &words, &ranges);
            // Without an answer the words in these places are reported, not dropped.
            let (hidden, parts) = found.unwrap_or_else(|_| {
                let near = |at: &usize| buried.iter().any(|run| run.meets(&words[*at].bbox));
                (Vec::new(), (0..words.len()).filter(near).collect())
            });
            let whole;
            let redrawn = buried.iter().filter(|run| run.redrawn());
            let redrawn: Vec<Rect> = redrawn.map(paint::CoveredRun::place).collect();
            (whole, overdrawn) = covers::left_out(&words, hidden, &redrawn);
            for at in whole {
                words[at].excluded = Some(Exclusion::Covered);
            }
            let left = parts.iter().filter(|at| words[**at].excluded.is_none());
            mixed += left.count() as u32;
        }
        covers::rejoin(
            &severed,
            &mut words,
            &mut cells,
            &mut marks,
            &mut pale,
            &mut tabular_digits,
        );
        let vast = !studio && covers.doubtful(&page, &words, &mut pale);
        if vast {
            covers::still(&page, true);
        }
        check_pale_text(&page, width, height, &mut words, &pale);
        if vast {
            covers::still(&page, false);
        }
        let mut tags = Vec::new();
        tabular::bind(&mut words, tabular_digits);
        if !studio {
            if leftward::present(&marks) {
                leftward::rebuild(&page, display, &chars, &marks, &mut words, &mut cells);
            } else if downward::present(&words) {
                downward::rebuild(display, &chars, &marks, &mut words, &mut cells);
            }
            tags = declared(tagged, index as u32, &chars, &cells, &mut words);
            // Letters beyond the first plane may be missing where others are read.
            let wide = |c: PdfPageTextChar<'_>| (0xd800..0xdc00).contains(&c.unicode_value());
            if display.upright
                && rotation == 0
                && let Some(again) = tagged
                && chars.iter().any(wide)
            {
                let letters = again.omitted(index as u32).into_iter().map(|own| {
                    let bounds = PdfRect::new_from_values(own.bottom, own.left, own.top, own.right);
                    let bbox = to_rect(bounds);
                    let over = |run: &&paint::CoveredRun| {
                        !run.redrawn() && run.place().contains_center(&bbox)
                    };
                    omitted::Letter {
                        covered: buried.iter().any(|run| over(&run)) || covers.hides(&bbox),
                        text: own.text,
                        bbox,
                        baseline: display.point(own.origin.0, own.origin.1).1,
                        size: own.size,
                        font: own.font,
                    }
                });
                let letters: Vec<omitted::Letter> = letters.collect();
                text_chars += letters.len() as u32;
                omitted::restore(letters, &fonts, &mut words, &mut cells);
            }
            let typed = |first: usize| {
                let blank = first.checked_sub(1).and_then(|at| chars.get(at).ok());
                blank.is_some_and(|c| {
                    c.unicode_char().is_some_and(char::is_whitespace)
                        && matches!(c.is_generated(), Ok(false))
                })
            };
            spacing::mend(&mut words, &mut cells, typed);
            spacing::spread(&mut words, &mut cells);
            spacing::close(&mut words, &mut cells, &gaps, typed);
            symbols::letter_bullets(&mut words, &fonts);
            // Copies that thicken the type say that it is bold. They come first.
            twice::copies(&mut words, &mut fonts, &mut heavy);
            faces.resize_with(fonts.len(), || None);
            covers::repeated(&mut words);
            covers.bars(&page, width, height, &mut words);
            covers.buried(&page, width, height, &mut words);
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
            None,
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
                None,
                0,
            );
        }
        drawn.rules.append(&mut bars);
        drawn.images.append(&mut added.images);
        drawn.seals.append(&mut added.seals);
        drawn.drawings.append(&mut added.drawings);
        drawn.outlined.append(&mut added.outlined);
        added.fills.append(&mut added.rules);
        added
            .fills
            .append(&mut forms::unframe(&form, &mut drawn.rules));
        if !studio {
            drawn.sketch.colour(&page, width, height);
        }
        let mut covered_text = Vec::new();
        let mut overlays = studio.then(|| pdf_overlays(&page, display, width, OverlayScope::All));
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
            let mut covers = drawn.fills.clone();
            covers.append(&mut drawn.overpaint);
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
            for i in covered_slots(&page, number, width, height, &words, &covers, |_, w| {
                w.excluded.is_none()
            })? {
                words[i].excluded = Some(Exclusion::Covered);
            }
        }
        let mut shapes = drawn.sketch.finish(studio);
        if let Some(shapes) = &mut shapes {
            shapes.retain(|shape| covers.shows(shape));
        }
        let mut input = PageInput {
            tags,
            regions: None,
            number,
            pdf_to_view: Some(display.matrix()),
            width,
            height,
            words,
            images: drawn.images,
            index_letters: vec![],
            covered_text,
            seals: drawn.seals,
            raster_regions: vec![],
            list_markers: vec![],
            markers_checked: false,
            overlays,
            omitted_printable_widgets: (form.omitted_widgets > 0).then_some(form.omitted_widgets),
            rules: drawn.rules,
            fills: drawn.fills,
            tones: drawn.tones,
            drawings: drawn.drawings,
            outlined: drawn.outlined,
            shapes,
            charts: Vec::new(),
            residue: None,
            frames: added.fills,
            unopened: false,
            enclosed,
            mixed,
            overdrawn,
            doubtful: 0,
            missed: 0,
            links,
            text_chars,
            bad_chars,
        };
        if studio {
            recognize_sparse_layer(&page, &mut input)?;
            input.screen_invisible();
        } else {
            layout::mark_words(&mut input, &drawn.tints, &marked);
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
        scene::chart(&mut input, &fonts, &mut hold);
        pages.push(input);
    }
    let mut usage = vec![0; fonts.len()];
    for word in pages.iter().flat_map(|page| &page.words) {
        if let Some(count) = usage.get_mut(word.font as usize) {
            *count += word.text.len();
        }
    }
    face::judge(&mut fonts, &faces, &usage);
    for (font, mend) in restored {
        fonts[font as usize].restored = Some(mend.report());
    }
    let heights: Vec<f32> = pages.iter().map(|p| p.height).collect();
    let mut input = DocumentInput {
        format: "pdf".to_owned(),
        fonts,
        outline: outline(pdf, &heights),
        pages,
    };
    operators::restore(&mut input);
    Ok(input)
}
