//! Geometry-First Band-Isolated OCR Planner.
//!
//! Running whole-image OCR on a chart image fails systematically:
//! 1. Hatched bars trigger dozens of fake letters (`\`, `7`, `L`, `Z`) that
//!    break page segmentation and drop axis tick numbers.
//! 2. Outward axis tick stubs fuse into adjacent tick numbers (`150` + `-` -> `1505`,
//!    `10` + `-` -> `104`).
//! 3. Solid legend swatches get misread as bogus words (`HM`, `HS`, `HE`) blocking
//!    legend matching.
//!
//! Instead, we locate the axis spines purely from pixels FIRST, measure the exact
//! tick-stub protrusion clearance, erase solid/hatched bar and swatch rectangles
//! inside the plot interior, and emit clean, 2x-upscaled white-padded text bands
//! for any local OCR engine (Tesseract, Paddle, or Apple Vision).

use crate::direct_reader::{
    find_frameless_grid_plot, find_horizontal_runs, find_vertical_runs, is_chromatic,
};
use crate::ink::{PxRect, estimate_paper_luma, rgb_to_luma};
use image::{DynamicImage, Rgb, RgbImage};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OcrBandKind {
    LeftAxisTicks,
    RightAxisTicks,
    LeftAxisTitle,
    RightAxisTitle,
    BottomAxisLabels,
    TopAxisLabels,
    TitleBand,
    PlotInteriorClean,
    RightMarginClean,
}

#[derive(Debug, Clone)]
pub struct OcrBand {
    pub kind: OcrBandKind,
    /// Origin `(x0, y0)` of the unpadded crop in the source image's pixel coordinates.
    pub origin_x: f32,
    pub origin_y: f32,
    /// Source crop width and height before any 90-degree rotation or upscaling.
    pub src_w: f32,
    pub src_h: f32,
    /// True if `image` was rotated 90 degrees clockwise to turn vertical axis titles horizontal.
    pub rotated_cw_90: bool,
    /// Upscale factor applied to `image` (`2` by default).
    pub scale: u32,
    /// Uniform white border added around the upscaled crop in `image` pixels.
    pub pad: u32,
    /// Clean, upscaled, white-padded image ready for OCR.
    pub image: RgbImage,
    /// Recommended Tesseract PSM mode (`6` = uniform block, `11` = sparse text).
    pub psm: u8,
}

impl OcrBand {
    /// Map a word box returned by OCR on `self.image` back to original crop pixel coordinates.
    pub fn map_box_back(&self, x: f32, y: f32, w: f32, h: f32) -> PxRect {
        let inv = 1.0 / (self.scale.max(1) as f32);
        let pad = self.pad as f32;
        let ux = (x - pad) * inv;
        let uy = (y - pad) * inv;
        let uw = w * inv;
        let uh = h * inv;
        if self.rotated_cw_90 {
            // Inverse of rotate90 (CW): original (ox, oy) -> rotated (src_h - 1 - oy, ox)
            // Therefore rotated (ux..ux+uw, uy..uy+uh) maps back to:
            // ox in [uy .. uy+uh], oy in [src_h - (ux+uw) .. src_h - ux]
            let ox0 = self.origin_x + uy.clamp(0.0, self.src_w);
            let oy0 = self.origin_y + (self.src_h - (ux + uw)).clamp(0.0, self.src_h);
            PxRect::new(
                ox0,
                oy0,
                uh.max(1.0).min(self.src_w),
                uw.max(1.0).min(self.src_h),
            )
        } else {
            PxRect::new(self.origin_x + ux, self.origin_y + uy, uw, uh)
        }
    }
}

