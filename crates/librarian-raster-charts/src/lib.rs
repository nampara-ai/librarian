//! Local, zero-network recovery of numerical records and provenance from raster charts.
//!
//! Provides two independent extraction readers over pixel rasters + positioned words:
//! - [`read_direct`]: Direct pixel profile & projection reader.
//! - [`read_contour`]: Morphological contour-to-scene vectorizer & solver.
//!
//! Both readers use inset color/ink/hatching texture signatures ([`ink::InkSignature`])
//! to match marks to legends (including black-and-white diagonal hatching) and
//! explicitly abstain from assigning series names when photocopy degradation
//! collapses ink separability below physical thresholds.

pub mod bands;
pub mod contour_reader;
pub mod deskew;
pub mod direct_reader;
pub mod ink;
pub mod line_reader;
pub mod reconcile;
pub mod scale;
pub mod types;

pub use bands::{OcrBand, OcrBandKind, plan_ocr_bands};
pub use contour_reader::read_contour;
pub use deskew::{deskew_image, estimate_skew_deg};
pub use direct_reader::{locate_chart_crops, read_direct};
pub use ink::{InkSignature, PxRect, SwatchSeparability};
pub use reconcile::{
    IntrinsicQuality, ReaderIndependence, ReconciliationReport, reconcile, render_evidence_sheet,
    score_intrinsic_quality,
};
pub use scale::{AxisCalibration, InputWord, ScaleKind, TickAnchor, TickGraduation};
pub use types::{
    ChartExtraction, ChartKind, CropTransform, LegendSwatch, ObservationState, PageRect,
    PrintedReading, ReaderConfig, RecoveredCategory, RecoveredChart, RecoveredObservation,
    RecoveredSeries, SeriesNameStatus, ValueConflict, ValueSource,
};

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    #[test]
    fn ink_signature_separates_solid_black_from_diagonal_hatch_and_collapses_when_filled() {
        let mut img = RgbImage::from_pixel(240, 120, Rgb([255, 255, 255]));
        // Left swatch: solid black
        for y in 20..100 {
            for x in 20..100 {
                img.put_pixel(x, y, Rgb([0, 0, 0]));
            }
        }
        // Right swatch: diagonal /// hatching inside black border
        for y in 20..100 {
            for x in 130..210 {
                let border = !(132..208).contains(&x) || !(22..98).contains(&y);
                let hatch = ((x + y) % 9) < 2;
                if border || hatch {
                    img.put_pixel(x, y, Rgb([0, 0, 0]));
                }
            }
        }
        let paper = ink::estimate_paper_luma(&img);
        let solid = ink::sample_signature(&img, PxRect::new(20.0, 20.0, 80.0, 80.0), paper);
        let hatch = ink::sample_signature(&img, PxRect::new(130.0, 20.0, 80.0, 80.0), paper);

        let delta = ink::signature_delta(&solid, &hatch);
        assert!(
            delta.combined > 0.55,
            "solid vs diagonal hatch must separate strongly, got {:.3}",
            delta.combined
        );
        assert_eq!(solid.pattern_class, "solid_black");
        assert!(hatch.pattern_class.contains("hatch"));

        // Simulate bad photocopy filling the hatched box solid black
        for y in 20..100 {
            for x in 130..210 {
                img.put_pixel(x, y, Rgb([12, 12, 12]));
            }
        }
        let filled = ink::sample_signature(&img, PxRect::new(130.0, 20.0, 80.0, 80.0), paper);
        let collapsed = ink::signature_delta(&solid, &filled);
        assert!(
            collapsed.combined < ink::SWATCH_SEP_FLOOR,
            "filled photocopy swatch must drop below abstention floor, got {:.3}",
            collapsed.combined
        );
    }

    #[test]
    fn scale_calibration_handles_linear_log_and_scientific_tokens() {
        assert_eq!(scale::parse_numeric_token("1e3"), Some(1000.0));
        assert_eq!(scale::parse_numeric_token("(42.5)"), Some(-42.5));
        assert_eq!(scale::parse_numeric_token("$1,250"), Some(1250.0));
        assert_eq!(scale::parse_numeric_token("-$60"), Some(-60.0));
        assert_eq!(scale::parse_numeric_token("$-40"), Some(-40.0));
        assert_eq!(scale::parse_numeric_token("($20)"), Some(-20.0));
        assert_eq!(scale::parse_numeric_token("-$1.5M"), Some(-1_500_000.0));
        assert_eq!(scale::parse_numeric_token("Q1"), None);

        // Linear ticks: 0 at y=500, 100 at y=300, 200 at y=100 (2 px/unit -> 0.5 units/px)
        let cands: Vec<scale::TickCandidate> = [(0.0, 500.0_f64), (100.0, 300.0), (200.0, 100.0)]
            .into_iter()
            .map(|(v, y)| scale::TickCandidate {
                label: format!("{v}"),
                value: v,
                word_id: None,
                bbox: PxRect::new(10.0, y as f32 - 6.0, 30.0, 12.0),
                pixel_pos: y,
                anchor: TickAnchor::TickMark,
            })
            .collect();
        let cal = scale::fit_axis_calibration("y", &cands, 400.0, false).unwrap();
        assert_eq!(cal.kind, ScaleKind::Linear);
        assert!(!cal.inverted);
        assert!((cal.value_at(200.0) - 150.0).abs() < 1e-6);
        assert!((cal.units_per_px(200.0) - 0.5).abs() < 1e-6);

        // Log10 ticks: 1 at y=400, 10 at y=300, 100 at y=200, 1000 at y=100
        let log_cands: Vec<scale::TickCandidate> = [
            (1.0, 400.0_f64),
            (10.0, 300.0),
            (100.0, 200.0),
            (1000.0, 100.0),
        ]
        .into_iter()
        .map(|(v, y)| scale::TickCandidate {
            label: format!("{v}"),
            value: v,
            word_id: None,
            bbox: PxRect::new(10.0, y as f32 - 6.0, 30.0, 12.0),
            pixel_pos: y,
            anchor: TickAnchor::TickMark,
        })
        .collect();
        let lcal = scale::fit_axis_calibration("y", &log_cands, 300.0, false).unwrap();
        assert_eq!(lcal.kind, ScaleKind::Log10);
        assert!((lcal.value_at(250.0) - 10.0_f64.powf(1.5)).abs() < 1e-4);
    }

    #[test]
    fn deskew_recovers_synthetic_axis_skew() {
        let mut img = RgbImage::from_pixel(600, 400, Rgb([255, 255, 255]));
        let true_deg = 0.85f64;
        let rad = true_deg.to_radians();
        let (cx, cy) = (300.0f64, 200.0f64);
        let draw_rot_line = |im: &mut RgbImage, x0: f64, y0: f64, x1: f64, y1: f64| {
            let steps = 800;
            for i in 0..=steps {
                let t = i as f64 / steps as f64;
                let lx = x0 + (x1 - x0) * t - cx;
                let ly = y0 + (y1 - y0) * t - cy;
                let rx = lx * rad.cos() - ly * rad.sin() + cx;
                let ry = lx * rad.sin() + ly * rad.cos() + cy;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let px = (rx.round() as i32 + dx).clamp(0, 599) as u32;
                        let py = (ry.round() as i32 + dy).clamp(0, 399) as u32;
                        im.put_pixel(px, py, Rgb([0, 0, 0]));
                    }
                }
            }
        };
        draw_rot_line(&mut img, 90.0, 50.0, 90.0, 340.0);
        draw_rot_line(&mut img, 90.0, 340.0, 540.0, 340.0);

        let est = deskew::estimate_skew_deg(&image::DynamicImage::ImageRgb8(img)) as f64;
        assert!(
            (est.abs() - true_deg).abs() < 0.12,
            "expected skew magnitude ~{true_deg:.2} deg, got {est:.3} deg"
        );
    }

    #[test]
    fn sequential_category_normalization_repairs_single_confusable_and_leaves_words_untouched() {
        let mk = |labels: &[&str]| -> Vec<RecoveredCategory> {
            labels
                .iter()
                .enumerate()
                .map(|(i, s)| RecoveredCategory {
                    index: i,
                    text: (*s).to_owned(),
                    word_ids: Vec::new(),
                    bbox_px: PxRect::default(),
                    bbox_page_pts: PageRect::default(),
                    center_px: i as f32 * 100.0,
                })
                .collect()
        };

        let mut q = mk(&["Ql", "Q2", "Q3", "Q4"]);
        let mut w = Vec::new();
        direct_reader::normalize_sequential_categories(&mut q, &mut w);
        assert_eq!(q[0].text, "Q1");
        assert_eq!(w.len(), 1);

        let mut yrs = mk(&["202O", "2021", "2022", "2023"]);
        let mut w2 = Vec::new();
        direct_reader::normalize_sequential_categories(&mut yrs, &mut w2);
        assert_eq!(yrs[0].text, "2020");
        assert_eq!(w2.len(), 1);

        // Non-sequential names must never be altered
        let mut names = mk(&["Al", "Bob", "Cal", "Dan"]);
        let mut w3 = Vec::new();
        direct_reader::normalize_sequential_categories(&mut names, &mut w3);
        assert_eq!(names[0].text, "Al");
        assert!(w3.is_empty());
    }

    #[test]
    fn opposing_diagonal_hatching_patterns_separate_cleanly() {
        let mut img = RgbImage::from_pixel(240, 120, Rgb([255, 255, 255]));
        // Left swatch: /// (x + y) % 9 < 2
        for y in 20..100 {
            for x in 20..100 {
                let border = !(22..98).contains(&x) || !(22..98).contains(&y);
                if border || ((x + y) % 9) < 2 {
                    img.put_pixel(x, y, Rgb([0, 0, 0]));
                }
            }
        }
        // Right swatch: \\\ (x + 120 - y) % 9 < 2
        for y in 20..100 {
            for x in 130..210 {
                let border = !(132..208).contains(&x) || !(22..98).contains(&y);
                if border || ((x + 120 - y) % 9) < 2 {
                    img.put_pixel(x, y, Rgb([0, 0, 0]));
                }
            }
        }
        let paper = ink::estimate_paper_luma(&img);
        let fwd = ink::sample_signature(&img, PxRect::new(20.0, 20.0, 80.0, 80.0), paper);
        let bwd = ink::sample_signature(&img, PxRect::new(130.0, 20.0, 80.0, 80.0), paper);
        let delta = ink::signature_delta(&fwd, &bwd);
        assert!(
            delta.combined > 0.45,
            "opposing /// vs \\\\\\ hatching must separate well above 0.22 floor, got {:.3}",
            delta.combined
        );
        // Without texture/orientation features, opposing hatching with identical ink density must collapse
        let no_tex = ink::signature_delta_with_texture(&fwd, &bwd, false);
        assert!(
            no_tex.combined < ink::SWATCH_SEP_FLOOR,
            "color/luma-only ablation must collapse opposing equal-density hatching below floor, got {:.3}",
            no_tex.combined
        );
    }

    #[test]
    fn adjudicator_prefers_uniform_bar_geometry_and_preserves_abstention_without_answer_key() {
        let mk_chart = |reader: &str,
                        widths: &[f32],
                        rms: f64,
                        status: &str,
                        series_name: Option<&str>|
         -> RecoveredChart {
            let values = widths
                .iter()
                .enumerate()
                .map(|(i, &w)| RecoveredObservation {
                    category_index: i,
                    state: ObservationState::Present,
                    source: Some(ValueSource::Measured),
                    number: Some(40.0 + i as f64 * 10.0),
                    formatted: Some(format!("{}", 40 + i * 10)),
                    measured_number: Some(40.0 + i as f64 * 10.0),
                    uncertainty: Some(0.5),
                    printed: None,
                    conflict: None,
                    mark_bbox_px: Some(PxRect::new(100.0 + i as f32 * 80.0, 100.0, w, 120.0)),
                    mark_bbox_page_pts: None,
                    ink: None,
                })
                .collect();
            RecoveredChart {
                reader: reader.to_owned(),
                kind: ChartKind::Bar,
                title: None,
                plot_bbox_px: PxRect::new(80.0, 40.0, 400.0, 300.0),
                plot_bbox_page_pts: PageRect::default(),
                baseline_px: 340.0,
                baseline_value: 0.0,
                transform: CropTransform::identity_at_dpi(1, 600, 400, 200.0),
                axes: vec![AxisCalibration {
                    side: "y".to_owned(),
                    kind: ScaleKind::Linear,
                    inverted: false,
                    slope: -0.5,
                    intercept: 170.0,
                    r_squared: 0.9999,
                    rms_residual_px: rms,
                    max_residual_px: rms,
                    units_per_px_mid: 0.5,
                    low_value: 0.0,
                    high_value: 150.0,
                    multiplier: Some(1.0),
                    unit_hint: None,
                    ticks: Vec::new(),
                }],
                categories: (0..widths.len())
                    .map(|i| RecoveredCategory {
                        index: i,
                        text: format!("Q{}", i + 1),
                        word_ids: Vec::new(),
                        bbox_px: PxRect::default(),
                        bbox_page_pts: PageRect::default(),
                        center_px: 120.0 + i as f32 * 80.0,
                    })
                    .collect(),
                legend: Vec::new(),
                series_assignment_status: status.to_owned(),
                separability: SwatchSeparability {
                    distinguishable: status != "ambiguous",
                    min_swatch_distance: 0.8,
                    swatch_threshold: ink::SWATCH_SEP_FLOOR,
                    median_mark_margin: if status == "ambiguous" { 0.05 } else { 0.85 },
                    min_mark_margin: 0.5,
                    mark_margin_threshold: ink::MARK_MARGIN_FLOOR,
                    bar_cluster_distance: 0.8,
                    pairs: Vec::new(),
                    abstention_reason: None,
                },
                series: vec![RecoveredSeries {
                    slot_index: 0,
                    name: series_name.map(str::to_owned),
                    name_status: if status == "ambiguous" {
                        SeriesNameStatus::Ambiguous
                    } else {
                        SeriesNameStatus::MatchedLegend
                    },
                    axis: "y".to_owned(),
                    legend_swatch_index: Some(0),
                    cluster_ink: InkSignature::default(),
                    values,
                }],
                warnings: Vec::new(),
            }
        };

        let wrap = |ch: RecoveredChart| ChartExtraction {
            schema: "gutenberg.chart.v1".to_owned(),
            reader: ch.reader.clone(),
            status: "ok".to_owned(),
            rejection_reason: None,
            elapsed_ms: 1.0,
            charts: vec![ch],
        };

        // Case 1: direct has uniform 42px bars & tight RMS; contour has a merged 96px bar artifact
        let clean = mk_chart(
            "direct_pixel",
            &[42.0, 42.0, 41.0, 42.0],
            0.25,
            "resolved",
            Some("North"),
        );
        let mut noisy = mk_chart(
            "contour_scene",
            &[42.0, 96.0, 20.0, 42.0],
            1.40,
            "resolved",
            Some("North"),
        );
        // Introduce a value disagreement so adjudication is triggered
        noisy.series[0].values[1].number = Some(12.0);
        let rep = reconcile(&wrap(clean.clone()), &wrap(noisy));
        assert_eq!(rep.adjudication_status, "adjudicated");
        assert_eq!(rep.recommended_reader.as_deref(), Some("direct_pixel"));

        // Case 2: conservative abstention veto — if either reader abstains, never pick a confident guess
        let abstained = mk_chart(
            "contour_scene",
            &[42.0, 42.0, 42.0, 42.0],
            0.25,
            "ambiguous",
            None,
        );
        let rep_abs = reconcile(&wrap(clean), &wrap(abstained));
        assert_eq!(rep_abs.adjudication_status, "abstain");
        assert_eq!(rep_abs.recommended_reader, None);
    }
}
