//! Immutable comparison. Keep values and annotation bodies in the input
//! documents. The report identifies which fields or annotations need review.
mod overlays;
use super::{Project, ProjectError, host};
use anyhow::{Context, Result, ensure};
use librarian_core::{
    layout::{PageInput, Rect},
    studio::compare::{self, Comparison, Link},
};
pub use overlays::{Address, Difference, Survey};
use pdfium_render::prelude::*;
use schemars::JsonSchema;
use serde::Serialize;
use std::path::Path;

const EDGE: i32 = 1280;

#[derive(Debug, Serialize, JsonSchema)]
pub enum Format {
    #[serde(rename = "librarian.comparison.v1")]
    V1,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Identity {
    pub source_blake3: String,
    pub base_blake3: String,
    pub revision: String,
    pub journal_events: usize,
    pub pages: usize,
    /// Only PDF widgets were inspected. XFA data, scripts and signatures are not verified.
    pub xfa: bool,
    /// Document attachments reported by PDFium. Their contents were not compared.
    pub unverified_attachments: u16,
}
impl Identity {
    fn new(p: &Project, pdf: &PdfDocument<'_>) -> Self {
        Self {
            source_blake3: p.version.source_blake3.clone(),
            base_blake3: p.base_digest().to_owned(),
            revision: p.version.revision.clone(),
            journal_events: p.version.sequence,
            pages: p.map.input.pages.len(),
            unverified_attachments: pdf.attachments().len(),
            xfa: pdf.form().is_some_and(|f| {
                matches!(
                    f.form_type(),
                    PdfFormType::XfaFull | PdfFormType::XfaForeground
                )
            }),
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Report {
    pub schema: Format,
    pub left: Identity,
    pub right: Identity,
    pub sensitive_copy: bool,
    #[serde(flatten)]
    pub comparison: Comparison,
    pub appearance: Appearance,
    pub forms: overlays::Survey,
    pub annotations: overlays::Survey,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Appearance {
    /// Both original PDFs. Manual project edits are reported in changes.
    pub max_edge_pixels: u32,
    pub paired_pages: usize,
    /// Pairs at the same address in byte-identical originals. No pixels compared.
    pub identical_source_pages: usize,
    /// Exact pixel matches among the remaining rendered pairs.
    pub exact_raster_matches: usize,
    pub differences: Vec<Visual>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VisualChangeKind {
    /// Non-paper ink present on the left page and absent (paper) on the right.
    Removed,
    /// Non-paper ink absent (paper) on the left page and present on the right.
    Added,
    /// Non-paper ink differs on both pages, or the region mixes additions and removals.
    Changed,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, JsonSchema)]
pub struct VisualAlignment {
    pub dx_pt: f32,
    pub dy_pt: f32,
    pub raw_changed_pixels: u64,
    pub aligned_changed_pixels: u64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct VisualRegion {
    pub kind: VisualChangeKind,
    pub bbox: Rect,
    pub changed_pixels: u64,
    pub left_only_pixels: u64,
    pub right_only_pixels: u64,
    pub modified_pixels: u64,
    pub max_channel_delta: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_blocks: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub right_blocks: Vec<String>,
}

fn is_zero(v: &usize) -> bool {
    *v == 0
}

fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Visual {
    pub left: u32,
    pub right: u32,
    pub uncertain: bool,
    /// Different page sizes cannot be subtracted on a common pixel grid.
    pub resized: bool,
    pub left_bbox: Rect,
    pub right_bbox: Rect,
    pub changed_pixels: Option<u64>,
    pub compared_pixels: Option<u64>,
    /// Global translational shift detected when aligning displaced impressions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alignment: Option<VisualAlignment>,
    /// True when pixel differences stay within lossy recompression / rendering noise bounds.
    #[serde(default, skip_serializing_if = "is_false")]
    pub rendering_noise_only: bool,
    /// Distinct spatially separated changed regions on this page pair.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regions: Vec<VisualRegion>,
    /// Count of additional changed regions beyond the per-page detail limit.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub omitted_regions: usize,
}

fn frame(p: &PageInput) -> Rect {
    Rect::new(0., 0., p.width, p.height)
}

fn region(p: &PageInput, b: [u32; 4], w: u32, h: u32) -> Rect {
    let dx = p.width / w as f32;
    let dy = p.height / h as f32;
    Rect::from_edges(
        b[0] as f32 * dx,
        b[1] as f32 * dy,
        b[2] as f32 * dx,
        b[3] as f32 * dy,
    )
}

fn raster(page: &PdfPage<'_>) -> Result<image::RgbImage> {
    let config = PdfRenderConfig::new()
        .set_target_width(EDGE)
        .set_maximum_height(EDGE)
        .render_form_data(true)
        .render_annotations(true);
    let img = page.render_with_config(&config)?.as_image()?.into_rgb8();
    ensure!(
        img.width() > 0 && img.height() > 0,
        "Empty comparison raster"
    );
    Ok(img)
}

fn is_paper(rgb: [u8; 3]) -> bool {
    rgb[0] >= 248 && rgb[1] >= 248 && rgb[2] >= 248
}

#[inline]
fn max_channel_diff(a: [u8; 3], b: [u8; 3]) -> u8 {
    a[0].abs_diff(b[0])
        .max(a[1].abs_diff(b[1]))
        .max(a[2].abs_diff(b[2]))
}

/// Minimum distance from pixel `rgb` to the 3x3 min/max RGB envelope of `other` around `(ox, oy)`.
#[inline]
fn envelope_distance(rgb: [u8; 3], other: &image::RgbImage, ox: u32, oy: u32) -> u8 {
    let (w, h) = other.dimensions();
    let x0 = ox.saturating_sub(1);
    let x1 = (ox + 1).min(w - 1);
    let y0 = oy.saturating_sub(1);
    let y1 = (oy + 1).min(h - 1);
    let mut lo = [255u8; 3];
    let mut hi = [0u8; 3];
    for y in y0..=y1 {
        for x in x0..=x1 {
            let p = other.get_pixel(x, y).0;
            for c in 0..3 {
                lo[c] = lo[c].min(p[c]);
                hi[c] = hi[c].max(p[c]);
            }
        }
    }
    let mut best = 0u8;
    for c in 0..3 {
        let d = lo[c]
            .saturating_sub(rgb[c])
            .max(rgb[c].saturating_sub(hi[c]));
        best = best.max(d);
    }
    best
}

#[inline]
fn symmetric_envelope_residual(
    one: &image::RgbImage,
    two: &image::RgbImage,
    x: u32,
    y: u32,
    dx: i32,
    dy: i32,
) -> u8 {
    let tx = (x as i32 + dx) as u32;
    let ty = (y as i32 + dy) as u32;
    let a = one.get_pixel(x, y).0;
    let b = two.get_pixel(tx, ty).0;
    if a == b {
        return 0;
    }
    envelope_distance(a, two, tx, ty).max(envelope_distance(b, one, x, y))
}

/// Signed 3x3 local mean channel difference scaled by 9 (integer arithmetic).
#[inline]
fn signed_3x3_diff_sum(
    one: &image::RgbImage,
    two: &image::RgbImage,
    x: u32,
    y: u32,
    dx: i32,
    dy: i32,
) -> i32 {
    let (w, h) = one.dimensions();
    let mut s = [0i32; 3];
    for oy in -1..=1 {
        let y1 = y as i32 + oy;
        let y2 = y1 + dy;
        if y1 < 0 || y1 >= h as i32 || y2 < 0 || y2 >= h as i32 {
            continue;
        }
        for ox in -1..=1 {
            let x1 = x as i32 + ox;
            let x2 = x1 + dx;
            if x1 < 0 || x1 >= w as i32 || x2 < 0 || x2 >= w as i32 {
                continue;
            }
            let a = one.get_pixel(x1 as u32, y1 as u32).0;
            let b = two.get_pixel(x2 as u32, y2 as u32).0;
            for c in 0..3 {
                s[c] += i32::from(a[c]) - i32::from(b[c]);
            }
        }
    }
    s[0].abs().max(s[1].abs()).max(s[2].abs())
}

const SUBSTANTIVE_PIXEL_DELTA: u8 = 52;
const SUBSTANTIVE_MEAN3_SUM: i32 = 16 * 9;
const SHIFT_ENVELOPE_TOL: u8 = 48;
const MAX_SHIFT_PX: i32 = 16;

fn overlap_bounds(w: u32, h: u32, dx: i32, dy: i32) -> (u32, u32, u32, u32) {
    let x0 = (-dx).max(0) as u32;
    let x1 = (w as i32 - dx).min(w as i32).max(0) as u32;
    let y0 = (-dy).max(0) as u32;
    let y1 = (h as i32 - dy).min(h as i32).max(0) as u32;
    (x0, y0, x1, y1)
}

fn count_envelope_diff(
    one: &image::RgbImage,
    two: &image::RgbImage,
    dx: i32,
    dy: i32,
    step: u32,
) -> u64 {
    let (w, h) = one.dimensions();
    let (x0, y0, x1, y1) = overlap_bounds(w, h, dx, dy);
    let mut count = 0u64;
    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            if symmetric_envelope_residual(one, two, x, y, dx, dy) > SHIFT_ENVELOPE_TOL {
                count += 1;
            }
            x += step;
        }
        y += step;
    }
    count
}

fn sample_l1_diff(
    one: &image::RgbImage,
    two: &image::RgbImage,
    dx: i32,
    dy: i32,
    step: u32,
) -> u64 {
    let (w, h) = one.dimensions();
    let (x0, y0, x1, y1) = overlap_bounds(w, h, dx, dy);
    let mut err = 0u64;
    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            let a = one.get_pixel(x, y).0;
            let b = two
                .get_pixel((x as i32 + dx) as u32, (y as i32 + dy) as u32)
                .0;
            err += u64::from(a[0].abs_diff(b[0]))
                + u64::from(a[1].abs_diff(b[1]))
                + u64::from(a[2].abs_diff(b[2]));
            x += step;
        }
        y += step;
    }
    err
}

/// Detect a global translational shift `(dx, dy)` in pixels (such that `two(x+dx, y+dy)`
/// aligns with `one(x, y)`), accepted only when the sub-pixel envelope residual drops
/// by at least 75% relative to `(0, 0)`.
fn detect_global_shift(
    one: &image::RgbImage,
    two: &image::RgbImage,
    raw_diff: u64,
) -> Option<(i32, i32, u64)> {
    let (w, h) = one.dimensions();
    let margin = MAX_SHIFT_PX as usize;
    if raw_diff <= 200 || (w as usize) <= margin * 2 + 8 || (h as usize) <= margin * 2 + 8 {
        return None;
    }
    let mut col_a = vec![0u64; w as usize];
    let mut col_b = vec![0u64; w as usize];
    let mut row_a = vec![0u64; h as usize];
    let mut row_b = vec![0u64; h as usize];
    for ((x, y, pa), pb) in one.enumerate_pixels().zip(two.pixels()) {
        let ia = 255 - ((u64::from(pa.0[0]) + u64::from(pa.0[1]) + u64::from(pa.0[2])) / 3);
        let ib = 255 - ((u64::from(pb.0[0]) + u64::from(pb.0[1]) + u64::from(pb.0[2])) / 3);
        col_a[x as usize] += ia;
        col_b[x as usize] += ib;
        row_a[y as usize] += ia;
        row_b[y as usize] += ib;
    }

    let best_axis = |a: &[u64], b: &[u64]| -> i32 {
        let mut best_d = 0i32;
        let mut best_err = u64::MAX;
        for d in -MAX_SHIFT_PX..=MAX_SHIFT_PX {
            let start_b = (margin as isize + d as isize) as usize;
            let len = a.len() - 2 * margin;
            let err: u64 = a[margin..margin + len]
                .iter()
                .zip(&b[start_b..start_b + len])
                .map(|(va, vb)| va.abs_diff(*vb))
                .sum();
            if err < best_err || (err == best_err && d.abs() < best_d.abs()) {
                best_err = err;
                best_d = d;
            }
        }
        best_d
    };

    let init_dx = best_axis(&col_a, &col_b);
    let init_dy = best_axis(&row_a, &row_b);
    if init_dx == 0 && init_dy == 0 {
        return None;
    }

    let mut best = (0i32, 0i32);
    let mut best_l1 = sample_l1_diff(one, two, 0, 0, 2);
    if best_l1 == 0 {
        return None;
    }
    for dy in (init_dy - 1).max(-MAX_SHIFT_PX)..=(init_dy + 1).min(MAX_SHIFT_PX) {
        for dx in (init_dx - 1).max(-MAX_SHIFT_PX)..=(init_dx + 1).min(MAX_SHIFT_PX) {
            if dx == 0 && dy == 0 {
                continue;
            }
            let l1 = sample_l1_diff(one, two, dx, dy, 2);
            if l1 < best_l1 {
                best_l1 = l1;
                best = (dx, dy);
            }
        }
    }
    if best == (0, 0) {
        return None;
    }
    let zero_exact = count_envelope_diff(one, two, 0, 0, 1);
    let aligned_exact = count_envelope_diff(one, two, best.0, best.1, 1);
    if aligned_exact.saturating_mul(4) <= zero_exact && aligned_exact.saturating_mul(4) <= raw_diff
    {
        Some((best.0, best.1, aligned_exact))
    } else {
        None
    }
}

#[derive(Clone, Copy)]
struct DiffCell {
    bbox: [u32; 4],
    left_only: u64,
    right_only: u64,
    modified: u64,
    max_delta: u8,
}

impl DiffCell {
    fn empty() -> Self {
        Self {
            bbox: [u32::MAX, u32::MAX, 0, 0],
            left_only: 0,
            right_only: 0,
            modified: 0,
            max_delta: 0,
        }
    }