/// Inspect a chart crop purely from pixels and produce clean, isolated OCR bands.
/// Returns `None` if no axis spines are present (e.g. impostor/non-chart), in which
/// case callers fall back to ordinary whole-image OCR.
pub fn plan_ocr_bands(img: &DynamicImage) -> Option<Vec<OcrBand>> {
    let rgb = img.to_rgb8();
    let (w, h) = (rgb.width() as usize, rgb.height() as usize);
    if w < 120 || h < 120 {
        return None;
    }
    let paper = estimate_paper_luma(&rgb);
    let ink_thresh = paper * 0.72;

    let v_lines = find_vertical_runs(&rgb, ink_thresh, ((h as f32 * 0.25) as usize).max(45));
    let h_lines = find_horizontal_runs(&rgb, ink_thresh, ((w as f32 * 0.28) as usize).max(60));

    let mut left_candidates: Vec<crate::direct_reader::LineRun> = v_lines
        .iter()
        .copied()
        .filter(|l| (l.pos as f32) < (w as f32) * 0.45 && (l.len as f32) >= (h as f32) * 0.30)
        .collect();
    left_candidates.sort_by_key(|l| l.pos);
    let paired = left_candidates.into_iter().find_map(|vl| {
        let hl = h_lines
            .iter()
            .copied()
            .filter(|l| {
                (l.len as f32) >= (w as f32) * 0.35
                    && (l.start as f32 - vl.pos as f32).abs() <= 28.0
            })
            .max_by_key(|hl| {
                let touches = (hl.pos as i32 - vl.end as i32).abs() <= 18
                    || (hl.pos as i32 - vl.start as i32).abs() <= 18;
                (touches as usize * 10_000) + hl.len
            })?;
        Some((vl, hl))
    });

    let (left_spine, horiz_spine) = paired.or_else(|| find_frameless_grid_plot(&rgb, paper))?;

    // Check for ruled table impostor (2+ inner vertical AND 2+ inner horizontal rules)
    let plot = PxRect::from_edges(
        left_spine.pos as f32,
        left_spine.start.min(horiz_spine.pos) as f32,
        horiz_spine.end as f32,
        left_spine.end.max(horiz_spine.pos) as f32,
    );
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
                && l.density > 0.70
        })
        .count();
    if inner_v >= 2 && inner_h >= 2 {
        return None;
    }

    let right_spine = v_lines
        .iter()
        .copied()
        .filter(|l| {
            (l.pos as f32) > plot.right() - 18.0
                && (l.pos as f32) <= plot.right() + 18.0
                && (l.len as f32) >= (left_spine.len as f32) * 0.75
        })
        .max_by_key(|l| l.len);

    // Measure outward tick-stub clearance along the left spine so tick marks NEVER
    // enter the left-axis OCR crop and fuse into digits like "1505" or "104"!
    // For synthetic frameless horizontal-gridline plots (density == 0), there are no
    // outward tick stubs and labels sit directly left of `left_spine.pos`.
    let left_tick_clear = if left_spine.density < 0.05 {
        0
    } else {
        measure_tick_stub_clear_x(
            &rgb,
            left_spine.pos,
            plot.y as usize,
            plot.bottom() as usize,
            ink_thresh,
            true,
        )
    };
    let right_tick_clear = right_spine
        .map(|rs| {
            measure_tick_stub_clear_x(
                &rgb,
                rs.pos,
                plot.y as usize,
                plot.bottom() as usize,
                ink_thresh,
                false,
            )
        })
        .unwrap_or(14);
    let horiz_is_top =
        (horiz_spine.pos as f32 - plot.y).abs() < (horiz_spine.pos as f32 - plot.bottom()).abs();
    let horiz_tick_clear = measure_tick_stub_clear_y(
        &rgb,
        horiz_spine.pos,
        plot.x as usize,
        plot.right() as usize,
        ink_thresh,
        !horiz_is_top,
    );

    let mut bands = Vec::new();
    let scale = 2u32;
    let pad = 28u32;

    // 1. Left Y-axis ticks/labels band (strictly left of tick stubs!)
    // Also strip a rotated y-axis title on the far left if there's a vertical text band
    let left_x1 = if left_tick_clear == 0 {
        left_spine.pos
    } else {
        left_spine.pos.saturating_sub(left_tick_clear + 2)
    };
    if left_x1 > 16 {
        let ly0 = (plot.y as usize).saturating_sub(28);
        let ly1 = ((plot.bottom() as usize) + 28).min(h);
        // Find where the rotated y-axis title ends (if any) by checking for a vertical blank gutter
        let left_x0 = skip_rotated_left_title(&rgb, 0, left_x1, ly0, ly1, ink_thresh);
        if left_x1 > left_x0 + 12 {
            let crop = extract_scaled_band(&rgb, left_x0, ly0, left_x1, ly1, scale, pad);
            bands.push(OcrBand {
                kind: OcrBandKind::LeftAxisTicks,
                origin_x: left_x0 as f32,
                origin_y: ly0 as f32,
                src_w: (left_x1 - left_x0) as f32,
                src_h: (ly1 - ly0) as f32,
                rotated_cw_90: false,
                scale,
                pad,
                image: crop,
                psm: 11,
            });
        }
        // On dual-axis charts, OCR the rotated left Y-axis title strip so series-to-axis
        // ownership can match axis titles/units independently of bar slot order!
        if right_spine.is_some() && left_x0 >= 12 {
            let raw_title = extract_raw_crop(&rgb, 0, ly0, left_x0, ly1);
            let rot = image::imageops::rotate90(&raw_title);
            let scaled = upscale_and_pad(&rot, scale, pad);
            bands.push(OcrBand {
                kind: OcrBandKind::LeftAxisTitle,
                origin_x: 0.0,
                origin_y: ly0 as f32,
                src_w: left_x0 as f32,
                src_h: (ly1 - ly0) as f32,
                rotated_cw_90: true,
                scale,
                pad,
                image: scaled,
                psm: 6,
            });
        }
    }

    // 2. Right Y2-axis ticks band (if right spine exists) OR external right-side legend margin
    if let Some(rs) = right_spine {
        let rx0 = (rs.pos + right_tick_clear + 2).min(w.saturating_sub(1));
        if w > rx0 + 16 {
            let ry0 = (plot.y as usize).saturating_sub(28);
            let ry1 = ((plot.bottom() as usize) + 28).min(h);
            let rx1 = skip_rotated_right_title(&rgb, rx0, w, ry0, ry1, ink_thresh);
            if rx1 > rx0 + 12 {
                let crop = extract_scaled_band(&rgb, rx0, ry0, rx1, ry1, scale, pad);
                bands.push(OcrBand {
                    kind: OcrBandKind::RightAxisTicks,
                    origin_x: rx0 as f32,
                    origin_y: ry0 as f32,
                    src_w: (rx1 - rx0) as f32,
                    src_h: (ry1 - ry0) as f32,
                    rotated_cw_90: false,
                    scale,
                    pad,
                    image: crop,
                    psm: 11,
                });
            }
            if w > rx1 + 12 {
                let raw_title = extract_raw_crop(&rgb, rx1, ry0, w, ry1);
                let rot = image::imageops::rotate90(&raw_title);
                let scaled = upscale_and_pad(&rot, scale, pad);
                bands.push(OcrBand {
                    kind: OcrBandKind::RightAxisTitle,
                    origin_x: rx1 as f32,
                    origin_y: ry0 as f32,
                    src_w: (w - rx1) as f32,
                    src_h: (ry1 - ry0) as f32,
                    rotated_cw_90: true,
                    scale,
                    pad,
                    image: scaled,
                    psm: 6,
                });
            }
        }
    } else {
        let rx0 = (plot.right() as usize + 6).min(w.saturating_sub(1));
        if w > rx0 + 55 {
            let ry0 = (plot.y as usize).saturating_sub(20);
            let ry1 = ((plot.bottom() as usize) + 20).min(h);
            if ry1 > ry0 + 24 {
                let cleaned = erase_bars_and_swatches(&rgb, rx0, ry0, w, ry1, paper);
                // Tight-crop around remaining text ink so Tesseract doesn't drop words in an empty tall strip
                let (cw, ch) = (cleaned.width(), cleaned.height());
                let (mut min_x, mut min_y, mut max_x, mut max_y) = (cw, ch, 0u32, 0u32);
                for y in 0..ch {
                    for x in 0..cw {
                        let p = cleaned.get_pixel(x, y).0;
                        if rgb_to_luma(p[0], p[1], p[2]) < 235.0 {
                            min_x = min_x.min(x);
                            min_y = min_y.min(y);
                            max_x = max_x.max(x);
                            max_y = max_y.max(y);
                        }
                    }
                }
                if max_x > min_x + 8 && max_y > min_y + 8 {
                    let tx0 = min_x.saturating_sub(6);
                    let ty0 = min_y.saturating_sub(6);
                    let tx1 = (max_x + 7).min(cw);
                    let ty1 = (max_y + 7).min(ch);
                    let mut tight = RgbImage::new(tx1 - tx0, ty1 - ty0);
                    for y in 0..(ty1 - ty0) {
                        for x in 0..(tx1 - tx0) {
                            tight.put_pixel(x, y, *cleaned.get_pixel(tx0 + x, ty0 + y));
                        }
                    }
                    let scaled = upscale_and_pad(&tight, scale, pad);
                    bands.push(OcrBand {
                        kind: OcrBandKind::RightMarginClean,
                        origin_x: rx0 as f32 + tx0 as f32,
                        origin_y: ry0 as f32 + ty0 as f32,
                        src_w: (tx1 - tx0) as f32,
                        src_h: (ty1 - ty0) as f32,
                        rotated_cw_90: false,
                        scale,
                        pad,
                        image: scaled,
                        psm: 6,
                    });
                }
            }
        }
    }

    // 3. Bottom category / x-tick band (strictly below bottom tick stubs; also cleans bottom-external legend swatches)
    if !horiz_is_top {
        let by0 = (horiz_spine.pos + horiz_tick_clear + 2).min(h.saturating_sub(1));
        if h > by0 + 14 {
            let bx0 = (plot.x as usize).saturating_sub(40);
            let bx1 = ((plot.right() as usize) + 40).min(w);
            let cleaned = erase_bars_and_swatches(&rgb, bx0, by0, bx1, h, paper);
            let crop = upscale_and_pad(&cleaned, scale, pad);
            bands.push(OcrBand {
                kind: OcrBandKind::BottomAxisLabels,
                origin_x: bx0 as f32,
                origin_y: by0 as f32,
                src_w: (bx1 - bx0) as f32,
                src_h: (h - by0) as f32,
                rotated_cw_90: false,
                scale,
                pad,
                image: crop,
                psm: 11,
            });
        }
    } else {
        // Inverted top-axis labels just above top spine
        let ty1 = horiz_spine.pos.saturating_sub(horiz_tick_clear + 2);
        let ty0 = ty1.saturating_sub(68);
        if ty1 > ty0 + 12 {
            let tx0 = (plot.x as usize).saturating_sub(40);
            let tx1 = ((plot.right() as usize) + 40).min(w);
            let crop = extract_scaled_band(&rgb, tx0, ty0, tx1, ty1, scale, pad);
            bands.push(OcrBand {
                kind: OcrBandKind::TopAxisLabels,
                origin_x: tx0 as f32,
                origin_y: ty0 as f32,
                src_w: (tx1 - tx0) as f32,
                src_h: (ty1 - ty0) as f32,
                rotated_cw_90: false,
                scale,
                pad,
                image: crop,
                psm: 11,
            });
        }
    }

    // 4. Title + top-external legend band (above plot top; cleans any rectangular swatches)
    let title_y1 = if horiz_is_top {
        horiz_spine.pos.saturating_sub(horiz_tick_clear + 52)
    } else {
        (plot.y as usize).saturating_sub(4)
    };
    if title_y1 > 18 {
        let cleaned = erase_bars_and_swatches(&rgb, 0, 0, w, title_y1, paper);
        let crop = upscale_and_pad(&cleaned, scale, pad);
        bands.push(OcrBand {
            kind: OcrBandKind::TitleBand,
            origin_x: 0.0,
            origin_y: 0.0,
            src_w: w as f32,
            src_h: title_y1 as f32,
            rotated_cw_90: false,
            scale,
            pad,
            image: crop,
            psm: 11,
        });
    }

    // 5. Plot interior CLEAN band: erase large solid/hatched bar components AND
    //    rectangular legend swatches (leaving ONLY crisp text characters: legend
    //    names, printed data labels, and baseline "0" markers)!
    let ix0 = (plot.x as usize + 3).min(w.saturating_sub(1));
    let iy0 = (plot.y as usize + 3).min(h.saturating_sub(1));
    let ix1 = (plot.right() as usize).saturating_sub(2).max(ix0 + 1);
    let iy1 = (plot.bottom() as usize).saturating_sub(2).max(iy0 + 1);
    if ix1 > ix0 + 30 && iy1 > iy0 + 30 {
        let cleaned = erase_bars_and_swatches(&rgb, ix0, iy0, ix1, iy1, paper);
        let scaled = upscale_and_pad(&cleaned, scale, pad);
        bands.push(OcrBand {
            kind: OcrBandKind::PlotInteriorClean,
            origin_x: ix0 as f32,
            origin_y: iy0 as f32,
            src_w: (ix1 - ix0) as f32,
            src_h: (iy1 - iy0) as f32,
            rotated_cw_90: false,
            scale,
            pad,
            image: scaled,
            psm: 11,
        });
    }

    Some(bands)
}

