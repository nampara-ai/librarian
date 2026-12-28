//! Core output types, coordinate transforms, and provenance records for raster chart recovery.

use crate::ink::{InkSignature, PxRect, SwatchSeparability};
use crate::scale::AxisCalibration;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Page-space rectangle in PDF points (72 pt/in), top-left origin.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PageRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Exact affine transform mapping working-crop pixels back to original page points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CropTransform {
    /// One-based page number.
    pub page: u32,
    pub page_width_pts: f32,
    pub page_height_pts: f32,
    /// Crop rectangle in original page points.
    pub crop_rect_pts: PageRect,
    pub crop_width_px: u32,
    pub crop_height_px: u32,
    pub dpi_x: f32,
    pub dpi_y: f32,
    /// Explicit page rotation in degrees (0, 90, 180, 270).
    #[serde(default)]
    pub rotation_deg: f32,
    /// Estimated scan deskew angle in degrees applied or observed during reading.
    #[serde(default)]
    pub deskew_deg: f32,
    /// Affine `[a, b, c, d, e, f]` mapping crop pixel `(px, py)` to page points
    /// `(a*px + c*py + e, b*px + d*py + f)`.
    pub pixel_to_page_pts: [f64; 6],
}

impl CropTransform {
    pub fn identity_at_dpi(page: u32, width_px: u32, height_px: u32, dpi: f32) -> Self {
        let sx = 72.0 / dpi as f64;
        let sy = 72.0 / dpi as f64;
        let w_pt = (width_px as f64 * sx) as f32;
        let h_pt = (height_px as f64 * sy) as f32;
        Self {
            page,
            page_width_pts: w_pt,
            page_height_pts: h_pt,
            crop_rect_pts: PageRect {
                x: 0.0,
                y: 0.0,
                w: w_pt,
                h: h_pt,
            },
            crop_width_px: width_px,
            crop_height_px: height_px,
            dpi_x: dpi,
            dpi_y: dpi,
            rotation_deg: 0.0,
            deskew_deg: 0.0,
            pixel_to_page_pts: [sx, 0.0, 0.0, sy, 0.0, 0.0],
        }
    }

    pub fn for_subcrop(&self, crop_px: PxRect) -> Self {
        let [a, b, c, d, e, f] = self.pixel_to_page_pts;
        let ox = a * crop_px.x as f64 + c * crop_px.y as f64 + e;
        let oy = b * crop_px.x as f64 + d * crop_px.y as f64 + f;
        let rect_pts = self.px_rect_to_page_pts(crop_px);
        Self {
            page: self.page,
            page_width_pts: self.page_width_pts,
            page_height_pts: self.page_height_pts,
            crop_rect_pts: rect_pts,
            crop_width_px: crop_px.w.round().max(1.0) as u32,
            crop_height_px: crop_px.h.round().max(1.0) as u32,
            dpi_x: self.dpi_x,
            dpi_y: self.dpi_y,
            rotation_deg: self.rotation_deg,
            deskew_deg: self.deskew_deg,
            pixel_to_page_pts: [a, b, c, d, ox, oy],
        }
    }

    pub fn px_point_to_page_pts(&self, px: f32, py: f32) -> (f32, f32) {
        let [a, b, c, d, e, f] = self.pixel_to_page_pts;
        let x = a * px as f64 + c * py as f64 + e;
        let y = b * px as f64 + d * py as f64 + f;
        (x as f32, y as f32)
    }

