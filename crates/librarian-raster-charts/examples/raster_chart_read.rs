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
                    librarian_raster_charts::OcrBandKind::LeftAxisTitle
                        | librarian_raster_charts::OcrBandKind::RightAxisTitle
                ) {
                    let has_alpha = |ws: &[InputWord]| {
                        ws.iter()
                            .any(|w| w.text.chars().any(char::is_alphabetic) && w.text.len() >= 2)
                    };
                    if !has_alpha(&raw) {
                        // Try 180-degree flip in case vertical right-axis title runs top-to-bottom
                        let flipped = image::imageops::rotate180(&band.image);
                        let flip_path = tmp_dir.join(format!("band_{idx}_flip.png"));
                        flipped.save(&flip_path)?;
                        let alt = tesseract_tsv(&flip_path, band.psm)?;
                        if has_alpha(&alt) {
                            raw = alt;
                        }
                    }
                } else if matches!(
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
                for mut w in raw.clone() {
                    w.bbox = band.map_box_back(w.bbox.x, w.bbox.y, w.bbox.w, w.bbox.h);
                    w.rotated = band.rotated_cw_90;
                    all_words.push(w);
                }
                if matches!(
                    band.kind,
                    librarian_raster_charts::OcrBandKind::PlotInteriorClean
                ) {
                    let extras = recover_isolated_interior_zeros(&band.image, &raw, &tmp_dir, idx)?;
                    for mut w in extras {
                        w.bbox = band.map_box_back(w.bbox.x, w.bbox.y, w.bbox.w, w.bbox.h);
                        w.rotated = band.rotated_cw_90;
                        all_words.push(w);
                    }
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

fn recover_isolated_interior_zeros(
    band_img: &image::RgbImage,
    existing: &[InputWord],
    tmp_dir: &Path,
    band_idx: usize,
) -> Result<Vec<InputWord>> {
    use std::collections::VecDeque;
    let (w, h) = (band_img.width() as usize, band_img.height() as usize);
    if w < 20 || h < 20 {
        return Ok(Vec::new());
    }
    let mut mask = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let p = band_img.get_pixel(x as u32, y as u32).0;
            let luma = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
            if luma < 175.0 {
                mask[y * w + x] = 1;
            }
        }
    }
    let mut seen = vec![0u8; w * h];
    let mut cands: Vec<(usize, usize, usize, usize)> = Vec::new();
    for sy in 0..h {
        for sx in 0..w {
            let si = sy * w + sx;
            if mask[si] == 0 || seen[si] != 0 {
                continue;
            }
            seen[si] = 1;
            let mut q = VecDeque::new();
            q.push_back((sx, sy));
            let (mut x0, mut x1, mut y0, mut y1) = (sx, sx, sy, sy);
            let mut count = 0usize;
            while let Some((cx, cy)) = q.pop_front() {
                count += 1;
                x0 = x0.min(cx);
                x1 = x1.max(cx);
                y0 = y0.min(cy);
                y1 = y1.max(cy);
                for (nx, ny) in [
                    (cx.wrapping_sub(1), cy),
                    (cx + 1, cy),
                    (cx, cy.wrapping_sub(1)),
                    (cx, cy + 1),
                ] {
                    if nx < w && ny < h {
                        let ni = ny * w + nx;
                        if mask[ni] != 0 && seen[ni] == 0 {
                            seen[ni] = 1;
                            q.push_back((nx, ny));
                        }
                    }
                }
            }
            let bw = x1 - x0 + 1;
            let bh = y1 - y0 + 1;
            let fill = count as f32 / (bw * bh) as f32;
            // In the 2x-upscaled PlotInteriorClean band, a single printed '0' glyph is ~14..54 px wide,
            // 20..76 px tall, with hollow-oval fill in ~0.22..0.68.
            if !(12..=58).contains(&bw)
                || !(18..=78).contains(&bh)
                || !(0.20..=0.72).contains(&fill)
            {
                continue;
            }
            let cx = 0.5 * (x0 + x1) as f32;
            let cy = 0.5 * (y0 + y1) as f32;
            let covered = existing.iter().any(|ew| {
                cx >= ew.bbox.x - 10.0
                    && cx <= ew.bbox.right() + 10.0
                    && cy >= ew.bbox.y - 10.0
                    && cy <= ew.bbox.bottom() + 10.0
            });
            if covered {
                continue;
            }
            // Ensure horizontally isolated (no adjacent glyph within 16 px left or right) so we
            // never chop a single letter out of an un-OCRed word.
            let mut has_neighbor = false;
            let ly0 = y0.saturating_sub(4);
            let ly1 = (y1 + 4).min(h - 1);
            for y in ly0..=ly1 {
                for x in x0.saturating_sub(18)..x0.saturating_sub(2) {
                    if mask[y * w + x] != 0 {
                        has_neighbor = true;
                        break;
                    }
                }
                if has_neighbor {
                    break;
                }
                for x in (x1 + 3).min(w)..(x1 + 19).min(w) {
                    if mask[y * w + x] != 0 {
                        has_neighbor = true;
                        break;
                    }
                }
                if has_neighbor {
                    break;
                }
            }
            if !has_neighbor {
                cands.push((x0, y0, x1, y1));
            }
        }
    }

    // Prioritize isolated glyphs closest to the bottom or left baseline edge (where printed '0' lives)
    cands.sort_by_key(|&(x0, _y0, _x1, y1)| h.saturating_sub(y1).min(x0));

    let mut out = Vec::new();
    for (ci, (x0, y0, x1, y1)) in cands.into_iter().take(12).enumerate() {
        let pad = 22usize;
        let cw = (x1 - x0 + 1) + 2 * pad;
        let ch = (y1 - y0 + 1) + 2 * pad;
        let mut crop =
            image::RgbImage::from_pixel(cw as u32, ch as u32, image::Rgb([255, 255, 255]));
        for y in y0..=y1 {
            for x in x0..=x1 {
                crop.put_pixel(
                    (x - x0 + pad) as u32,
                    (y - y0 + pad) as u32,
                    *band_img.get_pixel(x as u32, y as u32),
                );
            }
        }
        let crop_path = tmp_dir.join(format!("band_{band_idx}_iso_{ci}.png"));
        crop.save(&crop_path)?;
        let res = tesseract_tsv(&crop_path, 10)?;
        if let Some(w0) = res
            .into_iter()
            .find(|tw| tw.text.trim() == "0" && tw.confidence >= 0.55)
        {
            out.push(InputWord {
                text: "0".to_owned(),
                bbox: PxRect::from_edges(x0 as f32, y0 as f32, (x1 + 1) as f32, (y1 + 1) as f32),
                word_id: None,
                confidence: w0.confidence,
                rotated: false,
            });
        }
    }
    Ok(out)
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

fn crop_evidence_path(base: &Path, crop_idx: usize, reader: &str) -> PathBuf {
    let stem = base
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("evidence");
    let ext = base.extension().and_then(|s| s.to_str()).unwrap_or("png");
    let file_name = format!("{stem}_crop{:02}_{reader}.{ext}", crop_idx + 1);
    match base.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.join(file_name),
        _ => PathBuf::from(file_name),
    }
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
        for (crop_idx, crop) in crops.iter().enumerate() {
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
            let chosen_chart = if recon.recommended_reader.as_deref() == Some("contour_scene") {
                contour.charts.first().or(direct.charts.first())
            } else {
                direct.charts.first().or(contour.charts.first())
            };
            let (ev_written, ev_reader) =
                if let (Some(ep), Some(ch)) = (&evidence_path, chosen_chart) {
                    let out_ep = if crops.len() > 1 {
                        crop_evidence_path(ep, crop_idx, &ch.reader)
                    } else {
                        ep.clone()
                    };
                    render_evidence_sheet(&sub_img, ch, &out_ep)?;
                    (Some(out_ep), Some(ch.reader.clone()))
                } else {
                    (None, None)
                };
            results.push(serde_json::json!({
                "crop_index": crop_idx,
                "crop_px": crop,
                "crop_page_pts": raw_transform.px_rect_to_page_pts(*crop),
                "ocr_strategy": ocr_used,
                "evidence_png": ev_written,
                "evidence_reader": ev_reader,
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
            let chosen_chart = if recon.recommended_reader.as_deref() == Some("contour_scene") {
                contour.charts.first().or(direct.charts.first())
            } else {
                direct.charts.first().or(contour.charts.first())
            };
            let ev_reader = if let (Some(ep), Some(ch)) = (&evidence_path, chosen_chart) {
                render_evidence_sheet(&img, ch, ep)?;
                Some(ch.reader.clone())
            } else {
                None
            };
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "image": image_path,
                    "deskew_deg": xform.deskew_deg,
                    "ocr_strategy": ocr_used,
                    "ocr_word_count": words.len(),
                    "evidence_reader": ev_reader,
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
