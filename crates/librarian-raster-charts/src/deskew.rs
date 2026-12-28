//! Fast, pure-Rust scan deskew estimation and bilinear deskewing with exact
//! inverse affine coordinate tracking back to the original page.

use crate::ink::{estimate_paper_luma, rgb_to_luma};
use crate::types::CropTransform;
use image::{DynamicImage, Rgb, RgbImage};

/// Estimate small scan skew angle in degrees (in `[-3.0, +3.0]`) by finding the
/// rotation that maximizes the sharpest long horizontal and vertical line peaks
/// (top-4 row + column projection peaks of dark edge pixels).
/// Returns `theta_deg` such that rotating `(x - cx, y - cy)` by `+theta_deg`
/// (screen clockwise) aligns tilted lines with the image axes.
pub fn estimate_skew_deg(img: &DynamicImage) -> f32 {
    let rgb = img.to_rgb8();
    let (w, h) = (rgb.width() as usize, rgb.height() as usize);
    if w < 120 || h < 120 {
        return 0.0;
    }
    let paper = estimate_paper_luma(&rgb);
    let ink_thresh = paper * 0.72;
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;

    // Sample ALL rows along ~180 evenly spaced columns to guarantee hitting horizontal
    // axis spines cleanly (and similarly ALL columns along ~140 evenly spaced rows for
    // vertical spines). Only keep thin-stroke / boundary pixels (not solid interiors).
    let col_step = (w / 180).max(1);
    let row_step = (h / 140).max(1);
    let mut h_pts: Vec<(f32, f32)> = Vec::with_capacity(20_000);
    let mut v_pts: Vec<(f32, f32)> = Vec::with_capacity(20_000);

    let is_dark = |x: usize, y: usize| -> bool {
        let p = rgb.get_pixel(x as u32, y as u32).0;
        rgb_to_luma(p[0], p[1], p[2]) < ink_thresh
    };

    let mut x = 3;
    while x + 3 < w {
        for y in 3..(h - 3) {
            if is_dark(x, y) && (!is_dark(x, y - 3) || !is_dark(x, y + 3)) {
                h_pts.push((x as f32 - cx, y as f32 - cy));
            }
        }
        x += col_step;
    }

    let mut y = 3;
    while y + 3 < h {
        for xx in 3..(w - 3) {
            if is_dark(xx, y) && (!is_dark(xx - 3, y) || !is_dark(xx + 3, y)) {
                v_pts.push((xx as f32 - cx, y as f32 - cy));
            }
        }
        y += row_step;
    }

    if h_pts.len() < 80 || v_pts.len() < 80 {
        return 0.0;
    }

    let score_angle = |deg: f32| -> f64 {
        let rad = deg.to_radians();
        let (s, c) = rad.sin_cos();
        let mut h_hist = vec![0u32; h + 4];
        let mut v_hist = vec![0u32; w + 4];
        for &(dx, dy) in &h_pts {
            let by = (dx * s + dy * c + cy).round() as isize;
            if by >= 0 && (by as usize) < h_hist.len() {
                h_hist[by as usize] += 1;
            }
        }
        for &(dx, dy) in &v_pts {
            let bx = (dx * c - dy * s + cx).round() as isize;
            if bx >= 0 && (bx as usize) < v_hist.len() {
                v_hist[bx as usize] += 1;
            }
        }
        // Sum of squares of the top-6 sharpest row/column peaks (pure spine lock!)
        h_hist.sort_unstable();
        v_hist.sort_unstable();
        let sh: f64 = h_hist
            .iter()
            .rev()
            .take(6)
            .map(|&v| (v as f64).powi(2))
            .sum();
        let sv: f64 = v_hist
            .iter()
            .rev()
            .take(6)
            .map(|&v| (v as f64).powi(2))
            .sum();
        sh + sv
    };

    let zero_score = score_angle(0.0);
    let mut best_deg = 0.0f32;
    let mut best_score = zero_score;

    // Coarse search: -3.0..=+3.0 in 0.15 deg steps
    let mut d = -3.0f32;
    while d <= 3.01 {
        let sc = score_angle(d);
        if sc > best_score {
            best_score = sc;
            best_deg = d;
        }
        d += 0.15;
    }

    // Fine search: +-0.18 in 0.03 deg steps
    let mut fine = best_deg - 0.18;
    let hi = best_deg + 0.18;
    while fine <= hi + 0.001 {
        let sc = score_angle(fine);
        if sc > best_score {
            best_score = sc;
            best_deg = fine;
        }
        fine += 0.03;
    }

    if best_deg.abs() >= 0.10 && best_score > zero_score * 1.06 {
        best_deg
    } else {
        0.0
    }
}

