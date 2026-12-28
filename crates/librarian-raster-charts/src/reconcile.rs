//! Dual-reader reconciliation (graduation by graduation and mark by mark)
//! plus annotated visual evidence PNG rendering for human & Root inspection.

use crate::ink::PxRect;
use crate::types::{ChartExtraction, ObservationState, RecoveredChart};
use anyhow::Result;
use image::{DynamicImage, Rgb, RgbImage};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct GraduationDisagreement {
    pub axis: String,
    pub label: String,
    pub value: f64,
    pub direct_px: Option<f64>,
    pub contour_px: Option<f64>,
    pub delta_px: Option<f64>,
    pub delta_units: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct MarkDisagreement {
    pub category: String,
    pub series_direct: Option<String>,
    pub series_contour: Option<String>,
    pub direct_value: Option<f64>,
    pub contour_value: Option<f64>,
    pub delta_units: Option<f64>,
    pub bbox_iou: Option<f32>,
    /// `"agreed"`, `"minor_delta"`, `"series_disagreement"`, `"value_disagreement"`, `"state_disagreement"`, or `"one_sided"`.
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ReconciliationReport {
    pub direct_status: String,
    pub contour_status: String,
    pub both_agreed: bool,
    pub max_graduation_delta_px: f64,
    pub max_value_delta_units: f64,
    pub series_agreement: bool,
    pub graduations: Vec<GraduationDisagreement>,
    pub marks: Vec<MarkDisagreement>,
    pub summary: String,
}

/// Compare two independent readers (`direct_pixel` vs `contour_scene`) down to
/// every individual graduation and every individual mark.
pub fn reconcile(direct: &ChartExtraction, contour: &ChartExtraction) -> ReconciliationReport {
    let dc = direct.charts.first();
    let cc = contour.charts.first();

    match (dc, cc) {
        (None, None) => ReconciliationReport {
            direct_status: direct.status.clone(),
            contour_status: contour.status.clone(),
            both_agreed: true,
            max_graduation_delta_px: 0.0,
            max_value_delta_units: 0.0,
            series_agreement: true,
            graduations: Vec::new(),
            marks: Vec::new(),
            summary: format!(
                "Both readers rejected input (direct: {}; contour: {})",
                direct.rejection_reason.as_deref().unwrap_or("none"),
                contour.rejection_reason.as_deref().unwrap_or("none")
            ),
        },
        (Some(_), None) | (None, Some(_)) => ReconciliationReport {
            direct_status: direct.status.clone(),
            contour_status: contour.status.clone(),
            both_agreed: false,
            max_graduation_delta_px: 0.0,
            max_value_delta_units: 0.0,
            series_agreement: false,
            graduations: Vec::new(),
            marks: Vec::new(),
            summary: format!(
                "One-sided detection: direct={} ({}), contour={} ({})",
                direct.status,
                direct.rejection_reason.as_deref().unwrap_or("ok"),
                contour.status,
                contour.rejection_reason.as_deref().unwrap_or("ok"),
            ),
        },
        (Some(a), Some(b)) => reconcile_charts(a, b),
    }
}

fn reconcile_charts(a: &RecoveredChart, b: &RecoveredChart) -> ReconciliationReport {
    let mut graduations = Vec::new();
    let mut max_grad_px = 0.0f64;

    for ax_a in &a.axes {
        let ax_b = b.axes.iter().find(|x| x.side == ax_a.side);
        for ta in &ax_a.ticks {
            let tb = ax_b.and_then(|ab| {
                ab.ticks
                    .iter()
                    .find(|t| (t.value - ta.value).abs() <= 1e-6 * ta.value.abs().max(1.0))
            });
            let (cpx, dpx, du) = match tb {
                Some(t) => {
                    let d = ta.pixel_pos - t.pixel_pos;
                    max_grad_px = max_grad_px.max(d.abs());
                    (
                        Some(t.pixel_pos),
                        Some(d),
                        Some(d.abs() * ax_a.units_per_px_mid),
                    )
                }
                None => (None, None, None),
            };
            graduations.push(GraduationDisagreement {
                axis: ax_a.side.clone(),
                label: ta.label.clone(),
                value: ta.value,
                direct_px: Some(ta.pixel_pos),
                contour_px: cpx,
                delta_px: dpx,
                delta_units: du,
            });
        }
    }

    let mut marks = Vec::new();
    let mut max_val_delta = 0.0f64;
    let mut series_agreement = a.series_assignment_status == b.series_assignment_status;
    let mut all_ok = series_agreement;

    let ax_span = a
        .axes
        .first()
        .map(|ax| (ax.high_value - ax.low_value).abs().max(1.0))
        .unwrap_or(100.0);

    for (s_idx, sa) in a.series.iter().enumerate() {
        // Match series in `b` by name first, then by slot_index
        let sb = b
            .series
            .iter()
            .find(|s| sa.name.is_some() && s.name == sa.name)
            .or_else(|| b.series.iter().find(|s| s.slot_index == sa.slot_index))
            .or_else(|| b.series.get(s_idx));

        if let Some(sb_ref) = sb
            && sa.name != sb_ref.name
        {
            series_agreement = false;
            all_ok = false;
        }

        for (c_idx, cat) in a.categories.iter().enumerate() {
            let oa = sa.values.get(c_idx);
            let ob = sb.and_then(|s| s.values.get(c_idx));
            let (status, dv, cv, delta, iou) = match (oa, ob) {
                (Some(va), Some(vb)) => {
                    let iou = match (va.mark_bbox_px, vb.mark_bbox_px) {
                        (Some(ra), Some(rb)) => Some(ra.iou(rb)),
                        _ => None,
                    };
                    if va.state != vb.state {
                        all_ok = false;
                        (
                            "state_disagreement".to_owned(),
                            va.number,
                            vb.number,
                            None,
                            iou,
                        )
                    } else if va.state == ObservationState::Missing {
                        ("agreed".to_owned(), None, None, Some(0.0), iou)
                    } else if sa.name != sb.and_then(|s| s.name.clone()) {
                        all_ok = false;
                        let d = va.number.zip(vb.number).map(|(x, y)| (x - y).abs());
                        (
                            "series_disagreement".to_owned(),
                            va.number,
                            vb.number,
                            d,
                            iou,
                        )
                    } else if let (Some(x), Some(y)) = (va.number, vb.number) {
                        let d = (x - y).abs();
                        max_val_delta = max_val_delta.max(d);
                        let st = if d <= 0.01 * ax_span + 0.5 {
                            "agreed"
                        } else if d <= 0.025 * ax_span + 1.0 {
                            "minor_delta"
                        } else {
                            all_ok = false;
                            "value_disagreement"
                        };
                        (st.to_owned(), Some(x), Some(y), Some(d), iou)
                    } else {
                        ("agreed".to_owned(), va.number, vb.number, None, iou)
                    }
                }
                (Some(va), None) => {
                    all_ok = false;
                    ("one_sided".to_owned(), va.number, None, None, None)
                }
                _ => ("agreed".to_owned(), None, None, None, None),
            };

            marks.push(MarkDisagreement {
                category: cat.text.clone(),
                series_direct: sa.name.clone(),
                series_contour: sb.and_then(|s| s.name.clone()),
                direct_value: dv,
                contour_value: cv,
                delta_units: delta,
                bbox_iou: iou,
                status,
            });
        }
    }

    let summary = format!(
        "Graduations max delta: {:.2} px | Marks max delta: {:.2} units | Series agreement: {} | Status: direct={} contour={}",
        max_grad_px,
        max_val_delta,
        series_agreement,
        a.series_assignment_status,
        b.series_assignment_status,
    );

    ReconciliationReport {
        direct_status: "ok".to_owned(),
        contour_status: "ok".to_owned(),
        both_agreed: all_ok,
        max_graduation_delta_px: (max_grad_px * 1000.0).round() / 1000.0,
        max_value_delta_units: (max_val_delta * 1000.0).round() / 1000.0,
        series_agreement,
        graduations,
        marks,
        summary,
    }
}

/// Render an annotated inspection sheet PNG showing:
/// - Plot frame & calibrated baseline
/// - Every tick graduation line & mark
/// - Every detected bar bounding box color-coded by series (or amber when abstaining)
/// - A bottom evidence strip zooming 4x into every legend swatch and representative bar
///   interiors so a reviewer can immediately inspect disputed inks/hatching!
pub fn render_evidence_sheet(
    src: &DynamicImage,
    chart: &RecoveredChart,
    out_path: &Path,
) -> Result<()> {
    let base = src.to_rgb8();
    let (w, h) = (base.width(), base.height());
    let strip_h = 190u32;
    let mut canvas = RgbImage::from_pixel(w, h + strip_h, Rgb([248, 248, 248]));

    // Copy original sheet on top
    for y in 0..h {
        for x in 0..w {
            canvas.put_pixel(x, y, *base.get_pixel(x, y));
        }
    }

    // Draw plot box in subtle blue
    draw_rect(&mut canvas, chart.plot_bbox_px, Rgb([30, 110, 210]), 2);

    // Draw baseline in magenta
    let is_horiz = matches!(chart.kind, crate::types::ChartKind::HorizontalBar);
    if is_horiz {
        draw_vline(
            &mut canvas,
            chart.baseline_px.round() as i32,
            chart.plot_bbox_px.y as i32,
            chart.plot_bbox_px.bottom() as i32,
            Rgb([200, 40, 180]),
            2,
        );
    } else {
        draw_hline(
            &mut canvas,
            chart.baseline_px.round() as i32,
            chart.plot_bbox_px.x as i32,
            chart.plot_bbox_px.right() as i32,
            Rgb([200, 40, 180]),
            2,
        );
    }

    // Draw calibrated tick anchors in teal
    for ax in &chart.axes {
        for t in &ax.ticks {
            if ax.side == "x" {
                draw_vline(
                    &mut canvas,
                    t.pixel_pos.round() as i32,
                    chart.plot_bbox_px.bottom() as i32 - 8,
                    chart.plot_bbox_px.bottom() as i32 + 10,
                    Rgb([0, 165, 145]),
                    2,
                );
            } else {
                let sx = if ax.side == "y2" {
                    chart.plot_bbox_px.right() as i32
                } else {
                    chart.plot_bbox_px.x as i32
                };
                draw_hline(
                    &mut canvas,
                    t.pixel_pos.round() as i32,
                    sx - 12,
                    sx + 12,
                    Rgb([0, 165, 145]),
                    2,
                );
            }
        }
    }

    // Palette for series overlays (amber when ambiguous/abstained!)
    let palette = [
        Rgb([220, 45, 45]),
        Rgb([25, 145, 65]),
        Rgb([35, 95, 220]),
        Rgb([160, 50, 195]),
    ];
    let amber = Rgb([230, 145, 10]);
    let conflict_col = Rgb([240, 20, 220]);

    for (s_idx, s) in chart.series.iter().enumerate() {
        let col = if chart.series_assignment_status == "ambiguous" {
            amber
        } else {
            palette[s_idx % palette.len()]
        };
        if let Some(l_idx) = s.legend_swatch_index
            && let Some(sw) = chart.legend.get(l_idx)
        {
            draw_rect(&mut canvas, sw.swatch_bbox_px, col, 3);
        }
        for obs in &s.values {
            if let Some(r) = obs.mark_bbox_px {
                let c = if obs.state == ObservationState::Conflict {
                    conflict_col
                } else {
                    col
                };
                draw_rect(&mut canvas, r, c, 2);
            }
        }
    }

    // Also outline legend swatches in amber if abstained
    if chart.series_assignment_status == "ambiguous" {
        for sw in &chart.legend {
            draw_rect(&mut canvas, sw.swatch_bbox_px, amber, 3);
        }
    }

    // Bottom evidence strip: 4x zoomed crops of each legend swatch and first representative bar of each series
    draw_hline(&mut canvas, h as i32, 0, w as i32 - 1, Rgb([90, 90, 90]), 2);
    let mut cursor_x = 20u32;
    let strip_y = h + 20;

    for (i, sw) in chart.legend.iter().enumerate() {
        let col = if chart.series_assignment_status == "ambiguous" {
            amber
        } else {
            palette[i % palette.len()]
        };
        cursor_x = paste_zoom_crop(
            &mut canvas,
            &base,
            sw.swatch_bbox_px,
            cursor_x,
            strip_y,
            130,
            130,
            col,
        );
        cursor_x += 18;
    }
    // Separator
    if cursor_x + 20 < w {
        draw_vline(
            &mut canvas,
            cursor_x as i32,
            strip_y as i32,
            (strip_y + 130) as i32,
            Rgb([140, 140, 140]),
            2,
        );
        cursor_x += 22;
    }
    // Representative bar interior crop per series
    for (s_idx, s) in chart.series.iter().enumerate() {
        if let Some(obs) = s
            .values
            .iter()
            .find(|v| v.mark_bbox_px.is_some() && v.state == ObservationState::Present)
            && let Some(r) = obs.mark_bbox_px
        {
            let col = if chart.series_assignment_status == "ambiguous" {
                amber
            } else {
                palette[s_idx % palette.len()]
            };
            // Crop a square-ish window from the bar's upper interior
            let sample_h = r.h.min(r.w * 1.4).max(16.0);
            let sample_rect = PxRect::new(r.x, r.y + (r.h - sample_h) * 0.35, r.w, sample_h);
            cursor_x = paste_zoom_crop(
                &mut canvas,
                &base,
                sample_rect,
                cursor_x,
                strip_y,
                130,
                130,
                col,
            );
            cursor_x += 18;
        }
    }

    canvas.save(out_path)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn paste_zoom_crop(
    dst: &mut RgbImage,
    src: &RgbImage,
    rect: PxRect,
    dx0: u32,
    dy0: u32,
    box_w: u32,
    box_h: u32,
    border: Rgb<u8>,
) -> u32 {
    if dx0 + box_w + 4 >= dst.width() || dy0 + box_h + 4 >= dst.height() {
        return dx0;
    }
    let sx0 = rect.x.floor().max(0.0) as u32;
    let sy0 = rect.y.floor().max(0.0) as u32;
    let sw = rect.w.ceil().max(1.0) as u32;
    let sh = rect.h.ceil().max(1.0) as u32;

    for py in 0..box_h {
        let sy = (sy0 + (py * sh) / box_h).min(src.height() - 1);
        for px in 0..box_w {
            let sx = (sx0 + (px * sw) / box_w).min(src.width() - 1);
            dst.put_pixel(dx0 + px, dy0 + py, *src.get_pixel(sx, sy));
        }
    }
    draw_rect(
        dst,
        PxRect::new(dx0 as f32, dy0 as f32, box_w as f32, box_h as f32),
        border,
        3,
    );
    dx0 + box_w
}

fn draw_rect(img: &mut RgbImage, r: PxRect, color: Rgb<u8>, thickness: i32) {
    let x0 = r.x.round() as i32;
    let y0 = r.y.round() as i32;
    let x1 = r.right().round() as i32;
    let y1 = r.bottom().round() as i32;
    draw_hline(img, y0, x0, x1, color, thickness);
    draw_hline(img, y1, x0, x1, color, thickness);
    draw_vline(img, x0, y0, y1, color, thickness);
    draw_vline(img, x1, y0, y1, color, thickness);
}

fn draw_hline(img: &mut RgbImage, y: i32, x0: i32, x1: i32, color: Rgb<u8>, thickness: i32) {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let lo = x0.min(x1).max(0);
    let hi = x0.max(x1).min(w - 1);
    for dy in 0..thickness {
        let yy = y + dy - thickness / 2;
        if yy >= 0 && yy < h {
            for x in lo..=hi {
                img.put_pixel(x as u32, yy as u32, color);
            }
        }
    }
}

fn draw_vline(img: &mut RgbImage, x: i32, y0: i32, y1: i32, color: Rgb<u8>, thickness: i32) {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let lo = y0.min(y1).max(0);
    let hi = y0.max(y1).min(h - 1);
    for dx in 0..thickness {
        let xx = x + dx - thickness / 2;
        if xx >= 0 && xx < w {
            for y in lo..=hi {
                img.put_pixel(xx as u32, y as u32, color);
            }
        }
    }
}
