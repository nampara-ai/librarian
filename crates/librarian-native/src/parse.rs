//! Fast deterministic parsing: crack the file, extract positioned words with
//! font evidence plus everything drawn on the page, and rebuild layout without
//! model calls.
mod illustrations;
mod pictures;
mod raster;
pub(crate) use pictures::{crop_region, render_page};

use anyhow::{Context, Result, bail};
use librarian_core::layout::{
    self, Document, DocumentInput, Exclusion, Font, Link, Origin, OutlineItem, PageInput, Rect,
    Word,
};
pub use pdfium_render::prelude::Pdfium;
use pdfium_render::prelude::*;
use serde::Serialize;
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
    pub timing: Timing,
}

/// Bind PDFium: an explicit library path, the managed engine folder, or the
/// engines folder bundled beside the executable.
pub fn pdfium(library_root: &Path, explicit: Option<&Path>) -> Result<Pdfium> {
    let path: PathBuf = match explicit {
        Some(path) => path.to_owned(),
        None => crate::assets::locate(
            &library_root.join("engines"),
            "pdfium",
            &Pdfium::pdfium_platform_library_name().to_string_lossy(),
        )?,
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
    pub fn name(&self) -> &'static str {
        match self {
            Reader::Paddle(_) => "the bundled OCR engine",
            Reader::Tesseract(_) => "Tesseract",
        }
    }
    fn read(&mut self, image: &image::DynamicImage) -> Result<Vec<crate::ocr::OcrWord>> {
        match self {
            Reader::Paddle(engine) => Ok(crate::ocr::words_from_lines(
                &engine.recognize(image, || Ok(()))?.lines,
            )),
            Reader::Tesseract(language) => {
                let file = tempfile::Builder::new().suffix(".png").tempfile()?;
                image.save_with_format(file.path(), image::ImageFormat::Png)?;
                crate::ocr::tesseract_words(file.path(), language)
            }
        }
    }
}

fn ocr_font(input: &mut DocumentInput) -> u32 {
    let font = input.fonts.len() as u32;
    input.fonts.push(Font {
        name: "ocr".into(),
        ..Default::default()
    });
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
    let font = ocr_font(&mut input);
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
    raster::read_region(&mut page, bbox, Some(&resized), reader, font, |_| {
        Ok(Some(asset.to_owned()))
    })?;
    input.pages.push(page);
    let document = reconstruct(&input)?;
    Ok((input, document))
}

pub fn parse(pdfium: &Pdfium, path: &Path) -> Result<Parsed> {
    parse_with(pdfium, path, None)
}

/// As `parse`. With a reader, raster regions are read by local OCR and the
/// new positioned words enter the same layout reconstruction as native text.
pub fn parse_with(pdfium: &Pdfium, path: &Path, reader: Option<&mut Reader>) -> Result<Parsed> {
    parse_retaining(pdfium, path, reader, None, |_, _| Ok(()))
}

type SaveCrop<'a> = &'a mut dyn FnMut(&image::DynamicImage) -> Result<String>;

pub fn parse_bound(
    pdfium: &Pdfium,
    path: &Path,
    reader: Option<&mut Reader>,
) -> Result<(Parsed, String)> {
    use std::io::Seek;
    let mut file = std::fs::File::open(path)?;
    let original = file.metadata()?;
    anyhow::ensure!(original.is_file(), "Expected a regular document");
    #[cfg(not(unix))]
    let mut file = {
        let mut snapshot = tempfile::tempfile()?;
        std::io::copy(&mut file, &mut snapshot)?;
        snapshot.rewind()?;
        snapshot
    };
    let parsed = parse_open(pdfium, path, file.try_clone()?, reader, None, |_, _| Ok(()))?;
    file.rewind()?;
    let digest = crate::export::stream_digest(&mut file)?;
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
    Ok((parsed, digest))
}

pub(crate) fn parse_retaining(
    pdfium: &Pdfium,
    path: &Path,
    reader: Option<&mut Reader>,
    save_crop: Option<SaveCrop<'_>>,
    progress: impl FnMut(usize, usize) -> Result<()>,
) -> Result<Parsed> {
    parse_open(
        pdfium,
        path,
        std::fs::File::open(path)?,
        reader,
        save_crop,
        progress,
    )
}