/// Measure how far outward (in px) tick-mark stubs protrude from a vertical spine.
fn measure_tick_stub_clear_x(
    img: &RgbImage,
    spine_x: usize,
    y0: usize,
    y1: usize,
    ink_thresh: f32,
    left: bool,
) -> usize {
    let w = img.width() as usize;
    let mut max_stub = 0usize;
    for dist in 2..=20 {
        let x = if left {
            if spine_x < dist {
                break;
            }
            spine_x - dist
        } else {
            if spine_x + dist >= w {
                break;
            }
            spine_x + dist
        };
        // Count how many rows at `dist` are part of a continuous horizontal tick stub back to spine
        let mut stub_rows = 0usize;
        for y in y0..y1 {
            let p = img.get_pixel(x as u32, y as u32).0;
            if rgb_to_luma(p[0], p[1], p[2]) < ink_thresh {
                // Verify pixel adjacent toward spine is also dark (connected to spine)
                let x_in = if left { x + 1 } else { x - 1 };
                let p_in = img.get_pixel(x_in as u32, y as u32).0;
                if rgb_to_luma(p_in[0], p_in[1], p_in[2]) < ink_thresh {
                    stub_rows += 1;
                }
            }
        }
        if stub_rows >= 3 {
            max_stub = dist;
        } else if max_stub > 0 {
            break;
        }
    }
    max_stub.clamp(4, 18)
}

