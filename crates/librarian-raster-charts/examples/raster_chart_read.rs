//! Local CLI runner for raster chart recovery, dual-reader reconciliation,
//! geometry-first band-isolated OCR, auto-deskew, whole-page localization,
//! and annotated visual evidence sheets.
//!
//! Usage:
//!   cargo run --release -p librarian-raster-charts --example raster_chart_read -- \
//!     IMAGE.png [--dpi 200] [--whole-page] [--ocr-mode bands|whole] \
//!     [--words words.json] [--evidence out.png] [--reader both|direct|contour]

use anyhow::{Context, Result, bail};
use image::DynamicImage;
use librarian_raster_charts::{
    CropTransform, InputWord, PxRect, ReaderConfig, deskew_image, locate_chart_crops,
    plan_ocr_bands, read_contour, read_direct, reconcile, render_evidence_sheet,
};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Run local Tesseract TSV on a PNG file (zero network) and parse word boxes.
fn tesseract_tsv(image_path: &Path, psm: u8) -> Result<Vec<InputWord>> {
    let psm_str = psm.to_string();
    let out = Command::new("tesseract")
        .arg(image_path)
        .args(["stdout", "-l", "eng", "--psm", &psm_str, "tsv"])
        .env("OMP_THREAD_LIMIT", "1")
        .output()
        .context("failed to run local tesseract")?;
    if !out.status.success() {
        bail!("tesseract failed: {}", String::from_utf8_lossy(&out.stderr));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut words = Vec::new();
    for line in text.lines().skip(1) {
        let cols: Vec<&str> = line.splitn(12, '\t').collect();
        if cols.len() != 12 || cols[0] != "5" {
            continue;
        }
        let tok = cols[11].trim();
        if tok.is_empty() {
            continue;
        }
        let Ok(x) = cols[6].parse::<f32>() else {
            continue;
        };
        let Ok(y) = cols[7].parse::<f32>() else {
            continue;
        };
        let Ok(w) = cols[8].parse::<f32>() else {
            continue;
        };
        let Ok(h) = cols[9].parse::<f32>() else {
            continue;
        };
        let conf = cols[10].parse::<f32>().unwrap_or(0.0) / 100.0;
        if w <= 0.0 || h <= 0.0 || conf < 0.15 {
            continue;
        }
        words.push(InputWord {
            word_id: None,
            text: tok.to_owned(),
            bbox: PxRect::new(x, y, w, h),
            confidence: conf.clamp(0.0, 1.0),
            rotated: false,
        });
    }
    Ok(words)
}

/// Extract words using Geometry-First Band-Isolated OCR (excluding tick stubs,
/// hatched bars, and solid legend swatches before OCR). Falls back to whole-image
/// OCR when no chart axes are found (e.g., impostors or full pages).
fn extract_words_band_isolated(img: &DynamicImage) -> Result<(Vec<InputWord>, &'static str)> {
    let tmp_dir = std::env::temp_dir().join(format!(
        "gutenberg-ocr-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp_dir)?;

    let result = (|| -> Result<(Vec<InputWord>, &'static str)> {
        if let Some(bands) = plan_ocr_bands(img) {
            let mut all_words = Vec::new();
            for (idx, band) in bands.iter().enumerate() {
                let band_path = tmp_dir.join(format!("band_{idx}.png"));
                band.image.save(&band_path)?;
                let mut raw = tesseract_tsv(&band_path, band.psm)?;
                if matches!(
                    band.kind,
                    librarian_raster_charts::OcrBandKind::LeftAxisTicks
                        | librarian_raster_charts::OcrBandKind::RightAxisTicks
                ) {
                    let raw_nums = raw
                        .iter()
                        .filter(|w| {
                            librarian_raster_charts::scale::parse_numeric_token(&w.text).is_some()
                        })
                        .count();
                    if raw_nums < 3 {
                        let alt = tesseract_tsv(&band_path, 6)?;
                        let alt_nums = alt
                            .iter()
                            .filter(|w| {
                                librarian_raster_charts::scale::parse_numeric_token(&w.text)
                                    .is_some()
                            })
                            .count();
                        if alt_nums > raw_nums {
                            raw = alt;
                        }
                    }
                } else if raw.len() < 2
                    && matches!(
                        band.kind,
                        librarian_raster_charts::OcrBandKind::BottomAxisLabels
                            | librarian_raster_charts::OcrBandKind::TopAxisLabels
                            | librarian_raster_charts::OcrBandKind::RightMarginClean
                    )
                {
                    let alt_psm = if band.psm == 6 { 11 } else { 6 };
                    let alt = tesseract_tsv(&band_path, alt_psm)?;
                    if alt.len() > raw.len() {
                        raw = alt;
                    }
                }
                for mut w in raw {
                    w.bbox = band.map_box_back(w.bbox.x, w.bbox.y, w.bbox.w, w.bbox.h);
                    all_words.push(w);
                }
            }
            Ok((all_words, "band_isolated"))
        } else {
            let full_path = tmp_dir.join("whole.png");
            img.save(&full_path)?;
            Ok((tesseract_tsv(&full_path, 11)?, "whole_fallback"))
        }
    })();

    let _ = std::fs::remove_dir_all(&tmp_dir);
    result
}

fn extract_words_whole(img: &DynamicImage) -> Result<(Vec<InputWord>, &'static str)> {
    let tmp_path = std::env::temp_dir().join(format!(
        "gutenberg-whole-{}-{}.png",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    img.save(&tmp_path)?;
    let res = tesseract_tsv(&tmp_path, 11);
    let _ = std::fs::remove_file(&tmp_path);
    Ok((res?, "whole_image"))
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mut image_path: Option<PathBuf> = None;
    let mut words_path: Option<PathBuf> = None;
    let mut evidence_path: Option<PathBuf> = None;
    let mut dpi: f32 = 200.0;
    let mut whole_page = false;
    let mut mode = "both".to_owned();
    let mut ocr_mode = "bands".to_owned();
    let mut use_texture = true;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--dpi" => {
                dpi = args
                    .next()
                    .context("--dpi requires a value")?
                    .parse()
                    .context("invalid --dpi")?;
            }
            "--words" => {
                words_path = Some(PathBuf::from(
                    args.next().context("--words requires a path")?,
                ));
            }
            "--evidence" => {
                evidence_path = Some(PathBuf::from(
                    args.next().context("--evidence requires a path")?,
                ));
            }
            "--whole-page" => whole_page = true,
            "--no-texture" => use_texture = false,
            "--reader" => {
                mode = args
                    .next()
                    .context("--reader requires direct|contour|both")?
            }
            "--ocr-mode" => ocr_mode = args.next().context("--ocr-mode requires bands|whole")?,
            _ if image_path.is_none() => image_path = Some(PathBuf::from(arg)),
            other => bail!("unexpected argument: {other}"),
        }
    }

    let image_path = image_path.context("usage: raster_chart_read IMAGE.png [options]")?;
    let raw_img = image::open(&image_path)
        .with_context(|| format!("failed to open {}", image_path.display()))?;
    let raw_transform = CropTransform::identity_at_dpi(1, raw_img.width(), raw_img.height(), dpi);
    let cfg = ReaderConfig {
        use_texture,
        ..ReaderConfig::default()
    };

    // Optional whole-page localization mode (pixel-first: zero OCR on plain prose pages!)
    if whole_page {
        let supplied_words: Option<Vec<InputWord>> = match &words_path {
            Some(p) => Some(serde_json::from_slice(&std::fs::read(p)?)?),
            None => None,
        };
        let crops = locate_chart_crops(&raw_img, supplied_words.as_deref().unwrap_or(&[]));
        let mut results = Vec::new();
        for crop in &crops {
            let sub_raw = raw_img.crop_imm(
                crop.x.floor().max(0.0) as u32,
                crop.y.floor().max(0.0) as u32,
                crop.w.ceil().max(1.0) as u32,
                crop.h.ceil().max(1.0) as u32,
            );
            let sub_xform_raw = raw_transform.for_subcrop(*crop);
            let (sub_img, sub_xform) = if supplied_words.is_some() {
                (sub_raw, sub_xform_raw)
            } else {
                deskew_image(&sub_raw, &sub_xform_raw)
            };
            let (sub_words, ocr_used) = if let Some(ref pw) = supplied_words {
                let shifted = pw
                    .iter()
                    .filter(|w| crop.contains_point(w.bbox.cx(), w.bbox.cy()))
                    .map(|w| InputWord {
                        bbox: PxRect::new(w.bbox.x - crop.x, w.bbox.y - crop.y, w.bbox.w, w.bbox.h),
                        ..w.clone()
                    })
                    .collect();
                (shifted, "supplied")
            } else if ocr_mode == "bands" {
                extract_words_band_isolated(&sub_img)?
            } else {
                extract_words_whole(&sub_img)?
            };
            let direct = read_direct(&sub_img, &sub_words, &sub_xform, &cfg);
            let contour = read_contour(&sub_img, &sub_words, &sub_xform, &cfg);
            if direct.charts.is_empty() && contour.charts.is_empty() {
                continue;
            }
            let recon = reconcile(&direct, &contour);
            if let (Some(ep), Some(ch)) = (&evidence_path, direct.charts.first()) {
                render_evidence_sheet(&sub_img, ch, ep)?;
            }
            results.push(serde_json::json!({
                "crop_px": crop,
                "crop_page_pts": raw_transform.px_rect_to_page_pts(*crop),
                "ocr_strategy": ocr_used,
                "direct": direct,
                "contour": contour,
                "reconciliation": recon,
            }));
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "mode": "whole_page",
                "image": image_path,
                "located_crops": results.len(),
                "results": results,
            }))?
        );
        return Ok(());
    }

    // Single chart crop mode: auto-deskew before OCR unless pre-extracted words were supplied!
    let (img, xform) = if words_path.is_some() {
        (raw_img, raw_transform)
    } else {
        deskew_image(&raw_img, &raw_transform)
    };

    let (words, ocr_used) = match &words_path {
        Some(p) => (serde_json::from_slice(&std::fs::read(p)?)?, "supplied"),
        None if ocr_mode == "bands" => extract_words_band_isolated(&img)?,
        None => extract_words_whole(&img)?,
    };

    match mode.as_str() {
        "direct" => {
            let res = read_direct(&img, &words, &xform, &cfg);
            if let (Some(ep), Some(ch)) = (&evidence_path, res.charts.first()) {
                render_evidence_sheet(&img, ch, ep)?;
            }
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        "contour" => {
            let res = read_contour(&img, &words, &xform, &cfg);
            if let (Some(ep), Some(ch)) = (&evidence_path, res.charts.first()) {
                render_evidence_sheet(&img, ch, ep)?;
            }
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        "both" => {
            let direct = read_direct(&img, &words, &xform, &cfg);
            let contour = read_contour(&img, &words, &xform, &cfg);
            let recon = reconcile(&direct, &contour);
            if let (Some(ep), Some(ch)) = (
                &evidence_path,
                direct.charts.first().or(contour.charts.first()),
            ) {
                render_evidence_sheet(&img, ch, ep)?;
            }
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "image": image_path,
                    "deskew_deg": xform.deskew_deg,
                    "ocr_strategy": ocr_used,
                    "ocr_word_count": words.len(),
                    "direct": direct,
                    "contour": contour,
                    "reconciliation": recon,
                }))?
            );
        }
        other => bail!("unknown --reader '{other}' (expected direct|contour|both)"),
    }
    Ok(())
}
