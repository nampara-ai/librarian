//! Independent Reader A: Direct Pixel Profile & Projection Reader.
//!
//! Operates directly on pixel arrays and positioned words without intermediate
//! contour/polygon vectorization:
//! 1. Locates axis spines via 1D dark-run projections (vertical & horizontal).
//! 2. Calibrates quantitative scales by locking numeric tick labels onto printed
//!    tick stubs (supporting linear, non-zero baseline, negative, inverted, log10,
//!    and dual-axis y/y2).
//! 3. Rejects non-chart impostors (ruled data tables, org diagrams, decorative
//!    boxes, signature sheets) before admitting a chart.
//! 4. Discovers legend swatches and masks the legend box out of the plot area.
//! 5. Measures bar edges directly from baseline-anchored pixel occupancy profiles,
//!    including stacked-segment splits, missing vs genuine zero observations,
//!    printed-vs-measured conflicts, and inset ink/hatching signature matching.

use crate::ink::{
    InkSignature, PxRect, SwatchSeparability, estimate_paper_luma,
    match_series_to_legend_with_texture, mean_signature, rgb_to_luma, sample_signature,
    signature_delta,
};
use crate::scale::{
    AxisCalibration, InputWord, TickCandidate, fit_axis_calibration, parse_numeric_token,
    refine_horizontal_tick_x, refine_vertical_tick_y,
};
use crate::types::{
    ChartExtraction, ChartKind, CropTransform, LegendSwatch, ObservationState, PrintedReading,
    ReaderConfig, RecoveredCategory, RecoveredChart, RecoveredObservation, RecoveredSeries,
    SeriesNameStatus, ValueConflict, ValueSource,
};
use image::{DynamicImage, RgbImage};
use std::time::Instant;

