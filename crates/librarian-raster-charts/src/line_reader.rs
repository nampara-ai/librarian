//! Raster line-chart recovery (single-series, multi-series colored, and monochrome solid-vs-dashed).
//!
//! Invoked only after quantitative y-axis calibration succeeds (`R^2 >= 0.985`)
//! and baseline-seated bar detection finds insufficient bars. Enforces strict
//! curve-continuity and vertical-variation guards so tables, borders, and
//! scatter text never masquerade as line charts.

use crate::direct_reader::{is_chromatic, normalize_sequential_categories};
use crate::ink::{
    InkSignature, PxRect, SwatchSeparability, rgb_to_lab, rgb_to_luma, sample_signature,
    signature_delta_with_texture,
};
use crate::scale::{AxisCalibration, InputWord, parse_numeric_token};
use crate::types::{
    ChartKind, CropTransform, LegendSwatch, ObservationState, PrintedReading, RecoveredCategory,
    RecoveredChart, RecoveredObservation, RecoveredSeries, SeriesNameStatus, ValueConflict,
    ValueSource,
};
use image::RgbImage;

/// Vertical stroke hit along a single column `x`: centroid `y` and CIE Lab.
#[derive(Debug, Clone)]
struct StrokeHit {
    y: f64,
    lab: [f32; 3],
}

fn lab_dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dl = a[0] - b[0];
    let da = a[1] - b[1];
    let db = a[2] - b[2];
    (dl * dl + da * da + db * db).sqrt()
}

/// Extract representative stroke color/Lab and horizontal ink occupancy of a line legend swatch.
/// Insets rectangular framed swatches (`h >= 8`) by 2 px and prioritizes chromatic core pixels
/// so a 1-pt black rectangle border never contaminates a colored swatch toward black.
fn sample_line_swatch(
    img: &RgbImage,
    rect: PxRect,
    paper_luma: f32,
) -> ([f32; 3], [f32; 3], f32, f32) {
    let (iw, ih) = (img.width() as i32, img.height() as i32);
    let raw_x0 = (rect.x.floor() as i32).clamp(0, iw - 1);
    let raw_x1 = (rect.right().ceil() as i32).clamp(raw_x0 + 1, iw);
    let raw_y0 = (rect.y.floor() as i32).clamp(0, ih - 1);
    let raw_y1 = (rect.bottom().ceil() as i32).clamp(raw_y0 + 1, ih);
    let ink_thresh = paper_luma * 0.78;

    let sh = raw_y1 - raw_y0;
    let sw = raw_x1 - raw_x0;
    let pad_y = if sh >= 8 { 2 } else { 0 };
    let pad_x = if sh >= 8 && sw >= 10 { 2 } else { 0 };
    let x0 = (raw_x0 + pad_x).min(raw_x1 - 1);
    let x1 = (raw_x1 - pad_x).max(x0 + 1);
    let y0 = (raw_y0 + pad_y).min(raw_y1 - 1);
    let y1 = (raw_y1 - pad_y).max(y0 + 1);

    let mut sum_rgb = [0.0f64; 3];
    let mut n_ink = 0usize;
    let mut sum_chrom_rgb = [0.0f64; 3];
    let mut n_chrom = 0usize;
    let mut ink_cols = 0usize;
    let total_cols = (raw_x1 - raw_x0).max(1) as f32;

    for x in raw_x0..raw_x1 {
        let mut col_hit = false;
        for y in raw_y0..raw_y1 {
            let p = img.get_pixel(x as u32, y as u32).0;
            let l = rgb_to_luma(p[0], p[1], p[2]);
            let chrom = is_chromatic(p);
            if l < ink_thresh || chrom {
                col_hit = true;
                if x >= x0 && x < x1 && y >= y0 && y < y1 {
                    sum_rgb[0] += p[0] as f64;
                    sum_rgb[1] += p[1] as f64;
                    sum_rgb[2] += p[2] as f64;
                    n_ink += 1;
                    if chrom {
                        sum_chrom_rgb[0] += p[0] as f64;
                        sum_chrom_rgb[1] += p[1] as f64;
                        sum_chrom_rgb[2] += p[2] as f64;
                        n_chrom += 1;
                    }
                }
            }
        }
        if col_hit {
            ink_cols += 1;
        }
    }
    let rgb = if n_chrom >= 6 {
        [
            (sum_chrom_rgb[0] / n_chrom as f64) as f32,
            (sum_chrom_rgb[1] / n_chrom as f64) as f32,
            (sum_chrom_rgb[2] / n_chrom as f64) as f32,
        ]
    } else if n_ink > 0 {
        [
            (sum_rgb[0] / n_ink as f64) as f32,
            (sum_rgb[1] / n_ink as f64) as f32,
            (sum_rgb[2] / n_ink as f64) as f32,
        ]
    } else {
        [0.0, 0.0, 0.0]
    };
    let lab = rgb_to_lab(rgb);
    let chroma = (lab[1] * lab[1] + lab[2] * lab[2]).sqrt();
    let col_occ = ink_cols as f32 / total_cols;
    (rgb, lab, chroma, col_occ)
}

