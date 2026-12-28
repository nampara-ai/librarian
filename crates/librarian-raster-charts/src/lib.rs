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
pub mod reconcile;
pub mod scale;
pub mod types;

pub use bands::{OcrBand, OcrBandKind, plan_ocr_bands};
pub use contour_reader::read_contour;
pub use deskew::{deskew_image, estimate_skew_deg};
pub use direct_reader::{locate_chart_crops, read_direct};
pub use ink::{InkSignature, PxRect, SwatchSeparability};
pub use reconcile::{ReconciliationReport, reconcile, render_evidence_sheet};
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
}
