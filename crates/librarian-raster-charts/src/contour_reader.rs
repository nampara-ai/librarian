//! Independent Reader B: Morphological Contour-to-Scene Reader (`Ink -> RasterScene`).
//!
//! Tests the architectural boundary proposed in Section 04: recover geometric
//! primitives (`SceneSegment`, `SceneBox` with inset `InkSignature`) from pixels
//! via morphological opening (for axis segments) and hatch-bridging connected
//! components (for bar rectangles), then solve the chart from those recovered
//! primitives independently of Reader A's 1D pixel-projection profiles.

use crate::direct_reader::{
    DetectedBar, assemble_bar_chart, collect_horizontal_ticks, collect_vertical_ticks,
    discover_legend, discover_title, extract_categories, is_chromatic, rejected,
};
use crate::ink::{PxRect, estimate_paper_luma, rgb_to_luma, sample_signature, signature_delta};
use crate::scale::{InputWord, TickAnchor, TickCandidate, fit_axis_calibration};
use crate::types::{ChartExtraction, ChartKind, CropTransform, ReaderConfig};
use image::{DynamicImage, RgbImage};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::time::Instant;

/// Recovered axis or gridline segment from pixels (page/crop coordinates).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SceneSegment {
    pub horizontal: bool,
    pub coord: f32,
    pub start: f32,
    pub end: f32,
    pub thickness: f32,
}

/// Recovered rectangular mark from connected-component contour analysis.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SceneBox {
    pub bbox: PxRect,
    pub fill_ratio: f32,
    pub ink: crate::ink::InkSignature,
}

/// Intermediate vectorized scene recovered solely from raster pixels.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RasterScene {
    pub width: u32,
    pub height: u32,
    pub segments: Vec<SceneSegment>,
    pub boxes: Vec<SceneBox>,
}

/// Extract long horizontal and vertical segments via separable morphological opening
/// (1D erosion followed by dilation of length `k`).
fn morphological_segments(
    binary: &[u8],
    w: usize,
    h: usize,
    horizontal: bool,
    min_len: usize,
) -> Vec<SceneSegment> {
    let mut out = Vec::new();
    if horizontal {
        // Row-wise opening: find continuous runs >= min_len allowing 1-px morphological bridge
        let mut active_rows: Vec<(usize, usize, usize)> = Vec::new();
        for y in 0..h {
            let row = &binary[y * w..(y + 1) * w];
            let mut x = 0;
            while x < w {
                if row[x] == 0 {
                    x += 1;
                    continue;
                }
                let start = x;
                let mut end = x;
                let mut gap = 0;
                x += 1;
                while x < w {
                    if row[x] != 0 {
                        end = x;
                        gap = 0;
                    } else {
                        gap += 1;
                        if gap > 5 {
                            break;
                        }
                    }
                    x += 1;
                }
                if end - start + 1 >= min_len {
                    active_rows.push((y, start, end));
                }
            }
        }
        // Group adjacent rows into stroke bands and measure centroid + thickness
        let mut idx = 0;
        while idx < active_rows.len() {
            let (y0, mut s0, mut e0) = active_rows[idx];
            let mut y1 = y0;
            idx += 1;
            while idx < active_rows.len() {
                let (yn, sn, en) = active_rows[idx];
                if yn <= y1 + 3 && sn <= e0 + 10 && s0 <= en + 10 {
                    y1 = yn;
                    s0 = s0.min(sn);
                    e0 = e0.max(en);
                    idx += 1;
                } else {
                    break;
                }
            }
            out.push(SceneSegment {
                horizontal: true,
                coord: 0.5 * (y0 + y1) as f32,
                start: s0 as f32,
                end: e0 as f32,
                thickness: (y1 - y0 + 1) as f32,
            });
        }
    } else {
        let mut active_cols: Vec<(usize, usize, usize)> = Vec::new();
        for x in 0..w {
            let mut y = 0;
            while y < h {
                if binary[y * w + x] == 0 {
                    y += 1;
                    continue;
                }
                let start = y;
                let mut end = y;
                let mut gap = 0;
                y += 1;
                while y < h {
                    if binary[y * w + x] != 0 {
                        end = y;
                        gap = 0;
                    } else {
                        gap += 1;
                        if gap > 5 {
                            break;
                        }
                    }
                    y += 1;
                }
                if end - start + 1 >= min_len {
                    active_cols.push((x, start, end));
                }
            }
        }
        let mut idx = 0;
        while idx < active_cols.len() {
            let (x0, mut s0, mut e0) = active_cols[idx];
            let mut x1 = x0;
            idx += 1;
            while idx < active_cols.len() {
                let (xn, sn, en) = active_cols[idx];
                if xn <= x1 + 3 && sn <= e0 + 10 && s0 <= en + 10 {
                    x1 = xn;
                    s0 = s0.min(sn);
                    e0 = e0.max(en);
                    idx += 1;
                } else {
                    break;
                }
            }
            out.push(SceneSegment {
                horizontal: false,
                coord: 0.5 * (x0 + x1) as f32,
                start: s0 as f32,
                end: e0 as f32,
                thickness: (x1 - x0 + 1) as f32,
            });
        }
    }
    out
}

