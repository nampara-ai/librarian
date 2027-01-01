//! Carry the printed illustration into the reading edition. Reuse retained raster
//! placements, rendering vector or composite figures from their page when needed.
use super::sampling::Sampling;
use super::*;
use image::DynamicImage;
use librarian_core::layout::Role;
use std::cell::OnceCell;

pub(super) fn retain(
    pdf: &PdfDocument<'_>,
    input: &DocumentInput,
    doc: &mut Document,
    save: SaveCrop<'_>,
) -> Result<()> {
    let mut next = doc.elements.len() as u32;
    for elements in doc.elements.chunk_by_mut(|a, b| a.page == b.page) {
        let n = elements[0].page;
        let page = &input.pages[n as usize - 1];
        if page.unopened {
            continue;
        }
        let full_page = |r: Rect| r.area() >= 0.6 * page.width * page.height;
        let has_native = page
            .words
            .iter()
            .any(|w| !w.hidden && w.origin == Origin::Native);
        let has_prose = elements
            .iter()
            .any(|e| e.role == Role::Paragraph && e.text.split_whitespace().count() > 12);
        let has_caption = elements.iter().any(|e| e.role == Role::Caption);
        let has_detail = elements
            .iter()
            .any(|e| e.role == Role::Picture && !full_page(e.bbox));
        let mut rendered = None;
        for mut figure in super::illustrations::reading_figures(
            page,
            elements,
            doc.stats.body_font_size,
            &mut next,
        ) {
            if rendered.is_none() {
                rendered = Some(render_page(&pdf.pages().get((n - 1) as i32)?, page.width)?);
            }
            let picture = &mut figure.parts[0];
            if let Some(crop) = rendered
                .as_ref()
                .and_then(|image| crop_region(image, page.width, page.height, picture.bbox))
            {
                picture.image_asset = Some(save(&crop)?);
                doc.reading_figures.push(figure);
            }
        }
        for e in elements.iter_mut().filter(|e| e.role == Role::Picture) {
            if full_page(e.bbox) && !has_native && has_prose && (!has_caption || has_detail) {
                // The paper behind searchable words is kept in the source map.
                // Include an illustrated plate when the scan has no separate figure.
                continue;
            }
            let Some(rect) = clipped(e.bbox, page.width, page.height) else {
                continue;
            };
            if let Some(asset) = page
                .raster_regions
                .iter()
                .find(|r| r.bbox == rect)
                .and_then(|r| r.asset.as_ref())
            {
                e.image_asset = Some(asset.clone());
                continue;
            }
            if rendered.is_none() {
                rendered = Some(render_page(&pdf.pages().get((n - 1) as i32)?, page.width)?);
            }
            if let Some(crop) = rendered
                .as_ref()
                .and_then(|image| crop_region(image, page.width, page.height, rect))
            {
                e.image_asset = Some(save(&crop)?);
            }
        }
    }
    Ok(())
}

pub(super) fn clipped(rect: Rect, width: f32, height: f32) -> Option<Rect> {
    let r = Rect::from_edges(
        rect.x.max(0.),
        rect.y.max(0.),
        rect.right().min(width),
        rect.bottom().min(height),
    );
    (r.finite() && r.w > 0. && r.h > 0.).then_some(r)
}

pub(crate) const MAX_HEIGHT: i32 = 4200;

pub(crate) fn target_width(width: f32) -> i32 {
    ((width / 72. * 200.) as i32).clamp(900, 2600)
}

fn page_config(target: i32) -> PdfRenderConfig {
    PdfRenderConfig::new()
        .set_target_width(target)
        .set_maximum_height(MAX_HEIGHT)
}

pub(crate) fn render_page(page: &PdfPage<'_>, width: f32) -> Result<DynamicImage> {
    render_target(page, target_width(width))
}

pub(crate) fn render_target(page: &PdfPage<'_>, target: i32) -> Result<DynamicImage> {
    anyhow::ensure!((900..=2600).contains(&target), "Invalid publication width");
    Ok(page.render_with_config(&page_config(target))?.as_image()?)
}

/// Use a smaller bitmap for a single export crop, or return None to render the page.
pub(crate) fn try_render_crop(
    page: &PdfPage<'_>,
    width: f32,
    height: f32,
    rect: Rect,
) -> Option<DynamicImage> {
    PageWindows::new(page)
        .source_crop(width, height, rect)
        .map(|v| v.0)
}

/// Share the image inventory only within one live page. Inspect it lazily,
/// since most pages need no magnified marks or number comparisons.
pub(crate) struct PageWindows<'p, 'd> {
    pub(super) page: &'p PdfPage<'d>,
    sampling: OnceCell<Option<Sampling>>,
}

impl<'p, 'd> PageWindows<'p, 'd> {
    pub(crate) fn new(page: &'p PdfPage<'d>) -> Self {
        Self {
            page,
            sampling: OnceCell::new(),
        }
    }

    // The actual page window includes pixel rounding and edge clipping.
    // Keep it when a viewer needs to point to a word within the image.
    pub(crate) fn source_crop(
        &self,
        width: f32,
        height: f32,
        rect: Rect,
    ) -> Option<(DynamicImage, Rect)> {
        self.window_at(width, height, rect, target_width(width), MAX_HEIGHT)
    }

