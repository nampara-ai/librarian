//! Ink, color, and hatching/texture signature extraction and separability analysis.
//!
//! Flat RGB triples fail on black-and-white print, diagonal hatching, stippling,
//! cross-hatching, and office photocopies. Every mark interior and legend swatch
//! is characterized by its inset color distribution (CIE Lab), ink density,
//! bimodal luma spread, horizontal/vertical ink transition rates, 4-bin Sobel
//! gradient orientation histogram, and border-vs-interior hollow ratio.

use image::RgbImage;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Pixel-space rectangle with top-left origin.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PxRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl PxRect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn from_edges(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Self {
            x: x0,
            y: y0,
            w: (x1 - x0).max(0.0),
            h: (y1 - y0).max(0.0),
        }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn cx(self) -> f32 {
        self.x + 0.5 * self.w
    }

    pub fn cy(self) -> f32 {
        self.y + 0.5 * self.h
    }

    pub fn area(self) -> f32 {
        self.w.max(0.0) * self.h.max(0.0)
    }

    pub fn contains_point(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.right() && py >= self.y && py <= self.bottom()
    }

    pub fn intersection(self, other: Self) -> Self {
        Self::from_edges(
            self.x.max(other.x),
            self.y.max(other.y),
            self.right().min(other.right()),
            self.bottom().min(other.bottom()),
        )
    }

    pub fn union(self, other: Self) -> Self {
        Self::from_edges(
            self.x.min(other.x),
            self.y.min(other.y),
            self.right().max(other.right()),
            self.bottom().max(other.bottom()),
        )
    }

    pub fn iou(self, other: Self) -> f32 {
        let inter = self.intersection(other).area();
        let denom = self.area() + other.area() - inter;
        if denom <= 1e-6 { 0.0 } else { inter / denom }
    }
}

/// Measured ink, color, and hatching signature inside an inset region.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct InkSignature {
    pub mean_rgb: [f32; 3],
    pub mean_lab: [f32; 3],
    pub chroma: f32,
    /// Fraction of interior pixels darker than the adaptive ink threshold.
    pub ink_fraction: f32,
    /// Mean normalized luminance in [0, 1] (0 = black, 1 = white).
    pub mean_luma: f32,
    /// Standard deviation of interior normalized luminance (high for hatching).
    pub luma_std: f32,
    /// Horizontal ink↔paper transitions per interior pixel.
    pub transition_rate_x: f32,
    /// Vertical ink↔paper transitions per interior pixel.
    pub transition_rate_y: f32,
    /// Mean normalized Sobel gradient magnitude inside the interior.
    pub grad_energy: f32,
    /// Normalized 4-bin edge orientation histogram: [0° H, 45° \, 90° V, 135° /].
    pub grad_orient: [f32; 4],
    /// Ratio of border ink fraction to interior ink fraction (high for hollow/outlined).
    pub border_ink_fraction: f32,
    pub hollow_score: f32,
    /// Number of sampled interior pixels.
    pub sample_pixels: usize,
    /// Human-readable coarse pattern class for diagnostics.
    pub pattern_class: String,
}

/// Detailed physical breakdown of the distance between two ink signatures.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SignatureDelta {
    pub combined: f32,
    pub color: f32,
    pub density: f32,
    pub texture: f32,
    pub orientation: f32,
    pub hollow: f32,
}

/// Pairwise legend swatch separability report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SwatchPairDiagnostic {
    pub swatch_a: usize,
    pub name_a: String,
    pub swatch_b: usize,
    pub name_b: String,
    pub delta: SignatureDelta,
}

/// Summary of whether legend inks can still be reliably separated on this sheet.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SwatchSeparability {
    pub distinguishable: bool,
    pub min_swatch_distance: f32,
    pub swatch_threshold: f32,
    pub median_mark_margin: f32,
    pub min_mark_margin: f32,
    pub mark_margin_threshold: f32,
    pub bar_cluster_distance: f32,
    pub pairs: Vec<SwatchPairDiagnostic>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abstention_reason: Option<String>,
}