    fn occupied(&self) -> bool {
        self.left_only + self.right_only + self.modified > 0
    }
}

fn overlapping_blocks(
    map: &librarian_core::studio::SourceMap,
    page: u32,
    area: Rect,
) -> Vec<String> {
    let mut ids = Vec::new();
    for block in &map.blocks {
        if !block.visible() || block.element.page != page {
            continue;
        }
        let box_rect = block.crop.unwrap_or(block.element.bbox);
        if box_rect.intersection_area(&area) > 0.0 {
            ids.push(block.element.id.clone());
        }
    }
    ids
}

fn region_has_substantive_change(
    one: &image::RgbImage,
    two: &image::RgbImage,
    page: &PageInput,
    rect: Rect,
    shift: (i32, i32),
) -> bool {
    let (w, h) = one.dimensions();
    if two.dimensions() != (w, h) || page.width <= 0.0 || page.height <= 0.0 {
        return true;
    }
    let (dx, dy) = shift;
    let (ox0, oy0, ox1, oy1) = overlap_bounds(w, h, dx, dy);
    let sx = w as f32 / page.width;
    let sy = h as f32 / page.height;
    let x0 = ((rect.x.max(0.0) * sx).floor() as u32).max(ox0);
    let y0 = ((rect.y.max(0.0) * sy).floor() as u32).max(oy0);
    let x1 = (((rect.right().min(page.width) * sx).ceil() as u32).min(w)).min(ox1);
    let y1 = (((rect.bottom().min(page.height) * sy).ceil() as u32).min(h)).min(oy1);
    for y in y0..y1 {
        for x in x0..x1 {
            let tx = (x as i32 + dx) as u32;
            let ty = (y as i32 + dy) as u32;
            let a = one.get_pixel(x, y).0;
            let b = two.get_pixel(tx, ty).0;
            if a == b {
                continue;
            }
            if dx != 0 || dy != 0 {
                let res = symmetric_envelope_residual(one, two, x, y, dx, dy);
                if res >= 32 {
                    return true;
                }
                if res > SHIFT_ENVELOPE_TOL
                    && signed_3x3_diff_sum(one, two, x, y, dx, dy) >= SUBSTANTIVE_MEAN3_SUM
                {
                    return true;
                }
            } else {
                let d = max_channel_diff(a, b);
                if d >= SUBSTANTIVE_PIXEL_DELTA {
                    return true;
                }
                if d >= 10 && signed_3x3_diff_sum(one, two, x, y, 0, 0) >= SUBSTANTIVE_MEAN3_SUM {
                    return true;
                }
            }
        }
    }
    false
}

/// Segment differing pixels between two equal-sized page rasters into connected
/// spatial regions with directional ink polarity (removed / added / changed).
#[cfg(test)]
pub(crate) fn segment_visual_regions(
    one: &image::RgbImage,
    two: &image::RgbImage,
    l: &PageInput,
    r: &PageInput,
    left_map: &librarian_core::studio::SourceMap,
    right_map: &librarian_core::studio::SourceMap,
) -> ([u32; 4], u64, Vec<VisualRegion>, usize) {
    let (bbox, total, regions, omitted, _substantive) =
        segment_visual_regions_aligned(one, two, l, r, left_map, right_map, (0, 0));
    (bbox, total, regions, omitted)
}

fn segment_visual_regions_aligned(
    one: &image::RgbImage,
    two: &image::RgbImage,
    l: &PageInput,
    r: &PageInput,
    left_map: &librarian_core::studio::SourceMap,
    right_map: &librarian_core::studio::SourceMap,
    shift: (i32, i32),
) -> ([u32; 4], u64, Vec<VisualRegion>, usize, bool) {
    const CELL: u32 = 4;
    const MAX_REGIONS: usize = 64;
    let (w, h) = one.dimensions();
    let (dx, dy) = shift;
    let shifted = dx != 0 || dy != 0;
    let (ox0, oy0, ox1, oy1) = overlap_bounds(w, h, dx, dy);
    let gw = w.div_ceil(CELL) as usize;
    let gh = h.div_ceil(CELL) as usize;
    let mut grid = vec![DiffCell::empty(); gw * gh];
    let mut global_bbox = [w, h, 0, 0];
    let mut total = 0u64;
    let mut has_substantive = false;

    for y in oy0..oy1 {
        for x in ox0..ox1 {
            let tx = (x as i32 + dx) as u32;
            let ty = (y as i32 + dy) as u32;
            let p = one.get_pixel(x, y).0;
            let q = two.get_pixel(tx, ty).0;
            if p == q {
                continue;
            }
            let delta = if shifted {
                let res = symmetric_envelope_residual(one, two, x, y, dx, dy);
                if res <= SHIFT_ENVELOPE_TOL {
                    continue;
                }
                if !has_substantive
                    && (res >= 32
                        || signed_3x3_diff_sum(one, two, x, y, dx, dy) >= SUBSTANTIVE_MEAN3_SUM)
                {
                    has_substantive = true;
                }
                res
            } else {
                let d = max_channel_diff(p, q);
                if !has_substantive
                    && (d >= SUBSTANTIVE_PIXEL_DELTA
                        || (d >= 10
                            && signed_3x3_diff_sum(one, two, x, y, 0, 0) >= SUBSTANTIVE_MEAN3_SUM))
                {
                    has_substantive = true;
                }
                d
            };
            total += 1;
            global_bbox = [
                global_bbox[0].min(x),
                global_bbox[1].min(y),
                global_bbox[2].max(x + 1),
                global_bbox[3].max(y + 1),
            ];
            let cell = &mut grid[(y / CELL) as usize * gw + (x / CELL) as usize];
            cell.bbox = [
                cell.bbox[0].min(x),
                cell.bbox[1].min(y),
                cell.bbox[2].max(x + 1),
                cell.bbox[3].max(y + 1),
            ];
            cell.max_delta = cell.max_delta.max(delta);
            match (is_paper(p), is_paper(q)) {
                (false, true) => cell.left_only += 1,
                (true, false) => cell.right_only += 1,
                _ => cell.modified += 1,
            }
        }
    }

    if total == 0 || !has_substantive {
        return (global_bbox, total, Vec::new(), 0, false);
    }

    let polarity = |c: DiffCell| -> i8 {
        if c.left_only > c.right_only.saturating_mul(4) {
            -1
        } else if c.right_only > c.left_only.saturating_mul(4) {
            1
        } else {
            0
        }
    };

    let mut visited = vec![false; gw * gh];
    let mut queue = Vec::new();
    let mut regions = Vec::new();
    for start in 0..grid.len() {
        if visited[start] || !grid[start].occupied() {
            continue;
        }
        visited[start] = true;
        queue.clear();
        queue.push(start);
        let mut bb = [w, h, 0, 0];
        let (mut left_only, mut right_only, mut modified) = (0u64, 0u64, 0u64);
        let mut max_delta = 0u8;
        let seed_pol = polarity(grid[start]);
        let mut head = 0;
        while head < queue.len() {
            let idx = queue[head];
            head += 1;
            let cell = grid[idx];
            let pol = polarity(cell);
            bb = [
                bb[0].min(cell.bbox[0]),
                bb[1].min(cell.bbox[1]),
                bb[2].max(cell.bbox[2]),
                bb[3].max(cell.bbox[3]),
            ];
            left_only += cell.left_only;
            right_only += cell.right_only;
            modified += cell.modified;
            max_delta = max_delta.max(cell.max_delta);
            let cx = idx % gw;
            let cy = idx / gw;
            for ny in cy.saturating_sub(1)..=(cy + 1).min(gh - 1) {
                for nx in cx.saturating_sub(1)..=(cx + 1).min(gw - 1) {
                    let next = ny * gw + nx;
                    if visited[next] || !grid[next].occupied() {
                        continue;
                    }
                    let next_pol = polarity(grid[next]);
                    if pol * next_pol == -1 || seed_pol * next_pol == -1 {
                        continue;
                    }
                    let diagonal = nx != cx && ny != cy;
                    if diagonal && pol != next_pol {
                        continue;
                    }
                    visited[next] = true;
                    queue.push(next);
                }
            }
        }
        let changed = left_only + right_only + modified;
        if shifted && changed < 3 {
            continue;
        }
        let kind = if left_only > 0
            && ((right_only * 10 <= left_only && modified * 4 <= left_only)
                || (right_only == 0 && modified * 2 <= left_only))
        {
            VisualChangeKind::Removed
        } else if right_only > 0
            && ((left_only * 10 <= right_only && modified * 4 <= right_only)
                || (left_only == 0 && modified * 2 <= right_only))
        {
            VisualChangeKind::Added
        } else {
            VisualChangeKind::Changed
        };
        let rect = region(l, bb, w, h);
        regions.push(VisualRegion {
            kind,
            bbox: rect,
            changed_pixels: changed,
            left_only_pixels: left_only,
            right_only_pixels: right_only,
            modified_pixels: modified,
            max_channel_delta: max_delta,
            left_blocks: overlapping_blocks(left_map, l.number, rect),
            right_blocks: overlapping_blocks(right_map, r.number, rect),
        });
    }

    regions.sort_by(|a, b| {
        b.changed_pixels
            .cmp(&a.changed_pixels)
            .then_with(|| a.bbox.y.total_cmp(&b.bbox.y))
            .then_with(|| a.bbox.x.total_cmp(&b.bbox.x))
    });
    let omitted = regions.len().saturating_sub(MAX_REGIONS);
    regions.truncate(MAX_REGIONS);
    (global_bbox, total, regions, omitted, true)
}

impl Appearance {
    #[allow(clippy::too_many_arguments)]
    fn inspect(
        &mut self,
        a: &PdfPage<'_>,
        b: &PdfPage<'_>,
        l: &PageInput,
        r: &PageInput,
        left_map: &librarian_core::studio::SourceMap,
        right_map: &librarian_core::studio::SourceMap,
        comparison: &mut Comparison,
        uncertain: bool,
    ) -> Result<()> {
        let (one, two) = (raster(a)?, raster(b)?);
        let mut v = Visual {
            left: l.number,
            right: r.number,
            uncertain,
            resized: true,
            left_bbox: frame(l),
            right_bbox: frame(r),
            changed_pixels: None,
            compared_pixels: None,
            alignment: None,
            rendering_noise_only: false,
            regions: Vec::new(),
            omitted_regions: 0,
        };
        let same_grid =
            (l.width, l.height) == (r.width, r.height) && one.dimensions() == two.dimensions();
        let mut applied_shift = (0i32, 0i32);
        if same_grid {
            if one.as_raw() == two.as_raw() {
                self.exact_raster_matches += 1;
                return Ok(());
            }
            let (w, h) = one.dimensions();
            let raw_diff: u64 = one
                .pixels()
                .zip(two.pixels())
                .filter(|(p, q)| p != q)
                .count() as u64;
            if let Some((dx, dy, aligned_diff)) = detect_global_shift(&one, &two, raw_diff) {
                applied_shift = (dx, dy);
                v.alignment = Some(VisualAlignment {
                    dx_pt: dx as f32 * l.width / w as f32,
                    dy_pt: dy as f32 * l.height / h as f32,
                    raw_changed_pixels: raw_diff,
                    aligned_changed_pixels: aligned_diff,
                });
            }
            let (b, n, regions, omitted, substantive) = segment_visual_regions_aligned(
                &one,
                &two,
                l,
                r,
                left_map,
                right_map,
                applied_shift,
            );
            if n > 0 {
                v.left_bbox = region(l, b, w, h);
                v.right_bbox = region(r, b, w, h);
            } else {
                v.left_bbox = Rect::default();
                v.right_bbox = Rect::default();
            }
            v.changed_pixels = Some(if applied_shift == (0, 0) { raw_diff } else { n });
            v.compared_pixels = Some(u64::from(w) * u64::from(h));
            v.resized = false;
            v.rendering_noise_only = applied_shift == (0, 0) && !substantive;
            v.regions = regions;
            v.omitted_regions = omitted;
        }
        // Surface paired picture blocks whose rendered pixels changed substantively even
        // when their crop box and asset metadata remained identical.
        let changed_pictures: Vec<(String, String, bool)> = comparison
            .unchecked_picture_pairs()
            .iter()
            .filter(|(lp, rp, _, _, _)| *lp == l.number && *rp == r.number)
            .filter_map(|(_, _, lid, rid, pic_uncertain)| {
                let lb = left_map.blocks.iter().find(|b| b.element.id == *lid)?;
                let rect = lb.crop.unwrap_or(lb.element.bbox);
                (!same_grid || region_has_substantive_change(&one, &two, l, rect, applied_shift))
                    .then(|| (lid.clone(), rid.clone(), *pic_uncertain || uncertain))
            })
            .collect();
        for (lid, rid, pic_uncertain) in changed_pictures {
            comparison.record_picture_appearance_change(
                left_map,
                right_map,
                &lid,
                &rid,
                pic_uncertain,
            );
        }
        self.differences.push(v);
        Ok(())
    }
}

fn check(project: &Project, revision: Option<&str>, sensitive_copy: bool) -> Result<()> {
    ensure!(
        revision.is_none_or(|r| r == project.version.revision),
        ProjectError::Stale
    );
    project.with_current(false, || Ok(()))?;
    project.check_publication_policy(sensitive_copy)?;
    project.check_assets(&project.map.blocks)
}

/// Each side is an independently verified project snapshot. Do not hold
/// a lock while the renderer works. Recheck both identities before release.
pub fn compare_projects(
    library: &Path,
    left: &Path,
    right: &Path,
    left_revision: Option<&str>,
    right_revision: Option<&str>,
    sensitive_copy: bool,
) -> Result<Report> {
    compare_with_progress(
        library,
        left,
        right,
        left_revision,
        right_revision,
        sensitive_copy,
        |_| Ok(()),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    VerifyLeft,
    VerifyRight,
    CheckInk { page: u32 },
    Align,
    Inspect { current: usize, total: usize },
    Recheck,
}

/// The callback may cancel the comparison. Only a complete, revalidated
/// report is returned. Progress never includes document text or field data.
pub fn compare_with_progress(
    library: &Path,
    left: &Path,
    right: &Path,
    left_revision: Option<&str>,
    right_revision: Option<&str>,
    sensitive_copy: bool,
    mut tick: impl FnMut(Step) -> Result<()>,
) -> Result<Report> {
    host::check()?;
    tick(Step::VerifyLeft)?;
    let l = Project::open(left)?;
    check(&l, left_revision, sensitive_copy)?;
    tick(Step::VerifyRight)?;
    let r = Project::open(right)?;
    check(&r, right_revision, sensitive_copy)?;
    l.check_comparison_layers(&r, library, |page| {
        host::check()?;
        tick(Step::CheckInk { page })
    })?;
    tick(Step::Align)?;
    let mut comparison = compare::compare(&l.map, &r.map, l.base_digest() == r.base_digest())
        .context("Invalid comparison page")?;
    let mut appearance = Appearance {
        max_edge_pixels: EDGE as u32,
        paired_pages: 0,
        identical_source_pages: 0,
        exact_raster_matches: 0,
        differences: Vec::new(),
    };
    let (mut forms, mut annotations) = (overlays::Survey::default(), overlays::Survey::default());
    let engine = crate::parse::pdfium(library, None)?;
    // Each pdf() checks the digest on the same file it opens for PDFium.
    let (a, b) = (l.pdf(&engine)?, r.pdf(&engine)?);
    let same_pdf = l.version.source_blake3 == r.version.source_blake3;
    ensure!(
        usize::try_from(a.pages().len())? == l.map.input.pages.len()
            && usize::try_from(b.pages().len())? == r.map.input.pages.len(),
        "Unexpected PDF page count"
    );
    let page_links: Vec<_> = comparison
        .pages
        .iter()
        .map(|link| (link.left, link.right, link.basis))
        .collect();
    for (index, (left_page, right_page, basis)) in page_links.iter().copied().enumerate() {
        host::check()?;
        tick(Step::Inspect {
            current: index + 1,
            total: page_links.len(),
        })?;
        let p = left_page
            .map(|i| a.pages().get((i - 1) as PdfPageIndex))
            .transpose()?;
        let q = right_page
            .map(|i| b.pages().get((i - 1) as PdfPageIndex))
            .transpose()?;
        let uncertain = matches!(basis, Link::Tentative | Link::Unpaired);
        if let (Some(x), Some(y), Some(i), Some(j)) = (&p, &q, left_page, right_page) {
            let one = &l.map.input.pages[(i - 1) as usize];
            let two = &r.map.input.pages[(j - 1) as usize];
            appearance.paired_pages += 1;
            // Extraction can pair different pages of a single original.
            // Skip only the redundant raster work, never the overlay surveys.
            if same_pdf && i == j && (one.width, one.height) == (two.width, two.height) {
                appearance.identical_source_pages += 1;
            } else {
                appearance.inspect(x, y, one, two, &l.map, &r.map, &mut comparison, uncertain)?;
            }
        }
        let ls = overlays::survey(
            p.as_ref(),
            left_page.map(|i| &l.map.input.pages[(i - 1) as usize]),
        );
        let rs = overlays::survey(
            q.as_ref(),
            right_page.map(|i| &r.map.input.pages[(i - 1) as usize]),
        );
        forms.extend(ls.forms, rs.forms, uncertain);
        annotations.extend(ls.notes, rs.notes, uncertain);
    }
    let report = Report {
        schema: Format::V1,
        left: Identity::new(&l, &a),
        right: Identity::new(&r, &b),
        sensitive_copy,
        comparison,
        appearance,
        forms,
        annotations,
    };
    host::check()?;
    tick(Step::Recheck)?;
    l.with_current(false, || {
        r.with_current(false, || {
            l.check_assets(&l.map.blocks)?;
            r.check_assets(&r.map.blocks)?;
            Ok(report)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};
    use librarian_core::studio::SourceMap;

    fn blank(w: u32, h: u32) -> RgbImage {
        RgbImage::from_pixel(w, h, Rgb([255, 255, 255]))
    }

    fn paint(img: &mut RgbImage, x0: u32, y0: u32, x1: u32, y1: u32, color: Rgb<u8>) {
        for y in y0..y1 {
            for x in x0..x1 {
                img.put_pixel(x, y, color);
            }
        }
    }

    fn page_input() -> PageInput {
        PageInput {
            number: 1,
            width: 612.,
            height: 792.,
            ..PageInput::default()
        }
    }

    fn empty_map() -> SourceMap {
        let input = librarian_core::layout::DocumentInput {
            format: "pdf".into(),
            pages: vec![page_input()],
            outline: Vec::new(),
            fonts: Vec::new(),
        };
        let doc = librarian_core::layout::reconstruct(&input);
        SourceMap {
            schema: librarian_core::studio::Format::V1,
            source: librarian_core::studio::Source {
                name: "test.pdf".into(),
                bytes: 0,
                blake3: String::new(),
            },
            input,
            coverage: Vec::new(),
            routing: Vec::new(),
            stats: doc.stats,
            blocks: Vec::new(),
            findings: Vec::new(),
        }
    }

    #[test]
    fn segments_removed_corner_and_separates_distant_changes() {
        let mut left = blank(306, 396);
        let right = blank(306, 396);
        // Happy little tree in top-right corner + separate mark in bottom-left corner.
        paint(&mut left, 270, 20, 286, 40, Rgb([30, 120, 45]));
        paint(&mut left, 20, 350, 34, 364, Rgb([210, 30, 30]));

        let p = page_input();
        let empty = empty_map();
        let (_bbox, total, regions, omitted) =
            segment_visual_regions(&left, &right, &p, &p, &empty, &empty);
        assert_eq!(omitted, 0);
        assert_eq!(total, 16 * 20 + 14 * 14);
        assert_eq!(regions.len(), 2, "two distant corners must not collapse");
        assert!(regions.iter().all(|r| r.kind == VisualChangeKind::Removed));
        assert!(regions[0].bbox.w < 40.0 && regions[1].bbox.w < 40.0);
    }

    #[test]
    fn distinguishes_removed_and_added_shaded_cells() {
        let mut left = blank(306, 396);
        let mut right = blank(306, 396);
        paint(&mut left, 60, 70, 90, 90, Rgb([70, 120, 190]));
        paint(&mut right, 120, 130, 150, 150, Rgb([70, 120, 190]));

        let p = page_input();
        let empty = empty_map();
        let (_bbox, _total, regions, _) =
            segment_visual_regions(&left, &right, &p, &p, &empty, &empty);
        assert_eq!(regions.len(), 2);
        assert!(regions.iter().any(|r| r.kind == VisualChangeKind::Removed));
        assert!(regions.iter().any(|r| r.kind == VisualChangeKind::Added));
    }

    #[test]
    fn aligns_global_shift_and_isolates_removed_corner_mark() {
        let mut left = blank(306, 396);
        let mut right = blank(306, 396);
        // Repeating text-like bars on both pages, shifted (+3, +3) px on right.
        for row in 0..6 {
            let y = 50 + row * 40;
            paint(&mut left, 40, y, 220, y + 8, Rgb([20, 20, 20]));
            paint(&mut right, 43, y + 3, 223, y + 11, Rgb([20, 20, 20]));
        }
        // Corner mark present only on left.
        paint(&mut left, 260, 20, 276, 36, Rgb([30, 120, 45]));

        let raw_diff = left
            .pixels()
            .zip(right.pixels())
            .filter(|(p, q)| p != q)
            .count() as u64;
        let (dx, dy, aligned_diff) =
            detect_global_shift(&left, &right, raw_diff).expect("shift detected");
        assert_eq!((dx, dy), (3, 3));
        assert!(aligned_diff * 4 <= raw_diff);

        let p = page_input();
        let empty = empty_map();
        let (_bb, _n, regions, _omitted, substantive) =
            segment_visual_regions_aligned(&left, &right, &p, &p, &empty, &empty, (dx, dy));
        assert!(substantive);
        assert_eq!(
            regions.len(),
            1,
            "only the removed corner mark should remain"
        );
        assert_eq!(regions[0].kind, VisualChangeKind::Removed);
    }

    #[test]
    fn separates_low_amplitude_noise_from_micro_dot() {
        let left = RgbImage::from_pixel(160, 160, Rgb([140, 144, 148]));
        let mut noisy = left.clone();
        // Alternating +/-10 zero-mean checkerboard ringing (simulates JPEG quantization noise).
        for (x, y, px) in noisy.enumerate_pixels_mut() {
            let d: i16 = if (x + y) % 2 == 0 { 10 } else { -10 };
            px.0 = [(140 + d) as u8, (144 + d) as u8, (148 + d) as u8];
        }
        let p = page_input();
        let empty = empty_map();
        let (_bb, total_noisy, regs_noisy, _, sub_noisy) =
            segment_visual_regions_aligned(&left, &noisy, &p, &p, &empty, &empty, (0, 0));
        assert!(total_noisy > 0);
        assert!(!sub_noisy && regs_noisy.is_empty());

        // Single 3x3 high-contrast decimal dot on top of identical page.
        let mut dot = blank(160, 160);
        let base = blank(160, 160);
        paint(&mut dot, 80, 80, 83, 83, Rgb([0, 0, 0]));
        let (_bb, _n, regs_dot, _, sub_dot) =
            segment_visual_regions_aligned(&base, &dot, &p, &p, &empty, &empty, (0, 0));
        assert!(sub_dot && regs_dot.len() == 1);
        assert_eq!(regs_dot[0].kind, VisualChangeKind::Added);
    }
}