    // No full-page high resolution bitmap. Limit the frame dimensions and
    // allocate a bounded band at up to eight pixels per point.
    pub(super) fn mark_crop(
        &self,
        width: f32,
        height: f32,
        rect: Rect,
    ) -> Option<(DynamicImage, Rect)> {
        let scale = (1_200_000.0 / rect.area()).sqrt().min(8.0);
        let target = (width * scale).round().clamp(1., 8192.) as i32;
        self.window_at(width, height, rect, target, 8192)
    }

    /// Use two distinct resolutions or abstain. Never allocate the full page.
    pub(crate) fn number_crop(
        &self,
        width: f32,
        height: f32,
        rect: Rect,
        dpi: u32,
    ) -> Option<(DynamicImage, Rect)> {
        if !matches!(dpi, 200 | 400) || (width.max(height) * dpi as f32 / 72.).ceil() > 8192. {
            return None;
        }
        let target = (width * dpi as f32 / 72.).round() as i32;
        (1..=8192)
            .contains(&target)
            .then(|| self.window_at(width, height, rect, target, 8192))?
    }

    fn window_at(
        &self,
        width: f32,
        height: f32,
        rect: Rect,
        target: i32,
        max_height: i32,
    ) -> Option<(DynamicImage, Rect)> {
        let page = self.page;
        let (pw, ph) = (page.width().value, page.height().value);
        if ![width, height, pw, ph]
            .iter()
            .all(|&v| v.is_finite() && v > 0.)
            || !rect.finite()
            || !rect.right().is_finite()
            || !rect.bottom().is_finite()
        {
            return None;
        }
        // Match pdfium-render 0.9.5's full display frame, including f32 rounding.
        let mut scale = target as f32 / pw;
        if ph * scale > max_height as f32 {
            scale = max_height as f32 / ph;
        }
        let fw = (pw * scale).round() as u32;
        let fh = (ph * scale).round() as u32;
        if !(1..=target as u32).contains(&fw) || !(1..=max_height as u32).contains(&fh) {
            return None;
        }
        let (x, y, w, h) = crop_pixels(fw, fh, width, height, rect)?;
        // Keep antialiasing edges outside the crop. All sums and products below
        // are bounded by the 8192 x 8192 frame and a four-pixel gutter.
        const PAD: u32 = 4;
        let left = x.saturating_sub(PAD);
        let top = y.saturating_sub(PAD);
        let bw = (x + w + PAD).min(fw) - left;
        let bh = (y + h + PAD).min(fh) - top;
        let fits = |pixels: u32| {
            pixels * 4 < fw * fh * 3 && (max_height == MAX_HEIGHT || pixels <= 1_500_000)
        };
        if !fits(bw * bh) {
            return None;
        }
        let sampling = self
            .sampling
            .get_or_init(|| Sampling::read(page))
            .as_ref()?;
        let (wide, tall) = sampling.extent(fw, fh, bw, bh);
        let left = left.saturating_sub((wide - bw) / 2).min(fw - wide);
        let top = top.saturating_sub((tall - bh) / 2).min(fh - tall);
        let (bw, bh) = (wide, tall);
        if !fits(bw * bh) {
            return None;
        }
        // Translate the normal page and form draws together. Clipping disables forms.
        let config = page_config(target)
            .set_maximum_height(max_height)
            .set_origin(-(left as i32), -(top as i32));
        let mut bitmap = PdfBitmap::empty(bw as i32, bh as i32, PdfBitmapFormat::default()).ok()?;
        page.render_into_bitmap_with_config(&mut bitmap, &config)
            .ok()?;
        let image = bitmap.as_image().ok()?;
        if image.width() != bw || image.height() != bh {
            return None;
        }
        let sx = width / fw as f32;
        let sy = height / fh as f32;
        Some((
            image.crop_imm(x - left, y - top, w, h),
            Rect::new(x as f32 * sx, y as f32 * sy, w as f32 * sx, h as f32 * sy),
        ))
    }
}

pub(crate) fn crop_region(
    image: &DynamicImage,
    width: f32,
    height: f32,
    rect: Rect,
) -> Option<DynamicImage> {
    crop_region_with_origin(image, width, height, rect).map(|(crop, _, _)| crop)
}

/// Return the crop and its top-left pixel in the rendered page.
pub(crate) fn crop_region_with_origin(
    image: &DynamicImage,
    width: f32,
    height: f32,
    rect: Rect,
) -> Option<(DynamicImage, u32, u32)> {
    let (x, y, w, h) = crop_pixels(image.width(), image.height(), width, height, rect)?;
    Some((image.crop_imm(x, y, w, h), x, y))
}

pub(crate) fn crop_pixels(
    fw: u32,
    fh: u32,
    width: f32,
    height: f32,
    rect: Rect,
) -> Option<(u32, u32, u32, u32)> {
    let r = clipped(rect, width, height)?;
    let sx = fw as f32 / width;
    let sy = fh as f32 / height;
    let x = (r.x * sx).floor() as u32;
    let y = (r.y * sy).floor() as u32;
    let right = ((r.right() * sx).ceil() as u32).min(fw);
    let bottom = ((r.bottom() * sy).ceil() as u32).min(fh);
    (right > x && bottom > y).then(|| (x, y, right - x, bottom - y))
}