fn measure_tick_stub_clear_y(
    img: &RgbImage,
    spine_y: usize,
    x0: usize,
    x1: usize,
    ink_thresh: f32,
    below: bool,
) -> usize {
    let h = img.height() as usize;
    let mut max_stub = 0usize;
    for dist in 2..=20 {
        let y = if below {
            if spine_y + dist >= h {
                break;
            }
            spine_y + dist
        } else {
            if spine_y < dist {
                break;
            }
            spine_y - dist
        };
        let mut stub_cols = 0usize;
        for x in x0..x1 {
            let p = img.get_pixel(x as u32, y as u32).0;
            if rgb_to_luma(p[0], p[1], p[2]) < ink_thresh {
                let y_in = if below { y - 1 } else { y + 1 };
                let p_in = img.get_pixel(x as u32, y_in as u32).0;
                if rgb_to_luma(p_in[0], p_in[1], p_in[2]) < ink_thresh {
                    stub_cols += 1;
                }
            }
        }
        if stub_cols >= 3 {
            max_stub = dist;
        } else if max_stub > 0 {
            break;
        }
    }
    max_stub.clamp(4, 18)
}

/// If a vertical (rotated 90°) y-axis title sits along the far-left margin separated
/// from the numeric tick column by a clean white vertical gutter, skip past it!
fn skip_rotated_left_title(
    img: &RgbImage,
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
    ink_thresh: f32,
) -> usize {
    if x1 <= x0 + 60 {
        return x0;
    }
    let mut col_ink = vec![0usize; x1 - x0];
    for x in x0..x1 {
        let mut cnt = 0;
        for y in y0..y1 {
            let p = img.get_pixel(x as u32, y as u32).0;
            if rgb_to_luma(p[0], p[1], p[2]) < ink_thresh {
                cnt += 1;
            }
        }
        col_ink[x - x0] = cnt;
    }
    // Scan from right (closest to axis = ticks) leftward to find the first wide white gutter (>= 14 px)
    // after passing at least 18 px of ink (the tick column).
    let mut saw_ticks = 0usize;
    let mut white_run = 0usize;
    for i in (0..col_ink.len()).rev() {
        if col_ink[i] > 0 {
            saw_ticks += 1;
            white_run = 0;
        } else if saw_ticks >= 14 {
            white_run += 1;
            if white_run >= 12 {
                // Only cut if there actually IS another ink block further left (the rotated title)
                if col_ink[..i].iter().any(|&c| c > 12) {
                    return x0 + i + 6;
                }
                break;
            }
        }
    }
    x0
}