/// Detect candidate chart crops on a full-page raster image by locating
/// prominent axis-like L-frames (long vertical + horizontal dark lines)
/// surrounded by tick/category words.
pub fn locate_chart_crops(img: &DynamicImage, words: &[InputWord]) -> Vec<PxRect> {
    let rgb = img.to_rgb8();
    let (w, h) = (rgb.width(), rgb.height());
    if w < 120 || h < 120 {
        return Vec::new();
    }
    let paper = estimate_paper_luma(&rgb);
    let ink_thresh = paper * 0.72;

    // Find long horizontal and vertical dark segments across the page
    let min_v = ((h as f32) * 0.14).max(70.0) as usize;
    let min_h = ((w as f32) * 0.18).max(90.0) as usize;

    let v_lines = find_vertical_runs(&rgb, ink_thresh, min_v);
    let h_lines = find_horizontal_runs(&rgb, ink_thresh, min_h);

    let mut boxes: Vec<PxRect> = Vec::new();
    for vl in &v_lines {
        for hl in &h_lines {
            // Look for an L-junction (vertical spine meeting horizontal spine near left corner)
            let dx = (hl.start as f32 - vl.pos as f32).abs();
            let dy_bottom = (hl.pos as f32 - vl.end as f32).abs();
            let dy_top = (hl.pos as f32 - vl.start as f32).abs();
            let dy = dy_bottom.min(dy_top);
            if dx <= 28.0 && dy <= 28.0 {
                let plot = PxRect::from_edges(
                    vl.pos as f32,
                    vl.start.min(hl.pos) as f32,
                    hl.end as f32,
                    vl.end.max(hl.pos) as f32,
                );
                if plot.w < 100.0 || plot.h < 80.0 {
                    continue;
                }
                if !words.is_empty() {
                    // Check for at least 3 numeric words along left or bottom of this L-frame
                    let left_nums = words
                        .iter()
                        .filter(|wd| {
                            parse_numeric_token(&wd.text).is_some()
                                && wd.bbox.right() <= plot.x + 12.0
                                && wd.bbox.right() >= plot.x - 160.0
                                && wd.bbox.cy() >= plot.y - 30.0
                                && wd.bbox.cy() <= plot.bottom() + 30.0
                        })
                        .count();
                    let bottom_nums = words
                        .iter()
                        .filter(|wd| {
                            parse_numeric_token(&wd.text).is_some()
                                && wd.bbox.y >= plot.bottom() - 12.0
                                && wd.bbox.y <= plot.bottom() + 90.0
                                && wd.bbox.cx() >= plot.x - 30.0
                                && wd.bbox.cx() <= plot.right() + 30.0
                        })
                        .count();
                    if left_nums < 3 && bottom_nums < 3 {
                        continue;
                    }
                } else {
                    // Pixel-only fast pre-filter: skip obvious ruled multi-column tables
                    // and empty thin callout frames (require non-trivial interior ink inside plot)
                    let inner_v = v_lines
                        .iter()
                        .filter(|l| {
                            (l.pos as f32) > plot.x + 25.0
                                && (l.pos as f32) < plot.right() - 25.0
                                && (l.len as f32) >= plot.h * 0.65
                        })
                        .count();
                    let inner_h = h_lines
                        .iter()
                        .filter(|l| {
                            (l.pos as f32) > plot.y + 20.0
                                && (l.pos as f32) < plot.bottom() - 20.0
                                && (l.len as f32) >= plot.w * 0.65
                        })
                        .count();
                    if inner_v >= 2 && inner_h >= 2 {
                        continue;
                    }
                }
                // Expand generously to include title, y-axis title, ticks, x-categories, and legend
                let pad_left = (plot.w * 0.24).clamp(90.0, 260.0);
                let pad_right = (plot.w * 0.16).clamp(50.0, 220.0);
                let pad_top = (plot.h * 0.22).clamp(60.0, 170.0);
                let pad_bottom = (plot.h * 0.22).clamp(60.0, 170.0);
                let crop = PxRect::from_edges(
                    (plot.x - pad_left).max(0.0),
                    (plot.y - pad_top).max(0.0),
                    (plot.right() + pad_right).min(w as f32),
                    (plot.bottom() + pad_bottom).min(h as f32),
                );
                if let Some(existing) = boxes.iter_mut().find(|b| b.iou(crop) > 0.35) {
                    *existing = existing.union(crop);
                } else {
                    boxes.push(crop);
                }
            }
        }
    }
    boxes
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LineRun {
    pub pos: usize,
    pub start: usize,
    pub end: usize,
    pub len: usize,
    pub density: f32,
}

/// Find longest continuous dark vertical runs (tolerating tiny 3-px gaps from skew/noise).
pub(crate) fn find_vertical_runs(img: &RgbImage, ink_thresh: f32, min_len: usize) -> Vec<LineRun> {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let mut best_cols: Vec<LineRun> = Vec::new();
    for x in 1..w.saturating_sub(1) {
        let mut run_start = 0usize;
        let mut gap = 0usize;
        let mut dark_cnt = 0usize;
        let mut active = false;
        let mut best_for_col: Option<LineRun> = None;

        for y in 0..h {
            // Check 3-px horizontal band around x to tolerate small scan skew (up to ~1.5 deg)
            let dark = ((x.saturating_sub(1))..=(x + 1).min(w - 1)).any(|xx| {
                let p = img.get_pixel(xx as u32, y as u32).0;
                rgb_to_luma(p[0], p[1], p[2]) < ink_thresh
            });
            if dark {
                if !active {
                    active = true;
                    run_start = y;
                    dark_cnt = 0;
                }
                gap = 0;
                dark_cnt += 1;
            } else if active {
                gap += 1;
                if gap > 5 {
                    let end = y - gap;
                    let len = end.saturating_sub(run_start);
                    if len >= min_len {
                        let cand = LineRun {
                            pos: x,
                            start: run_start,
                            end,
                            len,
                            density: dark_cnt as f32 / len.max(1) as f32,
                        };
                        if best_for_col.is_none_or(|b| cand.len > b.len) {
                            best_for_col = Some(cand);
                        }
                    }
                    active = false;
                    gap = 0;
                }
            }
        }
        if active {
            let end = h - 1 - gap;
            let len = end.saturating_sub(run_start);
            if len >= min_len {
                let cand = LineRun {
                    pos: x,
                    start: run_start,
                    end,
                    len,
                    density: dark_cnt as f32 / len.max(1) as f32,
                };
                if best_for_col.is_none_or(|b| cand.len > b.len) {
                    best_for_col = Some(cand);
                }
            }
        }
        if let Some(c) = best_for_col {
            best_cols.push(c);
        }
    }
    merge_nearby_runs(best_cols, 5)
}

/// Find longest continuous dark horizontal runs (tolerating tiny gaps from skew/noise).
pub(crate) fn find_horizontal_runs(
    img: &RgbImage,
    ink_thresh: f32,
    min_len: usize,
) -> Vec<LineRun> {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let mut best_rows: Vec<LineRun> = Vec::new();
    for y in 1..h.saturating_sub(1) {
        let mut run_start = 0usize;
        let mut gap = 0usize;
        let mut dark_cnt = 0usize;
        let mut active = false;
        let mut best_for_row: Option<LineRun> = None;

        for x in 0..w {
            let dark = ((y.saturating_sub(1))..=(y + 1).min(h - 1)).any(|yy| {
                let p = img.get_pixel(x as u32, yy as u32).0;
                rgb_to_luma(p[0], p[1], p[2]) < ink_thresh
            });
            if dark {
                if !active {
                    active = true;
                    run_start = x;
                    dark_cnt = 0;
                }
                gap = 0;
                dark_cnt += 1;
            } else if active {
                gap += 1;
                if gap > 5 {
                    let end = x - gap;
                    let len = end.saturating_sub(run_start);
                    if len >= min_len {
                        let cand = LineRun {
                            pos: y,
                            start: run_start,
                            end,
                            len,
                            density: dark_cnt as f32 / len.max(1) as f32,
                        };
                        if best_for_row.is_none_or(|b| cand.len > b.len) {
                            best_for_row = Some(cand);
                        }
                    }
                    active = false;
                    gap = 0;
                }
            }
        }
        if active {
            let end = w - 1 - gap;
            let len = end.saturating_sub(run_start);
            if len >= min_len {
                let cand = LineRun {
                    pos: y,
                    start: run_start,
                    end,
                    len,
                    density: dark_cnt as f32 / len.max(1) as f32,
                };
                if best_for_row.is_none_or(|b| cand.len > b.len) {
                    best_for_row = Some(cand);
                }
            }
        }
        if let Some(c) = best_for_row {
            best_rows.push(c);
        }
    }
    merge_nearby_runs(best_rows, 5)
}

/// Detect a frameless horizontal-gridline plot (Economist / Financial Times / ggplot2
/// `theme_minimal()` style with no left vertical spine) from `>= 3` horizontally aligned
/// gridlines or baseline rules spanning at least 42% of the image width.
pub(crate) fn find_frameless_grid_plot(
    rgb: &RgbImage,
    paper_luma: f32,
) -> Option<(LineRun, LineRun)> {
    let (w, h) = (rgb.width() as usize, rgb.height() as usize);
    let min_len = ((w as f32) * 0.42) as usize;
    let grid_thresh = paper_luma * 0.91;

    // Scan horizontal runs using light-gray gridline threshold (bridging dashes up to 12 px)
    let mut rows: Vec<LineRun> = Vec::new();
    for y in (h / 25)..(h * 24 / 25) {
        let mut active = false;
        let mut start = 0usize;
        let mut gap = 0usize;
        let mut dark_cnt = 0usize;
        let mut best: Option<LineRun> = None;
        for x in 0..w {
            let p = rgb.get_pixel(x as u32, y as u32).0;
            let dark = rgb_to_luma(p[0], p[1], p[2]) < grid_thresh || is_chromatic(p);
            if dark {
                if !active {
                    active = true;
                    start = x;
                    dark_cnt = 0;
                }
                gap = 0;
                dark_cnt += 1;
            } else if active {
                gap += 1;
                if gap > 4 {
                    let end = x - gap;
                    let len = end.saturating_sub(start);
                    if len >= min_len {
                        let cand = LineRun {
                            pos: y,
                            start,
                            end,
                            len,
                            density: dark_cnt as f32 / len.max(1) as f32,
                        };
                        if best.is_none_or(|b| cand.len > b.len) {
                            best = Some(cand);
                        }
                    }
                    active = false;
                    gap = 0;
                }
            }
        }
        if active {
            let end = w - 1 - gap;
            let len = end.saturating_sub(start);
            if len >= min_len {
                let cand = LineRun {
                    pos: y,
                    start,
                    end,
                    len,
                    density: dark_cnt as f32 / len.max(1) as f32,
                };
                if best.is_none_or(|b| cand.len > b.len) {
                    best = Some(cand);
                }
            }
        }
        if let Some(c) = best {
            rows.push(c);
        }
    }
    let merged = merge_nearby_runs(rows, 5);
    if merged.len() < 3 {
        return None;
    }

    // Find largest cluster of horizontal gridlines sharing aligned [start..end] endpoints
    let mut best_cluster: Vec<LineRun> = Vec::new();
    for seed in &merged {
        let cl: Vec<LineRun> = merged
            .iter()
            .copied()
            .filter(|r| {
                (r.start as i32 - seed.start as i32).abs() <= 20
                    && (r.end as i32 - seed.end as i32).abs() <= 20
            })
            .collect();
        if cl.len() > best_cluster.len() {
            best_cluster = cl;
        }
    }
    if best_cluster.len() < 3 {
        return None;
    }
    best_cluster.sort_by_key(|r| r.pos);
    let top_y = best_cluster.first()?.pos;
    let bot_y = best_cluster.last()?.pos;
    let v_span = bot_y.saturating_sub(top_y);
    if (v_span as f32) < (h as f32) * 0.24 {
        return None;
    }
    // Check that gridline spacing is reasonably regular (rejects random prose underlines)
    let mut starts: Vec<usize> = best_cluster.iter().map(|r| r.start).collect();
    let mut ends: Vec<usize> = best_cluster.iter().map(|r| r.end).collect();
    starts.sort_unstable();
    ends.sort_unstable();
    let left_x = starts[starts.len() / 2];
    let right_x = ends[ends.len() / 2];

    let synth_vl = LineRun {
        pos: left_x,
        start: top_y,
        end: bot_y,
        len: v_span,
        density: 0.0,
    };
    let synth_hl = LineRun {
        pos: bot_y,
        start: left_x,
        end: right_x,
        len: right_x.saturating_sub(left_x),
        density: best_cluster.last()?.density,
    };
    Some((synth_vl, synth_hl))
}

fn merge_nearby_runs(mut runs: Vec<LineRun>, tol: usize) -> Vec<LineRun> {
    runs.sort_by_key(|r| r.pos);
    let mut merged: Vec<LineRun> = Vec::new();
    for r in runs {
        if let Some(last) = merged.last_mut()
            && r.pos.saturating_sub(last.pos) <= tol
            && r.start <= last.end + 12
            && last.start <= r.end + 12
        {
            if r.len > last.len {
                *last = r;
            }
            continue;
        }
        merged.push(r);
    }
    merged
}

/// Estimate small scan skew angle (degrees) along the dominant horizontal baseline.
fn estimate_deskew_deg(img: &RgbImage, hl: LineRun, ink_thresh: f32) -> f32 {
    let h = img.height() as i32;
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    let step = ((hl.end - hl.start) / 40).max(1);
    let mut x = hl.start + 10;
    while x + 10 < hl.end {
        let mut w_sum = 0.0f64;
        let mut wy_sum = 0.0f64;
        for dy in -5i32..=5 {
            let y = (hl.pos as i32 + dy).clamp(0, h - 1);
            let p = img.get_pixel(x as u32, y as u32).0;
            let l = rgb_to_luma(p[0], p[1], p[2]);
            if l < ink_thresh {
                let w = (ink_thresh - l) as f64;
                w_sum += w;
                wy_sum += w * y as f64;
            }
        }
        if w_sum > 10.0 {
            xs.push(x as f64);
            ys.push(wy_sum / w_sum);
        }
        x += step;
    }
    if xs.len() < 8 {
        return 0.0;
    }
    let n = xs.len() as f64;
    let mx = xs.iter().sum::<f64>() / n;
    let my = ys.iter().sum::<f64>() / n;
    let num: f64 = xs.iter().zip(&ys).map(|(x, y)| (x - mx) * (y - my)).sum();
    let den: f64 = xs.iter().map(|x| (x - mx).powi(2)).sum();
    if den < 1e-6 {
        return 0.0;
    }
    let deg = (num / den).atan().to_degrees() as f32;
    if deg.abs() <= 5.0 { deg } else { 0.0 }
}

/// Check if an image + words represents a ruled data table or org diagram impostor.
fn check_table_impostor(
    plot: PxRect,
    words: &[InputWord],
    v_lines: &[LineRun],
    h_lines: &[LineRun],
    legend_box: Option<PxRect>,
) -> Option<String> {
    // 1. Multiple internal full-height vertical grid rules + full-width horizontal rules = ruled table!
    let inner_v = v_lines
        .iter()
        .filter(|l| {
            let x = l.pos as f32;
            x > plot.x + 25.0
                && x < plot.right() - 25.0
                && l.len as f32 >= plot.h * 0.65
                && l.start as f32 <= plot.y + 20.0
                && l.end as f32 >= plot.bottom() - 20.0
        })
        .count();
    let inner_h = h_lines
        .iter()
        .filter(|l| {
            let y = l.pos as f32;
            y > plot.y + 20.0
                && y < plot.bottom() - 20.0
                && l.len as f32 >= plot.w * 0.65
                && l.density > 0.70
        })
        .count();
    if inner_v >= 2 && inner_h >= 2 {
        return Some(format!(
            "Ruled table grid detected ({inner_v} internal vertical rules, {inner_h} solid horizontal rules)"
        ));
    }

    // 2. Dense text words inside the plot interior (outside legend box)
    let interior_alpha = words
        .iter()
        .filter(|w| {
            let in_plot = plot.contains_point(w.bbox.cx(), w.bbox.cy())
                && w.bbox.x > plot.x + 12.0
                && w.bbox.right() < plot.right() - 12.0
                && w.bbox.y > plot.y + 10.0
                && w.bbox.bottom() < plot.bottom() - 10.0;
            let in_leg = legend_box.is_some_and(|lb| lb.contains_point(w.bbox.cx(), w.bbox.cy()));
            in_plot && !in_leg && w.text.chars().any(char::is_alphabetic)
        })
        .count();
    if interior_alpha >= 6 {
        return Some(format!(
            "Dense non-legend text inside candidate frame ({interior_alpha} alphabetic words; likely table or diagram)"
        ));
    }

    None
}

/// Probe for a compact rectangular legend swatch immediately to the left (`side_left=true`)
/// or right (`side_left=false`, e.g. ReportLab) of `phrase`.
#[allow(clippy::too_many_arguments)]
fn probe_legend_swatch(
    img: &RgbImage,
    words: &[InputWord],
    phrase: &WordPhrase,
    plot: PxRect,
    side_left: bool,
    ink_thresh: f32,
    paper_luma: f32,
    transform: &CropTransform,
) -> Option<LegendSwatch> {
    let (iw, ih) = (img.width() as i32, img.height() as i32);
    let pb = phrase.bbox;
    // Right-aligned swatch columns (e.g. ReportLab) can have wider label-to-swatch gap for short words
    let max_gap = if side_left {
        (pb.h * 2.4).clamp(18.0, 56.0)
    } else {
        (pb.h * 4.5).clamp(24.0, 110.0)
    };
    let (mut search_x0, mut search_x1) = if side_left {
        (
            (pb.x - max_gap - 126.0).round().max(1.0) as i32,
            (pb.x - 3.0).round().min((iw - 2) as f32) as i32,
        )
    } else {
        (
            (pb.right() + 3.0).round().max(1.0) as i32,
            (pb.right() + max_gap + 126.0).round().min((iw - 2) as f32) as i32,
        )
    };
    // Keep interior legend probes inside plot spines so a vertical spine is never merged with a swatch.
    if side_left && pb.x > plot.x + 12.0 && pb.x < plot.right() {
        search_x0 = search_x0.max((plot.x + 5.0).round() as i32);
    } else if !side_left && pb.right() < plot.right() - 12.0 && pb.right() > plot.x {
        search_x1 = search_x1.min((plot.right() - 5.0).round() as i32);
    }
    let cy = pb.cy().round() as i32;
    let half_h = (pb.h * 0.95).round().clamp(10.0, 26.0) as i32;
    let sy0 = (cy - half_h).max(1);
    let sy1 = (cy + half_h).min(ih - 2);
    if search_x1 <= search_x0 + 12 || sy1 <= sy0 + 6 {
        return None;
    }

    let strip_h = (sy1 - sy0) as usize;
    let n_cols = (search_x1 - search_x0) as usize;
    // Detect outer legend-box horizontal frame borders by checking rows strictly above or below
    // the label text (`y < pb.y - 1` or `y > pb.bottom() + 1`) that run continuously across the
    // label text span itself (`pb.x..pb.right()`). A swatch's own borders or horizontal hatching
    // never cross over the label text, so this strips only the outer frame border without ever
    // touching any swatch interior!
    let lx0 = (pb.x.round() as i32).clamp(0, iw - 1);
    let lx1 = (pb.right().round() as i32).clamp(lx0 + 1, iw);
    let label_span = (lx1 - lx0) as usize;
    let mut is_outer_hborder = vec![false; strip_h];
    if label_span >= 12 {
        for y in sy0..sy1 {
            if (y as f32) >= pb.y - 1.0 && (y as f32) <= pb.bottom() + 1.0 {
                continue;
            }
            let mut dark_over_text = 0usize;
            for x in lx0..lx1 {
                let p = img.get_pixel(x as u32, y as u32).0;
                if rgb_to_luma(p[0], p[1], p[2]) < ink_thresh {
                    dark_over_text += 1;
                }
            }
            if dark_over_text as f32 >= label_span as f32 * 0.72 {
                is_outer_hborder[(y - sy0) as usize] = true;
            }
        }
    }

    let mut col_dark = vec![0usize; n_cols];
    for x in search_x0..search_x1 {
        let mut dark_in_col = 0;
        for y in sy0..sy1 {
            if is_outer_hborder[(y - sy0) as usize] {
                continue;
            }
            let p = img.get_pixel(x as u32, y as u32).0;
            if rgb_to_luma(p[0], p[1], p[2]) < ink_thresh || is_chromatic(p) {
                dark_in_col += 1;
            }
        }
        col_dark[(x - search_x0) as usize] = dark_in_col;
    }
    let active_strip_h = is_outer_hborder.iter().filter(|&&b| !b).count().max(1);
    // Strip thin (1-4 px) vertical legend-box borders that span the full search strip height.
    let mut is_vborder = vec![false; n_cols];
    let mut ci = 0usize;
    while ci < n_cols {
        if col_dark[ci] + 2 >= active_strip_h {
            let s = ci;
            while ci < n_cols && col_dark[ci] + 2 >= active_strip_h {
                ci += 1;
            }
            if ci - s <= 4 {
                for flag in &mut is_vborder[s..ci] {
                    *flag = true;
                }
            }
        } else {
            ci += 1;
        }
    }
    let mut col_has_ink = vec![false; n_cols];
    let mut max_col_dark = 0usize;
    for i in 0..n_cols {
        if !is_vborder[i] && col_dark[i] >= 2 {
            col_has_ink[i] = true;
            max_col_dark = max_col_dark.max(col_dark[i]);
        }
    }
    // Thin line legend swatches can have 8-32 px dash gaps (`- - - -`); framed/hatched swatches tolerate up to 10 px scan blur gaps
    let max_dash_gap = if max_col_dark <= 8 { 34 } else { 10 };

    let mut runs: Vec<(i32, i32)> = Vec::new();
    let mut idx = 0usize;
    while idx < col_has_ink.len() {
        if !col_has_ink[idx] {
            idx += 1;
            continue;
        }
        let start = idx;
        let mut end = idx;
        let mut gap = 0;
        idx += 1;
        while idx < col_has_ink.len() {
            if col_has_ink[idx] {
                end = idx;
                gap = 0;
            } else {
                gap += 1;
                if gap > max_dash_gap {
                    break;
                }
            }
            idx += 1;
        }
        runs.push((search_x0 + start as i32, search_x0 + end as i32));
    }

    let (sx0, sx1) = if side_left {
        *runs.last()?
    } else {
        *runs.first()?
    };
    let sw = sx1 - sx0 + 1;
    let gap_to_text = if side_left {
        pb.x - sx1 as f32
    } else {
        sx0 as f32 - pb.right()
    };
    if !(14..=124).contains(&sw) || gap_to_text > max_gap || gap_to_text < 6.0 {
        return None;
    }

    // Ensure no other legitimate word sits strictly between swatch and label
    let swatch_approx = PxRect::from_edges(sx0 as f32, sy0 as f32, (sx1 + 1) as f32, sy1 as f32);
    let (mid_x0, mid_x1) = if side_left {
        (sx1 as f32 + 1.0, pb.x + 2.0)
    } else {
        (pb.right() - 2.0, sx0 as f32 - 1.0)
    };
    let blocked = words.iter().any(|w| {
        !phrase
            .word_indices
            .iter()
            .any(|&wi| words[wi].bbox == w.bbox)
            && w.bbox.iou(swatch_approx) < 0.25
            && w.bbox.x >= mid_x0
            && w.bbox.right() <= mid_x1
            && (w.bbox.cy() - pb.cy()).abs() < pb.h * 0.6
    });
    if blocked {
        return None;
    }

    // Measure vertical extent of swatch inside [sx0..=sx1] by expanding contiguously from `cy`
    // so closely stacked legend swatches never jump across white space into a neighbor entry,
    // while framed hollow, light-gray, or sparse vertical-hatch swatches stay connected via their side borders.
    let mut row_has_ink = vec![false; (sy1 - sy0) as usize];
    for y in sy0..sy1 {
        let mut row_ink = 0;
        let mut left_edge = false;
        let mut right_edge = false;
        for x in sx0..=sx1 {
            let p = img.get_pixel(x as u32, y as u32).0;
            if rgb_to_luma(p[0], p[1], p[2]) < ink_thresh || is_chromatic(p) {
                row_ink += 1;
                if x <= sx0 + 2 {
                    left_edge = true;
                }
                if x >= sx1 - 2 {
                    right_edge = true;
                }
            }
        }
        if row_ink as f32 >= sw as f32 * 0.25 || (sw >= 16 && left_edge && right_edge) {
            row_has_ink[(y - sy0) as usize] = true;
        }
    }
    let cy_rel = (cy - sy0).clamp(0, (sy1 - sy0 - 1).max(0)) as usize;
    let seed_row = (0..row_has_ink.len())
        .filter(|&i| row_has_ink[i])
        .min_by_key(|&i| i.abs_diff(cy_rel))?;
    let mut top_rel = seed_row;
    let mut gap = 0usize;
    let mut r = seed_row;
    while r > 0 {
        r -= 1;
        if row_has_ink[r] {
            top_rel = r;
            gap = 0;
        } else {
            gap += 1;
            if gap > 3 {
                break;
            }
        }
    }
    let mut bot_rel = seed_row;
    gap = 0;
    r = seed_row;
    while r + 1 < row_has_ink.len() {
        r += 1;
        if row_has_ink[r] {
            bot_rel = r;
            gap = 0;
        } else {
            gap += 1;
            if gap > 3 {
                break;
            }
        }
    }
    let top_y = sy0 + top_rel as i32;
    let bot_y = sy0 + bot_rel as i32;
    let sh = bot_y - top_y + 1;
    // Allow thin horizontal line legend swatches (sh 2..=7) when wide enough (sw >= 22),
    // and standard rectangular bar/hatch swatches (sh 8..=44).
    if !(2..=44).contains(&sh) || (sh < 8 && sw < 22) || (sh as f32) > pb.h * 2.2 {
        return None;
    }
    // Reject tall bars extending far above/below the search window
    let probe_above = (top_y - 6).max(0);
    let probe_below = (bot_y + 6).min(ih - 1);
    let mut above_ink = 0;
    let mut below_ink = 0;
    for x in (sx0 + 2)..=(sx1 - 2).max(sx0 + 2) {
        let pa = img.get_pixel(x as u32, probe_above as u32).0;
        if rgb_to_luma(pa[0], pa[1], pa[2]) < ink_thresh || is_chromatic(pa) {
            above_ink += 1;
        }
        let pb_px = img.get_pixel(x as u32, probe_below as u32).0;
        if rgb_to_luma(pb_px[0], pb_px[1], pb_px[2]) < ink_thresh || is_chromatic(pb_px) {
            below_ink += 1;
        }
    }
    let inner_w = ((sx1 - sx0 - 3).max(1)) as f32;
    if above_ink as f32 > inner_w * 0.6 && below_ink as f32 > inner_w * 0.6 {
        return None;
    }
    // Reject words/letters masquerading as a right-side swatch (a swatch is solid, chromatic, or has clean top+bottom frame)
    if !side_left {
        let rect_tmp = PxRect::from_edges(
            sx0 as f32,
            top_y as f32,
            (sx1 + 1) as f32,
            (bot_y + 1) as f32,
        );
        let sig_tmp = sample_signature(img, rect_tmp, paper_luma);
        if sig_tmp.ink_fraction < 0.22
            && sig_tmp.chroma < 12.0
            && sig_tmp.border_ink_fraction < 0.55
        {
            return None;
        }
    }

    let swatch_rect = PxRect::from_edges(
        sx0 as f32,
        top_y as f32,
        (sx1 + 1) as f32,
        (bot_y + 1) as f32,
    );
    let sig = sample_signature(img, swatch_rect, paper_luma);
    Some(LegendSwatch {
        index: 0,
        name: phrase.text.trim().to_owned(),
        word_ids: phrase.word_ids.clone(),
        swatch_bbox_px: swatch_rect,
        swatch_bbox_page_pts: transform.px_rect_to_page_pts(swatch_rect),
        label_bbox_px: pb,
        ink: sig,
    })
}

fn best_swatch_group(swatches: &[LegendSwatch], plot: PxRect) -> Vec<LegendSwatch> {
    if swatches.len() < 2 {
        return swatches.to_vec();
    }
    let mut best_group: Vec<LegendSwatch> = Vec::new();
    for seed in swatches {
        let group: Vec<LegendSwatch> = swatches
            .iter()
            .filter(|s| {
                let size_ok = (s.swatch_bbox_px.w - seed.swatch_bbox_px.w).abs()
                    <= seed.swatch_bbox_px.w * 0.30 + 6.0
                    && (s.swatch_bbox_px.h - seed.swatch_bbox_px.h).abs()
                        <= seed.swatch_bbox_px.h * 0.40 + 5.0;
                // Real legends align entries either in a column (stacked vertically) OR in a row (horizontal ncol)
                let col_aligned = (s.swatch_bbox_px.x - seed.swatch_bbox_px.x).abs() <= 45.0
                    && (s.swatch_bbox_px.y - seed.swatch_bbox_px.y).abs() <= plot.h * 0.65;
                let row_aligned = (s.swatch_bbox_px.cy() - seed.swatch_bbox_px.cy()).abs() <= 18.0
                    && (s.swatch_bbox_px.x - seed.swatch_bbox_px.x).abs() <= plot.w * 0.85;
                size_ok && (col_aligned || row_aligned)
            })
            .cloned()
            .collect();
        if group.len() > best_group.len() {
            best_group = group;
        }
    }
    best_group
}

/// Detect legend box and swatches (immediately left OR right of short text labels,
/// inside the plot or in external top/right/bottom margins).
pub(crate) fn discover_legend(
    img: &RgbImage,
    words: &[InputWord],
    plot: PxRect,
    paper_luma: f32,
    transform: &CropTransform,
) -> (Vec<LegendSwatch>, Option<PxRect>) {
    let (iw, ih) = (img.width() as i32, img.height() as i32);
    let ink_thresh = paper_luma * 0.72;

    let phrases = group_phrases(words);
    let mut left_swatches: Vec<LegendSwatch> = Vec::new();
    let mut right_swatches: Vec<LegendSwatch> = Vec::new();

    for phrase in &phrases {
        let text = phrase.text.trim();
        let is_year_label = text.len() == 4
            && text.chars().all(|c| c.is_ascii_digit())
            && text
                .parse::<u16>()
                .is_ok_and(|yr| (1900..=2100).contains(&yr));
        if text.is_empty()
            || text.len() > 36
            || (!is_year_label
                && (parse_numeric_token(text).is_some() || !text.chars().any(char::is_alphabetic)))
        {
            continue;
        }
        let pb = phrase.bbox;
        // Skip primary category row immediately below bottom axis, but allow external legends further below
        if pb.y > plot.bottom() + 4.0
            && pb.y < plot.bottom() + 45.0
            && pb.cx() > plot.x
            && pb.cx() < plot.right()
        {
            continue;
        }
        // Skip far-left y-axis tick/title margin
        if pb.right() < plot.x - 4.0 {
            continue;
        }
        // Exclude chart titles well above plot (either wide single title OR mid-title phrase flanked
        // by another title word on the same row, such as 'Yields — 2022 Tie Control (%)').
        if pb.bottom() < plot.y - 6.0 {
            let row_total_w: f32 = phrases
                .iter()
                .filter(|other| {
                    other.bbox.bottom() < plot.y - 6.0
                        && (other.bbox.cy() - pb.cy()).abs() <= pb.h.max(16.0)
                })
                .map(|other| other.bbox.w)
                .sum();
            let has_left_title_phrase = phrases.iter().any(|other| {
                other.bbox != pb
                    && other.bbox.bottom() < plot.y - 6.0
                    && (other.bbox.cy() - pb.cy()).abs() <= pb.h * 0.7
                    && other.bbox.right() < pb.x
                    && (pb.x - other.bbox.right()) <= 95.0
            });
            if pb.w > plot.w * 0.35 || row_total_w > plot.w * 0.48 || has_left_title_phrase {
                continue;
            }
        }

        if let Some(sw) = probe_legend_swatch(
            img, words, phrase, plot, true, ink_thresh, paper_luma, transform,
        ) {
            left_swatches.push(sw);
        }
        if let Some(sw) = probe_legend_swatch(
            img, words, phrase, plot, false, ink_thresh, paper_luma, transform,
        ) {
            right_swatches.push(sw);
        }
    }

    let left_group = best_swatch_group(&left_swatches, plot);
    let right_group = best_swatch_group(&right_swatches, plot);
    let mut swatches = if right_group.len() > left_group.len() {
        right_group
    } else {
        left_group
    };

    swatches.sort_by(|a, b| {
        a.swatch_bbox_px
            .y
            .total_cmp(&b.swatch_bbox_px.y)
            .then(a.swatch_bbox_px.x.total_cmp(&b.swatch_bbox_px.x))
    });
    for (i, s) in swatches.iter_mut().enumerate() {
        s.index = i;
    }

    // Compute enclosing legend box (padded by 16 px so legend frame border is masked out of plot!)
    let legend_box = if swatches.is_empty() {
        None
    } else {
        let union = swatches
            .iter()
            .map(|s| s.swatch_bbox_px.union(s.label_bbox_px))
            .reduce(|a, b| a.union(b))
            .unwrap();
        Some(PxRect::from_edges(
            (union.x - 16.0).max(0.0),
            (union.y - 16.0).max(0.0),
            (union.right() + 20.0).min(iw as f32),
            (union.bottom() + 16.0).min(ih as f32),
        ))
    };

    (swatches, legend_box)
}

#[inline]
pub(crate) fn is_chromatic(rgb: [u8; 3]) -> bool {
    let max_c = rgb[0].max(rgb[1]).max(rgb[2]);
    let min_c = rgb[0].min(rgb[1]).min(rgb[2]);
    max_c.saturating_sub(min_c) >= 24
}

#[derive(Debug, Clone)]
pub(crate) struct WordPhrase {
    pub text: String,
    pub bbox: PxRect,
    pub word_ids: Vec<u32>,
    pub word_indices: Vec<usize>,
}

/// Group adjacent words on the same horizontal row into phrases using a strict
/// gap threshold so neighboring category labels do not fuse.
pub(crate) fn group_phrases(words: &[InputWord]) -> Vec<WordPhrase> {
    let mut order: Vec<usize> = (0..words.len()).filter(|&i| !words[i].rotated).collect();
    order.sort_by(|&a, &b| {
        words[a]
            .bbox
            .cy()
            .total_cmp(&words[b].bbox.cy())
            .then(words[a].bbox.x.total_cmp(&words[b].bbox.x))
    });

    // Cluster into visual rows first
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for idx in order {
        let b = words[idx].bbox;
        if let Some(row) = rows.last_mut() {
            let anchor = words[row[0]].bbox;
            if (b.cy() - anchor.cy()).abs() <= 0.55 * anchor.h.max(b.h) {
                row.push(idx);
                continue;
            }
        }
        rows.push(vec![idx]);
    }

    let mut out = Vec::new();
    for mut row in rows {
        row.sort_by(|&a, &b| words[a].bbox.x.total_cmp(&words[b].bbox.x));
        let mut cur: Vec<usize> = Vec::new();
        for idx in row {
            if let Some(&prev) = cur.last() {
                let pb = words[prev].bbox;
                let nb = words[idx].bbox;
                let gap = nb.x - pb.right();
                let h = pb.h.max(nb.h);
                if gap <= 0.85 * h && gap >= -0.35 * h {
                    cur.push(idx);
                    continue;
                }
            }
            if !cur.is_empty() {
                out.push(make_phrase(words, &cur));
                cur.clear();
            }
            cur.push(idx);
        }
        if !cur.is_empty() {
            out.push(make_phrase(words, &cur));
        }
    }
    out
}

fn make_phrase(words: &[InputWord], indices: &[usize]) -> WordPhrase {
    let text = indices
        .iter()
        .map(|&i| words[i].text.trim())
        .collect::<Vec<_>>()
        .join(" ");
    let bbox = indices
        .iter()
        .map(|&i| words[i].bbox)
        .reduce(|a, b| a.union(b))
        .unwrap_or_default();
    let word_ids = indices.iter().filter_map(|&i| words[i].word_id).collect();
    WordPhrase {
        text,
        bbox,
        word_ids,
        word_indices: indices.to_vec(),
    }
}

/// Find the title above the plot area.
pub(crate) fn discover_title(words: &[InputWord], plot: PxRect) -> Option<String> {
    let phrases = group_phrases(words);
    phrases
        .into_iter()
        .filter(|p| {
            p.bbox.bottom() <= plot.y + 4.0
                && p.bbox.bottom() >= (plot.y - 180.0).max(0.0)
                && p.bbox.cx() >= plot.x - 40.0
                && p.bbox.cx() <= plot.right() + 40.0
                && p.text.chars().any(char::is_alphabetic)
                && parse_numeric_token(&p.text).is_none()
        })
        .max_by(|a, b| {
            // Prefer larger font height, then closer to horizontal center of plot
            let sa = a.bbox.h * 2.0 - (a.bbox.cx() - plot.cx()).abs() * 0.02;
            let sb = b.bbox.h * 2.0 - (b.bbox.cx() - plot.cx()).abs() * 0.02;
            sa.total_cmp(&sb)
        })
        .map(|p| p.text)
}

#[derive(Debug, Clone)]
pub(crate) struct DetectedBar {
    pub bbox: PxRect,
    /// Coordinate of the measured value end (top_y for positive vertical, bottom_y for negative/inverted, right_x for horizontal).
    pub value_end_px: f64,
    /// Coordinate of the bar's baseline end (for stacked bars, top of previous segment!).
    pub base_end_px: f64,
    /// Estimated edge localization half-width in pixels.
    pub edge_sigma_px: f64,
    /// Horizontal center (vertical bars) or vertical center (horizontal bars).
    pub slot_center_px: f32,
    pub ink: InkSignature,
    /// Stack layer index (0 = seated on baseline, 1 = stacked above layer 0, ...).
    pub stack_level: usize,
}

/// Measure vertical bars directly from pixel column/row occupancy profiles.
#[allow(clippy::too_many_arguments)]
fn detect_vertical_bars_direct(
    img: &RgbImage,
    plot: PxRect,
    baseline_y: f64,
    inverted: bool,
    has_negative: bool,
    paper_luma: f32,
    words: &[InputWord],
    legend_box: Option<PxRect>,
    grid_ys: &[f64],
) -> Vec<DetectedBar> {
    let (iw, ih) = (img.width() as i32, img.height() as i32);
    let ink_thresh = paper_luma * 0.78;
    let x_start = (plot.x.ceil() as i32 + 5).clamp(0, iw - 1);
    let x_end = (plot.right().floor() as i32 - 4).clamp(x_start + 1, iw);
    let y_top = (plot.y.ceil() as i32 + 3).clamp(0, ih - 1);
    let y_bot = (plot.bottom().floor() as i32 - 3).clamp(y_top + 1, ih);

    // Build exclusion mask for interior words (data labels / legend text) & legend box
    let mask_boxes: Vec<PxRect> = words
        .iter()
        .filter(|w| plot.contains_point(w.bbox.cx(), w.bbox.cy()))
        .map(|w| {
            PxRect::from_edges(
                w.bbox.x - 2.0,
                w.bbox.y - 2.0,
                w.bbox.right() + 2.0,
                w.bbox.bottom() + 2.0,
            )
        })
        .chain(legend_box)
        .collect();

    let is_masked = |x: i32, y: i32| -> bool {
        let (fx, fy) = (x as f32, y as f32);
        mask_boxes.iter().any(|m| m.contains_point(fx, fy))
    };
    let is_grid_row = |y: i32| -> bool { grid_ys.iter().any(|&gy| (y as f64 - gy).abs() <= 2.2) };
    let is_bar_pixel = |x: i32, y: i32| -> bool {
        if is_masked(x, y) {
            return false;
        }
        let p = img.get_pixel(x as u32, y as u32).0;
        rgb_to_luma(p[0], p[1], p[2]) < ink_thresh || is_chromatic(p)
    };

    // Direction(s) to scan outward from baseline_y:
    // Normal vertical: upward (dir = -1); Inverted: downward (dir = +1); Negative: BOTH (-1 and +1)!
    let dirs: Vec<i32> = if has_negative {
        vec![-1, 1]
    } else if inverted {
        vec![1]
    } else {
        vec![-1]
    };

    let base_i = baseline_y.round() as i32;
    let mut bars = Vec::new();

    for dir in dirs {
        // Step 1: Identify horizontal x-intervals that hold ink rising from the baseline!
        // Look at a band of 22 pixels just off the baseline (offset 4..26 px in `dir`).
        let mut col_score = vec![0usize; (x_end - x_start) as usize];
        for x in x_start..x_end {
            let mut hits = 0usize;
            for step in 4..28 {
                let y = base_i + dir * step;
                if y <= y_top || y >= y_bot {
                    break;
                }
                if !is_grid_row(y) && is_bar_pixel(x, y) {
                    hits += 1;
                }
            }
            col_score[(x - x_start) as usize] = hits;
        }

        // Because a hatched bar has periodic diagonal lines + vertical side borders,
        // interior columns have >= 3 hits out of 24 rows AND outer edges have continuous borders!
        // Bridge narrow 3-px gaps inside a bar, but split cleanly across inter-bar white gutters (>= 4 px).
        let mut raw_spans: Vec<(i32, i32)> = Vec::new();
        let mut i = 0usize;
        while i < col_score.len() {
            if col_score[i] < 2 {
                i += 1;
                continue;
            }
            let start = i;
            let mut end = i;
            let mut gap = 0usize;
            i += 1;
            while i < col_score.len() {
                if col_score[i] >= 2 {
                    end = i;
                    gap = 0;
                } else {
                    gap += 1;
                    if gap > 3 {
                        break;
                    }
                }
                i += 1;
            }
            let bx0 = x_start + start as i32;
            let bx1 = x_start + end as i32;
            if bx1 - bx0 + 1 >= 10 {
                raw_spans.push((bx0, bx1));
            }
        }

        // Split touching grouped bar spans (e.g. matplotlib `ax.bar(x-w/2)` + `ax.bar(x+w/2)` with 0-px gap)
        let mut split_spans: Vec<(i32, i32)> = Vec::new();
        for (bx0, bx1) in raw_spans {
            split_touching_bar_span_vertical(
                img,
                bx0,
                bx1,
                base_i,
                dir,
                y_top,
                y_bot,
                paper_luma,
                grid_ys,
                &mask_boxes,
                0,
                &mut split_spans,
            );
        }

        // Refine exact bar height for each horizontal span by marching row-by-row from baseline in `dir`
        for (bx0, bx1) in split_spans {
            let bw = (bx1 - bx0 + 1) as f32;
            let mut farthest = base_i;
            let mut empty_streak = 0usize;
            let mut y = base_i + dir * 3;
            while y >= y_top && y <= y_bot {
                // Skip thin horizontal gridline rows if only faint gray
                let mut dark_cols = 0usize;
                let mut left_edge = false;
                let mut right_edge = false;
                for x in bx0..=bx1 {
                    if is_bar_pixel(x, y) {
                        dark_cols += 1;
                        if x <= bx0 + 2 {
                            left_edge = true;
                        }
                        if x >= bx1 - 2 {
                            right_edge = true;
                        }
                    }
                }
                let frac = dark_cols as f32 / bw;
                let row_belongs = if is_grid_row(y) {
                    // On a gridline row, require strong bar ink OR vertical side borders
                    frac > 0.35 || (left_edge && right_edge)
                } else {
                    // For solid OR hatched OR hollow outlined bars: either >= 12% row ink or both vertical walls
                    frac >= 0.12 || (left_edge && right_edge)
                };
                if row_belongs {
                    farthest = y;
                    empty_streak = 0;
                } else {
                    empty_streak += 1;
                    // Stop cleanly before bridging across white space onto a nearby gridline
                    if empty_streak > 3 {
                        break;
                    }
                }
                y += dir;
            }

            let height_px = (farthest - base_i).abs();
            if height_px < 6 {
                continue;
            }

            // Refine bar top/bottom cap edge to sub-pixel precision via 1D vertical intensity transition
            let (refined_end, edge_sigma) =
                refine_bar_cap_y(img, bx0, bx1, farthest, dir, paper_luma);

            let (ry0, ry1) = if dir < 0 {
                (refined_end as f32, baseline_y as f32)
            } else {
                (baseline_y as f32, refined_end as f32)
            };

            // Check if this vertical bar is STACKED (contains a clean horizontal internal seam
            // separating two distinct ink/pattern regions!)
            let segments = split_stacked_bar_vertical(img, bx0, bx1, ry0, ry1, dir, paper_luma);
            if segments.len() >= 2 {
                for (level, (sy0, sy1)) in segments.into_iter().enumerate() {
                    let rect = PxRect::from_edges(bx0 as f32, sy0, (bx1 + 1) as f32, sy1);
                    let sig = sample_signature(img, rect, paper_luma);
                    let (v_end, b_end) = if dir < 0 {
                        (sy0 as f64, sy1 as f64)
                    } else {
                        (sy1 as f64, sy0 as f64)
                    };
                    bars.push(DetectedBar {
                        bbox: rect,
                        value_end_px: v_end,
                        base_end_px: b_end,
                        edge_sigma_px: edge_sigma.max(0.75),
                        slot_center_px: rect.cx(),
                        ink: sig,
                        stack_level: level,
                    });
                }
            } else {
                let rect = PxRect::from_edges(bx0 as f32, ry0, (bx1 + 1) as f32, ry1);
                let sig = sample_signature(img, rect, paper_luma);
                bars.push(DetectedBar {
                    bbox: rect,
                    value_end_px: refined_end,
                    base_end_px: baseline_y,
                    edge_sigma_px: edge_sigma,
                    slot_center_px: rect.cx(),
                    ink: sig,
                    stack_level: 0,
                });
            }
        }
    }

    bars
}

/// Recursively split touching grouped vertical bar spans (0-px gap between adjacent bars,
/// such as matplotlib `ax.bar(x - w/2, ...)` + `ax.bar(x + w/2, ...)`).
/// Splits only at an interior column with either:
/// - a crisp height step (`|h_left - h_right| >= 8 px`) accompanied by a dark vertical wall, OR
/// - a solid dark internal vertical border wall (`>= 75%` dark) dividing two halves whose
///   `InkSignature` differs by `>= 0.25` (handles equal-height touching bars with distinct fills/hatching).
#[allow(clippy::too_many_arguments)]
fn split_touching_bar_span_vertical(
    img: &RgbImage,
    bx0: i32,
    bx1: i32,
    base_i: i32,
    dir: i32,
    y_top: i32,
    y_bot: i32,
    paper_luma: f32,
    grid_ys: &[f64],
    mask_boxes: &[PxRect],
    depth: usize,
    out: &mut Vec<(i32, i32)>,
) {
    let bw = bx1 - bx0 + 1;
    if bw < 56 || depth >= 3 {
        out.push((bx0, bx1));
        return;
    }

    let ink_thresh = paper_luma * 0.78;
    let dark_wall_thresh = paper_luma * 0.65;
    let is_grid_row = |py: i32| grid_ys.iter().any(|&gy| (py as f64 - gy).abs() <= 2.2);

    // 1. Estimate per-column bar height (checking 3-px horizontal strip so hatched alleys stay connected,
    // while masking out printed data labels and legend boxes so text never creates false height steps!)
    let mut col_h = vec![0i32; bw as usize];
    for dx in 0..bw {
        let cx = bx0 + dx;
        let mut farthest = base_i;
        let mut empty_streak = 0usize;
        let mut y = base_i + dir * 3;
        while y >= y_top && y <= y_bot {
            let mut hit = false;
            for ox in -1..=1 {
                let xx = (cx + ox).clamp(bx0, bx1);
                if mask_boxes
                    .iter()
                    .any(|m| m.contains_point(xx as f32, y as f32))
                {
                    continue;
                }
                let p = img.get_pixel(xx as u32, y as u32).0;
                let l = rgb_to_luma(p[0], p[1], p[2]);
                let ok = if is_grid_row(y) {
                    is_chromatic(p) || l < paper_luma * 0.50
                } else {
                    is_chromatic(p) || l < ink_thresh
                };
                if ok {
                    hit = true;
                    break;
                }
            }
            if hit {
                farthest = y;
                empty_streak = 0;
            } else {
                empty_streak += 1;
                if empty_streak > 22 {
                    break;
                }
            }
            y += dir;
        }
        col_h[dx as usize] = (farthest - base_i).abs();
    }

    let median_slice = |s: &[i32]| -> i32 {
        let mut v = s.to_vec();
        v.sort_unstable();
        v[v.len() / 2]
    };

    // 2. Scan interior candidate split columns (>= 20 px from both ends)
    let mut best_split: Option<(i32, f32, bool)> = None;
    let margin = 20i32;
    for dx in margin..=(bw - margin) {
        let l_start = (dx - 12).max(2) as usize;
        let l_end = ((dx - 2).max(2) as usize).max(l_start + 1);
        let r_start = (dx + 2).min(bw - 2) as usize;
        let r_end = ((dx + 12).min(bw - 1) as usize).max(r_start + 1);
        let hl = median_slice(&col_h[l_start..l_end]);
        let hr = median_slice(&col_h[r_start..r_end]);
        let min_h = hl.min(hr);
        if min_h < 10 {
            continue;
        }
        // Require the height step (if any) to actually occur locally right across `dx`
        // rather than 7-10 px away!
        let local_hl = col_h[(dx - 2).max(0) as usize];
        let local_hr = col_h[(dx + 2).min(bw - 1) as usize];
        let local_h_diff = (local_hl - local_hr).abs();

        // Measure BOTH:
        // (a) vertical dark wall density along cx ± 1 over the shared overlap height [3..min_h-2]
        // (b) local color/luma step right across cx (3-px strip left [cx-4..=cx-2] vs right [cx+2..=cx+4])
        let cx = bx0 + dx;
        let mut wall_hits = 0usize;
        let mut wall_tot = 0usize;
        let mut l_rgb = [0.0f64; 3];
        let mut r_rgb = [0.0f64; 3];
        let mut c_luma_cols = [0.0f64; 3];
        let mut strip_n = 0usize;
        let check_h = (min_h - 3).max(4);
        let step_stride = (check_h / 40).max(1);
        let mut step = 3;
        while step <= check_h {
            let py = (base_i + dir * step).clamp(y_top, y_bot);
            wall_tot += 1;
            let mut dark = false;
            for (oi, ox) in [-1i32, 0, 1].into_iter().enumerate() {
                let xx = (cx + ox).clamp(bx0, bx1);
                let p = img.get_pixel(xx as u32, py as u32).0;
                let lu = rgb_to_luma(p[0], p[1], p[2]);
                c_luma_cols[oi] += lu as f64;
                if lu < dark_wall_thresh {
                    dark = true;
                }
            }
            if dark {
                wall_hits += 1;
            }
            for ox in 2..=4 {
                let pl = img.get_pixel((cx - ox).clamp(bx0, bx1) as u32, py as u32).0;
                let pr = img.get_pixel((cx + ox).clamp(bx0, bx1) as u32, py as u32).0;
                for ch in 0..3 {
                    l_rgb[ch] += pl[ch] as f64;
                    r_rgb[ch] += pr[ch] as f64;
                }
                strip_n += 1;
            }
            step += step_stride;
        }
        let wall_frac = wall_hits as f32 / wall_tot.max(1) as f32;
        let inv_strip = 1.0 / strip_n.max(1) as f64;
        let l_lab = crate::ink::rgb_to_lab([
            (l_rgb[0] * inv_strip) as f32,
            (l_rgb[1] * inv_strip) as f32,
            (l_rgb[2] * inv_strip) as f32,
        ]);
        let r_lab = crate::ink::rgb_to_lab([
            (r_rgb[0] * inv_strip) as f32,
            (r_rgb[1] * inv_strip) as f32,
            (r_rgb[2] * inv_strip) as f32,
        ]);
        let local_lab_jump = ((l_lab[0] - r_lab[0]).powi(2)
            + (l_lab[1] - r_lab[1]).powi(2)
            + (l_lab[2] - r_lab[2]).powi(2))
        .sqrt();
        let inv_c = 1.0 / wall_tot.max(1) as f64;
        let c_luma = c_luma_cols
            .iter()
            .map(|&v| (v * inv_c) as f32)
            .fold(f32::INFINITY, f32::min);
        let side_min_luma = rgb_to_luma(
            (l_rgb[0] * inv_strip) as u8,
            (l_rgb[1] * inv_strip) as u8,
            (l_rgb[2] * inv_strip) as u8,
        )
        .min(rgb_to_luma(
            (r_rgb[0] * inv_strip) as u8,
            (r_rgb[1] * inv_strip) as u8,
            (r_rgb[2] * inv_strip) as u8,
        ));
        // A true drawn vertical border wall is noticeably darker than the bar fills flanking it.
        let true_border_wall = wall_frac >= 0.78 && c_luma + 18.0 < side_min_luma;

        let h_diff = (hl - hr).abs();

        // Case A: crisp local height step (>= 8 px) right across `dx`, with stable plateaus on both sides
        let left_iqr = (col_h[l_start..l_end].iter().max().unwrap_or(&0)
            - col_h[l_start..l_end].iter().min().unwrap_or(&0))
        .abs();
        let right_iqr = (col_h[r_start..r_end].iter().max().unwrap_or(&0)
            - col_h[r_start..r_end].iter().min().unwrap_or(&0))
        .abs();
        let height_step_ok = h_diff >= 8
            && local_h_diff >= 6
            && left_iqr <= 10
            && right_iqr <= 10
            && (wall_frac >= 0.45 || local_lab_jump >= 16.0);

        // Case B: true dark internal border wall OR sharp local color transition dividing two distinct fills
        let mut ink_sep = 0.0f32;
        let wall_sep_ok = if (true_border_wall || local_lab_jump >= 18.0) && min_h >= 22 {
            let (ly0, ly1) = if dir < 0 {
                ((base_i - hl) as f32, base_i as f32)
            } else {
                (base_i as f32, (base_i + hl) as f32)
            };
            let (ry0, ry1) = if dir < 0 {
                ((base_i - hr) as f32, base_i as f32)
            } else {
                (base_i as f32, (base_i + hr) as f32)
            };
            let l_rect = PxRect::from_edges(bx0 as f32, ly0, (cx - 1) as f32, ly1);
            let r_rect = PxRect::from_edges((cx + 1) as f32, ry0, (bx1 + 1) as f32, ry1);
            let ls = sample_signature(img, l_rect, paper_luma);
            let rs = sample_signature(img, r_rect, paper_luma);
            ink_sep = signature_delta(&ls, &rs).combined;
            ink_sep >= 0.28
        } else {
            false
        };

        let side_max_luma = rgb_to_luma(
            (l_rgb[0] * inv_strip) as u8,
            (l_rgb[1] * inv_strip) as u8,
            (l_rgb[2] * inv_strip) as u8,
        )
        .max(rgb_to_luma(
            (r_rgb[0] * inv_strip) as u8,
            (r_rgb[1] * inv_strip) as u8,
            (r_rgb[2] * inv_strip) as u8,
        ));
        let keep_wall_here = true_border_wall
            || (wall_frac >= 0.72
                && c_luma < paper_luma * 0.45
                && side_max_luma > paper_luma * 0.65);

        if height_step_ok || wall_sep_ok {
            let score = (local_h_diff as f32 * 0.08)
                + (local_lab_jump * 0.12)
                + if true_border_wall { 2.0 } else { 0.0 }
                + ink_sep * 2.5;
            if best_split.is_none_or(|(_, bs, _)| score > bs) {
                best_split = Some((cx, score, keep_wall_here));
            }
        }
    }

    if let Some((sx, _, keep_wall)) = best_split {
        let (left_end, right_start) = if keep_wall {
            // Snap to the exact darkest border-wall column in [sx-2..=sx+2] so both framed/hatched
            // bars retain their shared vertical border wall when marching past gridlines!
            let mut wall_x = sx;
            let mut best_luma = f32::INFINITY;
            for cand_x in (sx - 2).max(bx0)..=(sx + 2).min(bx1) {
                let mut sum = 0.0f32;
                let mut n = 0usize;
                for step in (4..=40).step_by(3) {
                    let py = (base_i + dir * step).clamp(y_top, y_bot);
                    let p = img.get_pixel(cand_x as u32, py as u32).0;
                    sum += rgb_to_luma(p[0], p[1], p[2]);
                    n += 1;
                }
                let mean = sum / n.max(1) as f32;
                if mean < best_luma {
                    best_luma = mean;
                    wall_x = cand_x;
                }
            }
            ((wall_x + 1).min(bx1), (wall_x - 1).max(bx0))
        } else {
            ((sx - 1).max(bx0), (sx + 1).min(bx1))
        };
        split_touching_bar_span_vertical(
            img,
            bx0,
            left_end,
            base_i,
            dir,
            y_top,
            y_bot,
            paper_luma,
            grid_ys,
            mask_boxes,
            depth + 1,
            out,
        );
        split_touching_bar_span_vertical(
            img,
            right_start,
            bx1,
            base_i,
            dir,
            y_top,
            y_bot,
            paper_luma,
            grid_ys,
            mask_boxes,
            depth + 1,
            out,
        );
    } else {
        out.push((bx0, bx1));
    }
}

/// Detect internal horizontal seam inside a stacked vertical bar where ink/pattern changes abruptly.
fn split_stacked_bar_vertical(
    img: &RgbImage,
    bx0: i32,
    bx1: i32,
    ry0: f32,
    ry1: f32,
    dir: i32,
    paper_luma: f32,
) -> Vec<(f32, f32)> {
    let h = ry1 - ry0;
    if h < 64.0 || dir > 0 {
        return vec![(ry0, ry1)];
    }
    let ink_thresh = paper_luma * 0.72;
    let bw = (bx1 - bx0 + 1).max(1);
    let y0 = ry0.round() as i32;
    let y1 = ry1.round() as i32;

    // Require >= 26 px on both sides and a genuine density or color step across 26-px windows
    let mut best_split: Option<(i32, f32)> = None;
    for y in (y0 + 26)..=(y1 - 26) {
        let mut row_dark = 0;
        for x in (bx0 + 2)..=(bx1 - 2).max(bx0 + 2) {
            let p = img.get_pixel(x as u32, y as u32).0;
            if rgb_to_luma(p[0], p[1], p[2]) < ink_thresh {
                row_dark += 1;
            }
        }
        let is_border = row_dark as f32 >= (bw as f32 - 4.0) * 0.80;
        if !is_border && y % 4 != 0 {
            continue;
        }
        let above = PxRect::from_edges(
            bx0 as f32,
            (y - 26).max(y0) as f32,
            (bx1 + 1) as f32,
            y as f32,
        );
        let below = PxRect::from_edges(
            bx0 as f32,
            y as f32,
            (bx1 + 1) as f32,
            (y + 26).min(y1) as f32,
        );
        let sa = sample_signature(img, above, paper_luma);
        let sb = sample_signature(img, below, paper_luma);
        let d = signature_delta(&sa, &sb);
        // Reject hatching-phase ripples: require real fill-density OR color jump
        if d.combined > 0.44 && (d.density > 0.30 || d.color > 0.45) {
            let score = d.combined + if is_border { 0.12 } else { 0.0 };
            if best_split.is_none_or(|(_, s)| score > s) {
                best_split = Some((y, score));
            }
        }
    }

    if let Some((split_y, _)) = best_split {
        // Order bottom-to-top (stack_level 0 = seated on baseline, stack_level 1 = above)
        vec![(split_y as f32, ry1), (ry0, split_y as f32)]
    } else {
        vec![(ry0, ry1)]
    }
}

/// Sub-pixel refinement of a vertical bar's cap (top or bottom edge) from the 1D
/// averaged luma profile across the bar's interior width.
fn refine_bar_cap_y(
    img: &RgbImage,
    bx0: i32,
    bx1: i32,
    approx_y: i32,
    dir: i32,
    paper_luma: f32,
) -> (f64, f64) {
    let ih = img.height() as i32;
    let ix0 = bx0 + 2;
    let ix1 = (bx1 - 2).max(ix0);
    let mut profile: Vec<(i32, f64)> = Vec::new();
    for dy in -5..=5 {
        let y = (approx_y + dy).clamp(0, ih - 1);
        let mut dark = 0.0f64;
        let mut cnt = 0.0f64;
        for x in ix0..=ix1 {
            let p = img.get_pixel(x as u32, y as u32).0;
            let l = rgb_to_luma(p[0], p[1], p[2]);
            let strength = ((paper_luma - l).max(0.0) / paper_luma.max(1.0)) as f64;
            dark += strength.max(if is_chromatic(p) { 0.5 } else { 0.0 });
            cnt += 1.0;
        }
        profile.push((y, dark / cnt.max(1.0)));
    }
    // Look for the outermost row with strong cap stroke or transition
    let max_d = profile.iter().map(|p| p.1).fold(0.0f64, f64::max);
    if max_d < 0.08 {
        return (approx_y as f64, 1.5);
    }
    let thresh = max_d * 0.45;
    let mut edge_y = approx_y as f64;
    if dir < 0 {
        // Scanning downward from top of window to find first crossing >= thresh
        for w in profile.windows(2) {
            if w[0].1 < thresh && w[1].1 >= thresh {
                let frac = (thresh - w[0].1) / (w[1].1 - w[0].1).max(1e-6);
                edge_y = w[0].0 as f64 + frac;
                break;
            }
        }
    } else {
        for w in profile.windows(2).rev() {
            if w[1].1 < thresh && w[0].1 >= thresh {
                let frac = (thresh - w[1].1) / (w[0].1 - w[1].1).max(1e-6);
                edge_y = w[1].0 as f64 - frac;
                break;
            }
        }
    }
    let trans_rows = profile
        .iter()
        .filter(|p| p.1 >= max_d * 0.2 && p.1 <= max_d * 0.85)
        .count();
    let sigma = (0.5 * trans_rows.max(1) as f64).clamp(0.5, 2.5);
    (edge_y, sigma)
}

/// Measure horizontal bars directly from pixel row/column occupancy profiles.
fn detect_horizontal_bars_direct(
    img: &RgbImage,
    plot: PxRect,
    baseline_x: f64,
    paper_luma: f32,
    words: &[InputWord],
    legend_box: Option<PxRect>,
) -> Vec<DetectedBar> {
    let (iw, ih) = (img.width() as i32, img.height() as i32);
    let ink_thresh = paper_luma * 0.78;
    let y_start = (plot.y.ceil() as i32 + 4).clamp(0, ih - 1);
    let y_end = (plot.bottom().floor() as i32 - 4).clamp(y_start + 1, ih);
    let x_right = (plot.right().floor() as i32 - 3).clamp(0, iw - 1);
    let base_i = baseline_x.round() as i32;

    let mask_boxes: Vec<PxRect> = words
        .iter()
        .filter(|w| plot.contains_point(w.bbox.cx(), w.bbox.cy()))
        .map(|w| w.bbox)
        .chain(legend_box)
        .collect();
    let is_bar_pixel = |x: i32, y: i32| -> bool {
        let (fx, fy) = (x as f32, y as f32);
        if mask_boxes.iter().any(|m| m.contains_point(fx, fy)) {
            return false;
        }
        let p = img.get_pixel(x as u32, y as u32).0;
        rgb_to_luma(p[0], p[1], p[2]) < ink_thresh || is_chromatic(p)
    };

    let mut row_score = vec![0usize; (y_end - y_start) as usize];
    for y in y_start..y_end {
        let mut hits = 0usize;
        for step in 4..28 {
            let x = base_i + step;
            if x >= x_right {
                break;
            }
            if is_bar_pixel(x, y) {
                hits += 1;
            }
        }
        row_score[(y - y_start) as usize] = hits;
    }

    let mut spans = Vec::new();
    let mut i = 0usize;
    while i < row_score.len() {
        if row_score[i] < 2 {
            i += 1;
            continue;
        }
        let start = i;
        let mut end = i;
        let mut gap = 0usize;
        i += 1;
        while i < row_score.len() {
            if row_score[i] >= 2 {
                end = i;
                gap = 0;
            } else {
                gap += 1;
                if gap > 3 {
                    break;
                }
            }
            i += 1;
        }
        let by0 = y_start + start as i32;
        let by1 = y_start + end as i32;
        if by1 - by0 + 1 >= 10 {
            spans.push((by0, by1));
        }
    }

    let mut bars = Vec::new();
    for (by0, by1) in spans {
        let bh = (by1 - by0 + 1) as f32;
        let mut farthest = base_i;
        let mut empty = 0usize;
        for x in (base_i + 3)..=x_right {
            let mut dark_rows = 0usize;
            for y in by0..=by1 {
                if is_bar_pixel(x, y) {
                    dark_rows += 1;
                }
            }
            if dark_rows as f32 / bh >= 0.14 {
                farthest = x;
                empty = 0;
            } else {
                empty += 1;
                if empty > 6 {
                    break;
                }
            }
        }
        if farthest - base_i < 6 {
            continue;
        }
        let rect = PxRect::from_edges(
            baseline_x as f32,
            by0 as f32,
            (farthest + 1) as f32,
            (by1 + 1) as f32,
        );
        let sig = sample_signature(img, rect, paper_luma);
        bars.push(DetectedBar {
            bbox: rect,
            value_end_px: farthest as f64 + 0.5,
            base_end_px: baseline_x,
            edge_sigma_px: 0.8,
            slot_center_px: rect.cy(),
            ink: sig,
            stack_level: 0,
        });
    }
    bars
}

/// Extract category labels along the category axis (bottom/top for vertical charts, left for horizontal).
pub(crate) fn extract_categories(
    words: &[InputWord],
    plot: PxRect,
    horizontal: bool,
    inverted: bool,
    transform: &CropTransform,
) -> Vec<RecoveredCategory> {
    let phrases = group_phrases(words);
    if horizontal {
        // Categories lie to the left of plot.x, vertically aligned with the plot
        let mut cats: Vec<RecoveredCategory> = phrases
            .into_iter()
            .filter(|p| {
                p.bbox.right() <= plot.x + 6.0
                    && p.bbox.right() >= plot.x - 220.0
                    && p.bbox.cy() >= plot.y - 8.0
                    && p.bbox.cy() <= plot.bottom() + 8.0
                    && parse_numeric_token(&p.text).is_none()
                    && p.text.chars().any(char::is_alphabetic)
            })
            .map(|p| RecoveredCategory {
                index: 0,
                text: p.text,
                word_ids: p.word_ids,
                bbox_px: p.bbox,
                bbox_page_pts: transform.px_rect_to_page_pts(p.bbox),
                center_px: p.bbox.cy(),
            })
            .collect();
        cats.sort_by(|a, b| a.center_px.total_cmp(&b.center_px));
        for (i, c) in cats.iter_mut().enumerate() {
            c.index = i;
        }
        return cats;
    }

    // Vertical chart: categories sit just below plot.bottom() (or just above plot.y if inverted!)
    let mut row_phrases: Vec<WordPhrase> = phrases
        .into_iter()
        .filter(|p| {
            let x_ok = p.bbox.cx() >= plot.x - 16.0 && p.bbox.cx() <= plot.right() + 16.0;
            let y_ok = if inverted {
                p.bbox.bottom() <= plot.y + 8.0 && p.bbox.bottom() >= plot.y - 60.0
            } else {
                p.bbox.y >= plot.bottom() - 8.0 && p.bbox.y <= plot.bottom() + 75.0
            };
            x_ok && y_ok && !p.text.trim().is_empty()
        })
        .collect();

    if row_phrases.is_empty() {
        return Vec::new();
    }

    // Group into top-most category row + optional wrapped second line directly underneath each column!
    row_phrases.sort_by(|a, b| {
        a.bbox
            .y
            .total_cmp(&b.bbox.y)
            .then(a.bbox.x.total_cmp(&b.bbox.x))
    });
    let anchor_y = if inverted {
        row_phrases.last().unwrap().bbox.cy()
    } else {
        row_phrases.first().unwrap().bbox.cy()
    };
    let line_h = row_phrases.first().unwrap().bbox.h.max(14.0);

    let (mut primary, secondary): (Vec<WordPhrase>, Vec<WordPhrase>) = row_phrases
        .into_iter()
        .partition(|p| (p.bbox.cy() - anchor_y).abs() <= line_h * 0.8);

    primary.sort_by(|a, b| a.bbox.cx().total_cmp(&b.bbox.cx()));

    // Attach wrapped second-line words only if aligned directly below a single primary category
    let mut cats: Vec<RecoveredCategory> = Vec::new();
    for p in primary {
        let mut text = p.text;
        let mut bbox = p.bbox;
        let mut word_ids = p.word_ids;
        if !inverted {
            for s in &secondary {
                let dy = s.bbox.y - bbox.bottom();
                if dy >= -2.0
                    && dy <= line_h * 1.4
                    && (s.bbox.cx() - bbox.cx()).abs() <= bbox.w.max(line_h * 2.0) * 0.65
                {
                    text.push(' ');
                    text.push_str(s.text.trim());
                    bbox = bbox.union(s.bbox);
                    word_ids.extend_from_slice(&s.word_ids);
                }
            }
        }
        cats.push(RecoveredCategory {
            index: 0,
            text,
            word_ids,
            bbox_px: bbox,
            bbox_page_pts: transform.px_rect_to_page_pts(bbox),
            center_px: bbox.cx(),
        });
    }
    for (i, c) in cats.iter_mut().enumerate() {
        c.index = i;
    }
    cats
}

/// General, domain-free sequential-axis OCR consistency normalization.
///
/// When `n >= 3` category labels lie along a sequential axis and at least `n - 1`
/// labels parse as `<prefix><int>` sharing an identical prefix and unit arithmetic
/// step (`k_i = k_0 + i`), check the remaining 1 label: if it shares `<prefix>`
/// and its suffix matches the expected missing integer up to a single standard OCR
/// digit-confusable glyph (`l`/`I`/`|`/`!` -> `1`, `O`/`D` -> `0`, `S` -> `5`,
/// `B` -> `8`, `Z` -> `2`), repair the label and record an explicit warning with
/// the original OCR token.
pub(crate) fn normalize_sequential_categories(
    cats: &mut [RecoveredCategory],
    warnings: &mut Vec<String>,
) {
    if cats.len() < 3 {
        return;
    }
    let split_prefix_num = |s: &str| -> Option<(String, i64)> {
        let trimmed = s.trim();
        let digit_start = trimmed.find(|c: char| c.is_ascii_digit())?;
        let prefix = &trimmed[..digit_start];
        let num_str = &trimmed[digit_start..];
        if !num_str.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let val = num_str.parse::<i64>().ok()?;
        Some((prefix.to_owned(), val))
    };

    let parsed: Vec<Option<(String, i64)>> =
        cats.iter().map(|c| split_prefix_num(&c.text)).collect();
    let valid_indices: Vec<usize> = parsed
        .iter()
        .enumerate()
        .filter_map(|(i, p)| p.as_ref().map(|_| i))
        .collect();
    // Require exactly n - 1 clean sequential labels (at least 2 peers)
    if valid_indices.len() + 1 != cats.len() {
        return;
    }
    let first_idx = valid_indices[0];
    let (prefix, first_val) = parsed[first_idx].as_ref().unwrap();
    let k0 = first_val - first_idx as i64;
    // Verify EVERY valid peer shares identical prefix and exact arithmetic progression k0 + i
    let all_consistent = valid_indices.iter().all(|&i| {
        let (p, v) = parsed[i].as_ref().unwrap();
        p == prefix && *v == k0 + i as i64
    });
    if !all_consistent {
        return;
    }

    let Some(bad_idx) = (0..cats.len()).find(|i| parsed[*i].is_none()) else {
        return;
    };
    let raw = cats[bad_idx].text.trim().to_owned();
    let Some(raw_suffix) = raw.strip_prefix(prefix.as_str()) else {
        return;
    };
    let expected_num = k0 + bad_idx as i64;
    if expected_num < 0 {
        return;
    }
    let expected_str = expected_num.to_string();
    if raw_suffix.chars().count() != expected_str.chars().count() {
        return;
    }

    let is_ocr_digit_confusable = |got: char, want: char| -> bool {
        got == want
            || matches!(
                (got, want),
                ('l' | 'I' | '|' | '!' | 'i', '1')
                    | ('O' | 'o' | 'D', '0')
                    | ('S' | 's', '5')
                    | ('B', '8')
                    | ('Z' | 'z', '2')
                    | ('g' | 'q', '9')
            )
    };

    let mut diffs = 0usize;
    for (gc, wc) in raw_suffix.chars().zip(expected_str.chars()) {
        if !is_ocr_digit_confusable(gc, wc) {
            return;
        }
        if gc != wc {
            diffs += 1;
        }
    }
    if diffs == 1 {
        let repaired = format!("{prefix}{expected_str}");
        warnings.push(format!(
            "Category {bad_idx} OCR token '{raw}' normalized to '{repaired}' by sequential axis consistency"
        ));
        cats[bad_idx].text = repaired;
    }
}

/// Assemble categories, series slots, missing/zero states, printed data labels,
/// conflicts, and legend ink matching into a `RecoveredChart`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn assemble_bar_chart(
    reader_name: &str,
    img: &RgbImage,
    words: &[InputWord],
    plot: PxRect,
    kind: ChartKind,
    baseline_px: f64,
    baseline_val: f64,
    axes: Vec<AxisCalibration>,
    categories: Vec<RecoveredCategory>,
    legend: Vec<LegendSwatch>,
    bars: Vec<DetectedBar>,
    title: Option<String>,
    transform: CropTransform,
    paper_luma: f32,
    use_texture: bool,
) -> Option<RecoveredChart> {
    if bars.len() < 2 || axes.is_empty() {
        return None;
    }

    // Impostor guard: bars must show genuine value variation (rejects uniform table shading)
    let heights: Vec<f64> = bars
        .iter()
        .map(|b| (b.value_end_px - b.base_end_px).abs())
        .collect();
    let min_h = heights.iter().copied().fold(f64::INFINITY, f64::min);
    let max_h = heights.iter().copied().fold(0.0f64, f64::max);
    let axis_span_px = match kind {
        ChartKind::HorizontalBar => plot.w as f64,
        _ => plot.h as f64,
    };
    if max_h - min_h < axis_span_px * 0.04 {
        return None;
    }

    // Synthesize categories from bar clusters if OCR missed category text
    let mut cats = if categories.is_empty() {
        synthesize_categories_from_bars(&bars, kind, &transform)
    } else {
        categories
    };
    if cats.is_empty() {
        return None;
    }
    let mut warnings = Vec::new();
    normalize_sequential_categories(&mut cats, &mut warnings);

    // Assign each detected bar to its nearest category center
    let cat_pitch = if cats.len() >= 2 {
        (cats.last().unwrap().center_px - cats.first().unwrap().center_px) / (cats.len() - 1) as f32
    } else {
        match kind {
            ChartKind::HorizontalBar => plot.h,
            _ => plot.w,
        }
    };

    let mut per_cat: Vec<Vec<DetectedBar>> = vec![Vec::new(); cats.len()];
    for b in bars {
        if let Some((best_c, _)) = cats
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, c)| {
                (a.center_px - b.slot_center_px)
                    .abs()
                    .total_cmp(&(c.center_px - b.slot_center_px).abs())
            })
            .filter(|(_, c)| (c.center_px - b.slot_center_px).abs() <= cat_pitch * 0.55)
        {
            per_cat[best_c].push(b);
        }
    }

    // Only classify as stacked when categories have 1 column (all level-0 bars share one x)
    // AND at least half the categories have a genuine level-1 stacked segment!
    let cats_with_level1 = per_cat
        .iter()
        .filter(|v| v.iter().any(|b| b.stack_level > 0))
        .count();
    let has_multi_col_in_cat = per_cat
        .iter()
        .any(|v| v.iter().filter(|b| b.stack_level == 0).count() >= 2);
    let is_stacked = kind == ChartKind::StackedBar
        || (!has_multi_col_in_cat && cats_with_level1 * 2 >= cats.len().max(1));
    let kind = if is_stacked {
        ChartKind::StackedBar
    } else {
        kind
    };

    // Determine number of series slots `k`
    let k = if is_stacked {
        per_cat
            .iter()
            .map(|v| v.iter().map(|b| b.stack_level + 1).max().unwrap_or(0))
            .max()
            .unwrap_or(1)
    } else {
        let max_in_cat = per_cat
            .iter()
            .map(|v| v.iter().filter(|b| b.stack_level == 0).count())
            .max()
            .unwrap_or(1);
        max_in_cat.max(legend.len().min(max_in_cat.max(1)))
    };

    // Determine canonical sub-slot offsets inside a category group (e.g. left bar vs right bar)
    let mut slot_offsets = vec![0.0f32; k];
    if !is_stacked && k >= 2 {
        let mut accum = vec![Vec::<f32>::new(); k];
        for (c_idx, c_bars) in per_cat.iter_mut().enumerate() {
            c_bars.sort_by(|a, b| a.slot_center_px.total_cmp(&b.slot_center_px));
            if c_bars.len() == k {
                let cc = cats[c_idx].center_px;
                for (s, b) in c_bars.iter().enumerate() {
                    accum[s].push(b.slot_center_px - cc);
                }
            }
        }
        for s in 0..k {
            if !accum[s].is_empty() {
                accum[s].sort_by(f32::total_cmp);
                slot_offsets[s] = accum[s][accum[s].len() / 2];
            } else {
                // Spread evenly across half category pitch
                let span = cat_pitch * 0.45;
                slot_offsets[s] = -0.5 * span + span * (s as f32 / (k - 1).max(1) as f32);
            }
        }
    }

    // Map each bar in each category to its exact series slot (handling missing bars!)
    let mut grid: Vec<Vec<Option<DetectedBar>>> = vec![vec![None; cats.len()]; k];
    for (c_idx, mut c_bars) in per_cat.into_iter().enumerate() {
        if is_stacked {
            for b in c_bars {
                let lvl = b.stack_level;
                if lvl < k {
                    grid[lvl][c_idx] = Some(b);
                }
            }
        } else if k == 1 {
            c_bars.sort_by(|a, b| a.slot_center_px.total_cmp(&b.slot_center_px));
            grid[0][c_idx] = c_bars.into_iter().next();
        } else if c_bars.len() == k {
            c_bars.sort_by(|a, b| a.slot_center_px.total_cmp(&b.slot_center_px));
            for (s, b) in c_bars.into_iter().enumerate() {
                grid[s][c_idx] = Some(b);
            }
        } else {
            // Partial category (has a missing or genuine-zero bar!): place each present bar into its nearest sub-slot offset!
            let cc = cats[c_idx].center_px;
            for b in c_bars {
                let rel = b.slot_center_px - cc;
                if let Some((best_s, _)) = slot_offsets
                    .iter()
                    .enumerate()
                    .filter(|(s, _)| grid[*s][c_idx].is_none())
                    .min_by(|(_, a), (_, o)| (*a - rel).abs().total_cmp(&(*o - rel).abs()))
                {
                    grid[best_s][c_idx] = Some(b);
                }
            }
        }
    }

    // Compute per-series cluster ink signatures and match to legend swatches!
    let mut cluster_sigs: Vec<InkSignature> = Vec::with_capacity(k);
    let mut per_bar_sigs: Vec<(usize, InkSignature)> = Vec::new();
    for (s, row) in grid.iter().enumerate().take(k) {
        let sigs: Vec<InkSignature> = row.iter().flatten().map(|b| b.ink.clone()).collect();
        for sig in &sigs {
            per_bar_sigs.push((s, sig.clone()));
        }
        cluster_sigs.push(mean_signature(&sigs));
    }

    let swatch_names: Vec<String> = legend.iter().map(|l| l.name.clone()).collect();
    let swatch_sigs: Vec<InkSignature> = legend.iter().map(|l| l.ink.clone()).collect();

    let (assignment, separability) = if legend.len() >= 2 && k >= 2 {
        match_series_to_legend_with_texture(
            &cluster_sigs,
            &swatch_names,
            &swatch_sigs,
            &per_bar_sigs,
            use_texture,
        )
    } else if legend.len() == 1 && k == 1 {
        (
            vec![Some(0)],
            SwatchSeparability {
                distinguishable: true,
                min_swatch_distance: 1.0,
                swatch_threshold: crate::ink::SWATCH_SEP_FLOOR,
                median_mark_margin: 1.0,
                min_mark_margin: 1.0,
                mark_margin_threshold: crate::ink::MARK_MARGIN_FLOOR,
                bar_cluster_distance: 1.0,
                pairs: Vec::new(),
                abstention_reason: None,
            },
        )
    } else {
        (
            vec![None; k],
            SwatchSeparability {
                distinguishable: true,
                min_swatch_distance: 1.0,
                swatch_threshold: crate::ink::SWATCH_SEP_FLOOR,
                median_mark_margin: 1.0,
                min_mark_margin: 1.0,
                mark_margin_threshold: crate::ink::MARK_MARGIN_FLOOR,
                bar_cluster_distance: 1.0,
                pairs: Vec::new(),
                abstention_reason: None,
            },
        )
    };

    let series_assignment_status = if k == 1 && legend.is_empty() {
        "single_series".to_owned()
    } else if !separability.distinguishable {
        "ambiguous".to_owned()
    } else if assignment.iter().all(Option::is_some) {
        "resolved".to_owned()
    } else {
        "unresolved".to_owned()
    };

    // Collect numeric words inside the plot area (potential printed data labels or explicit "0" markers!)
    let mut tick_word_boxes: Vec<PxRect> = axes
        .iter()
        .flat_map(|a| a.ticks.iter().map(|t| t.label_bbox))
        .collect();
    for l in &legend {
        tick_word_boxes.push(l.label_bbox_px);
    }
    let data_label_words: Vec<&InputWord> = words
        .iter()
        .filter(|w| {
            parse_numeric_token(&w.text).is_some()
                && plot.contains_point(w.bbox.cx(), w.bbox.cy())
                && !tick_word_boxes.iter().any(|tb| tb.iou(w.bbox) > 0.3)
        })
        .collect();

    // Primary axis and optional secondary axis (for dual-axis charts)
    let primary_axis = &axes[0];
    let secondary_axis = axes.iter().find(|a| a.side == "y2");

    if let Some(reason) = &separability.abstention_reason {
        warnings.push(reason.clone());
    }

    // Pre-compute series names & name_status before global dual-axis ownership resolution
    let mut series_meta: Vec<(Option<String>, SeriesNameStatus, Option<usize>)> =
        Vec::with_capacity(k);
    for &swatch_idx in assignment.iter().take(k) {
        let (name, name_status) = match swatch_idx {
            Some(idx) => (
                Some(legend[idx].name.clone()),
                SeriesNameStatus::MatchedLegend,
            ),
            None if !separability.distinguishable => (None, SeriesNameStatus::Ambiguous),
            None => (
                if k == 1 {
                    Some("Series 1".to_owned())
                } else {
                    None
                },
                if k == 1 {
                    SeriesNameStatus::SingleUnnamed
                } else {
                    SeriesNameStatus::Ambiguous
                },
            ),
        };
        series_meta.push((name, name_status, swatch_idx));
    }

    // Resolve dual-axis series ownership globally from physical/textual evidence
    // (axis titles/ticks word & unit overlap, axis color affinity, and printed data-label fit)
    // with ZERO positional slot bias. If the picture leaves ownership undecidable, preserve
    // explicit doubt (`axis_assignment_status = "ambiguous"`) rather than guessing.
    let (axis_assignment_status, series_axes): (String, Vec<Option<&AxisCalibration>>) =
        if let Some(ax2) = secondary_axis {
            let names: Vec<Option<&str>> =
                series_meta.iter().map(|(n, _, _)| n.as_deref()).collect();
            let resolved = resolve_dual_axis_ownership(
                img,
                words,
                plot,
                primary_axis,
                ax2,
                &names,
                &cluster_sigs,
                &grid,
                &data_label_words,
                kind,
                &transform,
                paper_luma,
            );
            match resolved {
                Some(choices) => {
                    let mapped = choices
                        .into_iter()
                        .map(|use_y2| Some(if use_y2 { ax2 } else { primary_axis }))
                        .collect();
                    ("resolved".to_owned(), mapped)
                }
                None => {
                    warnings.push(
                        "Dual-axis series-to-axis ownership is undecidable from visual and text cues; holding back axis-calibrated values for human review".to_owned(),
                    );
                    ("ambiguous".to_owned(), vec![None; k])
                }
            }
        } else {
            ("single_axis".to_owned(), vec![Some(primary_axis); k])
        };

    let mut recovered_series = Vec::with_capacity(k);
    for s in 0..k {
        let (name, name_status, swatch_idx) = series_meta[s].clone();
        let opt_axis = series_axes[s];
        let axis_side = opt_axis
            .map(|a| a.side.clone())
            .unwrap_or_else(|| "ambiguous".to_owned());

        let mut values = Vec::with_capacity(cats.len());
        for c_idx in 0..cats.len() {
            if let Some(bar) = &grid[s][c_idx] {
                if let Some(axis) = opt_axis {
                    let axis_span = (axis.high_value - axis.low_value).abs().max(1e-6);
                    let raw_val = if is_stacked && bar.stack_level > 0 {
                        let top_v = axis.value_at(bar.value_end_px);
                        let bot_v = axis.value_at(bar.base_end_px);
                        (top_v - bot_v).abs()
                    } else {
                        axis.value_at(bar.value_end_px)
                    };
                    let unc = axis.uncertainty(bar.value_end_px, bar.edge_sigma_px, 0.5);

                    // Check for a printed data label right above/beside or inside this bar!
                    let printed =
                        find_printed_label_for_bar(bar, &data_label_words, kind, &transform);

                    let (state, source, number, formatted, conflict) = if let Some(pr) = &printed {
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
                                    "Printed label '{}' disagrees with bar height {:.1}±{:.1} by {:.1} units",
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
                        let fmt = AxisCalibration::format_honest(raw_val, unc);
                        (
                            ObservationState::Present,
                            Some(ValueSource::Measured),
                            Some((raw_val * 1000.0).round() / 1000.0),
                            Some(fmt),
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
                        mark_bbox_px: Some(bar.bbox),
                        mark_bbox_page_pts: Some(transform.px_rect_to_page_pts(bar.bbox)),
                        ink: Some(bar.ink.clone()),
                    });
                } else {
                    // Undecidable dual-axis ownership: preserve mark geometry & ink for review,
                    // but do NOT fabricate axis-calibrated numbers on a guessed scale!
                    let printed =
                        find_printed_label_for_bar(bar, &data_label_words, kind, &transform);
                    values.push(RecoveredObservation {
                        category_index: c_idx,
                        state: ObservationState::Present,
                        source: None,
                        number: None,
                        formatted: None,
                        measured_number: None,
                        uncertainty: None,
                        printed,
                        conflict: None,
                        mark_bbox_px: Some(bar.bbox),
                        mark_bbox_page_pts: Some(transform.px_rect_to_page_pts(bar.bbox)),
                        ink: Some(bar.ink.clone()),
                    });
                }
            } else {
                // No bar rose above baseline at (s, c_idx): distinguish Genuine Zero vs Missing,
                // keeping printed-only zero strictly separate from measured baseline-cap zero!
                let expected_pos = cats[c_idx].center_px + slot_offsets[s];
                let slot_half = (cat_pitch * 0.22).max(16.0);
                let is_horiz = matches!(kind, ChartKind::HorizontalBar);
                let zero_label = data_label_words.iter().find(|w| {
                    parse_numeric_token(&w.text).is_some_and(|v| v.abs() < 1e-6)
                        && if is_horiz {
                            (w.bbox.cy() - expected_pos).abs() <= slot_half
                                && (w.bbox.x - baseline_px as f32).abs() <= 45.0
                        } else {
                            (w.bbox.cx() - expected_pos).abs() <= slot_half
                                && (baseline_px as f32 - w.bbox.bottom()).abs() <= 45.0
                        }
                });
                let has_baseline_cap = if is_horiz {
                    check_zero_baseline_cap_horizontal(
                        img,
                        baseline_px as f32,
                        expected_pos,
                        slot_half * 0.65,
                        paper_luma,
                    )
                } else {
                    check_zero_baseline_cap(
                        img,
                        expected_pos,
                        baseline_px as f32,
                        slot_half * 0.65,
                        paper_luma,
                    )
                };
                if zero_label.is_some() || has_baseline_cap {
                    let pr = zero_label.map(|w| PrintedReading {
                        raw_text: w.text.clone(),
                        number: 0.0,
                        word_id: w.word_id,
                        bbox_px: w.bbox,
                        bbox_page_pts: transform.px_rect_to_page_pts(w.bbox),
                    });
                    let cap_box = if has_baseline_cap {
                        Some(if is_horiz {
                            PxRect::from_edges(
                                baseline_px as f32 - 2.0,
                                expected_pos - slot_half * 0.5,
                                baseline_px as f32 + 4.0,
                                expected_pos + slot_half * 0.5,
                            )
                        } else {
                            PxRect::from_edges(
                                expected_pos - slot_half * 0.5,
                                baseline_px as f32 - 4.0,
                                expected_pos + slot_half * 0.5,
                                baseline_px as f32 + 2.0,
                            )
                        })
                    } else {
                        None
                    };
                    let (source, measured_number, unc) = match (pr.is_some(), has_baseline_cap) {
                        (true, true) => (
                            Some(ValueSource::PrintedAndMeasured),
                            Some(0.0),
                            opt_axis.map(|a| a.uncertainty(baseline_px, 0.5, 0.5)),
                        ),
                        (true, false) => (Some(ValueSource::Printed), None, None),
                        (false, true) => (
                            Some(ValueSource::Measured),
                            Some(0.0),
                            opt_axis.map(|a| a.uncertainty(baseline_px, 0.5, 0.5)),
                        ),
                        (false, false) => unreachable!(),
                    };
                    values.push(RecoveredObservation {
                        category_index: c_idx,
                        state: ObservationState::Zero,
                        source,
                        number: Some(0.0),
                        formatted: Some(
                            pr.as_ref()
                                .map(|p| p.raw_text.clone())
                                .unwrap_or_else(|| "0".to_owned()),
                        ),
                        measured_number,
                        uncertainty: unc,
                        printed: pr,
                        conflict: None,
                        mark_bbox_px: cap_box,
                        mark_bbox_page_pts: cap_box.map(|b| transform.px_rect_to_page_pts(b)),
                        ink: None,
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
        }

        recovered_series.push(RecoveredSeries {
            slot_index: s,
            name,
            name_status,
            axis: axis_side,
            legend_swatch_index: swatch_idx,
            cluster_ink: cluster_sigs[s].clone(),
            values,
        });
    }

    // Order series to match legend order when resolved so schedules compare cleanly!
    if series_assignment_status == "resolved" {
        recovered_series.sort_by_key(|s| s.legend_swatch_index.unwrap_or(usize::MAX));
    }

    Some(RecoveredChart {
        reader: reader_name.to_owned(),
        kind,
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
        axis_assignment_status,
        separability,
        series: recovered_series,
        warnings,
    })
}

/// Normalize text into lowercase words and unit markers (`$`, `%`, `€`, `£`).
fn extract_semantic_tokens(texts: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for &t in texts {
        let low = t.to_lowercase();
        for sym in ['$', '%', '€', '£'] {
            if low.contains(sym) {
                out.push(sym.to_string());
            }
        }
        let mut cur = String::new();
        for ch in low.chars() {
            if ch.is_ascii_alphanumeric() {
                cur.push(ch);
            } else if !cur.is_empty() {
                if cur.len() >= 2 && !cur.chars().all(|c| c.is_ascii_digit()) {
                    out.push(cur.clone());
                }
                cur.clear();
            }
        }
        if cur.len() >= 2 && !cur.chars().all(|c| c.is_ascii_digit()) {
            out.push(cur);
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Sample dominant chromatic CIE Lab color of an axis margin region (spine + ticks + title),
/// returning `None` when the axis is achromatic (black/gray).
fn sample_axis_chromatic_lab(img: &RgbImage, rect: PxRect, paper_luma: f32) -> Option<[f32; 3]> {
    let (iw, ih) = (img.width() as i32, img.height() as i32);
    let x0 = (rect.x.floor() as i32).clamp(0, iw - 1);
    let y0 = (rect.y.floor() as i32).clamp(0, ih - 1);
    let x1 = (rect.right().ceil() as i32).clamp(x0 + 1, iw);
    let y1 = (rect.bottom().ceil() as i32).clamp(y0 + 1, ih);
    let mut sum = [0.0f64; 3];
    let mut n = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = img.get_pixel(x as u32, y as u32).0;
            if is_chromatic(p) && rgb_to_luma(p[0], p[1], p[2]) < paper_luma * 0.90 {
                sum[0] += p[0] as f64;
                sum[1] += p[1] as f64;
                sum[2] += p[2] as f64;
                n += 1;
            }
        }
    }
    if n < 25 {
        return None;
    }
    let rgb = [
        (sum[0] / n as f64) as f32,
        (sum[1] / n as f64) as f32,
        (sum[2] / n as f64) as f32,
    ];
    let lab = crate::ink::rgb_to_lab(rgb);
    let chroma = (lab[1] * lab[1] + lab[2] * lab[2]).sqrt();
    if chroma >= 14.0 { Some(lab) } else { None }
}

/// Resolve which series belongs to `primary_axis` (`false` = `y`) vs `secondary_axis` (`true` = `y2`)
/// using purely physical/textual evidence (zero bar-slot positional assumptions):
/// 1. Axis title + tick label word/unit overlap (bidirectional across left `y` and right `y2`).
/// 2. Chromatic axis spine/tick/title color affinity with series ink.
/// 3. Printed bar data-label calibration residual fit.
///
/// Returns `None` when the picture leaves dual-axis ownership undecidable.
#[allow(clippy::too_many_arguments)]
fn resolve_dual_axis_ownership(
    img: &RgbImage,
    words: &[InputWord],
    plot: PxRect,
    primary_axis: &AxisCalibration,
    secondary_axis: &AxisCalibration,
    series_names: &[Option<&str>],
    cluster_sigs: &[InkSignature],
    grid: &[Vec<Option<DetectedBar>>],
    data_label_words: &[&InputWord],
    kind: ChartKind,
    transform: &CropTransform,
    paper_luma: f32,
) -> Option<Vec<bool>> {
    let k = series_names.len();
    if k == 0 {
        return Some(Vec::new());
    }

    // 1. Collect left-axis and right-axis tokens (tick labels + unit hints + margin/rotated titles)
    let mut left_texts: Vec<&str> = primary_axis
        .ticks
        .iter()
        .map(|t| t.label.as_str())
        .collect();
    if let Some(u) = primary_axis.unit_hint.as_deref() {
        left_texts.push(u);
    }
    let mut right_texts: Vec<&str> = secondary_axis
        .ticks
        .iter()
        .map(|t| t.label.as_str())
        .collect();
    if let Some(u) = secondary_axis.unit_hint.as_deref() {
        right_texts.push(u);
    }
    for w in words {
        if w.bbox.cy() >= plot.y - 36.0 && w.bbox.cy() <= plot.bottom() + 36.0 {
            if w.bbox.right() <= plot.x + 4.0 {
                left_texts.push(w.text.as_str());
            } else if w.bbox.x >= plot.right() - 4.0 {
                right_texts.push(w.text.as_str());
            }
        }
    }
    let left_tokens = extract_semantic_tokens(&left_texts);
    let right_tokens = extract_semantic_tokens(&right_texts);

    // 2. Sample chromatic axis color (spine + margin ticks/titles) on left vs right
    let (iw, ih) = (img.width() as f32, img.height() as f32);
    let left_lab = sample_axis_chromatic_lab(
        img,
        PxRect::from_edges(
            0.0,
            (plot.y - 10.0).max(0.0),
            (plot.x + 6.0).min(iw),
            (plot.bottom() + 10.0).min(ih),
        ),
        paper_luma,
    );
    let right_lab = sample_axis_chromatic_lab(
        img,
        PxRect::from_edges(
            (plot.right() - 6.0).max(0.0),
            (plot.y - 10.0).max(0.0),
            iw,
            (plot.bottom() + 10.0).min(ih),
        ),
        paper_luma,
    );

    let lab_dist = |a: [f32; 3], b: [f32; 3]| -> f32 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    };

    let unit_token_match = |s_toks: &[String], ax_toks: &[String]| -> f64 {
        let mut sc = 0.0f64;
        for st in s_toks {
            if ax_toks.contains(st) {
                sc += if st.len() == 1 { 2.0 } else { 2.5 };
            }
        }
        // Also recognize standard synonyms when explicit unit symbol sits on the axis
        let s_has_pct = s_toks
            .iter()
            .any(|t| t == "%" || t == "percent" || t == "pct" || t == "margin" || t == "rate");
        let ax_has_pct = ax_toks
            .iter()
            .any(|t| t == "%" || t == "percent" || t == "pct" || t == "margin" || t == "rate");
        if s_has_pct && ax_has_pct {
            sc += 1.5;
        }
        let s_has_curr = s_toks
            .iter()
            .any(|t| t == "$" || t == "€" || t == "£" || t == "usd");
        let ax_has_curr = ax_toks
            .iter()
            .any(|t| t == "$" || t == "€" || t == "£" || t == "usd");
        if s_has_curr && ax_has_curr {
            sc += 1.5;
        }
        sc
    };

    // Score (s -> left y) and (s -> right y2) strictly from independent evidence
    let span_y = (primary_axis.high_value - primary_axis.low_value)
        .abs()
        .max(1e-6);
    let span_y2 = (secondary_axis.high_value - secondary_axis.low_value)
        .abs()
        .max(1e-6);

    let mut score_y = vec![0.0f64; k];
    let mut score_y2 = vec![0.0f64; k];

    for s in 0..k {
        if let Some(nm) = series_names[s] {
            let s_toks = extract_semantic_tokens(&[nm]);
            score_y[s] += unit_token_match(&s_toks, &left_tokens);
            score_y2[s] += unit_token_match(&s_toks, &right_tokens);
        }

        // Color affinity with left/right colored axes (if series is chromatic)
        if cluster_sigs[s].chroma >= 14.0 {
            let d_l = left_lab.map(|ll| lab_dist(cluster_sigs[s].mean_lab, ll));
            let d_r = right_lab.map(|rl| lab_dist(cluster_sigs[s].mean_lab, rl));
            if let Some(dl) = d_l
                && dl < 32.0
                && d_r.is_none_or(|dr| dl + 12.0 < dr)
            {
                score_y[s] += 2.5;
            }
            if let Some(dr) = d_r
                && dr < 32.0
                && d_l.is_none_or(|dl| dr + 12.0 < dl)
            {
                score_y2[s] += 2.5;
            }
        }

        // Printed data-label calibration residual fit
        let mut res_y = Vec::new();
        let mut res_y2 = Vec::new();
        for bar in grid[s].iter().flatten() {
            if let Some(pr) = find_printed_label_for_bar(bar, data_label_words, kind, transform) {
                res_y.push((pr.number - primary_axis.value_at(bar.value_end_px)).abs() / span_y);
                res_y2
                    .push((pr.number - secondary_axis.value_at(bar.value_end_px)).abs() / span_y2);
            }
        }
        if !res_y.is_empty() {
            res_y.sort_by(f64::total_cmp);
            res_y2.sort_by(f64::total_cmp);
            let my = res_y[res_y.len() / 2];
            let my2 = res_y2[res_y2.len() / 2];
            if my < 0.03 && my2 > 0.08 {
                score_y[s] += 4.0;
            } else if my2 < 0.03 && my > 0.08 {
                score_y2[s] += 4.0;
            }
        }
    }

    if k == 2 {
        // Global 1-to-1 assignment comparing (0->y, 1->y2) vs (0->y2, 1->y)
        let normal = score_y[0] + score_y2[1];
        let swapped = score_y2[0] + score_y[1];
        if (normal - swapped).abs() >= 1.0 {
            if normal > swapped {
                Some(vec![false, true])
            } else {
                Some(vec![true, false])
            }
        } else {
            None
        }
    } else {
        let mut out = Vec::with_capacity(k);
        for s in 0..k {
            if (score_y[s] - score_y2[s]).abs() < 1.0 {
                return None;
            }
            out.push(score_y2[s] > score_y[s]);
        }
        Some(out)
    }
}

fn find_printed_label_for_bar(
    bar: &DetectedBar,
    data_words: &[&InputWord],
    kind: ChartKind,
    transform: &CropTransform,
) -> Option<PrintedReading> {
    let mut best: Option<(&InputWord, f32)> = None;
    for &w in data_words {
        let Some(_) = parse_numeric_token(&w.text) else {
            continue;
        };
        let dist = match kind {
            ChartKind::HorizontalBar => {
                let dy = (w.bbox.cy() - bar.bbox.cy()).abs();
                let is_neg = bar.value_end_px < bar.base_end_px;
                let dx_end = if is_neg {
                    bar.bbox.x - w.bbox.right()
                } else {
                    w.bbox.x - bar.bbox.right()
                };
                if dy <= bar.bbox.h * 0.55 && (-bar.bbox.w * 0.5..=40.0).contains(&dx_end) {
                    Some(dx_end.abs() + dy)
                } else {
                    None
                }
            }
            _ => {
                let dx = (w.bbox.cx() - bar.bbox.cx()).abs();
                let is_down = bar.value_end_px > bar.base_end_px;
                let dy_end = if is_down {
                    w.bbox.y - bar.bbox.bottom()
                } else {
                    bar.bbox.y - w.bbox.bottom()
                };
                let inside = bar.bbox.contains_point(w.bbox.cx(), w.bbox.cy());
                if dx <= bar.bbox.w * 0.55 && ((-8.0..=38.0).contains(&dy_end) || inside) {
                    Some(dx + dy_end.abs())
                } else {
                    None
                }
            }
        };
        if let Some(d) = dist
            && best.is_none_or(|(_, bd)| d < bd)
        {
            best = Some((w, d));
        }
    }
    best.and_then(|(w, _)| {
        let num = parse_numeric_token(&w.text)?;
        Some(PrintedReading {
            raw_text: w.text.clone(),
            number: num,
            word_id: w.word_id,
            bbox_px: w.bbox,
            bbox_page_pts: transform.px_rect_to_page_pts(w.bbox),
        })
    })
}

/// Detect a thickened zero-height cap resting right on top of the horizontal baseline (vertical bars).
fn check_zero_baseline_cap(
    img: &RgbImage,
    center_x: f32,
    baseline_y: f32,
    half_w: f32,
    paper_luma: f32,
) -> bool {
    let (iw, ih) = (img.width() as i32, img.height() as i32);
    let x0 = (center_x - half_w).round().max(0.0) as i32;
    let x1 = (center_x + half_w).round().min((iw - 1) as f32) as i32;
    let by = baseline_y.round() as i32;
    if x1 <= x0 + 6 || by < 6 || by + 2 >= ih {
        return false;
    }
    let ink_thresh = paper_luma * 0.65;
    // Check 3 rows immediately above the baseline (by-4 ..= by-2) for a solid horizontal cap
    let mut cap_cols = 0usize;
    let mut total_cols = 0usize;
    for x in x0..=x1 {
        let mut dark = 0;
        for y in (by - 4)..=(by - 2) {
            let p = img.get_pixel(x as u32, y as u32).0;
            if rgb_to_luma(p[0], p[1], p[2]) < ink_thresh {
                dark += 1;
            }
        }
        if dark >= 2 {
            cap_cols += 1;
        }
        total_cols += 1;
    }
    // Also ensure it's NOT a tall bar (row by-12 should be white)
    let mut above_dark = 0usize;
    let y_hi = (by - 12).max(0);
    for x in x0..=x1 {
        let p = img.get_pixel(x as u32, y_hi as u32).0;
        if rgb_to_luma(p[0], p[1], p[2]) < ink_thresh {
            above_dark += 1;
        }
    }
    total_cols > 0
        && (cap_cols as f32 / total_cols as f32) >= 0.72
        && (above_dark as f32 / total_cols as f32) <= 0.15
}

/// Detect a thickened zero-length cap resting right beside the vertical baseline (horizontal bars).
fn check_zero_baseline_cap_horizontal(
    img: &RgbImage,
    baseline_x: f32,
    center_y: f32,
    half_h: f32,
    paper_luma: f32,
) -> bool {
    let (iw, ih) = (img.width() as i32, img.height() as i32);
    let y0 = (center_y - half_h).round().max(0.0) as i32;
    let y1 = (center_y + half_h).round().min((ih - 1) as f32) as i32;
    let bx = baseline_x.round() as i32;
    if y1 <= y0 + 6 || bx < 2 || bx + 12 >= iw {
        return false;
    }
    let ink_thresh = paper_luma * 0.65;
    let mut cap_rows = 0usize;
    let mut total_rows = 0usize;
    for y in y0..=y1 {
        let mut dark = 0;
        for x in (bx + 2)..=(bx + 4) {
            let p = img.get_pixel(x as u32, y as u32).0;
            if rgb_to_luma(p[0], p[1], p[2]) < ink_thresh {
                dark += 1;
            }
        }
        if dark >= 2 {
            cap_rows += 1;
        }
        total_rows += 1;
    }
    let mut right_dark = 0usize;
    let x_hi = (bx + 12).min(iw - 1);
    for y in y0..=y1 {
        let p = img.get_pixel(x_hi as u32, y as u32).0;
        if rgb_to_luma(p[0], p[1], p[2]) < ink_thresh {
            right_dark += 1;
        }
    }
    total_rows > 0
        && (cap_rows as f32 / total_rows as f32) >= 0.72
        && (right_dark as f32 / total_rows as f32) <= 0.15
}

fn synthesize_categories_from_bars(
    bars: &[DetectedBar],
    kind: ChartKind,
    transform: &CropTransform,
) -> Vec<RecoveredCategory> {
    let mut centers: Vec<f32> = bars.iter().map(|b| b.slot_center_px).collect();
    centers.sort_by(f32::total_cmp);
    let bw = bars
        .iter()
        .map(|b| match kind {
            ChartKind::HorizontalBar => b.bbox.h,
            _ => b.bbox.w,
        })
        .fold(0.0f32, f32::max)
        .max(12.0);
    let mut groups: Vec<Vec<f32>> = Vec::new();
    for c in centers {
        if let Some(g) = groups.last_mut()
            && c - *g.last().unwrap() <= bw * 1.4
        {
            g.push(c);
            continue;
        }
        groups.push(vec![c]);
    }
    groups
        .into_iter()
        .enumerate()
        .map(|(i, g)| {
            let mid = g.iter().sum::<f32>() / g.len() as f32;
            let bbox = PxRect::new(mid - bw * 0.5, 0.0, bw, 12.0);
            RecoveredCategory {
                index: i,
                text: format!("Cat {}", i + 1),
                word_ids: Vec::new(),
                bbox_px: bbox,
                bbox_page_pts: transform.px_rect_to_page_pts(bbox),
                center_px: mid,
            }
        })
        .collect()
}

/// Collect candidate vertical ticks beside `spine_x` (on left if `side_left`, right otherwise).
pub(crate) fn collect_vertical_ticks(
    img: &RgbImage,
    words: &[InputWord],
    spine_x: f32,
    y_min: f32,
    y_max: f32,
    paper_luma: f32,
    side_left: bool,
) -> Vec<TickCandidate> {
    let mut out = Vec::new();
    for w in words {
        if w.rotated {
            continue;
        }
        let Some(val) = parse_numeric_token(&w.text) else {
            continue;
        };
        let side_ok = if side_left {
            w.bbox.right() <= spine_x + 8.0 && w.bbox.right() >= spine_x - 150.0
        } else {
            w.bbox.x >= spine_x - 8.0 && w.bbox.x <= spine_x + 150.0
        };
        if !side_ok || w.bbox.cy() < y_min - 24.0 || w.bbox.cy() > y_max + 24.0 {
            continue;
        }
        let (px, anchor) = refine_vertical_tick_y(img, spine_x, w.bbox.cy(), paper_luma, side_left);
        out.push(TickCandidate {
            label: w.text.clone(),
            value: val,
            word_id: w.word_id,
            bbox: w.bbox,
            pixel_pos: px,
            anchor,
        });
    }
    // Keep the column closest to the spine when multiple numeric columns exist (e.g. a table beside a chart)
    if out.len() >= 4 {
        let mut dists: Vec<f32> = out
            .iter()
            .map(|c| {
                if side_left {
                    (spine_x - c.bbox.right()).abs()
                } else {
                    (c.bbox.x - spine_x).abs()
                }
            })
            .collect();
        dists.sort_by(f32::total_cmp);
        let min_d = dists[0];
        out.retain(|c| {
            let d = if side_left {
                (spine_x - c.bbox.right()).abs()
            } else {
                (c.bbox.x - spine_x).abs()
            };
            d <= min_d + 48.0
        });
    }
    out
}

/// Collect candidate horizontal ticks below/above `spine_y`.
pub(crate) fn collect_horizontal_ticks(
    img: &RgbImage,
    words: &[InputWord],
    spine_y: f32,
    x_min: f32,
    x_max: f32,
    paper_luma: f32,
    side_below: bool,
) -> Vec<TickCandidate> {
    let mut out = Vec::new();
    for w in words {
        if w.rotated {
            continue;
        }
        let Some(val) = parse_numeric_token(&w.text) else {
            continue;
        };
        let side_ok = if side_below {
            w.bbox.y >= spine_y - 8.0 && w.bbox.y <= spine_y + 70.0
        } else {
            w.bbox.bottom() <= spine_y + 8.0 && w.bbox.bottom() >= spine_y - 70.0
        };
        if !side_ok || w.bbox.cx() < x_min - 24.0 || w.bbox.cx() > x_max + 24.0 {
            continue;
        }
        let (px, anchor) =
            refine_horizontal_tick_x(img, spine_y, w.bbox.cx(), paper_luma, side_below);
        out.push(TickCandidate {
            label: w.text.clone(),
            value: val,
            word_id: w.word_id,
            bbox: w.bbox,
            pixel_pos: px,
            anchor,
        });
    }
    out
}

/// Run Independent Reader A (Direct Pixel Profile & Projection Reader) on one image crop.
pub fn read_direct(
    img: &DynamicImage,
    words: &[InputWord],
    transform: &CropTransform,
    config: &ReaderConfig,
) -> ChartExtraction {
    let start = Instant::now();
    let rgb = img.to_rgb8();
    let (w, h) = (rgb.width() as f32, rgb.height() as f32);
    let paper_luma = estimate_paper_luma(&rgb);
    let ink_thresh = paper_luma * 0.72;

    let v_lines = find_vertical_runs(&rgb, ink_thresh, ((h * 0.25) as usize).max(45));
    let h_lines = find_horizontal_runs(&rgb, ink_thresh, ((w * 0.28) as usize).max(60));

    // Find primary vertical spine (leftmost long vertical line in left half that actually
    // pairs with a horizontal axis spine, so a far-left scanner edge shadow cannot hijack it)
    let mut left_candidates: Vec<LineRun> = v_lines
        .iter()
        .copied()
        .filter(|l| (l.pos as f32) < w * 0.45 && (l.len as f32) >= h * 0.30)
        .collect();
    left_candidates.sort_by_key(|l| l.pos);

    let horiz_candidates: Vec<LineRun> = h_lines
        .iter()
        .copied()
        .filter(|l| (l.len as f32) >= w * 0.35)
        .collect();

    let paired = left_candidates.into_iter().find_map(|v| {
        let h_match = horiz_candidates
            .iter()
            .copied()
            .filter(|hl| (hl.start as f32 - v.pos as f32).abs() <= 28.0)
            .max_by_key(|hl| {
                let touches_end = (hl.pos as i32 - v.end as i32).abs() <= 18
                    || (hl.pos as i32 - v.start as i32).abs() <= 18;
                (touches_end as usize * 10_000) + hl.len
            })?;
        Some((v, h_match))
    });

    let Some((vl, hl)) = paired.or_else(|| find_frameless_grid_plot(&rgb, paper_luma)) else {
        return rejected(
            "direct_pixel",
            "No calibrated chart axis spines found",
            start,
        );
    };

    let mut xform = transform.clone();
    if xform.deskew_deg.abs() < 1e-4 {
        xform.deskew_deg = estimate_deskew_deg(&rgb, hl, ink_thresh);
    }

    // Optional right vertical spine for dual-axis charts
    let right_spine = v_lines
        .iter()
        .copied()
        .filter(|l| {
            (l.pos as f32) > (hl.end as f32 - 18.0)
                && (l.pos as f32) <= (hl.end as f32 + 18.0)
                && (l.len as f32) >= (vl.len as f32) * 0.75
        })
        .max_by_key(|l| l.len);

    let plot = PxRect::from_edges(
        vl.pos as f32,
        vl.start.min(hl.pos) as f32,
        hl.end as f32,
        vl.end.max(hl.pos) as f32,
    );

    // Try vertical value axis first, then horizontal value axis
    let left_ticks = collect_vertical_ticks(
        &rgb,
        words,
        vl.pos as f32,
        plot.y,
        plot.bottom(),
        paper_luma,
        true,
    );
    let y_cal = fit_axis_calibration("y", &left_ticks, plot.h as f64, false);

    let bot_ticks = collect_horizontal_ticks(
        &rgb,
        words,
        hl.pos as f32,
        plot.x,
        plot.right(),
        paper_luma,
        true,
    );
    let x_cal = fit_axis_calibration("x", &bot_ticks, plot.w as f64, true);

    let (legend, legend_box) = discover_legend(&rgb, words, plot, paper_luma, &xform);

    // Impostor check before bar/line recovery!
    if let Some(reason) = check_table_impostor(plot, words, &v_lines, &h_lines, legend_box) {
        return rejected("direct_pixel", &reason, start);
    }

    let title = discover_title(words, plot);

    if let Some(y_axis) = y_cal {
        let mut axes = vec![y_axis.clone()];
        let mut kind = ChartKind::Bar;

        // Check for optional right y2 axis
        if let Some(rs) = right_spine {
            let r_ticks = collect_vertical_ticks(
                &rgb,
                words,
                rs.pos as f32,
                plot.y,
                plot.bottom(),
                paper_luma,
                false,
            );
            if let Some(y2_axis) = fit_axis_calibration("y2", &r_ticks, plot.h as f64, false) {
                axes.push(y2_axis);
                kind = ChartKind::DualAxisBar;
            }
        }

        // Determine baseline_px & baseline_value:
        // If axis spans negative & positive, zero line sits inside the plot!
        let has_negative = y_axis.low_value < -1e-6 && y_axis.high_value > 1e-6;
        let (baseline_px, baseline_val) = if has_negative {
            let z_px = y_axis.px_at(0.0).unwrap_or(hl.pos as f64);
            (z_px, 0.0)
        } else if y_axis.inverted {
            let b_px = hl.pos as f64;
            let b_val = y_axis.value_at(b_px);
            (b_px, (b_val * 100.0).round() / 100.0)
        } else {
            // Standard vertical bar chart: bars stand on plot bottom (either 0 or non-zero low_value)
            let b_val = y_axis.value_at(hl.pos as f64);
            (hl.pos as f64, (b_val * 100.0).round() / 100.0)
        };

        let grid_ys: Vec<f64> = y_axis.ticks.iter().map(|t| t.pixel_pos).collect();
        let bars = detect_vertical_bars_direct(
            &rgb,
            plot,
            baseline_px,
            y_axis.inverted,
            has_negative,
            paper_luma,
            words,
            legend_box,
            &grid_ys,
        );
        let cats = extract_categories(words, plot, false, y_axis.inverted, &xform);

        if let Some(chart) = assemble_bar_chart(
            "direct_pixel",
            &rgb,
            words,
            plot,
            kind,
            baseline_px,
            baseline_val,
            axes.clone(),
            cats.clone(),
            legend.clone(),
            bars,
            title.clone(),
            xform.clone(),
            paper_luma,
            config.use_texture,
        ) {
            return ChartExtraction {
                schema: "gutenberg.chart.v1".to_owned(),
                reader: "direct_pixel".to_owned(),
                status: "ok".to_owned(),
                rejection_reason: None,
                elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
                charts: vec![chart],
            };
        }

        // Fall back to raster line-chart recovery when calibrated y-axis has curves instead of bars
        if let Some(chart) = crate::line_reader::recover_line_chart(
            "direct_pixel",
            &rgb,
            words,
            plot,
            baseline_px,
            axes,
            cats,
            legend,
            legend_box,
            title,
            xform,
            paper_luma,
            config.use_texture,
        ) {
            return ChartExtraction {
                schema: "gutenberg.chart.v1".to_owned(),
                reader: "direct_pixel".to_owned(),
                status: "ok".to_owned(),
                rejection_reason: None,
                elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
                charts: vec![chart],
            };
        }

        return rejected(
            "direct_pixel",
            "Calibrated y-axis found, but insufficient varying bar or line marks inside plot",
            start,
        );
    }

    if let Some(x_axis) = x_cal {
        let baseline_px = vl.pos as f64;
        let baseline_val = (x_axis.value_at(baseline_px) * 100.0).round() / 100.0;
        let bars =
            detect_horizontal_bars_direct(&rgb, plot, baseline_px, paper_luma, words, legend_box);
        let cats = extract_categories(words, plot, true, false, &xform);

        if let Some(chart) = assemble_bar_chart(
            "direct_pixel",
            &rgb,
            words,
            plot,
            ChartKind::HorizontalBar,
            baseline_px,
            baseline_val,
            vec![x_axis],
            cats,
            legend,
            bars,
            title,
            xform,
            paper_luma,
            config.use_texture,
        ) {
            return ChartExtraction {
                schema: "gutenberg.chart.v1".to_owned(),
                reader: "direct_pixel".to_owned(),
                status: "ok".to_owned(),
                rejection_reason: None,
                elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
                charts: vec![chart],
            };
        }
        return rejected(
            "direct_pixel",
            "Calibrated x-axis found, but insufficient varying horizontal bar marks",
            start,
        );
    }

    rejected(
        "direct_pixel",
        "No calibrated quantitative value axis (need >=3 monotonic ticks with R^2 >= 0.985)",
        start,
    )
}

pub(crate) fn rejected(reader: &str, reason: &str, start: Instant) -> ChartExtraction {
    ChartExtraction {
        schema: "gutenberg.chart.v1".to_owned(),
        reader: reader.to_owned(),
        status: "rejected".to_owned(),
        rejection_reason: Some(reason.to_owned()),
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
        charts: Vec::new(),
    }
}