/// Detect thin non-gridline vertical stroke segments at column `x` inside `plot`.
#[allow(clippy::too_many_arguments)]
fn column_strokes(
    img: &RgbImage,
    x: i32,
    y_top: i32,
    y_bot: i32,
    paper_luma: f32,
    grid_ys: &[f64],
    baseline_y: f64,
    mask_boxes: &[PxRect],
) -> Vec<StrokeHit> {
    let (iw, ih) = (img.width() as i32, img.height() as i32);
    if x < 0 || x >= iw {
        return Vec::new();
    }
    let ink_thresh = paper_luma * 0.72;
    let y0 = y_top.clamp(0, ih - 1);
    let y1 = y_bot.clamp(y0, ih - 1);

    let mut hits = Vec::new();
    let mut y = y0;
    while y <= y1 {
        let is_curve_px = |yy: i32| -> bool {
            if mask_boxes
                .iter()
                .any(|m| m.contains_point(x as f32, yy as f32))
            {
                return false;
            }
            let p = img.get_pixel(x as u32, yy as u32).0;
            let l = rgb_to_luma(p[0], p[1], p[2]);
            let chrom = is_chromatic(p);
            // Exclude achromatic horizontal axis spine (e.g. ReportLab X-axis above bottom tick overhang)
            if (yy as f64 - baseline_y).abs() <= 3.5 && !chrom {
                return false;
            }
            let on_grid = grid_ys.iter().any(|&gy| (yy as f64 - gy).abs() <= 2.2);
            if on_grid {
                // On a faint gray gridline, accept only chromatic strokes or very dark curve ink
                chrom || l < paper_luma * 0.45
            } else {
                chrom || l < ink_thresh
            }
        };

        if !is_curve_px(y) {
            y += 1;
            continue;
        }
        let start = y;
        let mut end = y;
        y += 1;
        while y <= y1 && is_curve_px(y) {
            end = y;
            y += 1;
        }
        let thick = (end - start + 1) as usize;
        // Line strokes + markers are compact vertically (1..20 px); reject tall vertical bars/rules!
        if thick > 22 {
            continue;
        }
        // Sample darkest/most-saturated pixels inside the stroke run to avoid anti-aliased edge washout
        let mut best_pixels: Vec<([u8; 3], f32)> = Vec::new();
        let mut w_sum = 0.0f64;
        let mut wy_sum = 0.0f64;
        for yy in start..=end {
            let p = img.get_pixel(x as u32, yy as u32).0;
            let l = rgb_to_luma(p[0], p[1], p[2]);
            let weight = ((paper_luma - l).max(5.0) / paper_luma.max(1.0)) as f64;
            w_sum += weight;
            wy_sum += weight * yy as f64;
            let score = (paper_luma - l)
                + (p[0].max(p[1]).max(p[2]) as f32 - p[0].min(p[1]).min(p[2]) as f32);
            best_pixels.push((p, score));
        }
        best_pixels.sort_by(|a, b| b.1.total_cmp(&a.1));
        let take_n = (best_pixels.len() / 2).max(1);
        let mut s_rgb = [0.0f32; 3];
        for (p, _) in best_pixels.iter().take(take_n) {
            s_rgb[0] += p[0] as f32 / take_n as f32;
            s_rgb[1] += p[1] as f32 / take_n as f32;
            s_rgb[2] += p[2] as f32 / take_n as f32;
        }
        let lab = rgb_to_lab(s_rgb);
        hits.push(StrokeHit {
            y: if w_sum > 0.0 {
                wy_sum / w_sum
            } else {
                0.5 * (start + end) as f64
            },
            lab,
        });
    }
    hits
}

