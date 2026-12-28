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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis_direct: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis_contour: Option<String>,
    pub direct_value: Option<f64>,
    pub contour_value: Option<f64>,
    pub delta_units: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct_measured: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contour_measured: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measured_delta_units: Option<f64>,
    pub bbox_iou: Option<f32>,
    /// `"agreed"`, `"minor_delta"`, `"series_disagreement"`, `"axis_disagreement"`, `"value_disagreement"`, `"measured_disagreement"`, `"state_disagreement"`, or `"one_sided"`.
    pub status: String,
}

/// Explicit accounting of which pipeline stages ran independently across Reader A
/// and Reader B versus which stages were shared, so dual agreement is never
/// over-counted as independent verification of shared steps.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ReaderIndependence {
    pub independent_stages: Vec<String>,
    pub shared_stages: Vec<String>,
    pub agreement_basis: String,
}

/// Answer-key-free intrinsic geometric quality signals for one recovered chart.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct IntrinsicQuality {
    pub overall: f64,
    pub axis_fit_score: f64,
    pub mark_geometry_score: f64,
    pub slot_coverage_score: f64,
    pub ink_margin_score: f64,
    pub mean_axis_rms_px: f64,
    pub mark_width_cv: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ReconciliationReport {
    pub direct_status: String,
    pub contour_status: String,
    pub both_agreed: bool,
    pub max_graduation_delta_px: f64,
    pub max_value_delta_units: f64,
    pub max_measured_delta_units: f64,
    pub series_agreement: bool,
    pub axis_agreement: bool,
    pub category_agreement: bool,
    /// `"agreed"`, `"adjudicated"`, `"abstain"`, `"review_required"`, or `"rejected"`.
    pub adjudication_status: String,
    /// Recommended reader (`"direct_pixel"` or `"contour_scene"`) when settled
    /// without an answer key; `None` when abstaining, rejected, or routing to review.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended_reader: Option<String>,
    pub adjudication_reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct_quality: Option<IntrinsicQuality>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contour_quality: Option<IntrinsicQuality>,
    pub independence: ReaderIndependence,
    pub graduations: Vec<GraduationDisagreement>,
    pub marks: Vec<MarkDisagreement>,
    pub summary: String,
}

fn independence_for_kind(kind: Option<crate::types::ChartKind>) -> ReaderIndependence {
    match kind {
        Some(crate::types::ChartKind::Line) => ReaderIndependence {
            independent_stages: vec![
                "axis_spine_detection".to_owned(),
                "tick_gridline_crosscheck".to_owned(),
            ],
            shared_stages: vec![
                "word_ocr".to_owned(),
                "legend_discovery".to_owned(),
                "line_trace_recovery".to_owned(),
                "series_assignment".to_owned(),
            ],
            agreement_basis: "Axis calibration and tick geometry are independent; line curve tracing and legend matching are shared.".to_owned(),
        },
        _ => ReaderIndependence {
            independent_stages: vec![
                "axis_spine_detection".to_owned(),
                "tick_gridline_crosscheck".to_owned(),
                "bar_segmentation".to_owned(),
                "bar_height_measurement".to_owned(),
            ],
            shared_stages: vec![
                "word_ocr".to_owned(),
                "legend_discovery".to_owned(),
                "series_assignment".to_owned(),
                "bar_table_assembly".to_owned(),
            ],
            agreement_basis: "Axis geometry, bar segmentation, and bar height measurements are independent; OCR words, legend discovery, and ink-to-legend matching are shared.".to_owned(),
        },
    }
}