    pub fn px_rect_to_page_pts(&self, r: PxRect) -> PageRect {
        let corners = [
            self.px_point_to_page_pts(r.x, r.y),
            self.px_point_to_page_pts(r.right(), r.y),
            self.px_point_to_page_pts(r.x, r.bottom()),
            self.px_point_to_page_pts(r.right(), r.bottom()),
        ];
        let min_x = corners.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
        let min_y = corners.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
        let max_x = corners
            .iter()
            .map(|p| p.0)
            .fold(f32::NEG_INFINITY, f32::max);
        let max_y = corners
            .iter()
            .map(|p| p.1)
            .fold(f32::NEG_INFINITY, f32::max);
        PageRect {
            x: min_x,
            y: min_y,
            w: (max_x - min_x).max(0.0),
            h: (max_y - min_y).max(0.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChartKind {
    Bar,
    StackedBar,
    HorizontalBar,
    DualAxisBar,
    Line,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ObservationState {
    Present,
    Zero,
    Missing,
    Conflict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ValueSource {
    Printed,
    Measured,
    PrintedAndMeasured,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PrintedReading {
    pub raw_text: String,
    pub number: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word_id: Option<u32>,
    pub bbox_px: PxRect,
    pub bbox_page_pts: PageRect,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ValueConflict {
    pub printed_text: String,
    pub printed_number: f64,
    pub measured_number: f64,
    pub measured_uncertainty: f64,
    pub delta: f64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RecoveredObservation {
    pub category_index: usize,
    pub state: ObservationState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<ValueSource>,
    /// Final reported number (printed if corroborating; measured if unprinted; `None` if missing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formatted: Option<String>,
    /// Measured value strictly from pixel geometry against the calibrated axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measured_number: Option<f64>,
    /// Physical uncertainty half-width in data units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncertainty: Option<f64>,
    /// Printed label at the mark, if present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub printed: Option<PrintedReading>,
    /// Populated when a printed data label contradicts the geometric bar measurement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<ValueConflict>,
    /// Exact bar/mark bounding box in working-crop pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark_bbox_px: Option<PxRect>,
    /// Exact bar/mark bounding box projected back onto the original page in PDF points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark_bbox_page_pts: Option<PageRect>,
    /// Ink/pattern signature measured inside this specific mark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ink: Option<InkSignature>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SeriesNameStatus {
    MatchedLegend,
    SingleUnnamed,
    Ambiguous,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RecoveredSeries {
    pub slot_index: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub name_status: SeriesNameStatus,
    /// `"y"`, `"y2"`, or `"x"` (for horizontal bar charts).
    pub axis: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legend_swatch_index: Option<usize>,
    pub cluster_ink: InkSignature,
    pub values: Vec<RecoveredObservation>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RecoveredCategory {
    pub index: usize,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub word_ids: Vec<u32>,
    pub bbox_px: PxRect,
    pub bbox_page_pts: PageRect,
    pub center_px: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LegendSwatch {
    pub index: usize,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub word_ids: Vec<u32>,
    pub swatch_bbox_px: PxRect,
    pub swatch_bbox_page_pts: PageRect,
    pub label_bbox_px: PxRect,
    pub ink: InkSignature,
}

fn default_axis_assignment_status() -> String {
    "single_axis".to_owned()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RecoveredChart {
    pub reader: String,
    pub kind: ChartKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub plot_bbox_px: PxRect,
    pub plot_bbox_page_pts: PageRect,
    pub baseline_px: f64,
    pub baseline_value: f64,
    pub transform: CropTransform,
    pub axes: Vec<AxisCalibration>,
    pub categories: Vec<RecoveredCategory>,
    pub legend: Vec<LegendSwatch>,
    /// `"resolved"`, `"single_series"`, or `"ambiguous"`.
    pub series_assignment_status: String,
    /// `"single_axis"`, `"resolved"`, or `"ambiguous"` (when dual-axis ownership is undecidable).
    #[serde(default = "default_axis_assignment_status")]
    pub axis_assignment_status: String,
    pub separability: SwatchSeparability,
    pub series: Vec<RecoveredSeries>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

impl RecoveredChart {
    /// Format the recovered schedule as a plain Markdown table, preserving
    /// uncertainty notes, missing cells, genuine zeros, and abstention banners.
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        if let Some(t) = &self.title {
            out.push_str(&format!("### {t}\n\n"));
        }
        if self.series_assignment_status == "ambiguous" {
            out.push_str("> **Series naming abstained:** ");
            out.push_str(
                self.separability
                    .abstention_reason
                    .as_deref()
                    .unwrap_or("legend inks indistinguishable"),
            );
            out.push_str("\n\n");
        }
        if self.axis_assignment_status == "ambiguous" {
            out.push_str(
                "> **Dual-axis ownership abstained:** visual and text cues do not uniquely bind series to left vs right axes.\n\n",
            );
        }
        out.push_str("| Category |");
        for (i, s) in self.series.iter().enumerate() {
            let col_name = s
                .name
                .as_deref()
                .map(|n| n.to_owned())
                .unwrap_or_else(|| format!("Unresolved Series {}", i + 1));
            out.push_str(&format!(" {col_name} |"));
        }
        out.push('\n');
        out.push_str("| --- |");
        for _ in &self.series {
            out.push_str(" ---: |");
        }
        out.push('\n');

        for (c_idx, cat) in self.categories.iter().enumerate() {
            out.push_str(&format!("| {} |", cat.text));
            for s in &self.series {
                let cell = match s.values.get(c_idx) {
                    Some(obs) => match obs.state {
                        ObservationState::Missing => "—".to_owned(),
                        ObservationState::Zero => "0".to_owned(),
                        ObservationState::Conflict => {
                            if let Some(c) = &obs.conflict {
                                format!(
                                    "{} (printed) / {:.1}±{:.1} (measured) [!]",
                                    c.printed_text, c.measured_number, c.measured_uncertainty
                                )
                            } else {
                                obs.formatted.clone().unwrap_or_default()
                            }
                        }
                        ObservationState::Present => {
                            let val = obs.formatted.clone().unwrap_or_default();
                            match (obs.source, obs.uncertainty) {
                                (Some(ValueSource::Measured), Some(u)) => {
                                    format!("{val} (±{u:.1})")
                                }
                                _ => val,
                            }
                        }
                    },
                    None => "—".to_owned(),
                };
                out.push_str(&format!(" {cell} |"));
            }
            out.push('\n');
        }
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ChartExtraction {
    pub schema: String,
    pub reader: String,
    /// `"ok"` or `"rejected"`.
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rejection_reason: Option<String>,
    pub elapsed_ms: f64,
    pub charts: Vec<RecoveredChart>,
}

#[derive(Debug, Clone, Copy)]
pub struct ReaderConfig {
    pub swatch_sep_floor: f32,
    pub mark_margin_floor: f32,
    /// When `false`, series assignment and separability use CIE Lab color and
    /// mean luminance/ink density only (no hatching texture, orientation, or
    /// dash-occupancy features), enabling controlled texture ablations.
    pub use_texture: bool,
}

impl Default for ReaderConfig {
    fn default() -> Self {
        Self {
            swatch_sep_floor: crate::ink::SWATCH_SEP_FLOOR,
            mark_margin_floor: crate::ink::MARK_MARGIN_FLOOR,
            use_texture: true,
        }
    }
}