/// Recover a raster line chart (single-series or multi-series) from `plot` + calibrated `y_axis`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn recover_line_chart(
    reader_name: &str,
    img: &RgbImage,
    words: &[InputWord],
    plot: PxRect,
    baseline_px: f64,
    axes: Vec<AxisCalibration>,
    mut cats: Vec<RecoveredCategory>,
    legend: Vec<LegendSwatch>,
    legend_box: Option<PxRect>,
    title: Option<String>,
    transform: CropTransform,
    paper_luma: f32,
    use_texture: bool,
) -> Option<RecoveredChart> {
    if axes.is_empty() || cats.len() < 2 {
        return None;
    }
    let y_axis = axes[0].clone();
    let grid_ys: Vec<f64> = y_axis.ticks.iter().map(|t| t.pixel_pos).collect();
    let y_top = (plot.y.ceil() as i32) + 3;
    let y_bot = (baseline_px.min(plot.bottom() as f64).floor() as i32) - 3;
    if y_bot <= y_top + 20 {
        return None;
    }

    let mut warnings = Vec::new();
    normalize_sequential_categories(&mut cats, &mut warnings);

    // Build interior mask boxes (legend box + words inside plot)
    let mask_boxes: Vec<PxRect> = words
        .iter()
        .filter(|w| plot.contains_point(w.bbox.cx(), w.bbox.cy()))
        .map(|w| {
            PxRect::from_edges(
                w.bbox.x - 3.0,
                w.bbox.y - 3.0,
                w.bbox.right() + 3.0,
                w.bbox.bottom() + 3.0,
            )
        })
        .chain(legend_box)
        .collect();

    let x_first = cats.first()?.center_px.round() as i32;
    let x_last = cats.last()?.center_px.round() as i32;
    if x_last <= x_first + 30 {
        return None;
    }

    // Continuity verification across [x_first..x_last] every 5 px:
    // A real line chart has thin strokes (<= 22 px) covering >= 55% of sampled columns
    // (lower than 100% to accommodate dashed lines and legend-masked spans).
    let mut sampled_cols = 0usize;
    let mut hit_cols = 0usize;
    let mut all_ys: Vec<f64> = Vec::new();
    let mut x = x_first;
    while x <= x_last {
        sampled_cols += 1;
        let strokes = column_strokes(
            img,
            x,
            y_top,
            y_bot,
            paper_luma,
            &grid_ys,
            baseline_px,
            &mask_boxes,
        );
        if !strokes.is_empty() {
            hit_cols += 1;
            for st in &strokes {
                all_ys.push(st.y);
            }
        }
        x += 5;
    }
    if sampled_cols < 8 || (hit_cols as f32 / sampled_cols as f32) < 0.55 {
        return None;
    }
    let min_y = all_ys.iter().copied().fold(f64::INFINITY, f64::min);
    let max_y = all_ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    // Reject flat horizontal table lines or rules with zero genuine vertical variation
    if (max_y - min_y) < (plot.h as f64) * 0.05 {
        return None;
    }

    // Determine series definitions from legend swatches (if >= 2) or single-series mode
    let k = if legend.len() >= 2 { legend.len() } else { 1 };

    let mut series_assignment_status = if k == 1 && legend.is_empty() {
        "single_series".to_owned()
    } else {
        "resolved".to_owned()
    };

    // Evaluate line-swatch separability for multi-series line charts!
    let swatch_infos: Vec<([f32; 3], [f32; 3], f32, f32)> = legend
        .iter()
        .map(|l| sample_line_swatch(img, l.swatch_bbox_px, paper_luma))
        .collect();

    let mut min_swatch_dist = 1.0f32;
    let mut abstention_reason: Option<String> = None;
    let mut distinguishable = true;
    if k >= 2 {
        min_swatch_dist = f32::INFINITY;
        for i in 0..k {
            for j in (i + 1)..k {
                let d_lab = lab_dist(swatch_infos[i].1, swatch_infos[j].1) / 35.0;
                let d_occ = if use_texture {
                    (swatch_infos[i].3 - swatch_infos[j].3).abs() * 2.2
                } else {
                    0.0
                };
                let d_sig =
                    signature_delta_with_texture(&legend[i].ink, &legend[j].ink, use_texture)
                        .combined;
                let d = d_lab.max(d_occ).max(d_sig * 0.8);
                if d < min_swatch_dist {
                    min_swatch_dist = d;
                }
            }
        }
        if min_swatch_dist < crate::ink::SWATCH_SEP_FLOOR {
            distinguishable = false;
            series_assignment_status = "ambiguous".to_owned();
            let msg = format!(
                "Line legend swatches are indistinguishable (distance {:.3} < {:.2}); abstaining from series names",
                min_swatch_dist,
                crate::ink::SWATCH_SEP_FLOOR
            );
            warnings.push(msg.clone());
            abstention_reason = Some(msg);
        }
    }

    // Track each series across category x-centers
    let mut series_ys: Vec<Vec<Option<f64>>> = vec![vec![None; cats.len()]; k];

    if k == 1 {
        for (c_idx, cat) in cats.iter().enumerate() {
            let cx = cat.center_px.round() as i32;
            // Search small ±6 px horizontal window around category center (bridges dash gaps)
            let mut found_ys = Vec::new();
            for dx in [0, -2, 2, -4, 4, -6, 6] {
                let strokes = column_strokes(
                    img,
                    cx + dx,
                    y_top,
                    y_bot,
                    paper_luma,
                    &grid_ys,
                    baseline_px,
                    &mask_boxes,
                );
                if let Some(st) = strokes.first() {
                    found_ys.push(st.y);
                    if found_ys.len() >= 3 {
                        break;
                    }
                }
            }
            if !found_ys.is_empty() {
                found_ys.sort_by(f64::total_cmp);
                series_ys[0][c_idx] = Some(found_ys[found_ys.len() / 2]);
            }
        }
    } else if distinguishable {
        // Multi-series: check if series separate by color (Lab distance >= 14) or by dash occupancy!
        let mut min_lab_pair = f32::INFINITY;
        for i in 0..k {
            for j in (i + 1)..k {
                min_lab_pair = min_lab_pair.min(lab_dist(swatch_infos[i].1, swatch_infos[j].1));
            }
        }
        let color_separable = min_lab_pair >= 14.0;

        for (c_idx, cat) in cats.iter().enumerate() {
            let cx = cat.center_px.round() as i32;
            // Gather strokes in a ±6 px horizontal window, and if fewer than `k` curves are seen
            // (e.g. a dashed line whose vertex falls inside a 20-30 px dash gap), scan symmetrically
            // up to ±26 px and linearly interpolate matching left/right dash heights back to `cx`.
            let mut candidates: Vec<StrokeHit> = Vec::new();
            for dx in [0, -3, 3, -6, 6] {
                let strokes = column_strokes(
                    img,
                    cx + dx,
                    y_top,
                    y_bot,
                    paper_luma,
                    &grid_ys,
                    baseline_px,
                    &mask_boxes,
                );
                for st in strokes {
                    if !candidates.iter().any(|c| (c.y - st.y).abs() < 12.0) {
                        candidates.push(st);
                    }
                }
                if candidates.len() >= k {
                    break;
                }
            }
            if candidates.len() < k {
                let mut left_extra: Option<(i32, StrokeHit)> = None;
                let mut right_extra: Option<(i32, StrokeHit)> = None;
                for dist in [10, 14, 18, 22, 26] {
                    if left_extra.is_none() && cx - dist > plot.x as i32 + 2 {
                        let strokes = column_strokes(
                            img,
                            cx - dist,
                            y_top,
                            y_bot,
                            paper_luma,
                            &grid_ys,
                            baseline_px,
                            &mask_boxes,
                        );
                        if let Some(st) = strokes
                            .into_iter()
                            .find(|st| !candidates.iter().any(|c| (c.y - st.y).abs() < 16.0))
                        {
                            left_extra = Some((dist, st));
                        }
                    }
                    if right_extra.is_none() && cx + dist < plot.right() as i32 - 2 {
                        let strokes = column_strokes(
                            img,
                            cx + dist,
                            y_top,
                            y_bot,
                            paper_luma,
                            &grid_ys,
                            baseline_px,
                            &mask_boxes,
                        );
                        if let Some(st) = strokes
                            .into_iter()
                            .find(|st| !candidates.iter().any(|c| (c.y - st.y).abs() < 16.0))
                        {
                            right_extra = Some((dist, st));
                        }
                    }
                    if left_extra.is_some() && right_extra.is_some() {
                        break;
                    }
                }
                match (left_extra, right_extra) {
                    (Some((dl, sl)), Some((dr, sr)))
                        if (sl.y - sr.y).abs() < plot.h as f64 * 0.25 =>
                    {
                        let w_tot = (dl + dr) as f64;
                        let y_interp = (dr as f64 * sl.y + dl as f64 * sr.y) / w_tot;
                        let lab_interp = [
                            0.5 * (sl.lab[0] + sr.lab[0]),
                            0.5 * (sl.lab[1] + sr.lab[1]),
                            0.5 * (sl.lab[2] + sr.lab[2]),
                        ];
                        candidates.push(StrokeHit {
                            y: y_interp,
                            lab: lab_interp,
                        });
                    }
                    (Some((_, sl)), _) => candidates.push(sl),
                    (_, Some((_, sr))) => candidates.push(sr),
                    (None, None) => {}
                }
            }
            if color_separable || !use_texture {
                // Order-independent global minimum-cost Lab color/luminance matching.
                // Also used strictly when `!use_texture` so `--no-texture` never leaks dash occupancy.
                let mut pairs: Vec<(f32, usize, usize)> = Vec::new();
                for (s, sw_info) in swatch_infos.iter().enumerate().take(k) {
                    let target_lab = sw_info.1;
                    for (ci, cand) in candidates.iter().enumerate() {
                        let d = lab_dist(cand.lab, target_lab);
                        if d < 38.0 {
                            pairs.push((d, s, ci));
                        }
                    }
                }
                pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut used_s = vec![false; k];
                let mut used_c = vec![false; candidates.len()];
                for (_, s, ci) in pairs {
                    if !used_s[s] && !used_c[ci] {
                        used_s[s] = true;
                        used_c[ci] = true;
                        series_ys[s][c_idx] = Some(candidates[ci].y);
                    }
                }
            } else {
                // Monochrome solid vs dashed (`use_texture == true`): track each curve along its
                // actual local slope (±36 px left and right) so steeply sloping solid lines keep
                // ~100% occupancy instead of exiting a fixed horizontal band!
                let mut scored: Vec<(usize, f32)> = Vec::new();
                for (ci, cand) in candidates.iter().enumerate() {
                    let mut side_occs: [f32; 2] = [0.0, 0.0];
                    let mut side_tots: [usize; 2] = [0, 0];
                    for (side_i, dir) in [-1i32, 1i32].into_iter().enumerate() {
                        let mut occ_hits = 0usize;
                        let mut occ_tot = 0usize;
                        let mut cur_y = cand.y;
                        let mut slope = 0.0f64;
                        let mut last_hit_step = 0i32;
                        for step in 1..=36 {
                            let px = cx + dir * step;
                            if px <= plot.x as i32 + 2 || px >= plot.right() as i32 - 2 {
                                break;
                            }
                            occ_tot += 1;
                            let pred_y = cur_y + slope * (step - last_hit_step) as f64;
                            let search_r = if step - last_hit_step <= 2 { 5.0 } else { 9.0 };
                            let strokes = column_strokes(
                                img,
                                px,
                                (pred_y - search_r).round() as i32,
                                (pred_y + search_r).round() as i32,
                                paper_luma,
                                &grid_ys,
                                baseline_px,
                                &mask_boxes,
                            );
                            if let Some(best_st) = strokes.into_iter().min_by(|a, b| {
                                (a.y - pred_y).abs().total_cmp(&(b.y - pred_y).abs())
                            }) {
                                occ_hits += 1;
                                let dt = (step - last_hit_step).max(1) as f64;
                                let inst_slope = ((best_st.y - cur_y) / dt).clamp(-2.5, 2.5);
                                slope = 0.65 * slope + 0.35 * inst_slope;
                                cur_y = best_st.y;
                                last_hit_step = step;
                            }
                        }
                        side_tots[side_i] = occ_tot;
                        if occ_tot > 0 {
                            side_occs[side_i] = occ_hits as f32 / occ_tot as f32;
                        }
                    }
                    // At curve endpoints or NaN breaks, a solid curve exists only on one side,
                    // so max(left_occ, right_occ) preserves ~1.0 solid occupancy vs ~0.55 dashed!
                    let local_occ = match (side_tots[0] >= 12, side_tots[1] >= 12) {
                        (true, true) => side_occs[0].max(side_occs[1]),
                        (true, false) => side_occs[0],
                        (false, true) => side_occs[1],
                        (false, false) => side_occs[0].max(side_occs[1]),
                    };
                    scored.push((ci, local_occ));
                }
                // Order-independent minimum-cost matching with mismatch ceiling (`<= 0.24`)
                // so a surviving dashed line is never stolen by an earlier broken solid legend entry!
                let mut pairs: Vec<(f32, usize, usize)> = Vec::new();
                for (s, sw_info) in swatch_infos.iter().enumerate().take(k) {
                    let target_occ = sw_info.3;
                    for &(ci, loc) in &scored {
                        let d = (loc - target_occ).abs();
                        if d <= 0.24 {
                            pairs.push((d, s, ci));
                        }
                    }
                }
                pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut used_s = vec![false; k];
                let mut used_c = vec![false; candidates.len()];
                for (_, s, ci) in pairs {
                    if !used_s[s] && !used_c[ci] {
                        used_s[s] = true;
                        used_c[ci] = true;
                        series_ys[s][c_idx] = Some(candidates[ci].y);
                    }
                }
            }
        }
    } else {
        // Indistinguishable multi-series: still recover unlabeled y-values sorted top-to-bottom per category
        for (c_idx, cat) in cats.iter().enumerate() {
            let cx = cat.center_px.round() as i32;
            let mut strokes = column_strokes(
                img,
                cx,
                y_top,
                y_bot,
                paper_luma,
                &grid_ys,
                baseline_px,
                &mask_boxes,
            );
            strokes.sort_by(|a, b| a.y.total_cmp(&b.y));
            for (s, st) in strokes.into_iter().take(k).enumerate() {
                series_ys[s][c_idx] = Some(st.y);
            }
        }
    }

    // Require at least half of all category slots to yield real points!
    let total_points: usize = series_ys
        .iter()
        .map(|row| row.iter().filter(|v| v.is_some()).count())
        .sum();
    if total_points < cats.len().max(2) {
        return None;
    }

    // Collect potential printed data labels inside plot and assign each word to at most ONE
    // unique closest `(series, category)` point (leaving equidistant shared labels unassigned!).
    let data_words: Vec<&InputWord> = words
        .iter()
        .filter(|w| {
            parse_numeric_token(&w.text).is_some()
                && plot.contains_point(w.bbox.cx(), w.bbox.cy())
                && legend_box.is_none_or(|lb| !lb.contains_point(w.bbox.cx(), w.bbox.cy()))
        })
        .collect();

    let mut assigned_word: Vec<Vec<Option<usize>>> = vec![vec![None; cats.len()]; k];
    let mut assigned_word_dist: Vec<Vec<f32>> = vec![vec![f32::INFINITY; cats.len()]; k];
    for (wi, &w) in data_words.iter().enumerate() {
        let mut nearby: Vec<(f32, usize, usize)> = Vec::new();
        for (s, row) in series_ys.iter().enumerate() {
            for (c_idx, &opt_y) in row.iter().enumerate() {
                if let Some(y_px) = opt_y {
                    let dx = (w.bbox.cx() - cats[c_idx].center_px).abs();
                    let dy = (w.bbox.cy() - y_px as f32).abs();
                    if dx <= 30.0 && dy <= 48.0 {
                        nearby.push(((dx * dx + dy * dy).sqrt(), s, c_idx));
                    }
                }
            }
        }
        nearby.sort_by(|a, b| a.0.total_cmp(&b.0));
        if let Some(&(d0, s0, c0)) = nearby.first() {
            // If a second point is nearly equidistant (ambiguous word between two lines), skip it!
            let ambiguous_between = nearby
                .get(1)
                .is_some_and(|&(d1, s1, _)| s1 != s0 && (d1 - d0) < 8.0);
            if !ambiguous_between && d0 < assigned_word_dist[s0][c0] {
                assigned_word[s0][c0] = Some(wi);
                assigned_word_dist[s0][c0] = d0;
            }
        }
    }

    let axis_span = (y_axis.high_value - y_axis.low_value).abs().max(1e-6);
    let mut recovered_series = Vec::with_capacity(k);
    for (s, row) in series_ys.iter().enumerate() {
        let (name, name_status, swatch_idx) = if k == 1 && legend.is_empty() {
            (
                Some("Series 1".to_owned()),
                SeriesNameStatus::SingleUnnamed,
                None,
            )
        } else if !distinguishable {
            (None, SeriesNameStatus::Ambiguous, None)
        } else {
            (
                Some(legend[s].name.clone()),
                SeriesNameStatus::MatchedLegend,
                Some(s),
            )
        };

        let mut values = Vec::with_capacity(cats.len());
        for (c_idx, &opt_y) in row.iter().enumerate() {
            if let Some(y_px) = opt_y {
                let raw_val = y_axis.value_at(y_px);
                let unc = y_axis.uncertainty(y_px, 0.9, 0.5);
                let cx = cats[c_idx].center_px;
                let mark_rect = PxRect::new(cx - 7.0, y_px as f32 - 7.0, 14.0, 14.0);
                let printed = assigned_word[s][c_idx].and_then(|wi| {
                    let w = data_words[wi];
                    parse_numeric_token(&w.text).map(|num| PrintedReading {
                        raw_text: w.text.clone(),
                        number: num,
                        word_id: w.word_id,
                        bbox_px: w.bbox,
                        bbox_page_pts: transform.px_rect_to_page_pts(w.bbox),
                    })
                });
                let (state, source, number, formatted, conflict) = if let Some(ref pr) = printed {
                    let delta = (pr.number - raw_val).abs();
                    let conflict_thresh = (3.0 * unc).max(0.04 * axis_span);
                    if delta > conflict_thresh {
                        let c = ValueConflict {
                            printed_text: pr.raw_text.clone(),
                            printed_number: pr.number,
                            measured_number: (raw_val * 100.0).round() / 100.0,
                            measured_uncertainty: (unc * 100.0).round() / 100.0,
                            delta: (delta * 100.0).round() / 100.0,
                            reason: format!(
                                "Printed label '{}' disagrees with curve height {:.1}±{:.1} by {:.1} units",
                                pr.raw_text, raw_val, unc, delta
                            ),
                        };
                        warnings.push(format!(
                            "Category {} ({}): {}",
                            cats[c_idx].text,
                            name.as_deref().unwrap_or("unnamed"),
                            c.reason
                        ));
                        (
                            ObservationState::Conflict,
                            Some(ValueSource::PrintedAndMeasured),
                            Some(pr.number),
                            Some(pr.raw_text.clone()),
                            Some(c),
                        )
                    } else {
                        (
                            ObservationState::Present,
                            Some(ValueSource::PrintedAndMeasured),
                            Some(pr.number),
                            Some(pr.raw_text.clone()),
                            None,
                        )
                    }
                } else {
                    (
                        ObservationState::Present,
                        Some(ValueSource::Measured),
                        Some((raw_val * 1000.0).round() / 1000.0),
                        Some(AxisCalibration::format_honest(raw_val, unc)),
                        None,
                    )
                };
                values.push(RecoveredObservation {
                    category_index: c_idx,
                    state,
                    source,
                    number,
                    formatted,
                    measured_number: Some((raw_val * 1000.0).round() / 1000.0),
                    uncertainty: Some((unc * 1000.0).round() / 1000.0),
                    printed,
                    conflict,
                    mark_bbox_px: Some(mark_rect),
                    mark_bbox_page_pts: Some(transform.px_rect_to_page_pts(mark_rect)),
                    ink: Some(sample_signature(img, mark_rect, paper_luma)),
                });
            } else {
                values.push(RecoveredObservation {
                    category_index: c_idx,
                    state: ObservationState::Missing,
                    source: None,
                    number: None,
                    formatted: None,
                    measured_number: None,
                    uncertainty: None,
                    printed: None,
                    conflict: None,
                    mark_bbox_px: None,
                    mark_bbox_page_pts: None,
                    ink: None,
                });
            }
        }

        let cluster_ink = legend
            .get(s)
            .map(|l| l.ink.clone())
            .unwrap_or_else(InkSignature::default);

        recovered_series.push(RecoveredSeries {
            slot_index: s,
            name,
            name_status,
            axis: y_axis.side.clone(),
            legend_swatch_index: swatch_idx,
            cluster_ink,
            values,
        });
    }

    let baseline_val = (y_axis.value_at(baseline_px) * 100.0).round() / 100.0;

    Some(RecoveredChart {
        reader: reader_name.to_owned(),
        kind: ChartKind::Line,
        title,
        plot_bbox_px: plot,
        plot_bbox_page_pts: transform.px_rect_to_page_pts(plot),
        baseline_px,
        baseline_value: baseline_val,
        transform,
        axes,
        categories: cats,
        legend,
        series_assignment_status,
        axis_assignment_status: "single_axis".to_owned(),
        separability: SwatchSeparability {
            distinguishable,
            min_swatch_distance: min_swatch_dist,
            swatch_threshold: crate::ink::SWATCH_SEP_FLOOR,
            median_mark_margin: if distinguishable { 1.0 } else { 0.0 },
            min_mark_margin: if distinguishable { 1.0 } else { 0.0 },
            mark_margin_threshold: crate::ink::MARK_MARGIN_FLOOR,
            bar_cluster_distance: min_swatch_dist,
            pairs: Vec::new(),
            abstention_reason,
        },
        series: recovered_series,
        warnings,
    })
}
