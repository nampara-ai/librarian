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

pub(super) fn export(
    pdf: &PdfDocument<'_>,
    input: &DocumentInput,
    document: &mut Document,
    tilts: &HashMap<usize, f32>,
    progress: &mut impl FnMut(usize, usize) -> Result<()>,
    keep: Keep<'_>,
) -> Result<()> {
    for elements in document.elements.chunk_by_mut(|a, b| a.page == b.page) {
        let index = elements[0].page as usize - 1;
        let page = &input.pages[index];
        let written = elements
            .iter()
            .any(|e| e.role != Role::Picture && !e.text.is_empty());
        let sheet = 0.6 * page.width * page.height;
        let mut drawn = None;
        for element in elements
            .iter_mut()
            .filter(|e| e.role == Role::Picture && !e.repeated)
            .filter(|e| !(written && e.bbox.area() >= sheet))
        {
            if drawn.is_none() {
                progress(index, input.pages.len())?;
                let sheet = pdf.pages().get(index as i32).map_err(anyhow::Error::from);
                let Ok(image) = sheet.and_then(|sheet| render_page(&sheet, page.width)) else {
                    break;
                };
                drawn = Some(match tilts.get(&index) {
                    Some(&degrees) => level::straightened(&image, degrees),
                    None => image,
                });
            }
            let labels = element
                .words
                .iter()
                .filter_map(|&at| page.words.get(at as usize));
            let whole = labels.fold(element.bbox, |whole, word| whole.union(&word.bbox));
            let part = drawn
                .as_ref()
                .and_then(|image| crop_region(image, page.width, page.height, whole));
            if let Some(part) = part {
                let mut data = std::io::Cursor::new(Vec::new());
                part.to_rgb8()
                    .write_to(&mut data, image::ImageFormat::Png)?;
                element.image_asset = Some(keep(element.page, "png", data.get_ref())?);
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

const MAX_HEIGHT: i32 = 4200;

fn target_width(width: f32) -> i32 {
    ((width / 72. * 200.) as i32).clamp(900, 2600)
}

fn page_config(target: i32) -> PdfRenderConfig {
    PdfRenderConfig::new()
        .set_target_width(target)
        .set_maximum_height(MAX_HEIGHT)
}

pub(crate) fn render_page(page: &PdfPage<'_>, width: f32) -> Result<DynamicImage> {
    Ok(page
        .render_with_config(&page_config(target_width(width)))?
        .as_image()?)
}

/// The darkness of the page in a grid of cells over a small area. What stands
/// there is turned clockwise by some quarter turns, and the grid is turned back.
pub(super) fn cells(
    page: &PdfPage<'_>,
    (width, height): (f32, f32),
    rect: Rect,
    side: usize,
    turns: u8,
) -> Option<Vec<f32>> {
    const PIXELS: f32 = 80.0;
    const WIDEST: f32 = 60_000.0;
    let r = clipped(rect, width, height)?;
    let scale = (PIXELS / r.h.min(r.w).max(0.5)).min(WIDEST / width.max(height));
    let (left, top) = ((r.x * scale).floor(), (r.y * scale).floor());
    let across = ((r.right() * scale).ceil() - left) as i32;
    let down = ((r.bottom() * scale).ceil() - top) as i32;
    if !(1..=2000).contains(&across) || !(1..=2000).contains(&down) {
        return None;
    }
    let config = PdfRenderConfig::new()
        .set_fixed_size(
            (width * scale).round() as i32,
            (height * scale).round() as i32,
        )
        .limit_render_image_cache_size(true)
        .set_origin(-(left as i32), -(top as i32));
    let mut bitmap = PdfBitmap::empty(across, down, PdfBitmapFormat::default()).ok()?;
    page.render_into_bitmap_with_config(&mut bitmap, &config)
        .ok()?;
    let image = bitmap.as_image().ok()?.to_luma8();
    let mut sums = vec![(0.0_f32, 0_u32); side * side];
    for (x, y, pixel) in image.enumerate_pixels() {
        let place = |at: u32, first: f32, from: f32, size: f32| {
            let part = (at as f32 + 0.5 + first - from * scale) / (size * scale);
            (0.0..1.0)
                .contains(&part)
                .then_some((part * side as f32) as usize)
        };
        if let (Some(column), Some(row)) = (place(x, left, r.x, r.w), place(y, top, r.y, r.h)) {
            let cell = &mut sums[row.min(side - 1) * side + column.min(side - 1)];
            cell.0 += 1.0 - f32::from(pixel.0[0]) / 255.0;
            cell.1 += 1;
        }
    }
    // In an area with fewer pixels than cells, some cells have no pixel centre.
    let nearest = |at: usize, first: f32, from: f32, size: f32, most: u32| {
        let part = (at as f32 + 0.5) / side as f32;
        (((from + part * size) * scale - first) as u32).min(most - 1)
    };
    let drawn = |row: usize, column: usize| match sums[row * side + column] {
        (_, 0) => {
            let x = nearest(column, left, r.x, r.w, image.width());
            let y = nearest(row, top, r.y, r.h, image.height());
            1.0 - f32::from(image.get_pixel(x, y).0[0]) / 255.0
        }
        (sum, count) => sum / count as f32,
    };
    let cells = (0..side * side).map(|at| {
        let (row, column) = standing((at / side, at % side), side - 1, turns);
        drawn(row, column)
    });
    Some(cells.collect())
}

/// Where a cell of an upright drawing stands after some clockwise quarter turns.
fn standing((row, column): (usize, usize), last: usize, turns: u8) -> (usize, usize) {
    (0..turns % 4).fold((row, column), |(row, column), _| (column, last - row))
}

/// Use a smaller bitmap for a single export crop, or return None to render the page.
pub(crate) fn try_render_crop(
    page: &PdfPage<'_>,
    width: f32,
    height: f32,
    rect: Rect,
) -> Option<DynamicImage> {
    window_at(page, width, height, rect, target_width(width), MAX_HEIGHT).map(|v| v.0)
}

// No full-page high resolution bitmap. Limit the frame dimensions and
// allocate only the requested band at up to eight pixels per point.
pub(super) fn mark_crop(
    page: &PdfPage<'_>,
    width: f32,
    height: f32,
    rect: Rect,
) -> Option<(DynamicImage, Rect)> {
    let scale = (1_200_000.0 / rect.area()).sqrt().min(8.0);
    let target = (width * scale).round().clamp(1., 8192.) as i32;
    window_at(page, width, height, rect, target, 8192)
}

fn window_at(
    page: &PdfPage<'_>,
    width: f32,
    height: f32,
    rect: Rect,
    target: i32,
    max_height: i32,
) -> Option<(DynamicImage, Rect)> {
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
    if bw * bh * 4 >= fw * fh * 3 || (max_height != MAX_HEIGHT && bw * bh > 1_500_000) {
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

fn crop_pixels(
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

#[cfg(test)]
mod tests {
    use super::standing;

    #[test]
    fn a_cell_of_turned_type_is_found_where_it_stands_on_the_page() {
        // The top left corner goes to the top right, and so on around.
        let corner = |turns| standing((0, 0), 19, turns);
        assert_eq!(
            [0, 1, 2, 3].map(corner),
            [(0, 0), (0, 19), (19, 19), (19, 0)]
        );
        assert_eq!(standing((3, 5), 19, 1), (5, 16));
        assert_eq!(standing((3, 5), 19, 4), (3, 5));
    }
}