/// Extract rectangular bar components inside `plot` via connected-component labeling
/// after removing axis spines, text boxes, and faint gridlines, using interior
/// flood-fill of closed borders so hatched & hollow bars become solid rectangles!
#[allow(clippy::too_many_arguments)]
fn extract_bar_boxes_cc(
    img: &RgbImage,
    plot: PxRect,
    paper_luma: f32,
    words: &[InputWord],
    legend_box: Option<PxRect>,
    grid_ys: &[f64],
    baseline_y: f64,
    horizontal: bool,
) -> Vec<SceneBox> {
    let (iw, ih) = (img.width() as i32, img.height() as i32);
    let x0 = (plot.x.ceil() as i32 + 4).clamp(0, iw - 1);
    let y0 = (plot.y.ceil() as i32 + 3).clamp(0, ih - 1);
    let x1 = (plot.right().floor() as i32 - 3).clamp(x0 + 1, iw);
    let y1 = (plot.bottom().floor() as i32 - 3).clamp(y0 + 1, ih);
    let rw = (x1 - x0) as usize;
    let rh = (y1 - y0) as usize;
    if rw < 16 || rh < 16 {
        return Vec::new();
    }

    let ink_thresh = paper_luma * 0.78;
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

    // 1. Build foreground binary mask inside plot ROI (excluding text, legend, and grid rows)
    let mut fg = vec![0u8; rw * rh];
    for dy in 0..rh {
        let py = y0 + dy as i32;
        let on_grid = !horizontal && grid_ys.iter().any(|&gy| (py as f64 - gy).abs() <= 2.5);
        let on_base = !horizontal && (py as f64 - baseline_y).abs() <= 2.2;
        for dx in 0..rw {
            let px = x0 + dx as i32;
            if on_base {
                continue;
            }
            if mask_boxes
                .iter()
                .any(|m| m.contains_point(px as f32, py as f32))
            {
                continue;
            }
            let p = img.get_pixel(px as u32, py as u32).0;
            let l = rgb_to_luma(p[0], p[1], p[2]);
            let dark = if on_grid {
                // Even if a dark photocopy crushes gray dashed gridlines to black,
                // a true gridline between bars has white paper 4 px above AND below it!
                // Only keep a pixel on a grid row if vertical bar ink continues above or below.
                let is_dark = l < ink_thresh || is_chromatic(p);
                if !is_dark {
                    false
                } else {
                    let ya = (py - 4).max(0) as u32;
                    let yb = (py + 4).min(ih - 1) as u32;
                    let pa = img.get_pixel(px as u32, ya).0;
                    let pb = img.get_pixel(px as u32, yb).0;
                    let da = rgb_to_luma(pa[0], pa[1], pa[2]) < ink_thresh || is_chromatic(pa);
                    let db = rgb_to_luma(pb[0], pb[1], pb[2]) < ink_thresh || is_chromatic(pb);
                    da || db
                }
            } else {
                l < ink_thresh || is_chromatic(p)
            };
            if dark {
                fg[dy * rw + dx] = 1;
            }
        }
    }

    // 2. Flood-fill exterior background from the ROI border (treating baseline border as closed
    //    where foreground touches it) so closed outlined/hatched bars get completely filled!
    //    First close 1-px breaks in bar borders via 3x3 max filter on fg only for connectivity,
    //    OR flood-fill from top/left/right margins of ROI.
    let mut visited = vec![0u8; rw * rh];
    let mut queue = VecDeque::new();
    let seed_bottom = horizontal || (baseline_y - y1 as f64).abs() > 12.0;
    for dx in 0..rw {
        if fg[dx] == 0 {
            visited[dx] = 1;
            queue.push_back((dx, 0usize));
        }
        if seed_bottom {
            let bot = (rh - 1) * rw + dx;
            if fg[bot] == 0 {
                visited[bot] = 1;
                queue.push_back((dx, rh - 1));
            }
        }
    }
    for dy in 0..rh {
        if fg[dy * rw] == 0 {
            visited[dy * rw] = 1;
            queue.push_back((0usize, dy));
        }
        let right = dy * rw + (rw - 1);
        if fg[right] == 0 {
            visited[right] = 1;
            queue.push_back((rw - 1, dy));
        }
    }
    while let Some((cx, cy)) = queue.pop_front() {
        for (nx, ny) in [
            (cx.wrapping_sub(1), cy),
            (cx + 1, cy),
            (cx, cy.wrapping_sub(1)),
            (cx, cy + 1),
        ] {
            if nx < rw && ny < rh {
                let ni = ny * rw + nx;
                if visited[ni] == 0 && fg[ni] == 0 {
                    visited[ni] = 1;
                    queue.push_back((nx, ny));
                }
            }
        }
    }

    // Filled foreground = original fg OR any interior pocket unreachable from ROI boundary!
    let mut filled = vec![0u8; rw * rh];
    for i in 0..(rw * rh) {
        if fg[i] != 0 || visited[i] == 0 {
            filled[i] = 1;
        }
    }

    // 3. Connected-component labeling on `filled`
    let mut seen = vec![0u8; rw * rh];
    let mut boxes = Vec::new();
    for sy in 0..rh {
        for sx in 0..rw {
            let si = sy * rw + sx;
            if filled[si] == 0 || seen[si] != 0 {
                continue;
            }
            seen[si] = 1;
            let mut q = VecDeque::new();
            q.push_back((sx, sy));
            let (mut min_x, mut max_x) = (sx, sx);
            let (mut min_y, mut max_y) = (sy, sy);
            let mut area = 0usize;

            while let Some((cx, cy)) = q.pop_front() {
                area += 1;
                min_x = min_x.min(cx);
                max_x = max_x.max(cx);
                min_y = min_y.min(cy);
                max_y = max_y.max(cy);
                for (nx, ny) in [
                    (cx.wrapping_sub(1), cy),
                    (cx + 1, cy),
                    (cx, cy.wrapping_sub(1)),
                    (cx, cy + 1),
                ] {
                    if nx < rw && ny < rh {
                        let ni = ny * rw + nx;
                        if filled[ni] != 0 && seen[ni] == 0 {
                            seen[ni] = 1;
                            q.push_back((nx, ny));
                        }
                    }
                }
            }

            let bw = max_x - min_x + 1;
            let bh = max_y - min_y + 1;
            if bw < 8 || bh < 8 || area < 90 {
                continue;
            }
            let rect_area = (bw * bh) as f32;
            let fill_ratio = area as f32 / rect_area;
            if fill_ratio < 0.18 {
                continue;
            }

            // Project `filled` mask onto columns within this component:
            // - Inside any solid, hatched, OR hollow bar, `filled` column height equals full bar height (>= 10 px).
            // - Along a horizontal gridline whisker or speckle bridge between two adjacent bars,
            //   `filled` column height is <= 6 px (open to ROI boundary above/below!).
            // Splitting into contiguous runs where `filled_col_h > 6` strips whiskers AND cleanly
            // separates bridged adjacent bars in one pass!
            if !horizontal {
                let mut col_h = vec![0usize; bw];
                for col in min_x..=max_x {
                    let mut cnt = 0usize;
                    for row in min_y..=max_y {
                        if filled[row * rw + col] != 0 {
                            cnt += 1;
                        }
                    }
                    col_h[col - min_x] = cnt;
                }
                let mut idx = 0usize;
                let mut emitted = 0usize;
                while idx < bw {
                    if col_h[idx] <= 6 {
                        idx += 1;
                        continue;
                    }
                    let start = idx;
                    let mut end = idx;
                    let mut gap = 0usize;
                    idx += 1;
                    while idx < bw {
                        if col_h[idx] > 6 {
                            end = idx;
                            gap = 0;
                        } else {
                            gap += 1;
                            if gap > 2 {
                                break;
                            }
                        }
                        idx += 1;
                    }
                    let sub_w = end - start + 1;
                    if sub_w < 8 {
                        continue;
                    }
                    let sc0 = min_x + start;
                    let sc1 = min_x + end;
                    let mut sub_spans: Vec<(usize, usize)> = Vec::new();
                    split_contour_span_vertical(
                        img,
                        &filled,
                        rw,
                        x0,
                        y0,
                        min_y,
                        max_y,
                        sc0,
                        sc1,
                        paper_luma,
                        0,
                        &mut sub_spans,
                    );
                    for (ux0, ux1) in sub_spans {
                        let uw = ux1 - ux0 + 1;
                        if uw < 8 {
                            continue;
                        }
                        // Measure exact vertical extent using rows with >= 33% horizontal occupancy in this sub-bar
                        let mut s_min_y = max_y;
                        let mut s_max_y = min_y;
                        let mut s_area = 0usize;
                        for row in min_y..=max_y {
                            let mut row_cnt = 0usize;
                            for col in ux0..=ux1 {
                                if filled[row * rw + col] != 0 {
                                    row_cnt += 1;
                                }
                            }
                            s_area += row_cnt;
                            if row_cnt * 3 >= uw {
                                s_min_y = s_min_y.min(row);
                                s_max_y = s_max_y.max(row);
                            }
                        }
                        let s_h = s_max_y.saturating_sub(s_min_y) + 1;
                        let sub_fill = (s_area as f32 / (uw * s_h).max(1) as f32).min(1.0);
                        if s_h < 8 || s_area < 80 || sub_fill < 0.45 {
                            continue;
                        }
                        let sub_bbox = PxRect::from_edges(
                            (x0 + ux0 as i32) as f32,
                            (y0 + s_min_y as i32) as f32,
                            (x0 + ux1 as i32 + 1) as f32,
                            (y0 + s_max_y as i32 + 1) as f32,
                        );
                        let sub_sig = sample_signature(img, sub_bbox, paper_luma);
                        boxes.push(SceneBox {
                            bbox: sub_bbox,
                            fill_ratio: sub_fill,
                            ink: sub_sig,
                        });
                        emitted += 1;
                    }
                }
                if emitted > 0 {
                    continue;
                }
            }
            if fill_ratio < 0.45 {
                continue;
            }

            let bbox = PxRect::from_edges(
                (x0 + min_x as i32) as f32,
                (y0 + min_y as i32) as f32,
                (x0 + max_x as i32 + 1) as f32,
                (y0 + max_y as i32 + 1) as f32,
            );
            // Sample the ORIGINAL UNCLOSED pixels for accurate ink & hatching signature!
            let sig = sample_signature(img, bbox, paper_luma);
            boxes.push(SceneBox {
                bbox,
                fill_ratio,
                ink: sig,
            });
        }
    }
    boxes
}