/// Score a recovered chart purely from intrinsic geometric consistency, with no answer key.
pub fn score_intrinsic_quality(chart: &RecoveredChart) -> IntrinsicQuality {
    // 1. Axis calibration fit precision (lower RMS residual + higher R^2 is better)
    let (mean_rms, axis_fit_score) = if chart.axes.is_empty() {
        (99.0, 0.0)
    } else {
        let rms: f64 =
            chart.axes.iter().map(|a| a.rms_residual_px).sum::<f64>() / chart.axes.len() as f64;
        let r2: f64 = chart.axes.iter().map(|a| a.r_squared).sum::<f64>() / chart.axes.len() as f64;
        let s = (1.0 / (1.0 + rms / 1.5)) * r2.clamp(0.0, 1.0);
        (rms, s)
    };

    // 2. Mark geometry uniformity (bar width CV catches merged bars & gridline whiskers!)
    let is_horiz = matches!(chart.kind, crate::types::ChartKind::HorizontalBar);
    let is_line = matches!(chart.kind, crate::types::ChartKind::Line);
    let (mark_width_cv, mark_geometry_score) = if is_line {
        let total = (chart.series.len() * chart.categories.len()).max(1);
        let present = chart
            .series
            .iter()
            .flat_map(|s| s.values.iter())
            .filter(|v| v.state != ObservationState::Missing)
            .count();
        (None, (present as f64 / total as f64).clamp(0.0, 1.0))
    } else {
        let breadths: Vec<f64> = chart
            .series
            .iter()
            .flat_map(|s| s.values.iter())
            .filter_map(|v| {
                v.mark_bbox_px
                    .map(|r| if is_horiz { r.h as f64 } else { r.w as f64 })
            })
            .filter(|&b| b > 1.0)
            .collect();
        if breadths.len() >= 2 {
            let mean = breadths.iter().sum::<f64>() / breadths.len() as f64;
            let var =
                breadths.iter().map(|b| (b - mean).powi(2)).sum::<f64>() / breadths.len() as f64;
            let cv = var.sqrt() / mean.max(1.0);
            // CV <= 0.06 -> ~1.0; CV = 0.25 -> ~0.55; CV = 0.60 -> ~0.18
            let score = (1.0 / (1.0 + (cv / 0.22).powi(2))).clamp(0.0, 1.0);
            (Some((cv * 1000.0).round() / 1000.0), score)
        } else {
            (None, 0.5)
        }
    };

    // 3. Slot coverage (penalize empty/dropped cells without rewarding hallucinated extra series)
    let expected_slots = (chart.series.len() * chart.categories.len()).max(1);
    let filled_slots = chart
        .series
        .iter()
        .flat_map(|s| s.values.iter())
        .filter(|v| v.state != ObservationState::Missing)
        .count();
    let mut slot_coverage_score = (filled_slots as f64 / expected_slots as f64).clamp(0.0, 1.0);
    if !chart.legend.is_empty() && chart.series.len() != chart.legend.len() {
        slot_coverage_score *= 0.85;
    }

    // 4. Ink assignment margin (higher margin between assigned swatch & competitor is cleaner)
    let ink_margin_score = if chart.series.len() <= 1 {
        1.0
    } else if chart.series_assignment_status == "ambiguous" {
        0.0
    } else {
        (chart.separability.median_mark_margin as f64).clamp(0.0, 1.0)
    };

    let overall = 0.30 * axis_fit_score
        + 0.35 * mark_geometry_score
        + 0.20 * slot_coverage_score
        + 0.15 * ink_margin_score;

    IntrinsicQuality {
        overall: (overall * 1000.0).round() / 1000.0,
        axis_fit_score: (axis_fit_score * 1000.0).round() / 1000.0,
        mark_geometry_score: (mark_geometry_score * 1000.0).round() / 1000.0,
        slot_coverage_score: (slot_coverage_score * 1000.0).round() / 1000.0,
        ink_margin_score: (ink_margin_score * 1000.0).round() / 1000.0,
        mean_axis_rms_px: (mean_rms * 1000.0).round() / 1000.0,
        mark_width_cv,
    }
}

