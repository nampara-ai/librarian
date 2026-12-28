use image::{DynamicImage, GrayImage, RgbImage, imageops};
use librarian_core::layout::{PageInput, Rect};

const VIEW: u32 = 1100;
const WIDEST: f32 = 8.0;
const LEAST: f32 = 0.12;
const GAIN: f32 = 1.08;
const POINTS: usize = 24_000;
const TYPED: usize = 60;

pub fn scanned(page: &PageInput, regions: &[Rect]) -> bool {
    let sheet = page.width * page.height;
    let shown = page.words.iter().filter(|w| w.excluded.is_none());
    page.rules.len() + page.drawings.len() < 40
        && shown.filter(|w| !w.hidden).count() < TYPED
        && regions.iter().any(|r| r.area() >= 0.8 * sheet)
}

pub fn follow(page: &mut PageInput, degrees: f32) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (cx, cy) = (page.width / 2.0, page.height / 2.0);
    for word in page.words.iter_mut().filter(|word| word.hidden) {
        let (dx, dy) = (word.bbox.cx() - cx, word.bbox.cy() - cy);
        let across = dx * cos + dy * sin - dx;
        let down = dy * cos - dx * sin - dy;
        word.bbox.x += across;
        word.bbox.y += down;
        if word.baseline > 0.0 {
            word.baseline += down;
        }
    }
}

fn edges(gray: &GrayImage) -> [Vec<(f32, f32)>; 2] {
    let mut shades = gray.as_raw().clone();
    let (low, high) = (shades.len() / 50, shades.len() * 4 / 5);
    let dark = *shades.select_nth_unstable(low).1;
    let paper = *shades.select_nth_unstable(high).1;
    if paper.saturating_sub(dark) < 50 {
        return Default::default();
    }
    let level = dark / 2 + paper / 2;
    let ink = |x: u32, y: u32| gray.get_pixel(x, y)[0] < level;
    let (width, height) = gray.dimensions();
    let (cx, cy) = (width as f32 / 2.0, height as f32 / 2.0);
    let mut found: [Vec<(f32, f32)>; 2] = Default::default();
    for y in 0..height - 1 {
        for x in 0..width - 1 {
            if ink(x, y) {
                if !ink(x, y + 1) {
                    found[0].push((x as f32 - cx, y as f32 - cy));
                }
                if !ink(x + 1, y) {
                    found[1].push((y as f32 - cy, -(x as f32 - cx)));
                }
            }
        }
    }
    found.map(|points| {
        let step = points.len().div_ceil(POINTS).max(1);
        points.into_iter().step_by(step).collect()
    })
}

fn order(points: &[(f32, f32)], degrees: f32, reach: f32) -> f32 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let mut bins = vec![0u32; (2.0 * reach) as usize + 2];
    for (x, y) in points {
        if let Some(bin) = bins.get_mut((y * cos - x * sin + reach) as usize) {
            *bin += 1;
        }
    }
    bins.iter().map(|&n| (n as f32).powi(2)).sum::<f32>() / points.len().max(1) as f32
}

fn tilt(image: &DynamicImage) -> f32 {
    let longest = image.width().max(image.height());
    let gray = if longest > VIEW {
        imageops::thumbnail(
            &image.to_luma8(),
            (image.width() * VIEW / longest).max(1),
            (image.height() * VIEW / longest).max(1),
        )
    } else {
        image.to_luma8()
    };
    if gray.width() < 64 || gray.height() < 64 {
        return 0.0;
    }
    let reach = (gray.width() as f32).hypot(gray.height() as f32) / 2.0 + 1.0;
    let sides = edges(&gray);
    if sides.iter().all(|points| points.len() < 500) {
        return 0.0;
    }
    let score = |degrees: f32| -> f32 {
        sides
            .iter()
            .filter(|points| points.len() >= 500)
            .map(|points| order(points, degrees, reach))
            .sum()
    };
    let level = score(0.0);
    let mut best = (0.0, level);
    for (span, step) in [(WIDEST, 0.5), (0.5, 0.1), (0.1, 0.02)] {
        let around = best.0;
        let steps = (span / step) as i32;
        for k in -steps..=steps {
            let angle = around + k as f32 * step;
            let found = score(angle);
            if found > best.1 {
                best = (angle, found);
            }
        }
    }
    if best.0.abs() >= LEAST && best.1 >= GAIN * level {
        best.0
    } else {
        0.0
    }
}