fn skip_rotated_right_title(
    img: &RgbImage,
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
    ink_thresh: f32,
) -> usize {
    if x1 <= x0 + 60 {
        return x1;
    }
    let mut col_ink = vec![0usize; x1 - x0];
    for x in x0..x1 {
        let mut cnt = 0;
        for y in y0..y1 {
            let p = img.get_pixel(x as u32, y as u32).0;
            if rgb_to_luma(p[0], p[1], p[2]) < ink_thresh {
                cnt += 1;
            }
        }
        col_ink[x - x0] = cnt;
    }
    let mut saw_ticks = 0usize;
    let mut white_run = 0usize;
    for (i, &c) in col_ink.iter().enumerate() {
        if c > 0 {
            saw_ticks += 1;
            white_run = 0;
        } else if saw_ticks >= 14 {
            white_run += 1;
            if white_run >= 12 {
                if col_ink[i..].iter().any(|&v| v > 12) {
                    return x0 + i.saturating_sub(6);
                }
                break;
            }
        }
    }
    x1
}

/// Paint out bars, hatched bar regions, legend swatches, legend borders, and faint
/// gridlines inside the plot interior, leaving ONLY glyph-sized text components!
pub(crate) fn erase_bars_and_swatches(
    img: &RgbImage,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    paper_luma: f32,
) -> RgbImage {
    let rw = x1 - x0;
    let rh = y1 - y0;
    let ink_thresh = paper_luma * 0.65;
    let mut out = RgbImage::from_pixel(rw as u32, rh as u32, Rgb([255, 255, 255]));

    // Copy crisp dark text pixels (ignoring faint gray gridlines with luma > paper * 0.65)
    let mut mask = vec![0u8; rw * rh];
    for dy in 0..rh {
        for dx in 0..rw {
            let p = img.get_pixel((x0 + dx) as u32, (y0 + dy) as u32).0;
            let l = rgb_to_luma(p[0], p[1], p[2]);
            if l < ink_thresh || is_chromatic(p) {
                mask[dy * rw + dx] = 1;
                out.put_pixel(dx as u32, dy as u32, Rgb(p));
            }
        }
    }

    // Connected-component filter on `mask`: erase any component that is clearly a bar,
    // a hatched bar, a legend frame border, or a solid/colored/hatched legend swatch!
    // Text glyphs at 150-300 DPI are compact: width <= 42 px, height <= 46 px,
    // and NOT solid filled blocks with area/(w*h) > 0.86.
    let mut seen = vec![0u8; rw * rh];
    for sy in 0..rh {
        for sx in 0..rw {
            let si = sy * rw + sx;
            if mask[si] == 0 || seen[si] != 0 {
                continue;
            }
            seen[si] = 1;
            let mut q = VecDeque::new();
            let mut pixels = Vec::new();
            q.push_back((sx, sy));
            let (mut min_x, mut max_x) = (sx, sx);
            let (mut min_y, mut max_y) = (sy, sy);
            while let Some((cx, cy)) = q.pop_front() {
                pixels.push((cx, cy));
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
                        if mask[ni] != 0 && seen[ni] == 0 {
                            seen[ni] = 1;
                            q.push_back((nx, ny));
                        }
                    }
                }
            }
            let bw = max_x - min_x + 1;
            let bh = max_y - min_y + 1;
            let fill = pixels.len() as f32 / (bw * bh) as f32;
            // Detect closed rectangular borders (framed swatches with loose hatching, including 10-13px heights)
            let is_framed_rect = if bw >= 32 && bh >= 10 {
                let mut top_hits = 0usize;
                let mut bot_hits = 0usize;
                for x in min_x..=max_x {
                    if mask[min_y * rw + x] != 0
                        || (min_y + 1 < rh && mask[(min_y + 1) * rw + x] != 0)
                    {
                        top_hits += 1;
                    }
                    if mask[max_y * rw + x] != 0 || (max_y > 0 && mask[(max_y - 1) * rw + x] != 0) {
                        bot_hits += 1;
                    }
                }
                (top_hits as f32 / bw as f32) > 0.72 && (bot_hits as f32 / bw as f32) > 0.72
            } else {
                false
            };

            // A bar, hatched bar, legend frame, or legend swatch is either:
            // - taller than any chart text glyph (bh > 46), OR
            // - a wide rule/frame border (bw > 240 && bh <= 8), OR
            // - a thin horizontal line/dash swatch (bw >= 28 && bh <= 5 && fill > 0.40;
            //   spares 150-300 DPI minus signs and hyphens which are <= 24 px wide), OR
            // - a medium-height horizontal swatch (bw >= 18 && (6..=10).contains(&bh) && fill > 0.45), OR
            // - a dense 11-13 px solid rectangular swatch (bw >= 3 * bh && fill > 0.80; closes the 10..14 px gap
            //   while sparing colored text glyphs, short rules, and minus signs), OR
            // - a framed rectangular swatch (solid top+bottom border, bw >= 32 && bh >= 10), OR
            // - a wide dense swatch (bw >= 40 && bh >= 14 && fill > 0.56), OR
            // - a smaller solid filled block swatch (bw >= 18 && bh >= 11 && fill > 0.86).
            // Never erase 22-39 px touching capital-letter pairs (e.g. 'Fo', 'Ma')!
            let is_non_text = bh > 46
                || (bw > 240 && bh <= 8)
                || (bw >= 28 && bh <= 5 && fill > 0.40)
                || (bw >= 18 && (6..=10).contains(&bh) && fill > 0.45)
                || ((11..=13).contains(&bh) && bw >= 3 * bh && fill > 0.80)
                || is_framed_rect
                || (bw >= 40 && bh >= 14 && fill > 0.56)
                || (bw >= 18 && bh >= 11 && fill > 0.86);
            if is_non_text {
                for (px, py) in pixels {
                    out.put_pixel(px as u32, py as u32, Rgb([255, 255, 255]));
                }
            }
        }
    }
    out
}

