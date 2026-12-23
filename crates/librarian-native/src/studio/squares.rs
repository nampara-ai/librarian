//! Local raster evidence only; list membership belongs to the layout pass.
use image::{DynamicImage, GenericImageView, Pixel};
use librarian_core::layout::{ListMarker, PageInput, Rect};

fn axis(start: f32, length: f32, points: f32, pixels: u32) -> Option<(u32, usize, f64)> {
    if !start.is_finite() || !(0.0..=24.0).contains(&length) || length == 0.0 {
        return None;
    }
    let scale = f64::from(pixels) / f64::from(points);
    if !(1.0..=8.0).contains(&scale) {
        return None;
    }
    let lo = (f64::from(start) * scale).floor().max(0.0);
    let hi = ((f64::from(start) + f64::from(length)) * scale)
        .ceil()
        .min(f64::from(pixels));
    let size = hi - lo;
    (10.0..=64.0)
        .contains(&size)
        .then_some((lo as u32, size as usize, scale))
}

// Ignore isolated flecks when locating the outer edges. A side must also
// have a strong single scanline, not just a broad arch in projection.
fn extent(profile: &[usize], cross: usize) -> Option<(usize, usize)> {
    let supported = |&n: &usize| n >= 4;
    let lo = profile.iter().position(supported)?;
    let hi = profile.iter().rposition(supported)?;
    if hi - lo < 9 || lo == 0 || hi + 1 == profile.len() {
        return None;
    }
    let peak = |i: usize| profile[i].max(profile[i + 1]);
    (peak(lo).min(peak(hi - 1)) * 10 >= cross * 7).then_some((lo, hi))
}

type Axis = (u32, usize, f64);

/// Only the bounded grayscale windows, in probe order. Keep the pixels
/// independent of detector decisions so a better detector can reuse them.
pub(super) struct Samples {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}
impl Samples {
    fn window(&self, page: &PageInput, probe: Rect) -> Option<(Axis, Axis)> {
        Some((
            axis(probe.x, probe.w, page.width, self.width)?,
            axis(probe.y, probe.h, page.height, self.height)?,
        ))
    }
    pub fn capture(image: &DynamicImage, page: &PageInput, probes: &[ListMarker]) -> Self {
        let mut samples = Self {
            width: image.width(),
            height: image.height(),
            pixels: Vec::new(),
        };
        for item in probes {
            let Some(((x0, w, _), (y0, h, _))) = samples.window(page, item.bbox) else {
                continue;
            };
            samples.pixels.reserve(w * h);
            for y in 0..h {
                for x in 0..w {
                    let p = image.get_pixel(x0 + x as u32, y0 + y as u32);
                    let darkness = u16::from(255 - p.to_luma()[0]) * u16::from(p[3]) / 255;
                    samples.pixels.push(255 - darkness as u8);
                }
            }
        }
        samples
    }
    pub fn detect(&self, page: &PageInput, probes: &[ListMarker]) -> Option<Vec<ListMarker>> {
        let mut data = self.pixels.as_slice();
        let mut hits = Vec::new();
        for item in probes {
            let Some((xs, ys)) = self.window(page, item.bbox) else {
                continue;
            };
            let (gray, rest) = data.split_at_checked(xs.1 * ys.1)?;
            data = rest;
            if let Some(bbox) = square(gray, xs, ys) {
                hits.push(ListMarker { bbox, ..*item });
            }
        }
        data.is_empty().then_some(hits)
    }
}

fn square(gray: &[u8], (x0, w, sx): Axis, (y0, h, sy): Axis) -> Option<Rect> {
    // Estimate paper and stroke locally without letting a few black specks
    // determine the contrast of a faint, antialiased outline.
    let mut levels = gray.to_vec();
    levels.sort_unstable();
    let paper = levels[levels.len() * 4 / 5];
    let contrast = paper - levels[levels.len() / 50];
    if contrast < 38 {
        return None;
    }
    let threshold = paper - (u16::from(contrast) * 2 / 5) as u8;
    // A narrow full-height scan edge sometimes runs through the left
    // gutter. Ignore only a detached strip with a clean paper column.
    let mut inset = 0;
    if (0..h).filter(|&y| gray[y * w] <= threshold).count() * 4 >= h * 3 {
        inset = (1..=w / 4)
            .find(|&x| (0..h).all(|y| gray[y * w + x] > threshold))
            .unwrap_or(0);
    }
    let ink = |x: usize, y: usize| x >= inset && gray[y * w + x] <= threshold;
    let mut cols = vec![0; w];
    let mut rows = vec![0; h];
    for (y, row) in rows.iter_mut().enumerate() {
        for (x, col) in cols.iter_mut().enumerate() {
            if ink(x, y) {
                *row += 1;
                *col += 1;
            }
        }
    }
    let (left, right) = extent(&cols, 0)?;
    let (top, bottom) = extent(&rows, right - left + 1)?;
    extent(&cols, bottom - top + 1)?;
    let width = (right - left + 1) as f64 / sx;
    let height = (bottom - top + 1) as f64 / sy;
    let filled = (top + 2..=bottom - 2).all(|y| (left + 2..=right - 2).all(|x| ink(x, y)));
    // Bold rectangular bullets often have narrower horizontal strokes.
    let ratio = if filled { 0.76 } else { 0.82 };
    if !(3.5..=7.5).contains(&width)
        || !(3.5..=7.5).contains(&height)
        || width.min(height) < ratio * width.max(height)
    {
        return None;
    }

    // Check both pixels at the outer rim. On long borders permit two
    // faint pixels, with support still required at all four corners.
    for (x, dx) in [(left, left + 1), (right, right - 1)] {
        for (y, dy) in [(top, top + 1), (bottom, bottom - 1)] {
            if !ink(x, y) && !ink(dx, y) && !ink(x, dy) && !ink(dx, dy) {
                return None;
            }
        }
        if (top..=bottom)
            .filter(|&y| !ink(x, y) && !ink(dx, y))
            .count()
            > (bottom - top + 1) / 7
        {
            return None;
        }
    }
    for (y, dy) in [(top, top + 1), (bottom, bottom - 1)] {
        if (left..=right)
            .filter(|&x| !ink(x, y) && !ink(x, dy))
            .count()
            > (right - left + 1) / 7
        {
            return None;
        }
    }

    // Leave room for the inner antialias fringe. Check the center at a
    // lower contrast too, so a lighter handwritten tick is still visible.
    let mut inside = 0;
    let mut outside = 0;
    for y in 0..h {
        for x in 0..w {
            if (left + 3..=right - 3).contains(&x) && (top + 3..=bottom - 3).contains(&y) {
                let core =
                    (left + 4..=right - 4).contains(&x) && (top + 4..=bottom - 4).contains(&y);
                // A continuous, faint fourth scanline can be the fringe
                // of a thick rule. Isolated marks still use the full test.
                let fringe = !core
                    && (rows[y] + 2 > right - left || cols[x] + 2 > bottom - top)
                    && gray[y * w + x] > paper - contrast / 2;
                inside += usize::from(
                    (ink(x, y) && !fringe) || (core && gray[y * w + x] <= paper - contrast / 4),
                );
            } else if !(left..=right).contains(&x) || !(top..=bottom).contains(&y) {
                outside += usize::from(ink(x, y));
            }
        }
    }
    if (!filled && inside > 1) || outside > 6 {
        return None;
    }
    Some(Rect {
        x: ((f64::from(x0) + left as f64) / sx) as f32,
        y: ((f64::from(y0) + top as f64) / sy) as f32,
        w: width as f32,
        h: height as f32,
    })
}