/// A legacy read may use straightened pixels while retaining the original
/// crop. Apply the same output-to-source transform as turned, in pixel space.
/// The PDF render can round its two axes independently.
pub(super) fn anchor_strips(
    page: &mut PageInput,
    first: usize,
    image: &DynamicImage,
    degrees: f32,
) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (w, h) = (image.width() as f32, image.height() as f32);
    let (sx, sy) = (w / page.width, h / page.height);
    for region in &mut page.raster_regions[first..] {
        let Some(boxes) = &mut region.rejected_strips else {
            continue;
        };
        let crop = region.bbox;
        boxes.retain_mut(|b| {
            let (dx, dy) = (b.cx() * sx - w / 2., b.cy() * sy - h / 2.);
            let cx = (dx * cos - dy * sin + w / 2.) / sx;
            let cy = (dx * sin + dy * cos + h / 2.) / sy;
            // Bounding box of all four transformed corners.
            let rx = (b.w * sx * cos.abs() + b.h * sy * sin.abs()) / (2. * sx);
            let ry = (b.w * sx * sin.abs() + b.h * sy * cos.abs()) / (2. * sy);
            *b = Rect::from_edges(
                (cx - rx).max(crop.x).max(0.),
                (cy - ry).max(crop.y).max(0.),
                (cx + rx).min(crop.right()).min(page.width),
                (cy + ry).min(crop.bottom()).min(page.height),
            );
            b.finite() && b.w > 0. && b.h > 0.
        });
    }
}

fn turned(page: &RgbImage, degrees: f32) -> RgbImage {
    let (width, height) = page.dimensions();
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (cx, cy) = (width as f32 / 2.0, height as f32 / 2.0);
    let row = 3 * width as usize;
    let mut pixels = vec![255u8; row * height as usize];
    let workers = crate::inference::share().min(8);
    let share = (height as usize).div_ceil(workers).max(1);
    std::thread::scope(|scope| {
        for (part, rows) in pixels.chunks_mut(share * row).enumerate() {
            scope.spawn(move || {
                for (at, line) in rows.chunks_mut(row).enumerate() {
                    let dy = (part * share + at) as f32 + 0.5 - cy;
                    for (x, out) in line.chunks_exact_mut(3).enumerate() {
                        let dx = x as f32 + 0.5 - cx;
                        let sx = dx * cos - dy * sin + cx - 0.5;
                        let sy = dx * sin + dy * cos + cy - 0.5;
                        if sx < 0.0 || sy < 0.0 {
                            continue;
                        }
                        let (left, top) = (sx as u32, sy as u32);
                        if left + 1 >= width || top + 1 >= height {
                            continue;
                        }
                        let (fx, fy) = (sx - left as f32, sy - top as f32);
                        let near = [(0, 0), (1, 0), (0, 1), (1, 1)]
                            .map(|(i, j)| page.get_pixel(left + i, top + j).0.map(f32::from));
                        for (c, value) in out.iter_mut().enumerate() {
                            let upper = near[0][c] * (1.0 - fx) + near[1][c] * fx;
                            let lower = near[2][c] * (1.0 - fx) + near[3][c] * fx;
                            *value = (upper * (1.0 - fy) + lower * fy).round() as u8;
                        }
                    }
                }
            });
        }
    });
    RgbImage::from_raw(width, height, pixels).unwrap_or_else(|| page.clone())
}

pub fn straighten(image: &DynamicImage) -> Option<(DynamicImage, f32)> {
    let degrees = tilt(image);
    (degrees != 0.0).then(|| (straightened(image, degrees), degrees))
}

pub fn straightened(image: &DynamicImage, degrees: f32) -> DynamicImage {
    DynamicImage::ImageRgb8(turned(&image.to_rgb8(), degrees))
}