/// Recursively split touching grouped bars in Contour Reader B using its own
/// flood-filled component column heights plus vertical border/ink separation.
#[allow(clippy::too_many_arguments)]
fn split_contour_span_vertical(
    img: &RgbImage,
    filled: &[u8],
    rw: usize,
    x0: i32,
    y0: i32,
    min_y: usize,
    max_y: usize,
    sc0: usize,
    sc1: usize,
    paper_luma: f32,
    depth: usize,
    out: &mut Vec<(usize, usize)>,
) {
    let bw = sc1 - sc0 + 1;
    if bw < 56 || depth >= 3 {
        out.push((sc0, sc1));
        return;
    }

    let mut ch = vec![0i32; bw];
    let mut top_y = vec![max_y; bw];
    let mut bot_y = vec![min_y; bw];
    for c in 0..bw {
        let col = sc0 + c;
        let mut cnt = 0i32;
        for row in min_y..=max_y {
            if filled[row * rw + col] != 0 {
                cnt += 1;
                top_y[c] = top_y[c].min(row);
                bot_y[c] = bot_y[c].max(row);
            }
        }
        ch[c] = cnt;
    }

    let median_i32 = |s: &[i32]| -> i32 {
        let mut v = s.to_vec();
        v.sort_unstable();
        v[v.len() / 2]
    };

    let dark_wall = paper_luma * 0.65;
    let margin = 20usize;
    let mut best: Option<(usize, f32)> = None;

    for dx in margin..=(bw - margin) {
        let ls = dx.saturating_sub(12).max(2);
        let le = dx.saturating_sub(2).max(ls + 1);
        let rs = (dx + 2).min(bw - 2);
        let re = (dx + 12).min(bw - 1).max(rs + 1);
        let hl = median_i32(&ch[ls..le]);
        let hr = median_i32(&ch[rs..re]);
        let min_h = hl.min(hr);
        if min_h < 10 {
            continue;
        }
        let local_h_diff = (ch[dx.saturating_sub(2)] - ch[(dx + 2).min(bw - 1)]).abs();
        let cx_img = x0 + (sc0 + dx) as i32;
        let overlap_bot = y0 + max_y as i32;
        let overlap_top = (overlap_bot - min_h + 3).max(y0 + min_y as i32);
        let mut wall_hits = 0usize;
        let mut wall_tot = 0usize;
        let mut l_rgb = [0.0f64; 3];
        let mut r_rgb = [0.0f64; 3];
        let mut c_rgb = [0.0f64; 3];
        let mut strip_n = 0usize;
        let span_y = (overlap_bot.saturating_sub(3) - overlap_top).max(1);
        let stride = (span_y / 40).max(1);
        let mut py = overlap_top;
        while py <= overlap_bot.saturating_sub(3) {
            wall_tot += 1;
            let dark = (-1..=1).any(|ox| {
                let xx = (cx_img + ox).clamp(x0 + sc0 as i32, x0 + sc1 as i32) as u32;
                let p = img.get_pixel(xx, py as u32).0;
                rgb_to_luma(p[0], p[1], p[2]) < dark_wall
            });
            if dark {
                wall_hits += 1;
            }
            let pc = img.get_pixel(cx_img as u32, py as u32).0;
            for ch_i in 0..3 {
                c_rgb[ch_i] += pc[ch_i] as f64;
            }
            for ox in 2..=4 {
                let pl = img
                    .get_pixel(
                        (cx_img - ox).clamp(x0 + sc0 as i32, x0 + sc1 as i32) as u32,
                        py as u32,
                    )
                    .0;
                let pr = img
                    .get_pixel(
                        (cx_img + ox).clamp(x0 + sc0 as i32, x0 + sc1 as i32) as u32,
                        py as u32,
                    )
                    .0;
                for ch_i in 0..3 {
                    l_rgb[ch_i] += pl[ch_i] as f64;
                    r_rgb[ch_i] += pr[ch_i] as f64;
                }
                strip_n += 1;
            }
            py += stride;
        }
        let wall_frac = wall_hits as f32 / wall_tot.max(1) as f32;
        let inv_s = 1.0 / strip_n.max(1) as f64;
        let l_lab = crate::ink::rgb_to_lab([
            (l_rgb[0] * inv_s) as f32,
            (l_rgb[1] * inv_s) as f32,
            (l_rgb[2] * inv_s) as f32,
        ]);
        let r_lab = crate::ink::rgb_to_lab([
            (r_rgb[0] * inv_s) as f32,
            (r_rgb[1] * inv_s) as f32,
            (r_rgb[2] * inv_s) as f32,
        ]);
        let local_lab_jump = ((l_lab[0] - r_lab[0]).powi(2)
            + (l_lab[1] - r_lab[1]).powi(2)
            + (l_lab[2] - r_lab[2]).powi(2))
        .sqrt();
        let inv_c = 1.0 / wall_tot.max(1) as f64;
        let c_luma = rgb_to_luma(
            (c_rgb[0] * inv_c) as u8,
            (c_rgb[1] * inv_c) as u8,
            (c_rgb[2] * inv_c) as u8,
        );
        let side_min_luma = rgb_to_luma(
            (l_rgb[0] * inv_s) as u8,
            (l_rgb[1] * inv_s) as u8,
            (l_rgb[2] * inv_s) as u8,
        )
        .min(rgb_to_luma(
            (r_rgb[0] * inv_s) as u8,
            (r_rgb[1] * inv_s) as u8,
            (r_rgb[2] * inv_s) as u8,
        ));
        let true_border_wall = wall_frac >= 0.78 && c_luma + 18.0 < side_min_luma;
        let h_diff = (hl - hr).abs();

        let l_span =
            (ch[ls..le].iter().max().unwrap_or(&0) - ch[ls..le].iter().min().unwrap_or(&0)).abs();
        let r_span =
            (ch[rs..re].iter().max().unwrap_or(&0) - ch[rs..re].iter().min().unwrap_or(&0)).abs();
        let step_ok = h_diff >= 8
            && local_h_diff >= 6
            && l_span <= 10
            && r_span <= 10
            && (wall_frac >= 0.45 || local_lab_jump >= 16.0);

        let mut ink_sep = 0.0f32;
        let wall_ok = if (true_border_wall || local_lab_jump >= 18.0) && min_h >= 22 {
            let l_rect = PxRect::from_edges(
                (x0 + sc0 as i32) as f32,
                (overlap_bot - hl) as f32,
                (cx_img - 1) as f32,
                overlap_bot as f32,
            );
            let r_rect = PxRect::from_edges(
                (cx_img + 1) as f32,
                (overlap_bot - hr) as f32,
                (x0 + sc1 as i32 + 1) as f32,
                overlap_bot as f32,
            );
            let ls_sig = sample_signature(img, l_rect, paper_luma);
            let rs_sig = sample_signature(img, r_rect, paper_luma);
            ink_sep = signature_delta(&ls_sig, &rs_sig).combined;
            ink_sep >= 0.28
        } else {
            false
        };

        if step_ok || wall_ok {
            let score = (local_h_diff as f32 * 0.08)
                + (local_lab_jump * 0.12)
                + if true_border_wall { 2.0 } else { 0.0 }
                + ink_sep * 2.5;
            if best.is_none_or(|(_, bs)| score > bs) {
                best = Some((sc0 + dx, score));
            }
        }
    }

    if let Some((sx, _)) = best {
        split_contour_span_vertical(
            img,
            filled,
            rw,
            x0,
            y0,
            min_y,
            max_y,
            sc0,
            sx.saturating_sub(1).max(sc0),
            paper_luma,
            depth + 1,
            out,
        );
        split_contour_span_vertical(
            img,
            filled,
            rw,
            x0,
            y0,
            min_y,
            max_y,
            (sx + 1).min(sc1),
            sc1,
            paper_luma,
            depth + 1,
            out,
        );
    } else {
        out.push((sc0, sc1));
    }
}

