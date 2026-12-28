use super::{Cell, Reading};
use crate::ocr::{invoke, parse_tsv, resolved_tesseract_language};
use anyhow::Result;
use image::{GrayImage, Luma, imageops};

const STEP: u32 = 48;
const WIDTH: u32 = 384;

// A batch amortizes process startup. Blank gutters separate the crops.
// Keep each location even if the engine misses an entire line.
pub(super) fn read(
    gray: &GrayImage,
    cells: &mut [Cell],
    ids: &[usize],
    language: &str,
) -> Result<()> {
    let language = resolved_tesseract_language(language)?;
    let mut sheet = GrayImage::from_pixel(WIDTH, STEP * ids.len() as u32 * 2, Luma([255]));
    let mut bounds = Vec::new();
    for &id in ids {
        let [l, t, r, b] = cells[id].ink.unwrap();
        let src = imageops::crop_imm(gray, l, t, r - l, b - t).to_image();
        for h in [26, 32] {
            let w = ((r - l) * h / (b - t)).clamp(1, WIDTH - 24);
            let mut img = imageops::resize(&src, w, h, imageops::FilterType::Triangle);
            if h == 32 {
                for v in img.as_mut() {
                    *v = if *v < 155 { 0 } else { 255 };
                }
            }
            let x = (WIDTH - w) / 2;
            let y = STEP * bounds.len() as u32 + (STEP - h) / 2;
            imageops::replace(&mut sheet, &img, x as i64, y as i64);
            bounds.push((x, x + w, y, y + h));
        }
    }
    let file = tempfile::Builder::new().suffix(".png").tempfile()?;
    sheet.save_with_format(file.path(), image::ImageFormat::Png)?;
    let output = invoke(
        file.path(),
        &["stdout", "-l", &language, "--psm", "6", "tsv"],
        30,
    )?;
    let words = parse_tsv(&output)?;
    for (line, (l, r, top, bottom)) in bounds.into_iter().enumerate() {
        let y = (line as u32 * STEP) as f32;
        let mut hits = words
            .iter()
            .filter(|w| {
                let [_, t, _, h] = w.ink.unwrap();
                t + h / 2. >= y && t + h / 2. < y + STEP as f32
            })
            .collect::<Vec<_>>();
        hits.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
        let mut result = Reading {
            text: String::new(),
            confidence: if hits.is_empty() { 0. } else { 1. },
            covered: !hits.is_empty(),
        };
        let mut above = f32::INFINITY;
        let mut below = 0f32;
        let mut left = WIDTH as f32;
        let mut right = 0f32;
        for w in hits {
            let [x, t, width, h] = w.ink.unwrap();
            result.text.push_str(&w.text);
            result.confidence = result.confidence.min(w.score);
            result.covered &= (0.0..=1.).contains(&w.score)
                && (right == 0. || x - right < 0.45 * (bottom - top) as f32);
            above = above.min(t);
            below = below.max(t + h);
            result.covered &= t >= y && t + h <= y + STEP as f32;
            left = left.min(x);
            right = right.max(x + width);
        }
        result.covered &= above <= top as f32 + 3.
            && below >= bottom as f32 - 3.
            && left <= l as f32 + 3.
            && right >= r as f32 - 3.;
        cells[ids[line / 2]].readings.push(result);
    }
    Ok(())
}