fn extract_raw_crop(img: &RgbImage, x0: usize, y0: usize, x1: usize, y1: usize) -> RgbImage {
    let rw = (x1 - x0).max(1) as u32;
    let rh = (y1 - y0).max(1) as u32;
    let mut crop = RgbImage::new(rw, rh);
    for dy in 0..rh {
        for dx in 0..rw {
            crop.put_pixel(dx, dy, *img.get_pixel(x0 as u32 + dx, y0 as u32 + dy));
        }
    }
    crop
}

fn extract_scaled_band(
    img: &RgbImage,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    scale: u32,
    pad: u32,
) -> RgbImage {
    let crop = extract_raw_crop(img, x0, y0, x1, y1);
    upscale_and_pad(&crop, scale, pad)
}

fn upscale_and_pad(crop: &RgbImage, scale: u32, pad: u32) -> RgbImage {
    // Strip flatbed scanner paper grain & uneven illumination gradients while preserving
    // all dark and chromatic text glyphs (no-op on clean digital RGB=255 backgrounds).
    let paper = estimate_paper_luma(crop);
    let bg_cut = (paper * 0.85).clamp(185.0, 224.0);
    let mut cleaned = crop.clone();
    for p in cleaned.pixels_mut() {
        let rgb = p.0;
        if rgb_to_luma(rgb[0], rgb[1], rgb[2]) >= bg_cut && !is_chromatic(rgb) {
            *p = Rgb([255, 255, 255]);
        }
    }
    let sw = cleaned.width() * scale;
    let sh = cleaned.height() * scale;
    let scaled = image::imageops::resize(&cleaned, sw, sh, image::imageops::FilterType::Triangle);
    let mut out = RgbImage::from_pixel(sw + 2 * pad, sh + 2 * pad, Rgb([255, 255, 255]));
    for y in 0..sh {
        for x in 0..sw {
            out.put_pixel(x + pad, y + pad, *scaled.get_pixel(x, y));
        }
    }
    out
}