/// Compare two readers (`direct_pixel` vs `contour_scene`) down to every
/// individual graduation and mark, and adjudicate using intrinsic geometry alone.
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
            max_measured_delta_units: 0.0,
            series_agreement: true,
            axis_agreement: true,
            category_agreement: true,
            adjudication_status: "rejected".to_owned(),
            recommended_reader: None,
            adjudication_reason: "Both readers rejected input as non-chart".to_owned(),
            direct_quality: None,
            contour_quality: None,
            independence: independence_for_kind(None),
            graduations: Vec::new(),
            marks: Vec::new(),
            summary: format!(
                "Both readers rejected input (direct: {}; contour: {})",
                direct.rejection_reason.as_deref().unwrap_or("none"),
                contour.rejection_reason.as_deref().unwrap_or("none")
            ),
        },
        (Some(a), None) => ReconciliationReport {
            direct_status: direct.status.clone(),
            contour_status: contour.status.clone(),
            both_agreed: false,
            max_graduation_delta_px: 0.0,
            max_value_delta_units: 0.0,
            max_measured_delta_units: 0.0,
            series_agreement: false,
            axis_agreement: false,
            category_agreement: false,
            adjudication_status: "review_required".to_owned(),
            recommended_reader: None,
            adjudication_reason:
                "Only direct_pixel detected a chart; route one-sided detection to human review"
                    .to_owned(),
            direct_quality: Some(score_intrinsic_quality(a)),
            contour_quality: None,
            independence: independence_for_kind(Some(a.kind)),
            graduations: Vec::new(),
            marks: Vec::new(),
            summary: format!(
                "One-sided detection: direct=ok, contour={} ({})",
                contour.status,
                contour.rejection_reason.as_deref().unwrap_or("ok"),
            ),
        },
        (None, Some(b)) => ReconciliationReport {
            direct_status: direct.status.clone(),
            contour_status: contour.status.clone(),
            both_agreed: false,
            max_graduation_delta_px: 0.0,
            max_value_delta_units: 0.0,
            max_measured_delta_units: 0.0,
            series_agreement: false,
            axis_agreement: false,
            category_agreement: false,
            adjudication_status: "review_required".to_owned(),
            recommended_reader: None,
            adjudication_reason:
                "Only contour_scene detected a chart; route one-sided detection to human review"
                    .to_owned(),
            direct_quality: None,
            contour_quality: Some(score_intrinsic_quality(b)),
            independence: independence_for_kind(Some(b.kind)),
            graduations: Vec::new(),
            marks: Vec::new(),
            summary: format!(
                "One-sided detection: direct={} ({}), contour=ok",
                direct.status,
                direct.rejection_reason.as_deref().unwrap_or("ok"),
            ),
        },
        (Some(a), Some(b)) => reconcile_charts(a, b),
    }
}

fn norm_key(s: &str) -> String {
    s.trim().to_ascii_lowercase()
}

