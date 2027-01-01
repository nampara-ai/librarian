//! A ruled header can disappear in a whole-page read when the OCR engine
//! discards the grid. Revisit only empty, physically bounded cells. No
//! knowledge of labels, dates or neighbouring sheets enters the reading.
use super::ReadRaster;
use anyhow::Result;
use image::{DynamicImage, Rgb, RgbImage, imageops};
use librarian_core::layout::{self, Exclusion, Origin, PageInput, Rect, Word};

const PAD: u32 = 10;

pub(super) fn recover(
    page: &mut PageInput,
    image: &DynamicImage,
    reader: &mut (impl ReadRaster + ?Sized),
    font: u32,
) -> Result<()> {
    let sx = image.width() as f32 / page.width;
    let sy = image.height() as f32 / page.height;
    if !sx.is_finite() || !sy.is_finite() || sx <= 0. || sy <= 0. {
        return Ok(());
    }
    for cell in layout::unread_header_cells(page) {
        if cell.x < 0. || cell.y < 0. || cell.right() > page.width || cell.bottom() > page.height {
            continue;
        }
        // Trim the rules and give the recognizer clean margins. Remember
        // the true pixel origin, including rounding on each axis.
        let x = ((cell.x * sx).round() as u32).saturating_add(2);
        let y = ((cell.y * sy).round() as u32).saturating_add(2);
        let right = ((cell.right() * sx).round() as u32)
            .min(image.width())
            .saturating_sub(2);
        let bottom = ((cell.bottom() * sy).round() as u32)
            .min(image.height())
            .saturating_sub(2);
        let w = right.saturating_sub(x);
        let h = bottom.saturating_sub(y);
        if !(20..=1600).contains(&w) || !(12..=384).contains(&h) {
            continue;
        }
        let mut crop = RgbImage::from_pixel(w + 2 * PAD, h + 2 * PAD, Rgb([255; 3]));
        let print = image.crop_imm(x, y, w, h).into_rgb8();
        imageops::replace(&mut crop, &print, PAD.into(), PAD.into());
        let scan = reader.observe(&DynamicImage::ImageRgb8(crop))?;
        if !(1..=16).contains(&scan.words.len()) || scan.rejected.is_some_and(|r| !r.is_empty()) {
            continue;
        }
        let first = page.next_line();
        let readings: Option<Vec<Word>> = scan
            .words
            .into_iter()
            .map(|item| {
                let [left, top, width, height] = item.rect;
                let bbox = Rect::new(
                    (x as f32 + left - PAD as f32) / sx,
                    (y as f32 + top - PAD as f32) / sy,
                    width / sx,
                    height / sy,
                );
                let line = first.checked_add(item.line)?;
                if item.turn != 0
                    || !(0.85..=1.).contains(&item.score)
                    || line >= u32::MAX / 2
                    || !bbox.finite()
                    || width <= 0.
                    || height <= 0.
                    || !cell.contains_point(bbox.x, bbox.y)
                    || !cell.contains_point(bbox.right(), bbox.bottom())
                    || !item.text.chars().any(char::is_alphabetic)
                    || !item.text.chars().all(|c| c.is_alphabetic() || c == ' ')
                {
                    return None;
                }
                Some(Word {
                    text: item.text,
                    bbox,
                    font,
                    size: bbox.h * 0.8,
                    line,
                    origin: Origin::Ocr,
                    confidence: item.score,
                    reread: true,
                    ..Default::default()
                })
            })
            .collect();
        if let Some(readings) = readings
            && anchored(page, cell, &readings)
        {
            page.words.extend(readings);
        }
    }
    Ok(())
}

// A single native box can represent several words. Require evidence in
// both directions and coverage across each original span. A plausible
// fragment at one end of a label must not fill the cell by itself.
fn anchored(page: &PageInput, cell: Rect, words: &[Word]) -> bool {
    let source: Vec<_> = page
        .words
        .iter()
        .filter(|w| w.excluded == Some(Exclusion::Undecodable) && cell.contains_center(&w.bbox))
        .map(|w| w.bbox)
        .collect();
    let matches = |r: &Rect, b: &Rect| r.intersection_area(b) >= 0.6 * b.area();
    if !(1..=16).contains(&source.len())
        || words.iter().enumerate().any(|(i, w)| {
            source.iter().filter(|r| matches(r, &w.bbox)).count() != 1
                || words[..i].iter().any(|u| {
                    u.bbox.intersection_area(&w.bbox) > 0.2 * u.bbox.area().min(w.bbox.area())
                })
        })
    {
        return false;
    }
    let mut sorted: Vec<_> = words.iter().map(|w| w.bbox).collect();
    sorted.sort_unstable_by(|a, b| a.x.total_cmp(&b.x));
    source.iter().all(|r| {
        let selected = sorted.iter().copied().filter(|b| matches(r, b));
        librarian_core::layout::decoding::covered_width(*r, selected) >= 0.8 * r.w
    })
}