/// Split a tall vertical `SceneBox` if it contains two stacked segments with distinct inks.
fn maybe_split_stacked_box(img: &RgbImage, sb: &SceneBox, paper_luma: f32) -> Vec<(PxRect, usize)> {
    let b = sb.bbox;
    if b.h < 64.0 {
        return vec![(b, 0)];
    }
    let y0 = b.y.round() as i32;
    let y1 = b.bottom().round() as i32;
    let mut best: Option<(i32, f32)> = None;
    let mut y = y0 + 26;
    while y <= y1 - 26 {
        let above = PxRect::from_edges(b.x, (y - 26).max(y0) as f32, b.right(), y as f32);
        let below = PxRect::from_edges(b.x, y as f32, b.right(), (y + 26).min(y1) as f32);
        let d = signature_delta(
            &sample_signature(img, above, paper_luma),
            &sample_signature(img, below, paper_luma),
        );
        if d.combined > 0.44
            && (d.density > 0.30 || d.color > 0.45)
            && best.is_none_or(|(_, bd)| d.combined > bd)
        {
            best = Some((y, d.combined));
        }
        y += 3;
    }
    if let Some((sy, _)) = best {
        vec![
            (PxRect::from_edges(b.x, sy as f32, b.right(), b.bottom()), 0),
            (PxRect::from_edges(b.x, b.y, b.right(), sy as f32), 1),
        ]
    } else {
        vec![(b, 0)]
    }
}