fn parse_open(
    pdfium: &Pdfium,
    path: &Path,
    input: std::fs::File,
    mut reader: Option<&mut Reader>,
    mut save_crop: Option<SaveCrop<'_>>,
    mut progress: impl FnMut(usize, usize) -> Result<()>,
) -> Result<Parsed> {
    if !supported(path) {
        bail!("parse currently reads PDF files; other formats use `librarian clean`");
    }
    let started = Instant::now();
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
    let mut input = pdf_input(&pdf)?;
    let mut read = Vec::new();
    let mut font = None;
    for index in 0..input.pages.len() {
        if index > 0 {
            progress(index, pages)?;
        }
        let regions = raster::placements(&input.pages[index]);
        if regions.is_empty() {
            continue;
        }
        let font = if reader.is_some() {
            *font.get_or_insert_with(|| ocr_font(&mut input))
        } else {
            0
        };
        let page = &mut input.pages[index];
        let image = if reader.is_some() || save_crop.is_some() {
            Some(render_page(&pdf.pages().get(index as i32)?, page.width)?)
        } else {
            None
        };
        for rect in regions {
            raster::read_region(
                page,
                rect,
                image.as_ref(),
                reader.as_deref_mut(),
                font,
                |crop| save_crop.as_mut().map(|save| save(crop)).transpose(),
            )?;
        }
        if reader.is_some() {
            read.push(page.number);
        }
    }
    let extracted = started.elapsed();
    let mut document = reconstruct(&input)?;
    if let Some(save) = save_crop {
        pictures::retain(&pdf, &input, &mut document, save)?;
    }
    let finished = started.elapsed();
    Ok(Parsed {
        input,
        document,
        ocr_pages: read,
        timing: Timing {
            open_ms: opened.as_secs_f64() * 1e3,
            extract_ms: (extracted - opened).as_secs_f64() * 1e3,
            layout_ms: (finished - extracted).as_secs_f64() * 1e3,
        },
    })
}

fn reconstruct(input: &DocumentInput) -> Result<Document> {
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
                .any(|w| lower.contains(w)),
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
        if area >= 4
            && (y..bottom)
                .all(|j| (x..right).all(|i| image.get_pixel(i, j).0[..3].iter().all(|v| *v >= 252)))
        {
            word.excluded = Some(Exclusion::NoContrast);
        }
    }
}

fn unpainted(c: &PdfPageTextChar<'_>) -> bool {
    matches!(
        c.render_mode(),
        Ok(PdfPageTextRenderMode::Invisible | PdfPageTextRenderMode::InvisibleClipping)
    )
}

struct Pending {
    text: String,
    bbox: Rect,
    /// Right edge of the last glyph's advance box.
    cell_right: f32,
    baseline: f32,
    font: u32,
    size: f32,
    hyphen: bool,
    hidden: bool,
    rotated: bool,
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
    images: Vec<Rect>,
    rules: Vec<Rect>,
    fills: Vec<Rect>,
    drawings: Vec<Rect>,
    paths: usize,
}

const PATH_BUDGET: usize = 6000;
const SEGMENT_BUDGET: u32 = 400;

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
    for object in objects {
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
            PdfPageObject::Image(_) => {
                if let Some(rect) = bounds(chain) {
                    drawn.images.push(rect);
                }
            }
            PdfPageObject::Shading(_) => {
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
                let Some(rect) = bounds(chain) else {
                    continue;
                };
                drawn.paths += 1;
                let stroked = path.is_stroked().unwrap_or(false);
                let filled = !matches!(path.fill_mode(), Ok(PdfPathFillMode::None) | Err(_));
                if !stroked && !filled {
                    continue; // A clipping or invisible path draws nothing.
                }
                if rect.h <= 1.5 && rect.w >= 4.0 {
                    drawn.rules.push(Rect::new(rect.x, rect.cy(), rect.w, 0.0));
                    continue;
                }
                if rect.w <= 1.5 && rect.h >= 4.0 {
                    drawn.rules.push(Rect::new(rect.cx(), rect.y, 0.0, rect.h));
                    continue;
                }
                let segments = path.segments();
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
                    drawn.rules.extend(lines);
                } else if rect.area() < 0.9 * page_area {
                    // A filled box: shading behind cells or a callout.
                    drawn.fills.push(rect);
                }
            }
            _ => {}
        }
    }
}

fn outline(pdf: &PdfDocument<'_>, heights: &[f32]) -> Vec<OutlineItem> {
    let mut items = Vec::new();
    for bookmark in pdf.bookmarks().iter().take(5000) {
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
        let mut level = 1u8;
        let mut parent = bookmark.parent();
        while let Some(up) = parent {
            level = level.saturating_add(1);
            if level > 8 {
                break;
            }
            parent = up.parent();
        }
        items.push(OutlineItem {
            level,
            title,
            page: page + 1,
            y,
        });
    }
    items
}