/// Deskew `img` using bilinear interpolation and update `transform` so coordinates
/// in the deskewed image project back cleanly to the original sheet coordinates.
pub fn deskew_image(
    img: &DynamicImage,
    transform: &CropTransform,
) -> (DynamicImage, CropTransform) {
    let deg = estimate_skew_deg(img);
    if deg.abs() < 0.10 {
        return (img.clone(), transform.clone());
    }
    let rgb = img.to_rgb8();
    let (w, h) = (rgb.width(), rgb.height());
    let cx = (w as f64 - 1.0) * 0.5;
    let cy = (h as f64 - 1.0) * 0.5;

    // Forward: (dx, dy) = R(+deg) * (ox, oy). Inverse: (ox, oy) = R(-deg) * (dx, dy).
    let rad = (-deg as f64).to_radians();
    let (sin_inv, cos_inv) = rad.sin_cos();

    let mut out = RgbImage::from_pixel(w, h, Rgb([255, 255, 255]));
    for dy in 0..h {
        let ry = dy as f64 - cy;
        for dx in 0..w {
            let rx = dx as f64 - cx;
            let ox = rx * cos_inv - ry * sin_inv + cx;
            let oy = rx * sin_inv + ry * cos_inv + cy;
            if ox >= 0.0 && oy >= 0.0 && ox < (w - 1) as f64 && oy < (h - 1) as f64 {
                let x0 = ox.floor() as u32;
                let y0 = oy.floor() as u32;
                let fx = ox - x0 as f64;
                let fy = oy - y0 as f64;
                let p00 = rgb.get_pixel(x0, y0).0;
                let p10 = rgb.get_pixel(x0 + 1, y0).0;
                let p01 = rgb.get_pixel(x0, y0 + 1).0;
                let p11 = rgb.get_pixel(x0 + 1, y0 + 1).0;
                let mut pix = [0u8; 3];
                for c in 0..3 {
                    let top = p00[c] as f64 * (1.0 - fx) + p10[c] as f64 * fx;
                    let bot = p01[c] as f64 * (1.0 - fx) + p11[c] as f64 * fx;
                    pix[c] = (top * (1.0 - fy) + bot * fy).round().clamp(0.0, 255.0) as u8;
                }
                out.put_pixel(dx, dy, Rgb(pix));
            }
        }
    }

    let [a, b, c, d, e, f] = transform.pixel_to_page_pts;
    let tx = cx - cos_inv * cx + sin_inv * cy;
    let ty = cy - sin_inv * cx - cos_inv * cy;

    let na = a * cos_inv + c * sin_inv;
    let nb = b * cos_inv + d * sin_inv;
    let nc = -a * sin_inv + c * cos_inv;
    let nd = -b * sin_inv + d * cos_inv;
    let ne = a * tx + c * ty + e;
    let nf = b * tx + d * ty + f;

    let mut next_xform = transform.clone();
    next_xform.deskew_deg = deg;
    next_xform.pixel_to_page_pts = [na, nb, nc, nd, ne, nf];

    (DynamicImage::ImageRgb8(out), next_xform)
}
