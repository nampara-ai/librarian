//! Axis scale calibration, tick-mark refinement, and physical uncertainty budget.
//!
//! Supports linear, non-zero baseline, inverted, negative, logarithmic (base 10),
//! and dual value axes. Every calibrated scale verifies itself against all ticks
//! and reports explicit per-graduation residuals and measurement uncertainty
//! warranted by resolution, stroke width, and tick fit.

use crate::ink::{PxRect, rgb_to_luma};
use image::RgbImage;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A positioned word from native PDF extraction or local OCR.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct InputWord {
    /// Original page word index when sourced from a PDF word map; `None` for pixel-only OCR.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word_id: Option<u32>,
    pub text: String,
    pub bbox: PxRect,
    #[serde(default = "default_conf")]
    pub confidence: f32,
    #[serde(default)]
    pub rotated: bool,
}

fn default_conf() -> f32 {
    1.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TickAnchor {
    /// Locked onto a printed tick protrusion along the axis spine.
    TickMark,
    /// Locked onto a horizontal/vertical gridline across the plot.
    Gridline,
    /// Fallback to OCR/native word center when no tick stub was visible.
    LabelCenter,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TickGraduation {
    pub label: String,
    pub value: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word_id: Option<u32>,
    pub label_bbox: PxRect,
    /// Measured pixel coordinate along the value axis.
    pub pixel_pos: f64,
    /// Predicted pixel coordinate from the fitted scale.
    pub predicted_pixel_pos: f64,
    /// Signed residual in pixels (`pixel_pos - predicted_pixel_pos`).
    pub residual_px: f64,
    /// Residual converted to data units.
    pub residual_units: f64,
    pub anchor: TickAnchor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScaleKind {
    Linear,
    Log10,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AxisCalibration {
    /// `"y"`, `"y2"`, or `"x"`.
    pub side: String,
    pub kind: ScaleKind,
    pub inverted: bool,
    /// `transformed_value = intercept + slope * pixel_pos`
    /// where `transformed_value` is `v` for Linear and `log10(v)` for Log10.
    pub intercept: f64,
    pub slope: f64,
    pub low_value: f64,
    pub high_value: f64,
    pub units_per_px_mid: f64,
    pub r_squared: f64,
    pub rms_residual_px: f64,
    pub max_residual_px: f64,
    pub ticks: Vec<TickGraduation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multiplier: Option<f64>,
}

impl AxisCalibration {
    pub fn value_at(&self, px: f64) -> f64 {
        let t = self.intercept + self.slope * px;
        match self.kind {
            ScaleKind::Linear => t,
            ScaleKind::Log10 => 10.0_f64.powf(t),
        }
    }

    pub fn px_at(&self, value: f64) -> Option<f64> {
        if self.slope.abs() < 1e-12 {
            return None;
        }
        let t = match self.kind {
            ScaleKind::Linear => value,
            ScaleKind::Log10 => {
                if value <= 0.0 {
                    return None;
                }
                value.log10()
            }
        };
        Some((t - self.intercept) / self.slope)
    }

    /// Local `|dv / dpx|` at pixel `px`.
    pub fn units_per_px(&self, px: f64) -> f64 {
        match self.kind {
            ScaleKind::Linear => self.slope.abs(),
            ScaleKind::Log10 => {
                let v = self.value_at(px);
                (v * std::f64::consts::LN_10 * self.slope.abs()).abs()
            }
        }
    }

    /// Honest ~95% conservative measurement uncertainty half-width in data units at pixel `px`.
    pub fn uncertainty(&self, px: f64, edge_sigma_px: f64, base_sigma_px: f64) -> f64 {
        let cal_sigma = self.rms_residual_px.max(0.35);
        let sigma_px =
            (edge_sigma_px * edge_sigma_px + base_sigma_px * base_sigma_px + cal_sigma * cal_sigma)
                .sqrt();
        let bound_px = (1.96 * sigma_px).max(1.25);
        self.units_per_px(px) * bound_px
    }

    /// Honest decimal formatting matching the warranted uncertainty.
    pub fn format_honest(value: f64, uncertainty: f64) -> String {
        if !value.is_finite() {
            return String::new();
        }
        let u = uncertainty.abs();
        let decimals = if u <= 0.0 {
            1
        } else if u >= 1.0 {
            0
        } else if u >= 0.1 {
            1
        } else if u >= 0.01 {
            2
        } else {
            3
        };
        let factor = 10.0_f64.powi(decimals);
        let rounded = (value * factor).round() / factor;
        let rounded = if rounded == 0.0 { 0.0 } else { rounded };
        format!("{:.*}", decimals as usize, rounded)
    }
}

/// Parse a printed tick or data-label number (handles signs, currency, commas,
/// percentages, parentheses negatives, K/M/B suffixes, and scientific notation).
pub fn parse_numeric_token(raw: &str) -> Option<f64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    // Reject obvious category tokens like "Q1", "2024-01", "FY26"
    if s.starts_with('Q') || s.starts_with('q') {
        return None;
    }
    let mut s = s.replace(['−', '–', '—'], "-").replace(',', "");
    let mut neg = false;
    if s.starts_with('(') && s.ends_with(')') && s.len() > 2 {
        neg = true;
        s = s[1..s.len() - 1].to_owned();
    }
    let mut slice = s.as_str().trim();
    // Strip leading sign, currency symbol, and optional sign after currency (e.g. "-$20" or "$-20")
    loop {
        if let Some(rest) = slice.strip_prefix('-') {
            neg = !neg;
            slice = rest.trim_start();
        } else if let Some(rest) = slice.strip_prefix('+') {
            slice = rest.trim_start();
        } else if let Some(rest) = slice.strip_prefix(['$', '€', '£', '¥']) {
            slice = rest.trim_start();
        } else {
            break;
        }
    }
    // Strip trailing % or unit multiplier
    let (core, mult) = if let Some(rest) = slice.strip_suffix('%') {
        (rest, 1.0)
    } else if let Some(rest) = slice.strip_suffix(['k', 'K']) {
        (rest, 1_000.0)
    } else if let Some(rest) = slice.strip_suffix('M') {
        (rest, 1_000_000.0)
    } else if let Some(rest) = slice.strip_suffix('B') {
        (rest, 1_000_000_000.0)
    } else {
        (slice, 1.0)
    };
    if core.is_empty() || !core.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    // Reject OCR confusions like "0." without digits or trailing letters
    let v = core.parse::<f64>().ok()?;
    if !v.is_finite() {
        return None;
    }
    let signed = if neg { -v.abs() } else { v };
    Some(signed * mult)
}

/// Candidate tick before fitting.
#[derive(Debug, Clone)]
pub struct TickCandidate {
    pub label: String,
    pub value: f64,
    pub word_id: Option<u32>,
    pub bbox: PxRect,
    pub pixel_pos: f64,
    pub anchor: TickAnchor,
}

/// Refine a vertical-axis tick label's `y` pixel coordinate by scanning for the
/// printed tick protrusion stub touching `spine_x` (to the left for `"y"`, right for `"y2"`).
pub fn refine_vertical_tick_y(
    img: &RgbImage,
    spine_x: f32,
    approx_y: f32,
    paper_luma: f32,
    side_left: bool,
) -> (f64, TickAnchor) {
    let (iw, ih) = (img.width() as i32, img.height() as i32);
    let sx = spine_x.round() as i32;
    let cy = approx_y.round() as i32;
    let ink_thresh = paper_luma * 0.72;
    let search_r = 12i32;

    // Scan outward tick stub first (3..12 px from spine on the label side)
    let (rx0, rx1) = if side_left {
        ((sx - 12).max(0), (sx - 2).max(0))
    } else {
        ((sx + 3).min(iw), (sx + 13).min(iw))
    };

    if rx1 > rx0 + 1 {
        let mut best_y = None;
        let mut best_score = 0.0f64;
        for y in (cy - search_r).max(1)..(cy + search_r).min(ih - 1) {
            let mut dark_run = 0;
            let mut max_run = 0;
            let mut darkness = 0.0f64;
            for x in rx0..rx1 {
                let p = img.get_pixel(x as u32, y as u32).0;
                let l = rgb_to_luma(p[0], p[1], p[2]);
                if l < ink_thresh {
                    dark_run += 1;
                    max_run = max_run.max(dark_run);
                    darkness += (paper_luma - l) as f64;
                } else {
                    dark_run = 0;
                }
            }
            if max_run >= 3 {
                // Favor strong horizontal run near approx_y
                let dist_pen = 1.0 / (1.0 + 0.08 * ((y - cy) as f64).abs());
                let score = darkness * (max_run as f64) * dist_pen;
                if score > best_score {
                    best_score = score;
                    best_y = Some(y);
                }
            }
        }
        if let Some(by) = best_y {
            // Sub-pixel centroid over [by-2 ..= by+2]
            let mut w_sum = 0.0f64;
            let mut wy_sum = 0.0f64;
            for y in (by - 2).max(0)..=(by + 2).min(ih - 1) {
                let mut row_w = 0.0f64;
                for x in rx0..rx1 {
                    let p = img.get_pixel(x as u32, y as u32).0;
                    let l = rgb_to_luma(p[0], p[1], p[2]);
                    if l < ink_thresh {
                        row_w += (paper_luma - l) as f64;
                    }
                }
                w_sum += row_w;
                wy_sum += row_w * y as f64;
            }
            if w_sum > 1e-3 {
                return (wy_sum / w_sum, TickAnchor::TickMark);
            }
        }
    }

    (approx_y as f64, TickAnchor::LabelCenter)
}

/// Refine a horizontal-axis tick label's `x` pixel coordinate by scanning for the
/// printed tick protrusion stub touching `spine_y` (below for bottom axis, above for top axis).
pub fn refine_horizontal_tick_x(
    img: &RgbImage,
    spine_y: f32,
    approx_x: f32,
    paper_luma: f32,
    side_below: bool,
) -> (f64, TickAnchor) {
    let (iw, ih) = (img.width() as i32, img.height() as i32);
    let sy = spine_y.round() as i32;
    let cx = approx_x.round() as i32;
    let ink_thresh = paper_luma * 0.72;
    let search_r = 12i32;

    let (ry0, ry1) = if side_below {
        ((sy + 3).min(ih), (sy + 13).min(ih))
    } else {
        ((sy - 12).max(0), (sy - 2).max(0))
    };

    if ry1 > ry0 + 1 {
        let mut best_x = None;
        let mut best_score = 0.0f64;
        for x in (cx - search_r).max(1)..(cx + search_r).min(iw - 1) {
            let mut dark_run = 0;
            let mut max_run = 0;
            let mut darkness = 0.0f64;
            for y in ry0..ry1 {
                let p = img.get_pixel(x as u32, y as u32).0;
                let l = rgb_to_luma(p[0], p[1], p[2]);
                if l < ink_thresh {
                    dark_run += 1;
                    max_run = max_run.max(dark_run);
                    darkness += (paper_luma - l) as f64;
                } else {
                    dark_run = 0;
                }
            }
            if max_run >= 3 {
                let dist_pen = 1.0 / (1.0 + 0.08 * ((x - cx) as f64).abs());
                let score = darkness * (max_run as f64) * dist_pen;
                if score > best_score {
                    best_score = score;
                    best_x = Some(x);
                }
            }
        }
        if let Some(bx) = best_x {
            let mut w_sum = 0.0f64;
            let mut wx_sum = 0.0f64;
            for x in (bx - 2).max(0)..=(bx + 2).min(iw - 1) {
                let mut col_w = 0.0f64;
                for y in ry0..ry1 {
                    let p = img.get_pixel(x as u32, y as u32).0;
                    let l = rgb_to_luma(p[0], p[1], p[2]);
                    if l < ink_thresh {
                        col_w += (paper_luma - l) as f64;
                    }
                }
                w_sum += col_w;
                wx_sum += col_w * x as f64;
            }
            if w_sum > 1e-3 {
                return (wx_sum / w_sum, TickAnchor::TickMark);
            }
        }
    }

    (approx_x as f64, TickAnchor::LabelCenter)
}

/// Fit the best monotonic scale (Linear or Log10) to a set of candidate ticks,
/// using RANSAC over pairs to resist a single OCR outlier tick label.
pub fn fit_axis_calibration(
    side: &str,
    candidates: &[TickCandidate],
    axis_len_px: f64,
    horizontal: bool,
) -> Option<AxisCalibration> {
    if candidates.len() < 3 || axis_len_px < 20.0 {
        return None;
    }

    let mut best: Option<AxisCalibration> = None;

    for kind in [ScaleKind::Linear, ScaleKind::Log10] {
        let valid: Vec<&TickCandidate> = candidates
            .iter()
            .filter(|c| kind == ScaleKind::Linear || c.value > 0.0)
            .collect();
        if valid.len() < 3 {
            continue;
        }
        let transform = |v: f64| match kind {
            ScaleKind::Linear => v,
            ScaleKind::Log10 => v.log10(),
        };

        // RANSAC over pairs of distinct ticks to find the largest collinear consensus set
        let inlier_tol_px = (0.025 * axis_len_px).clamp(3.0, 9.0);
        let mut best_inliers: Vec<usize> = Vec::new();
        let mut best_err_sum = f64::INFINITY;

        for i in 0..valid.len() {
            for j in (i + 1)..valid.len() {
                let dp = valid[j].pixel_pos - valid[i].pixel_pos;
                let dv = transform(valid[j].value) - transform(valid[i].value);
                if dp.abs() < 12.0 || dv.abs() < 1e-9 {
                    continue;
                }
                let slope = dv / dp;
                let intercept = transform(valid[i].value) - slope * valid[i].pixel_pos;
                let mut inliers = Vec::new();
                let mut err_sum = 0.0;
                for (k, c) in valid.iter().enumerate() {
                    let pred_px = (transform(c.value) - intercept) / slope;
                    let err = (c.pixel_pos - pred_px).abs();
                    if err <= inlier_tol_px {
                        inliers.push(k);
                        err_sum += err * err;
                    }
                }
                if inliers.len() > best_inliers.len()
                    || (inliers.len() == best_inliers.len() && err_sum < best_err_sum)
                {
                    best_inliers = inliers;
                    best_err_sum = err_sum;
                }
            }
        }

        if best_inliers.len() < 3 {
            continue;
        }

        // Weighted OLS on inliers (TickMark anchors get weight 4x vs LabelCenter 1x)
        let mut sw = 0.0;
        let mut sp = 0.0;
        let mut sv = 0.0;
        let mut spp = 0.0;
        let mut spv = 0.0;
        for &idx in &best_inliers {
            let c = valid[idx];
            let w = match c.anchor {
                TickAnchor::TickMark => 4.0,
                TickAnchor::Gridline => 2.5,
                TickAnchor::LabelCenter => 1.0,
            };
            let p = c.pixel_pos;
            let v = transform(c.value);
            sw += w;
            sp += w * p;
            sv += w * v;
            spp += w * p * p;
            spv += w * p * v;
        }
        let denom = sw * spp - sp * sp;
        if denom.abs() < 1e-12 {
            continue;
        }
        let slope = (sw * spv - sp * sv) / denom;
        let intercept = (sv - slope * sp) / sw;
        if slope.abs() < 1e-12 {
            continue;
        }

        // Compute R^2 and per-tick residuals
        let mean_v = sv / sw;
        let mut ss_tot = 0.0;
        let mut ss_res = 0.0;
        let mut sq_px = 0.0;
        let mut max_px = 0.0f64;
        let mut ticks = Vec::with_capacity(best_inliers.len());
        let mut low_val = f64::INFINITY;
        let mut high_val = f64::NEG_INFINITY;

        for &idx in &best_inliers {
            let c = valid[idx];
            let tv = transform(c.value);
            let pred_tv = intercept + slope * c.pixel_pos;
            ss_tot += (tv - mean_v).powi(2);
            ss_res += (tv - pred_tv).powi(2);

            let pred_px = (tv - intercept) / slope;
            let res_px = c.pixel_pos - pred_px;
            sq_px += res_px * res_px;
            max_px = max_px.max(res_px.abs());

            let pred_val = match kind {
                ScaleKind::Linear => pred_tv,
                ScaleKind::Log10 => 10.0_f64.powf(pred_tv),
            };
            low_val = low_val.min(c.value);
            high_val = high_val.max(c.value);
            ticks.push(TickGraduation {
                label: c.label.clone(),
                value: c.value,
                word_id: c.word_id,
                label_bbox: c.bbox,
                pixel_pos: c.pixel_pos,
                predicted_pixel_pos: pred_px,
                residual_px: res_px,
                residual_units: pred_val - c.value,
                anchor: c.anchor,
            });
        }
        ticks.sort_by(|a, b| a.pixel_pos.total_cmp(&b.pixel_pos));

        // Verify strict monotonicity in pixel order
        let monotonic_inc = ticks.windows(2).all(|w| w[1].value > w[0].value);
        let monotonic_dec = ticks.windows(2).all(|w| w[1].value < w[0].value);
        if !monotonic_inc && !monotonic_dec {
            continue;
        }

        let r_squared = if ss_tot > 1e-12 {
            1.0 - ss_res / ss_tot
        } else {
            0.0
        };
        let rms_residual_px = (sq_px / ticks.len() as f64).sqrt();
        if r_squared < 0.985 || rms_residual_px > (0.03 * axis_len_px).max(4.5) {
            continue;
        }

        // For vertical axis, standard increases upward (slope < 0 since y grows downward).
        // For horizontal axis, standard increases rightward (slope > 0).
        let inverted = if horizontal { slope < 0.0 } else { slope > 0.0 };

        let mid_px = 0.5 * (ticks.first().unwrap().pixel_pos + ticks.last().unwrap().pixel_pos);
        let mut cal = AxisCalibration {
            side: side.to_owned(),
            kind,
            inverted,
            intercept,
            slope,
            low_value: low_val,
            high_value: high_val,
            units_per_px_mid: 0.0,
            r_squared,
            rms_residual_px,
            max_residual_px: max_px,
            ticks,
            unit_hint: None,
            multiplier: None,
        };
        cal.units_per_px_mid = cal.units_per_px(mid_px);

        // Prefer Linear over Log10 unless Log10 explains significantly more ticks or dramatically better R^2/RMS
        let better = match &best {
            None => true,
            Some(prev) => {
                if cal.ticks.len() > prev.ticks.len() {
                    true
                } else if cal.ticks.len() < prev.ticks.len() {
                    false
                } else if prev.kind == ScaleKind::Linear && cal.kind == ScaleKind::Log10 {
                    cal.rms_residual_px < prev.rms_residual_px * 0.45
                        && cal.r_squared > prev.r_squared + 0.005
                } else {
                    cal.rms_residual_px < prev.rms_residual_px
                }
            }
        };
        if better {
            best = Some(cal);
        }
    }

    best
}