pub fn pdf_input(pdf: &PdfDocument<'_>) -> Result<DocumentInput> {
    let mut fonts: Vec<Font> = Vec::new();
    let mut font_index: HashMap<String, u32> = HashMap::new();
    let mut pages = Vec::new();
    for (index, page) in pdf.pages().iter().enumerate() {
        let (width, height) = (page.width().value, page.height().value);
        let rotation = match page.rotation() {
            Ok(PdfPageRenderRotation::Degrees90) => 1,
            Ok(PdfPageRenderRotation::Degrees180) => 2,
            Ok(PdfPageRenderRotation::Degrees270) => 3,
            _ => 0,
        };
        let user = page
            .boundaries()
            .bounding()
            .map(|b| b.bounds)
            .unwrap_or_else(|_| page.page_size());
        let display = Display {
            rotation,
            left: user.left().value,
            bottom: user.bottom().value,
            right: user.right().value,
            top: user.top().value,
            height,
        };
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
        let mut pale = Vec::new();
        let (mut text_chars, mut bad_chars, mut line) = (0u32, 0u32, 0u32);
        let mut current: Option<Pending> = None;
        let flush = |current: &mut Option<Pending>, words: &mut Vec<Word>, line: u32| {
            if let Some(p) = current.take() {
                words.push(Word {
                    text: p.text,
                    excluded: None,
                    bbox: p.bbox,
                    font: p.font,
                    size: p.size,
                    line,
                    baseline: p.baseline,
                    hyphen: p.hyphen,
                    hidden: p.hidden,
                    rotated: p.rotated,
                    origin: Origin::Native,
                    confidence: 1.0,
                });
            }
        };
        let text = page.text()?;
        let chars = text.chars();
        let mut fraction_end = 0;
        for character in chars.iter() {
            if character.index() < fraction_end {
                continue;
            }
            let c = character.unicode_char().unwrap_or('\0');
            if c == '\n' || c == '\r' {
                flush(&mut current, &mut words, line);
                if c == '\n' {
                    line += 1;
                }
                continue;
            }
            if c.is_whitespace() {
                flush(&mut current, &mut words, line);
                continue;
            }
            text_chars += 1;
            if c == '\0' || c == '\u{fffd}' {
                bad_chars += 1;
                continue;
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
            let hidden = unpainted(&character);
            if current.as_ref().is_some_and(|p| p.hidden != hidden) {
                flush(&mut current, &mut words, line);
            }
            if c == '⁄'
                && let Some(p) = current.as_mut().filter(|p| !p.rotated)
                && let Some((end, digits)) =
                    read_stacked_fraction(p, &chars, &character, bbox, &to_rect)
            {
                fraction_end = end;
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
            let size = character.scaled_font_size().value;
            // Some files carry no space characters at all. The advance boxes
            // of neighbouring letters touch; a clear gap between them is a
            // word space the file left implicit.
            let cell = character.loose_bounds().map(&to_rect).ok();
            if let (Some(p), Some(cell)) = (current.as_ref(), cell.as_ref())
                && !p.rotated
                && cell.x - p.cell_right > 0.1 * size.max(1.0)
                && cell.overlap_y(&p.bbox) > 0.0
            {
                flush(&mut current, &mut words, line);
            }
            let cell_right = cell.map_or(bbox.right(), |c| c.right());
            let glyph = if soft || marker { '-' } else { c };
            match current.as_mut() {
                // A style change inside a word keeps the word whole; the first
                // glyph describes it.
                Some(p) => {
                    p.text.push(glyph);
                    p.cell_right = cell_right;
                    p.bbox = p.bbox.union(&bbox);
                    p.hyphen = soft;
                }
                None => {
                    if !hidden
                        && character
                            .fill_color()
                            .is_ok_and(|c| c.red().min(c.green()).min(c.blue()) >= 252)
                    {
                        pale.push(words.len());
                    }
                    let name = character.font_name();
                    let font = match font_index.get(&name) {
                        Some(id) => *id,
                        None => {
                            let id = fonts.len() as u32;
                            fonts.push(font_flags(&name, &character));
                            font_index.insert(name, id);
                            id
                        }
                    };
                    let baseline = match character.origin() {
                        Ok((x, y)) if rotation == 0 => display.point(x.value, y.value).1,
                        _ => bbox.bottom(),
                    };
                    let angle = (character.angle_degrees().unwrap_or(0.0)
                        + 90.0 * f32::from(rotation))
                    .rem_euclid(360.0);
                    let rotated = angle > 5.0 && angle < 355.0;
                    current = Some(Pending {
                        text: glyph.to_string(),
                        bbox,
                        cell_right,
                        baseline,
                        font,
                        size,
                        hyphen: soft,
                        hidden,
                        rotated,
                    });
                }
            }
        }
        flush(&mut current, &mut words, line);

        check_pale_text(&page, width, height, &mut words, &pale);
        let mut drawn = Drawn::default();
        let mut chain = Vec::new();
        walk(
            page.objects().iter(),
            &mut chain,
            &display,
            width * height,
            &mut drawn,
            0,
        );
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
        pages.push(PageInput {
            number: index as u32 + 1,
            width,
            height,
            words,
            images: drawn.images,
            raster_regions: vec![],
            rules: drawn.rules,
            fills: drawn.fills,
            drawings: drawn.drawings,
            links,
            text_chars,
            bad_chars,
        });
    }
    let heights: Vec<f32> = pages.iter().map(|p| p.height).collect();
    Ok(DocumentInput {
        format: "pdf".to_owned(),
        fonts,
        outline: outline(pdf, &heights),
        pages,
    })
}
