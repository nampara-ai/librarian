//! Carry the printed illustration into the reading edition. Reuse retained raster
//! placements, rendering vector or composite figures from their page when needed.
use super::*;
use image::DynamicImage;
use librarian_core::layout::Role;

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

pub(crate) fn render_page(page: &PdfPage<'_>, width: f32) -> Result<DynamicImage> {
    Ok(page
        .render_with_config(
            &PdfRenderConfig::new()
                .set_target_width(((width / 72. * 200.) as i32).clamp(900, 2600))
                .set_maximum_height(4200),
        )?
        .as_image()?)
}

pub(crate) fn crop_region(
    image: &DynamicImage,
    width: f32,
    height: f32,
    rect: Rect,
) -> Option<DynamicImage> {
    let r = clipped(rect, width, height)?;
    let sx = image.width() as f32 / width;
    let sy = image.height() as f32 / height;
    let x = (r.x * sx).floor() as u32;
    let y = (r.y * sy).floor() as u32;
    let right = ((r.right() * sx).ceil() as u32).min(image.width());
    let bottom = ((r.bottom() * sy).ceil() as u32).min(image.height());
    (right > x && bottom > y).then(|| image.crop_imm(x, y, right - x, bottom - y))
}