/// Run Independent Reader B (Morphological Contour-to-Scene Reader) on one image crop.
pub fn read_contour(
    img: &DynamicImage,
    words: &[InputWord],
    transform: &CropTransform,
    config: &ReaderConfig,
) -> ChartExtraction {
    let start = Instant::now();
    let rgb = img.to_rgb8();
    let (w, h) = (rgb.width() as usize, rgb.height() as usize);
    let paper_luma = estimate_paper_luma(&rgb);
    let ink_thresh = paper_luma * 0.72;

    // Build global binary mask for morphological spine extraction
    let mut bin = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let p = rgb.get_pixel(x as u32, y as u32).0;
            if rgb_to_luma(p[0], p[1], p[2]) < ink_thresh {
                bin[y * w + x] = 1;
            }
        }
    }

    let v_segs = morphological_segments(&bin, w, h, false, ((h as f32) * 0.25) as usize);
    let h_segs = morphological_segments(&bin, w, h, true, ((w as f32) * 0.28) as usize);

    // Find left vertical spine and mating horizontal spine
    let left_spine = v_segs
        .iter()
        .filter(|s| s.coord < (w as f32) * 0.45 && (s.end - s.start) >= (h as f32) * 0.30)
        .min_by(|a, b| a.coord.total_cmp(&b.coord))
        .cloned();

    let horiz_spine = left_spine.as_ref().and_then(|v| {
        h_segs
            .iter()
            .filter(|s| (s.end - s.start) >= (w as f32) * 0.35 && (s.start - v.coord).abs() <= 24.0)
            .max_by(|a, b| {
                let ta =
                    ((a.coord - v.end).abs() <= 16.0 || (a.coord - v.start).abs() <= 16.0) as u8;
                let tb =
                    ((b.coord - v.end).abs() <= 16.0 || (b.coord - v.start).abs() <= 16.0) as u8;
                ta.cmp(&tb)
                    .then((a.end - a.start).total_cmp(&(b.end - b.start)))
            })
            .cloned()
    });

    let paired_segs = left_spine.and_then(|vs| {
        let hs = horiz_spine?;
        Some((vs, hs))
    });

    let Some((vs, hs)) = paired_segs.or_else(|| {
        crate::direct_reader::find_frameless_grid_plot(&rgb, paper_luma).map(|(vl, hl)| {
            (
                SceneSegment {
                    horizontal: false,
                    coord: vl.pos as f32,
                    start: vl.start as f32,
                    end: vl.end as f32,
                    thickness: 1.0,
                },
                SceneSegment {
                    horizontal: true,
                    coord: hl.pos as f32,
                    start: hl.start as f32,
                    end: hl.end as f32,
                    thickness: 1.0,
                },
            )
        })
    }) else {
        return rejected(
            "contour_scene",
            "Morphological spine opening found no paired axis segments",
            start,
        );
    };

    let plot = PxRect::from_edges(
        vs.coord,
        vs.start.min(hs.coord),
        hs.end,
        vs.end.max(hs.coord),
    );

    // Table impostor check via internal morphological segments + interior words
    let inner_v = v_segs
        .iter()
        .filter(|s| {
            s.coord > plot.x + 25.0
                && s.coord < plot.right() - 25.0
                && (s.end - s.start) >= plot.h * 0.65
        })
        .count();
    let inner_h = h_segs
        .iter()
        .filter(|s| {
            s.coord > plot.y + 20.0
                && s.coord < plot.bottom() - 20.0
                && (s.end - s.start) >= plot.w * 0.65
        })
        .count();
    if inner_v >= 2 && inner_h >= 2 {
        return rejected(
            "contour_scene",
            &format!(
                "Ruled table grid detected ({inner_v} vertical, {inner_h} horizontal segments)"
            ),
            start,
        );
    }

    let (legend, legend_box) = discover_legend(&rgb, words, plot, paper_luma, transform);
    let interior_alpha = words
        .iter()
        .filter(|wd| {
            let in_plot = plot.contains_point(wd.bbox.cx(), wd.bbox.cy())
                && wd.bbox.x > plot.x + 12.0
                && wd.bbox.right() < plot.right() - 12.0
                && wd.bbox.y > plot.y + 10.0
                && wd.bbox.bottom() < plot.bottom() - 10.0;
            let in_leg = legend_box.is_some_and(|lb| lb.contains_point(wd.bbox.cx(), wd.bbox.cy()));
            in_plot && !in_leg && wd.text.chars().any(char::is_alphabetic)
        })
        .count();
    if interior_alpha >= 6 {
        return rejected(
            "contour_scene",
            &format!("Dense interior text ({interior_alpha} words); rejected as non-chart"),
            start,
        );
    }

    // Calibrate vertical axis using label centers first, then tick stubs (independent anchor check!)
    let left_ticks_raw = collect_vertical_ticks(
        &rgb,
        words,
        vs.coord,
        plot.y,
        plot.bottom(),
        paper_luma,
        true,
    );
    // Reader B cross-checks against morphological gridline segments when present!
    let left_ticks: Vec<TickCandidate> = left_ticks_raw
        .into_iter()
        .map(|mut tc| {
            if tc.anchor != TickAnchor::TickMark
                && let Some(g) = h_segs.iter().find(|s| {
                    (s.coord as f64 - tc.pixel_pos).abs() <= 5.0
                        && (s.end - s.start) >= plot.w * 0.4
                })
            {
                tc.pixel_pos = g.coord as f64;
                tc.anchor = TickAnchor::Gridline;
            }
            tc
        })
        .collect();

    let y_cal = fit_axis_calibration("y", &left_ticks, plot.h as f64, false);
    let bot_ticks = collect_horizontal_ticks(
        &rgb,
        words,
        hs.coord,
        plot.x,
        plot.right(),
        paper_luma,
        true,
    );
    let x_cal = fit_axis_calibration("x", &bot_ticks, plot.w as f64, true);
    let title = discover_title(words, plot);

    if let Some(y_axis) = y_cal {
        let mut axes = vec![y_axis.clone()];
        let mut kind = ChartKind::Bar;
        if let Some(rs) = v_segs
            .iter()
            .filter(|s| {
                (s.coord - hs.end).abs() <= 18.0 && (s.end - s.start) >= (vs.end - vs.start) * 0.75
            })
            .max_by(|a, b| (a.end - a.start).total_cmp(&(b.end - b.start)))
        {
            let r_ticks = collect_vertical_ticks(
                &rgb,
                words,
                rs.coord,
                plot.y,
                plot.bottom(),
                paper_luma,
                false,
            );
            if let Some(y2) = fit_axis_calibration("y2", &r_ticks, plot.h as f64, false) {
                axes.push(y2);
                kind = ChartKind::DualAxisBar;
            }
        }

        let has_negative = y_axis.low_value < -1e-6 && y_axis.high_value > 1e-6;
        let (baseline_px, baseline_val) = if has_negative {
            (y_axis.px_at(0.0).unwrap_or(hs.coord as f64), 0.0)
        } else {
            let bv = y_axis.value_at(hs.coord as f64);
            (hs.coord as f64, (bv * 100.0).round() / 100.0)
        };

        let grid_ys: Vec<f64> = y_axis.ticks.iter().map(|t| t.pixel_pos).collect();
        let raw_boxes = extract_bar_boxes_cc(
            &rgb,
            plot,
            paper_luma,
            words,
            legend_box,
            &grid_ys,
            baseline_px,
            false,
        );

        // Keep boxes seated near the baseline (within 10 px of baseline_px)
        let mut bars = Vec::new();
        for sb in &raw_boxes {
            let b = sb.bbox;
            // Filter out full-width horizontal artifacts or legend borders
            if b.w > plot.w * 0.40 || b.w < 10.0 || b.h < 6.0 {
                continue;
            }
            let touches_from_above =
                (b.bottom() as f64 - baseline_px).abs() <= 10.0 && b.y < baseline_px as f32;
            let touches_from_below =
                (b.y as f64 - baseline_px).abs() <= 10.0 && b.bottom() > baseline_px as f32;

            if touches_from_above && (!y_axis.inverted || has_negative) {
                let parts = maybe_split_stacked_box(&rgb, sb, paper_luma);
                for (rect, level) in parts {
                    let sig = sample_signature(&rgb, rect, paper_luma);
                    let base_end = if level == 0 {
                        baseline_px
                    } else {
                        rect.bottom() as f64
                    };
                    bars.push(DetectedBar {
                        bbox: rect,
                        value_end_px: rect.y as f64,
                        base_end_px: base_end,
                        edge_sigma_px: 0.9,
                        slot_center_px: rect.cx(),
                        ink: sig,
                        stack_level: level,
                    });
                }
            } else if touches_from_below && (y_axis.inverted || has_negative) {
                bars.push(DetectedBar {
                    bbox: b,
                    value_end_px: b.bottom() as f64,
                    base_end_px: baseline_px,
                    edge_sigma_px: 0.9,
                    slot_center_px: b.cx(),
                    ink: sb.ink.clone(),
                    stack_level: 0,
                });
            }
        }

        let cats = extract_categories(words, plot, false, y_axis.inverted, transform);
        if let Some(chart) = assemble_bar_chart(
            "contour_scene",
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
            transform.clone(),
            paper_luma,
            config.use_texture,
        ) {
            return ChartExtraction {
                schema: "gutenberg.chart.v1".to_owned(),
                reader: "contour_scene".to_owned(),
                status: "ok".to_owned(),
                rejection_reason: None,
                elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
                charts: vec![chart],
            };
        }
        if let Some(chart) = crate::line_reader::recover_line_chart(
            "contour_scene",
            &rgb,
            words,
            plot,
            baseline_px,
            axes,
            cats,
            legend,
            legend_box,
            title,
            transform.clone(),
            paper_luma,
            config.use_texture,
        ) {
            return ChartExtraction {
                schema: "gutenberg.chart.v1".to_owned(),
                reader: "contour_scene".to_owned(),
                status: "ok".to_owned(),
                rejection_reason: None,
                elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
                charts: vec![chart],
            };
        }
        return rejected(
            "contour_scene",
            "Contour vectorizer found axis but insufficient baseline-seated bars or curves",
            start,
        );
    }

    if let Some(x_axis) = x_cal {
        let baseline_px = vs.coord as f64;
        let baseline_val = (x_axis.value_at(baseline_px) * 100.0).round() / 100.0;
        let raw_boxes =
            extract_bar_boxes_cc(&rgb, plot, paper_luma, words, legend_box, &[], 0.0, true);
        let mut bars = Vec::new();
        for sb in raw_boxes {
            let b = sb.bbox;
            if b.h > plot.h * 0.40 || b.h < 10.0 || b.w < 6.0 {
                continue;
            }
            if (b.x as f64 - baseline_px).abs() <= 12.0 {
                bars.push(DetectedBar {
                    bbox: b,
                    value_end_px: b.right() as f64,
                    base_end_px: baseline_px,
                    edge_sigma_px: 0.9,
                    slot_center_px: b.cy(),
                    ink: sb.ink,
                    stack_level: 0,
                });
            }
        }
        let cats = extract_categories(words, plot, true, false, transform);
        if let Some(chart) = assemble_bar_chart(
            "contour_scene",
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
            transform.clone(),
            paper_luma,
            config.use_texture,
        ) {
            return ChartExtraction {
                schema: "gutenberg.chart.v1".to_owned(),
                reader: "contour_scene".to_owned(),
                status: "ok".to_owned(),
                rejection_reason: None,
                elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
                charts: vec![chart],
            };
        }
    }

    rejected(
        "contour_scene",
        "No calibrated quantitative axis recovered by contour reader",
        start,
    )
}