fn axis_span_for(chart: &RecoveredChart, side: &str) -> Option<f64> {
    chart
        .axes
        .iter()
        .find(|ax| ax.side == side)
        .or_else(|| chart.axes.first())
        .map(|ax| (ax.high_value - ax.low_value).abs().max(1.0))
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
            let (cpx, dpx, du) = match (tb, ax_b) {
                (Some(t), Some(ab)) => {
                    let d = ta.pixel_pos - t.pixel_pos;
                    max_grad_px = max_grad_px.max(d.abs());
                    let upp = 0.5 * (ax_a.units_per_px_mid + ab.units_per_px_mid);
                    (Some(t.pixel_pos), Some(d), Some(d.abs() * upp))
                }
                _ => (None, None, None),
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
    // Include any ticks present only in `b` so graduation reporting is symmetric.
    for ax_b in &b.axes {
        let ax_a = a.axes.iter().find(|x| x.side == ax_b.side);
        for tb in &ax_b.ticks {
            let matched = ax_a.is_some_and(|aa| {
                aa.ticks
                    .iter()
                    .any(|t| (t.value - tb.value).abs() <= 1e-6 * tb.value.abs().max(1.0))
            });
            if !matched {
                graduations.push(GraduationDisagreement {
                    axis: ax_b.side.clone(),
                    label: tb.label.clone(),
                    value: tb.value,
                    direct_px: None,
                    contour_px: Some(tb.pixel_pos),
                    delta_px: None,
                    delta_units: None,
                });
            }
        }
    }

    // 1. Bidirectional 1-to-1 category alignment (symmetric under reader swap).
    let mut cat_b_used = vec![false; b.categories.len()];
    let mut cat_a_match: Vec<Option<usize>> = vec![None; a.categories.len()];
    for (i, ca) in a.categories.iter().enumerate() {
        let ka = norm_key(&ca.text);
        if !ka.is_empty()
            && let Some((j, _)) = b
                .categories
                .iter()
                .enumerate()
                .find(|(j, cb)| !cat_b_used[*j] && norm_key(&cb.text) == ka)
        {
            cat_a_match[i] = Some(j);
            cat_b_used[j] = true;
        }
    }
    // Pair remaining unmatched same-index slots only when both are unmatched (still flags category disagreement).
    let mut cat_pairs: Vec<(Option<usize>, Option<usize>, String)> = Vec::new();
    let mut category_agreement = a.categories.len() == b.categories.len();
    for (i, ca) in a.categories.iter().enumerate() {
        if let Some(j) = cat_a_match[i] {
            cat_pairs.push((Some(i), Some(j), ca.text.clone()));
        } else if i < b.categories.len() && !cat_b_used[i] {
            cat_b_used[i] = true;
            category_agreement = false;
            cat_pairs.push((
                Some(i),
                Some(i),
                format!("{} / {}", ca.text, b.categories[i].text),
            ));
        } else {
            category_agreement = false;
            cat_pairs.push((Some(i), None, ca.text.clone()));
        }
    }
    for (j, cb) in b.categories.iter().enumerate() {
        if !cat_b_used[j] {
            category_agreement = false;
            cat_pairs.push((None, Some(j), cb.text.clone()));
        }
    }

    // 2. Bidirectional 1-to-1 series alignment (symmetric under reader swap).
    let mut ser_b_used = vec![false; b.series.len()];
    let mut ser_a_match: Vec<Option<usize>> = vec![None; a.series.len()];
    for (i, sa) in a.series.iter().enumerate() {
        if sa.name.is_some()
            && let Some((j, _)) = b
                .series
                .iter()
                .enumerate()
                .find(|(j, sb)| !ser_b_used[*j] && sb.name == sa.name)
        {
            ser_a_match[i] = Some(j);
            ser_b_used[j] = true;
        }
    }
    for (i, sa) in a.series.iter().enumerate() {
        if ser_a_match[i].is_none()
            && let Some((j, _)) = b
                .series
                .iter()
                .enumerate()
                .find(|(j, sb)| !ser_b_used[*j] && sb.slot_index == sa.slot_index)
        {
            ser_a_match[i] = Some(j);
            ser_b_used[j] = true;
        }
    }
    let mut ser_pairs: Vec<(Option<usize>, Option<usize>)> = Vec::new();
    for (i, m) in ser_a_match.iter().enumerate() {
        ser_pairs.push((Some(i), *m));
    }
    for (j, used) in ser_b_used.iter().enumerate() {
        if !*used {
            ser_pairs.push((None, Some(j)));
        }
    }

    let mut marks = Vec::new();
    let mut max_val_delta = 0.0f64;
    let mut max_meas_delta = 0.0f64;
    let mut series_agreement = a.series_assignment_status == b.series_assignment_status
        && a.series.len() == b.series.len();
    let mut axis_agreement = a.axis_assignment_status == b.axis_assignment_status;
    let mut all_ok = series_agreement && axis_agreement && category_agreement;

    for (sa_idx, sb_idx) in ser_pairs {
        let sa = sa_idx.map(|i| &a.series[i]);
        let sb = sb_idx.map(|j| &b.series[j]);

        match (sa, sb) {
            (Some(sa_ref), Some(sb_ref)) => {
                if sa_ref.name != sb_ref.name {
                    series_agreement = false;
                    all_ok = false;
                }
                if sa_ref.axis != sb_ref.axis {
                    axis_agreement = false;
                    all_ok = false;
                }
            }
            _ => {
                series_agreement = false;
                all_ok = false;
            }
        }

        let span_a = sa.and_then(|s| axis_span_for(a, &s.axis));
        let span_b = sb.and_then(|s| axis_span_for(b, &s.axis));
        let ax_span = match (span_a, span_b) {
            (Some(x), Some(y)) => 0.5 * (x + y),
            (Some(x), None) | (None, Some(x)) => x,
            (None, None) => 100.0,
        };
        let minor_tol = 0.01 * ax_span + 0.5;
        let major_tol = 0.025 * ax_span + 1.0;

        for (ca_idx, cb_idx, cat_label) in &cat_pairs {
            let oa = sa.and_then(|s| ca_idx.and_then(|i| s.values.get(i)));
            let ob = sb.and_then(|s| cb_idx.and_then(|j| s.values.get(j)));
            let axis_a = sa.map(|s| s.axis.clone());
            let axis_b = sb.map(|s| s.axis.clone());
            let name_a = sa.and_then(|s| s.name.clone());
            let name_b = sb.and_then(|s| s.name.clone());

            let (status, dv, cv, delta, dm, cm, mdelta, iou) = match (oa, ob) {
                (Some(va), Some(vb)) => {
                    let iou = match (va.mark_bbox_px, vb.mark_bbox_px) {
                        (Some(ra), Some(rb)) => Some(ra.iou(rb)),
                        _ => None,
                    };
                    let val_d = va.number.zip(vb.number).map(|(x, y)| (x - y).abs());
                    let meas_d = va
                        .measured_number
                        .zip(vb.measured_number)
                        .map(|(x, y)| (x - y).abs());
                    if let Some(d) = val_d {
                        max_val_delta = max_val_delta.max(d);
                    }
                    if let Some(d) = meas_d {
                        max_meas_delta = max_meas_delta.max(d);
                    }

                    if va.state != vb.state {
                        all_ok = false;
                        (
                            "state_disagreement".to_owned(),
                            va.number,
                            vb.number,
                            val_d,
                            va.measured_number,
                            vb.measured_number,
                            meas_d,
                            iou,
                        )
                    } else if va.state == ObservationState::Missing {
                        (
                            "agreed".to_owned(),
                            None,
                            None,
                            Some(0.0),
                            None,
                            None,
                            Some(0.0),
                            iou,
                        )
                    } else if name_a != name_b {
                        all_ok = false;
                        (
                            "series_disagreement".to_owned(),
                            va.number,
                            vb.number,
                            val_d,
                            va.measured_number,
                            vb.measured_number,
                            meas_d,
                            iou,
                        )
                    } else if axis_a != axis_b {
                        all_ok = false;
                        (
                            "axis_disagreement".to_owned(),
                            va.number,
                            vb.number,
                            val_d,
                            va.measured_number,
                            vb.measured_number,
                            meas_d,
                            iou,
                        )
                    } else if va.number.is_some() != vb.number.is_some()
                        || val_d.is_some_and(|d| d > major_tol)
                    {
                        all_ok = false;
                        (
                            "value_disagreement".to_owned(),
                            va.number,
                            vb.number,
                            val_d,
                            va.measured_number,
                            vb.measured_number,
                            meas_d,
                            iou,
                        )
                    } else if va.measured_number.is_some() != vb.measured_number.is_some()
                        || meas_d.is_some_and(|d| d > major_tol)
                    {
                        all_ok = false;
                        (
                            "measured_disagreement".to_owned(),
                            va.number,
                            vb.number,
                            val_d,
                            va.measured_number,
                            vb.measured_number,
                            meas_d,
                            iou,
                        )
                    } else if val_d.is_some_and(|d| d > minor_tol)
                        || meas_d.is_some_and(|d| d > minor_tol)
                    {
                        (
                            "minor_delta".to_owned(),
                            va.number,
                            vb.number,
                            val_d,
                            va.measured_number,
                            vb.measured_number,
                            meas_d,
                            iou,
                        )
                    } else {
                        (
                            "agreed".to_owned(),
                            va.number,
                            vb.number,
                            val_d,
                            va.measured_number,
                            vb.measured_number,
                            meas_d,
                            iou,
                        )
                    }
                }
                (Some(va), None) => {
                    all_ok = false;
                    (
                        "one_sided".to_owned(),
                        va.number,
                        None,
                        None,
                        va.measured_number,
                        None,
                        None,
                        None,
                    )
                }
                (None, Some(vb)) => {
                    all_ok = false;
                    (
                        "one_sided".to_owned(),
                        None,
                        vb.number,
                        None,
                        None,
                        vb.measured_number,
                        None,
                        None,
                    )
                }
                (None, None) => (
                    "agreed".to_owned(),
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                ),
            };

            marks.push(MarkDisagreement {
                category: cat_label.clone(),
                series_direct: name_a,
                series_contour: name_b,
                axis_direct: axis_a,
                axis_contour: axis_b,
                direct_value: dv,
                contour_value: cv,
                delta_units: delta,
                direct_measured: dm,
                contour_measured: cm,
                measured_delta_units: mdelta,
                bbox_iou: iou,
                status,
            });
        }
    }

    let dq = score_intrinsic_quality(a);
    let cq = score_intrinsic_quality(b);

    let (adjudication_status, recommended_reader, adjudication_reason) = if a
        .series_assignment_status
        == "ambiguous"
        || b.series_assignment_status == "ambiguous"
        || a.axis_assignment_status == "ambiguous"
        || b.axis_assignment_status == "ambiguous"
    {
        (
            "abstain".to_owned(),
            None,
            format!(
                "Conservative abstention preserved (series: direct={}, contour={}; axis: direct={}, contour={}); neither reader's guess overrides an ambiguous assignment",
                a.series_assignment_status,
                b.series_assignment_status,
                a.axis_assignment_status,
                b.axis_assignment_status,
            ),
        )
    } else if all_ok {
        let pref = if dq.overall >= cq.overall {
            "direct_pixel"
        } else {
            "contour_scene"
        };
        (
            "agreed".to_owned(),
            Some(pref.to_owned()),
            format!(
                "Both readers agreed (max reported delta {:.2}, max measured delta {:.2} units); intrinsic quality direct={:.3} vs contour={:.3}",
                max_val_delta, max_meas_delta, dq.overall, cq.overall
            ),
        )
    } else if (dq.overall - cq.overall).abs() >= 0.06 {
        let (winner, wq, lq) = if dq.overall > cq.overall {
            ("direct_pixel", &dq, &cq)
        } else {
            ("contour_scene", &cq, &dq)
        };
        (
            "adjudicated".to_owned(),
            Some(winner.to_owned()),
            format!(
                "Selected {winner} without answer key (intrinsic quality {:.3} vs {:.3}; axis RMS {:.2} vs {:.2} px; mark_geom {:.2} vs {:.2}; coverage {:.2} vs {:.2})",
                wq.overall,
                lq.overall,
                wq.mean_axis_rms_px,
                lq.mean_axis_rms_px,
                wq.mark_geometry_score,
                lq.mark_geometry_score,
                wq.slot_coverage_score,
                lq.slot_coverage_score,
            ),
        )
    } else {
        (
            "review_required".to_owned(),
            None,
            format!(
                "Readers disagreed with close intrinsic quality (direct={:.3} vs contour={:.3}); routing to human review",
                dq.overall, cq.overall
            ),
        )
    };

    let summary = format!(
        "Graduations max delta: {:.2} px | Marks max delta: {:.2} units (measured {:.2}) | Agreement: series={} axis={} cats={} | Status: direct={}/{} contour={}/{} | Adjudication: {}",
        max_grad_px,
        max_val_delta,
        max_meas_delta,
        series_agreement,
        axis_agreement,
        category_agreement,
        a.series_assignment_status,
        a.axis_assignment_status,
        b.series_assignment_status,
        b.axis_assignment_status,
        adjudication_status,
    );

    ReconciliationReport {
        direct_status: "ok".to_owned(),
        contour_status: "ok".to_owned(),
        both_agreed: all_ok,
        max_graduation_delta_px: (max_grad_px * 1000.0).round() / 1000.0,
        max_value_delta_units: (max_val_delta * 1000.0).round() / 1000.0,
        max_measured_delta_units: (max_meas_delta * 1000.0).round() / 1000.0,
        series_agreement,
        axis_agreement,
        category_agreement,
        adjudication_status,
        recommended_reader,
        adjudication_reason,
        direct_quality: Some(dq),
        contour_quality: Some(cq),
        independence: independence_for_kind(Some(a.kind)),
        graduations,
        marks,
        summary,
    }
}

/// Render an annotated inspection sheet PNG showing:
/// - Plot frame & calibrated baseline
/// - Every tick graduation line & mark
/// - Every detected bar bounding box color-coded by series (or amber when abstaining)
/// - A bottom evidence strip identifying the winning reader & status and zooming 4x into
///   every legend swatch and representative bar interiors so a reviewer can immediately
///   inspect disputed inks/hatching!
pub fn render_evidence_sheet(
    src: &DynamicImage,
    chart: &RecoveredChart,
    out_path: &Path,
) -> Result<()> {
    let base = src.to_rgb8();
    let (w, h) = (base.width(), base.height());
    let banner_h = 28u32;
    let strip_h = 190u32 + banner_h;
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
    let abstained = chart.series_assignment_status == "ambiguous"
        || chart.axis_assignment_status == "ambiguous";

    for (s_idx, s) in chart.series.iter().enumerate() {
        let col = if abstained {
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
    if abstained {
        for sw in &chart.legend {
            draw_rect(&mut canvas, sw.swatch_bbox_px, amber, 3);
        }
    }

    // Reader & status identity banner at top of bottom strip (never obscures the chart).
    let banner_bg = if abstained {
        Rgb([165, 95, 10])
    } else if chart.reader == "contour_scene" {
        Rgb([22, 110, 82])
    } else {
        Rgb([26, 78, 150])
    };
    for y in h..(h + banner_h).min(canvas.height()) {
        for x in 0..w {
            canvas.put_pixel(x, y, banner_bg);
        }
    }
    let label = format!(
        "READER: {} | SERIES: {} | AXIS: {}",
        chart.reader.to_ascii_uppercase(),
        chart.series_assignment_status.to_ascii_uppercase(),
        chart.axis_assignment_status.to_ascii_uppercase(),
    );
    draw_ascii_text(&mut canvas, 12, h + 7, &label, Rgb([255, 255, 255]), 2);

    // Bottom evidence strip: 4x zoomed crops of each legend swatch and first representative bar of each series
    draw_hline(&mut canvas, h as i32, 0, w as i32 - 1, Rgb([90, 90, 90]), 2);
    let mut cursor_x = 20u32;
    let strip_y = h + banner_h + 16;

    for (i, sw) in chart.legend.iter().enumerate() {
        let col = if abstained {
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
            let col = if abstained {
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

fn draw_ascii_text(img: &mut RgbImage, x0: u32, y0: u32, text: &str, color: Rgb<u8>, scale: u32) {
    let mut cx = x0;
    for ch in text.chars() {
        let rows = glyph_5x7(ch);
        for (ry, bits) in rows.iter().enumerate() {
            for rx in 0..5u32 {
                if (bits >> (4 - rx)) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = cx + rx * scale + sx;
                            let py = y0 + ry as u32 * scale + sy;
                            if px < img.width() && py < img.height() {
                                img.put_pixel(px, py, color);
                            }
                        }
                    }
                }
            }
        }
        cx = cx.saturating_add(6 * scale);
        if cx + 6 * scale >= img.width() {
            break;
        }
    }
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
        ':' => [
            0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000,
        ],
        '|' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        '_' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111,
        ],
        '-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        _ => [0; 7],
    }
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
