use super::{Cell, Reading};
use crate::ocr::{invoke, parse_tsv, resolved_tesseract_language};
use anyhow::Result;
use image::{GrayImage, Luma, imageops};

const STEP: u32 = 48;
const WIDTH: u32 = 384;

#[derive(Clone, Copy)]
pub(super) enum Mode {
    Mixed,
    Local,
}

// Keep the two renderings distinct. Threshold the smaller view with
// Otsu's rule on its own histogram. For the larger view, retain the
// original cutoff on dark print and adapt it on low-contrast crops.
// Both views go to Tesseract as black and white. Unrelated slots cannot
// change their pixel masks. Recognition can still depend on context.
fn local_threshold(image: &GrayImage, small: bool) -> u8 {
    let mut hist = [0u32; 256];
    for &v in image.as_raw() {
        hist[v as usize] += 1;
    }
    let n = image.as_raw().len() as u32;
    if !small {
        let percentile = |target: u32| {
            let mut count = 0;
            hist.iter()
                .position(|a| {
                    count += a;
                    count > target
                })
                .unwrap_or(255)
        };
        return ((percentile(n / 10) + percentile(9 * n / 10)) / 2).clamp(155, 210) as u8;
    }
    let total: u32 = hist.iter().enumerate().map(|(v, c)| v as u32 * c).sum();
    let (mut count, mut sum) = (0u32, 0u32);
    let (mut best, mut threshold) = (0.0, 155);
    for (v, &c) in hist[..255].iter().enumerate() {
        count += c;
        sum += v as u32 * c;
        if c == 0 || count == n {
            continue;
        }
        let delta = total as f64 * count as f64 - n as f64 * sum as f64;
        let score = delta * delta / (count as f64 * (n - count) as f64);
        if score > best {
            best = score;
            threshold = (v + 1) as u8;
        }
    }
    threshold
}

// A batch amortizes process startup. Blank gutters separate the crops.
// Keep each location even if the engine misses an entire line.
pub(super) fn read(
    gray: &GrayImage,
    cells: &mut [Cell],
    ids: &[usize],
    language: &str,
    mode: Mode,
) -> Result<()> {
    let crops: Vec<_> = ids.iter().map(|&i| cells[i].ink.unwrap()).collect();
    for (&id, pair) in ids.iter().zip(read_boxes(gray, &crops, language, mode)?) {
        cells[id].readings = pair;
    }
    Ok(())
}

pub(super) fn read_boxes(
    gray: &GrayImage,
    crops: &[[u32; 4]],
    language: &str,
    mode: Mode,
) -> Result<Vec<Vec<Reading>>> {
    debug_assert!((1..=64).contains(&crops.len()));
    let language = resolved_tesseract_language(language)?;
    let mut sheet = GrayImage::from_pixel(WIDTH, STEP * crops.len() as u32 * 2, Luma([255]));
    let mut bounds = Vec::new();
    for &[l, t, r, b] in crops {
        let src = imageops::crop_imm(gray, l, t, r - l, b - t).to_image();
        for h in [26, 32] {
            let w = ((r - l) * h / (b - t)).clamp(1, WIDTH - 24);
            let mut img = imageops::resize(&src, w, h, imageops::FilterType::Triangle);
            let threshold = match mode {
                Mode::Mixed if h == 26 => None,
                Mode::Mixed => Some(155),
                Mode::Local => Some(local_threshold(&img, h == 26)),
            };
            if let Some(cutoff) = threshold {
                for v in img.as_mut() {
                    *v = if *v < cutoff { 0 } else { 255 };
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
    let mut pairs: Vec<_> = crops.iter().map(|_| Vec::with_capacity(2)).collect();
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
        pairs[line / 2].push(result);
    }
    Ok(pairs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faint_and_dark_strokes_survive_both_local_masks() {
        for ink in [0, 144, 151] {
            let mut image = GrayImage::from_pixel(10, 10, Luma([249]));
            for y in 0..10 {
                for x in 2..5 {
                    image.put_pixel(x, y, Luma([ink]));
                }
            }
            for small in [true, false] {
                let threshold = local_threshold(&image, small);
                assert!(ink < threshold && threshold <= 249);
            }
        }
    }
}