/// Frozen separability floors (must not be tuned to a single document).
pub const SWATCH_SEP_FLOOR: f32 = 0.22;
pub const MARK_MARGIN_FLOOR: f32 = 0.20;
pub const BAR_CLUSTER_FLOOR: f32 = 0.20;

/// Estimate paper luminance (90th percentile luma, clamped to [180, 255]).
pub fn estimate_paper_luma(img: &RgbImage) -> f32 {
    let mut hist = [0u64; 256];
    let step = ((img.width() * img.height()) / 40_000).max(1) as usize;
    let raw = img.as_raw();
    let mut total = 0u64;
    let mut i = 0usize;
    while i + 2 < raw.len() {
        let l = (0.299 * raw[i] as f32 + 0.587 * raw[i + 1] as f32 + 0.114 * raw[i + 2] as f32)
            .round()
            .clamp(0.0, 255.0) as usize;
        hist[l] += 1;
        total += 1;
        i += 3 * step;
    }
    if total == 0 {
        return 250.0;
    }
    let target = (total as f64 * 0.90) as u64;
    let mut acc = 0u64;
    for (v, &c) in hist.iter().enumerate() {
        acc += c;
        if acc >= target {
            return (v as f32).clamp(180.0, 255.0);
        }
    }
    250.0
}

#[inline]
pub fn rgb_to_luma(r: u8, g: u8, b: u8) -> f32 {
    0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32
}

