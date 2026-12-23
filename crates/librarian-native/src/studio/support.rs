//! Local contrast can contradict a hidden layer, never verify its reading.

use image::GrayImage;
use librarian_core::layout::Rect;

const CONTRAST: u8 = 32;
const MAX_BOXES: usize = 8192;
const MAX_EDGE: u32 = 2048;

#[derive(Clone, Debug, Default, serde::Serialize)]
pub(super) struct Support {
    pub(super) eligible: usize,
    pub(super) supported: usize,
    pub(super) tiny: usize,
    pub(super) unmapped: usize,
    pub(super) skipped: usize,
    pub(super) page_range: Option<u8>,
    /// Zero-based [row, column] in a 4 by 4 grid of the viewed page.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) gaps: Vec<[usize; 2]>,
    pub(super) suspect: bool,
    pub(super) uncertain: bool,
}

pub(super) fn measure(pixels: &GrayImage, width: f32, height: f32, boxes: &[Rect]) -> Support {
    let mut result = Support::default();
    if boxes.is_empty() {
        return result;
    }
    let (cols, rows) = pixels.dimensions();
    if ![width, height].iter().all(|v| v.is_finite() && *v > 0.0)
        || !(1..=MAX_EDGE).contains(&cols)
        || !(1..=MAX_EDGE).contains(&rows)
    {
        result.skipped = boxes.len();
        result.uncertain = true;
        return result;
    }

    // Limit even a ceiling-sized stack of coincident, full-page boxes. Spread
    // the budget across the source order rather than inspecting only a prefix.
    let mut regions = [[(0usize, 0usize); 4]; 4];
    let count = boxes.len().min(MAX_BOXES);
    result.skipped = boxes.len() - count;
    for i in 0..count {
        let index = (i as u128 * boxes.len() as u128 / count as u128) as usize;
        let b = boxes[index];
        let x = span(b.x, b.w, width, cols);
        let y = span(b.y, b.h, height, rows);
        let (Some((left, w)), Some((top, h))) = (x, y) else {
            result.unmapped += 1;
            continue;
        };
        if w < 4 || h < 3 {
            result.tiny += 1;
            continue;
        }
        result.eligible += 1;
        let col = ((left + w / 2) * 4 / cols) as usize;
        let row = ((top + h / 2) * 4 / rows) as usize;
        let (samples, missed) = &mut regions[row][col];
        *samples += 1;
        if has_contrast(pixels, left, top, w, h) {
            result.supported += 1;
        } else {
            *missed += 1;
        }
    }

    // Only a uniform render is conclusive even for a single subpixel box.
    // A nonuniform but globally faint render deserves a higher-resolution look.
    if result.supported == 0 {
        let mut low = u8::MAX;
        let mut high = u8::MIN;
        for &value in &pixels.as_raw()[..(cols * rows) as usize] {
            low = low.min(value);
            high = high.max(value);
        }
        result.page_range = Some(high - low);
        if high - low < CONTRAST {
            result.suspect = high == low;
            result.uncertain = !result.suspect;
            return result;
        }
    }

    let misses = result.eligible - result.supported;
    let substantial = misses * 5 >= result.eligible;
    // Dense text elsewhere on a page must not hide a local displacement.
    // Record the region so an operator knows where to look on the original.
    for (row, band) in regions.iter().enumerate() {
        for (col, &(total, missing)) in band.iter().enumerate() {
            if missing >= 4 && missing * 2 >= total {
                result.gaps.push([row, col]);
            }
        }
    }
    result.suspect = (substantial && misses >= 3) || !result.gaps.is_empty();
    // Do not let a few punctuation-sized boxes veto convincing coverage.
    result.uncertain = !result.suspect
        && (substantial || result.tiny + result.unmapped > result.eligible || result.skipped > 0);
    result
}

// Normalize before clipping. Round outwards only after rejecting empty spans.
fn span(start: f32, extent: f32, view: f32, pixels: u32) -> Option<(u32, u32)> {
    if !start.is_finite() || !extent.is_finite() {
        return None;
    }
    let a = f64::from(start);
    let b = a + f64::from(extent);
    let lo = a.min(b).max(0.0);
    let hi = a.max(b).min(f64::from(view));
    if hi <= lo {
        return None;
    }
    let map = |v: f64| v * f64::from(pixels) / f64::from(view);
    let first = map(lo).floor() as u32;
    let end = (map(hi).ceil() as u32).min(pixels);
    Some((first, end.saturating_sub(first)))
}

// Exact for ordinary word boxes. Larger spans retain both edges and use a
// regular grid of at most 64 x 32 pixels, independent of overlap depth.
fn has_contrast(image: &GrayImage, left: u32, top: u32, w: u32, h: u32) -> bool {
    let nx = w.min(64);
    let ny = h.min(32);
    let mut low = u8::MAX;
    let mut high = u8::MIN;
    for j in 0..ny {
        let y = top + j * (h - 1) / (ny - 1);
        for i in 0..nx {
            let x = left + i * (w - 1) / (nx - 1);
            let value = image.get_pixel(x, y)[0];
            low = low.min(value);
            high = high.max(value);
            if high - low >= CONTRAST {
                return true;
            }
        }
    }
    false
}