/// Convert sRGB [0..255] to CIE Lab (D65).
pub fn rgb_to_lab(rgb: [f32; 3]) -> [f32; 3] {
    let lin = |c: f32| {
        let v = (c / 255.0).clamp(0.0, 1.0);
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (lin(rgb[0]), lin(rgb[1]), lin(rgb[2]));
    let x = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047;
    let y = (0.2126729 * r + 0.7151522 * g + 0.0721750 * b) / 1.00000;
    let z = (0.0193339 * r + 0.119_192 * g + 0.9503041 * b) / 1.08883;
    let f = |t: f32| {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// Compute the inset ink/color/texture signature of a rectangle in `img`.
pub fn sample_signature(img: &RgbImage, rect: PxRect, paper_luma: f32) -> InkSignature {
    let (iw, ih) = (img.width() as i32, img.height() as i32);
    let x0 = (rect.x.floor() as i32).clamp(0, iw.saturating_sub(1));
    let y0 = (rect.y.floor() as i32).clamp(0, ih.saturating_sub(1));
    let x1 = (rect.right().ceil() as i32).clamp(x0 + 1, iw);
    let y1 = (rect.bottom().ceil() as i32).clamp(y0 + 1, ih);
    let w = x1 - x0;
    let h = y1 - y0;

    let ink_thresh = paper_luma * 0.68;

    // Border ink fraction on the outer 2-pixel rim
    let mut border_dark = 0usize;
    let mut border_tot = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            if x - x0 < 2 || x1 - 1 - x < 2 || y - y0 < 2 || y1 - 1 - y < 2 {
                let p = img.get_pixel(x as u32, y as u32).0;
                if rgb_to_luma(p[0], p[1], p[2]) < ink_thresh {
                    border_dark += 1;
                }
                border_tot += 1;
            }
        }
    }
    let border_ink_fraction = if border_tot > 0 {
        border_dark as f32 / border_tot as f32
    } else {
        0.0
    };

    // Inset interior so outline strokes do not contaminate fill texture
    let pad_x = ((w as f32 * 0.14).round() as i32)
        .clamp(2, 8)
        .min((w - 2) / 2)
        .max(0);
    let pad_y = ((h as f32 * 0.14).round() as i32)
        .clamp(2, 8)
        .min((h - 2) / 2)
        .max(0);
    let ix0 = x0 + pad_x;
    let iy0 = y0 + pad_y;
    let ix1 = (x1 - pad_x).max(ix0 + 1);
    let iy1 = (y1 - pad_y).max(iy0 + 1);
    let nw = (ix1 - ix0) as usize;
    let nh = (iy1 - iy0) as usize;
    let n = nw * nh;

    let mut luma_buf = vec![0.0f32; n];
    let mut sum_rgb = [0.0f64; 3];
    let mut sum_luma = 0.0f64;
    let mut dark_count = 0usize;
    let mut min_l = 255.0f32;
    let mut max_l = 0.0f32;

    for dy in 0..nh {
        for dx in 0..nw {
            let p = img
                .get_pixel((ix0 + dx as i32) as u32, (iy0 + dy as i32) as u32)
                .0;
            let l = rgb_to_luma(p[0], p[1], p[2]);
            luma_buf[dy * nw + dx] = l;
            sum_rgb[0] += p[0] as f64;
            sum_rgb[1] += p[1] as f64;
            sum_rgb[2] += p[2] as f64;
            sum_luma += (l / 255.0) as f64;
            if l < ink_thresh {
                dark_count += 1;
            }
            if l < min_l {
                min_l = l;
            }
            if l > max_l {
                max_l = l;
            }
        }
    }

    let nf = n.max(1) as f64;
    let mean_rgb = [
        (sum_rgb[0] / nf) as f32,
        (sum_rgb[1] / nf) as f32,
        (sum_rgb[2] / nf) as f32,
    ];
    let mean_lab = rgb_to_lab(mean_rgb);
    let chroma = (mean_lab[1] * mean_lab[1] + mean_lab[2] * mean_lab[2]).sqrt();
    let mean_luma = (sum_luma / nf) as f32;
    let ink_fraction = dark_count as f32 / n.max(1) as f32;

    let mut var_luma = 0.0f64;
    for &l in &luma_buf {
        let d = (l / 255.0) - mean_luma;
        var_luma += (d * d) as f64;
    }
    let luma_std = (var_luma / nf).sqrt() as f32;

    // Transition rates (only when genuine ink-to-paper contrast survives inside the interior;
    // dark-on-dark toner noise in a filled-solid photocopy must not mimic hatching!)
    let mut trans_x = 0usize;
    let mut trans_y = 0usize;
    let contrast = max_l - min_l;
    if contrast > 55.0 && max_l > paper_luma * 0.45 && nw >= 3 && nh >= 3 {
        let mid = 0.5 * (min_l + max_l);
        for dy in 0..nh {
            for dx in 1..nw {
                let a = luma_buf[dy * nw + dx - 1] < mid;
                let b = luma_buf[dy * nw + dx] < mid;
                if a != b {
                    trans_x += 1;
                }
            }
        }
        for dy in 1..nh {
            for dx in 0..nw {
                let a = luma_buf[(dy - 1) * nw + dx] < mid;
                let b = luma_buf[dy * nw + dx] < mid;
                if a != b {
                    trans_y += 1;
                }
            }
        }
    }
    let transition_rate_x = trans_x as f32 / (nh * nw.saturating_sub(1)).max(1) as f32;
    let transition_rate_y = trans_y as f32 / (nw * nh.saturating_sub(1)).max(1) as f32;

    // Interior 3x3 Sobel gradient magnitude and 4-bin orientation histogram
    let mut grad_sum = 0.0f64;
    let mut grad_bins = [0.0f64; 4];
    let mut grad_cnt = 0usize;
    if nw >= 3 && nh >= 3 {
        for dy in 1..nh - 1 {
            for dx in 1..nw - 1 {
                let at = |y: usize, x: usize| luma_buf[y * nw + x];
                let gx = -at(dy - 1, dx - 1) + at(dy - 1, dx + 1) - 2.0 * at(dy, dx - 1)
                    + 2.0 * at(dy, dx + 1)
                    - at(dy + 1, dx - 1)
                    + at(dy + 1, dx + 1);
                let gy = -at(dy - 1, dx - 1) - 2.0 * at(dy - 1, dx) - at(dy - 1, dx + 1)
                    + at(dy + 1, dx - 1)
                    + 2.0 * at(dy + 1, dx)
                    + at(dy + 1, dx + 1);
                let mag = (gx * gx + gy * gy).sqrt() / (4.0 * 255.0);
                grad_sum += mag as f64;
                grad_cnt += 1;
                if mag > 0.04 {
                    // Angle in [0, pi)
                    let mut deg = gy.atan2(gx).to_degrees();
                    if deg < 0.0 {
                        deg += 180.0;
                    }
                    // 4 bins centered on 0, 45, 90, 135 deg
                    let bin = (((deg + 22.5) / 45.0).floor() as usize) % 4;
                    grad_bins[bin] += mag as f64;
                }
            }
        }
    }
    let grad_energy = if grad_cnt > 0 {
        (grad_sum / grad_cnt as f64) as f32
    } else {
        0.0
    };
    let bin_tot: f64 = grad_bins.iter().sum();
    let grad_orient = if bin_tot > 1e-6 {
        [
            (grad_bins[0] / bin_tot) as f32,
            (grad_bins[1] / bin_tot) as f32,
            (grad_bins[2] / bin_tot) as f32,
            (grad_bins[3] / bin_tot) as f32,
        ]
    } else {
        [0.25; 4]
    };

    let hollow_score = (border_ink_fraction - ink_fraction).max(0.0);

    let pattern_class = classify_pattern(
        chroma,
        ink_fraction,
        luma_std,
        transition_rate_x + transition_rate_y,
        grad_energy,
        grad_orient,
        hollow_score,
    );

    InkSignature {
        mean_rgb,
        mean_lab,
        chroma,
        ink_fraction,
        mean_luma,
        luma_std,
        transition_rate_x,
        transition_rate_y,
        grad_energy,
        grad_orient,
        border_ink_fraction,
        hollow_score,
        sample_pixels: n,
        pattern_class,
    }
}

fn classify_pattern(
    chroma: f32,
    ink: f32,
    luma_std: f32,
    trans: f32,
    grad: f32,
    orient: [f32; 4],
    hollow: f32,
) -> String {
    if trans > 0.08 && luma_std > 0.14 && grad > 0.05 {
        if orient[3] > 0.42 {
            "diagonal_hatch_slash".to_owned()
        } else if orient[1] > 0.42 {
            "diagonal_hatch_backslash".to_owned()
        } else if orient[1] + orient[3] > 0.65 {
            "cross_hatch".to_owned()
        } else if orient[0] > 0.45 {
            "vertical_hatch".to_owned()
        } else if orient[2] > 0.45 {
            "horizontal_hatch".to_owned()
        } else {
            "textured_pattern".to_owned()
        }
    } else if chroma > 14.0 {
        "solid_color".to_owned()
    } else if hollow > 0.45 && ink < 0.12 {
        "hollow_white".to_owned()
    } else if ink > 0.78 {
        "solid_black".to_owned()
    } else if ink > 0.15 {
        "solid_gray".to_owned()
    } else {
        "light_fill".to_owned()
    }
}

/// Calibrated physical distance between two ink/pattern signatures.
pub fn signature_delta(a: &InkSignature, b: &InkSignature) -> SignatureDelta {
    signature_delta_with_texture(a, b, true)
}

/// Calibrated physical distance between two ink/pattern signatures, optionally
/// disabling texture, gradient-orientation, and hollow features (`use_texture = false`)
/// so controlled color/luminance-only ablations can be measured cleanly.
pub fn signature_delta_with_texture(
    a: &InkSignature,
    b: &InkSignature,
    use_texture: bool,
) -> SignatureDelta {
    let color = if a.chroma.max(b.chroma) > 10.0 {
        let dl = a.mean_lab[0] - b.mean_lab[0];
        let da = a.mean_lab[1] - b.mean_lab[1];
        let db = a.mean_lab[2] - b.mean_lab[2];
        ((dl * dl + da * da + db * db).sqrt() / 42.0).min(2.0)
    } else {
        0.0
    };

    let d_ink = (a.ink_fraction - b.ink_fraction).abs();
    let d_luma = (a.mean_luma - b.mean_luma).abs();
    let density = (0.55 * d_ink + 0.45 * d_luma).min(1.5);

    if !use_texture {
        let combined = color.max(0.75 * density);
        return SignatureDelta {
            combined,
            color,
            density,
            texture: 0.0,
            orientation: 0.0,
            hollow: 0.0,
        };
    }

    let d_std = ((a.luma_std - b.luma_std).abs() * 2.2).min(1.5);
    let d_trans = (((a.transition_rate_x - b.transition_rate_x).abs()
        + (a.transition_rate_y - b.transition_rate_y).abs())
        * 2.6)
        .min(1.5);
    let d_grad = ((a.grad_energy - b.grad_energy).abs() * 3.0).min(1.5);
    let texture = (0.35 * d_std + 0.35 * d_trans + 0.30 * d_grad).min(1.5);

    // Orientation distance matters when BOTH patterns have genuine edge texture
    let orient_weight = (a.grad_energy.min(b.grad_energy) / 0.12).clamp(0.0, 1.0);
    let l1_orient: f32 = (0..4)
        .map(|k| (a.grad_orient[k] - b.grad_orient[k]).abs())
        .sum();
    let orientation = orient_weight * 0.5 * l1_orient;

    let hollow = ((a.hollow_score - b.hollow_score).abs() * 0.9).min(1.0);

    let achrom = 0.52 * density + 0.48 * texture + 0.65 * orientation + 0.25 * hollow;
    // Allow strong texture, strong density, strong pattern orientation (e.g. /// vs \\\ hatch),
    // or strong color to separate cleanly, while collapsing to < 0.20 when hatching fills solid black.
    let combined = color
        .max(achrom)
        .max(0.75 * density.max(texture).max(orientation));

    SignatureDelta {
        combined,
        color,
        density,
        texture,
        orientation,
        hollow,
    }
}

/// Average multiple signatures (e.g., all bars in one series cluster).
pub fn mean_signature(sigs: &[InkSignature]) -> InkSignature {
    if sigs.is_empty() {
        return InkSignature::default();
    }
    let n = sigs.len() as f32;
    let mut out = InkSignature::default();
    for s in sigs {
        for c in 0..3 {
            out.mean_rgb[c] += s.mean_rgb[c] / n;
            out.mean_lab[c] += s.mean_lab[c] / n;
        }
        out.chroma += s.chroma / n;
        out.ink_fraction += s.ink_fraction / n;
        out.mean_luma += s.mean_luma / n;
        out.luma_std += s.luma_std / n;
        out.transition_rate_x += s.transition_rate_x / n;
        out.transition_rate_y += s.transition_rate_y / n;
        out.grad_energy += s.grad_energy / n;
        for b in 0..4 {
            out.grad_orient[b] += s.grad_orient[b] / n;
        }
        out.border_ink_fraction += s.border_ink_fraction / n;
        out.hollow_score += s.hollow_score / n;
        out.sample_pixels += s.sample_pixels;
    }
    out.pattern_class = classify_pattern(
        out.chroma,
        out.ink_fraction,
        out.luma_std,
        out.transition_rate_x + out.transition_rate_y,
        out.grad_energy,
        out.grad_orient,
        out.hollow_score,
    );
    out
}

/// Match `k` bar-cluster signatures to `k` legend swatches (minimum total distance)
/// and decide whether the series inks remain physically distinguishable.
pub fn match_series_to_legend(
    cluster_sigs: &[InkSignature],
    swatch_names: &[String],
    swatch_sigs: &[InkSignature],
    per_bar_sigs: &[(usize, InkSignature)],
) -> (Vec<Option<usize>>, SwatchSeparability) {
    match_series_to_legend_with_texture(cluster_sigs, swatch_names, swatch_sigs, per_bar_sigs, true)
}

/// Same as [`match_series_to_legend`], with explicit control over whether texture,
/// orientation, and hollowness features are included in ink distance.
pub fn match_series_to_legend_with_texture(
    cluster_sigs: &[InkSignature],
    swatch_names: &[String],
    swatch_sigs: &[InkSignature],
    per_bar_sigs: &[(usize, InkSignature)],
    use_texture: bool,
) -> (Vec<Option<usize>>, SwatchSeparability) {
    let k = cluster_sigs.len();
    let m = swatch_sigs.len();

    let mut pairs = Vec::new();
    let mut min_swatch_distance = f32::INFINITY;
    for i in 0..m {
        for j in (i + 1)..m {
            let delta = signature_delta_with_texture(&swatch_sigs[i], &swatch_sigs[j], use_texture);
            min_swatch_distance = min_swatch_distance.min(delta.combined);
            pairs.push(SwatchPairDiagnostic {
                swatch_a: i,
                name_a: swatch_names[i].clone(),
                swatch_b: j,
                name_b: swatch_names[j].clone(),
                delta,
            });
        }
    }
    if !min_swatch_distance.is_finite() {
        min_swatch_distance = 1.0;
    }

    let mut bar_cluster_distance = f32::INFINITY;
    for i in 0..k {
        for j in (i + 1)..k {
            let d = signature_delta_with_texture(&cluster_sigs[i], &cluster_sigs[j], use_texture)
                .combined;
            bar_cluster_distance = bar_cluster_distance.min(d);
        }
    }
    if !bar_cluster_distance.is_finite() {
        bar_cluster_distance = 1.0;
    }

    // Solve optimal injective assignment of clusters -> swatches
    let assignment: Vec<Option<usize>> = if k == 0 || m == 0 {
        vec![None; k]
    } else if k <= 6 && m <= 6 && k <= m {
        best_permutation_assign(cluster_sigs, swatch_sigs, use_texture)
    } else {
        greedy_assign(cluster_sigs, swatch_sigs, use_texture)
    };

    // Evaluate per-bar margin between assigned swatch and nearest competing swatch
    let mut margins = Vec::new();
    for (cluster_idx, bar_sig) in per_bar_sigs {
        if m < 2 {
            margins.push(1.0);
            continue;
        }
        let Some(assigned) = assignment.get(*cluster_idx).copied().flatten() else {
            margins.push(0.0);
            continue;
        };
        let d_assigned =
            signature_delta_with_texture(bar_sig, &swatch_sigs[assigned], use_texture).combined;
        let d_other = (0..m)
            .filter(|&j| j != assigned)
            .map(|j| signature_delta_with_texture(bar_sig, &swatch_sigs[j], use_texture).combined)
            .fold(f32::INFINITY, f32::min);
        let margin = (d_other - d_assigned) / (d_other.max(d_assigned) + 1e-4);
        margins.push(margin);
    }
    margins.sort_by(f32::total_cmp);
    let min_mark_margin = margins.first().copied().unwrap_or(0.0);
    let median_mark_margin = if margins.is_empty() {
        0.0
    } else {
        margins[margins.len() / 2]
    };

    let mut abstention_reason = None;
    let distinguishable = if m >= 2 && k >= 2 {
        if min_swatch_distance < SWATCH_SEP_FLOOR {
            let worst = pairs
                .iter()
                .min_by(|a, b| a.delta.combined.total_cmp(&b.delta.combined));
            abstention_reason = Some(match worst {
                Some(p) => format!(
                    "Legend swatches '{}' ({}, ink={:.2}, tex={:.2}) and '{}' ({}, ink={:.2}, tex={:.2}) are indistinguishable (distance {:.3} < {:.2})",
                    p.name_a,
                    swatch_sigs[p.swatch_a].pattern_class,
                    swatch_sigs[p.swatch_a].ink_fraction,
                    swatch_sigs[p.swatch_a].transition_rate_x
                        + swatch_sigs[p.swatch_a].transition_rate_y,
                    p.name_b,
                    swatch_sigs[p.swatch_b].pattern_class,
                    swatch_sigs[p.swatch_b].ink_fraction,
                    swatch_sigs[p.swatch_b].transition_rate_x
                        + swatch_sigs[p.swatch_b].transition_rate_y,
                    p.delta.combined,
                    SWATCH_SEP_FLOOR,
                ),
                None => format!(
                    "Legend swatch separation {:.3} fell below threshold {:.2}",
                    min_swatch_distance, SWATCH_SEP_FLOOR
                ),
            });
            false
        } else if bar_cluster_distance < BAR_CLUSTER_FLOOR {
            abstention_reason = Some(format!(
                "Bar interior inks collapsed together (cluster distance {:.3} < {:.2}); series cannot be separated reliably",
                bar_cluster_distance, BAR_CLUSTER_FLOOR
            ));
            false
        } else if median_mark_margin < MARK_MARGIN_FLOOR {
            abstention_reason = Some(format!(
                "Bar-to-legend assignment margin collapsed (median margin {:.3} < {:.2}); ink texture no longer settles series identity",
                median_mark_margin, MARK_MARGIN_FLOOR
            ));
            false
        } else {
            true
        }
    } else {
        true
    };

    let sep = SwatchSeparability {
        distinguishable,
        min_swatch_distance,
        swatch_threshold: SWATCH_SEP_FLOOR,
        median_mark_margin,
        min_mark_margin,
        mark_margin_threshold: MARK_MARGIN_FLOOR,
        bar_cluster_distance,
        pairs,
        abstention_reason,
    };

    if distinguishable {
        (assignment, sep)
    } else {
        (vec![None; k], sep)
    }
}

fn best_permutation_assign(
    clusters: &[InkSignature],
    swatches: &[InkSignature],
    use_texture: bool,
) -> Vec<Option<usize>> {
    let k = clusters.len();
    let m = swatches.len();
    let mut cost = vec![vec![0.0f32; m]; k];
    for i in 0..k {
        for j in 0..m {
            cost[i][j] =
                signature_delta_with_texture(&clusters[i], &swatches[j], use_texture).combined;
        }
    }
    let mut used = vec![false; m];
    let mut cur = vec![0usize; k];
    let mut best_cost = f32::INFINITY;
    let mut best = vec![0usize; k];

    #[allow(clippy::too_many_arguments)]
    fn dfs(
        row: usize,
        k: usize,
        m: usize,
        cost: &[Vec<f32>],
        used: &mut [bool],
        cur: &mut [usize],
        acc: f32,
        best_cost: &mut f32,
        best: &mut [usize],
    ) {
        if acc >= *best_cost {
            return;
        }
        if row == k {
            *best_cost = acc;
            best.copy_from_slice(cur);
            return;
        }
        for col in 0..m {
            if !used[col] {
                used[col] = true;
                cur[row] = col;
                dfs(
                    row + 1,
                    k,
                    m,
                    cost,
                    used,
                    cur,
                    acc + cost[row][col],
                    best_cost,
                    best,
                );
                used[col] = false;
            }
        }
    }

    dfs(
        0,
        k,
        m,
        &cost,
        &mut used,
        &mut cur,
        0.0,
        &mut best_cost,
        &mut best,
    );
    best.into_iter().map(Some).collect()
}

fn greedy_assign(
    clusters: &[InkSignature],
    swatches: &[InkSignature],
    use_texture: bool,
) -> Vec<Option<usize>> {
    let mut used = vec![false; swatches.len()];
    let mut out = vec![None; clusters.len()];
    let mut pairs: Vec<(f32, usize, usize)> = Vec::new();
    for (i, c) in clusters.iter().enumerate() {
        for (j, s) in swatches.iter().enumerate() {
            pairs.push((
                signature_delta_with_texture(c, s, use_texture).combined,
                i,
                j,
            ));
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, i, j) in pairs {
        if out[i].is_none() && !used[j] {
            out[i] = Some(j);
            used[j] = true;
        }
    }
    out
}
