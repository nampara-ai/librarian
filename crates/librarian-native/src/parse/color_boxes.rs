//! Closed, unambiguous color swatches in displayed page coordinates.
//! This supplements the page art. It never participates in cover exclusion.
use super::{Display, PdfColor, PdfPage, PdfRenderConfig, Rect, Word};
use librarian_core::layout::{ColorBox, PaintObservation, PaintOutcome};
use std::collections::BTreeMap;

const LIMIT: usize = 512;

// Office exporters sometimes repaint each line with the exact same opaque
// color already covering the whole cell. A text-sized rectangle there
// supplies no separate highlight evidence. Keep the original fills, paths
// and observations for layout, and leave explicit annotations untouched.
pub(super) fn text_tints(
    candidates: Vec<(Rect, Option<u32>)>,
    samples: &[PaintObservation],
) -> Vec<Rect> {
    if samples.is_empty() || candidates.len() < 2 {
        return candidates.into_iter().map(|(rect, _)| rect).collect();
    }
    let single: std::collections::BTreeSet<_> =
        candidates.iter().filter_map(|&(_, slot)| slot).collect();
    let mut confirmed = BTreeMap::new();
    for s in samples {
        if let [id] = s.object_path.as_slice()
            && single.contains(id)
            && s.subpath == 0
            && s.outcome == PaintOutcome::Observed
            && s.measured == Some(s.declared.rgb)
        {
            confirmed.insert(*id, s.declared);
        }
    }
    candidates
        .into_iter()
        .filter_map(|(rect, slot)| {
            let Some((id, ink)) = slot.and_then(|id| confirmed.get_key_value(&id)) else {
                return Some(rect);
            };
            // A different color underneath the text can indicate a real
            // highlight. Check the closest overlapping paint, in source order.
            let repaint = confirmed
                .range(..*id)
                .rev()
                .find(|(_, box_)| box_.bbox.intersection_area(&ink.bbox) > 0.0)
                .is_some_and(|(_, parent)| {
                    let b = parent.bbox;
                    let r = ink.bbox;
                    parent.rgb == ink.rgb
                        && b.h > 2.0 * r.h
                        && b.x <= r.x
                        && b.right() >= r.right()
                        && b.y <= r.y
                        && b.bottom() >= r.bottom()
                        && r.w >= 0.8 * b.w
                });
            (!repaint).then_some(rect)
        })
        .collect()
}

struct Mark {
    paint: ColorBox,
    address: [u32; 9],
    length: usize,
    subpath: u32,
}

#[derive(Default)]
pub(super) struct Paint {
    squares: Vec<Mark>,
    neutral: Vec<Mark>,
    neutral_full: bool,
    full: bool,
}

#[derive(Default)]
pub(super) struct Path {
    vertices: [(f32, f32); 5],
    count: usize,
    complete: Vec<Rect>,
    invalid: bool,
}

impl Path {
    pub(super) fn push(&mut self, p: (f32, f32), start: bool, close: bool) {
        if self.invalid {
            return;
        }
        if !p.0.is_finite()
            || !p.1.is_finite()
            || start != (self.count == 0)
            || close != (self.count == 4)
        {
            self.invalid = true;
            return;
        }
        self.vertices[self.count] = p;
        self.count += 1;
        if !close {
            return;
        }
        self.count = 0;
        let [a, b, c, d, end] = self.vertices;
        let horizontal =
            |a: (f32, f32), b: (f32, f32)| (a.1 - b.1).abs() <= 0.05 && (a.0 - b.0).abs() >= 1.;
        let vertical = |a: (f32, f32), b: (f32, f32)| horizontal((a.1, a.0), (b.1, b.0));
        if a != end
            || !(horizontal(a, b) && vertical(b, c) && horizontal(c, d) && vertical(d, a)
                || vertical(a, b) && horizontal(b, c) && vertical(c, d) && horizontal(d, a))
        {
            self.invalid = true;
            return;
        }
        self.complete.push(Rect::new(
            a.0.min(c.0),
            a.1.min(c.1),
            (a.0 - c.0).abs(),
            (a.1 - c.1).abs(),
        ));
    }
}

impl Paint {
    pub(super) fn accept(
        &mut self,
        path: Path,
        outer: Rect,
        color: &PdfColor,
        address: &[u32; 9],
        length: usize,
    ) {
        if self.full || path.invalid || path.count != 0 || color.alpha() != 255 {
            return;
        }
        let rgb = [color.red(), color.green(), color.blue()];
        let neutral = rgb.iter().max().unwrap() - rgb.iter().min().unwrap() < 22;
        let Some(span) = path.complete.iter().copied().reduce(|a, b| a.union(&b)) else {
            return;
        };
        if !span.finite()
            || !outer.finite()
            || [
                span.x - outer.x,
                span.y - outer.y,
                span.right() - outer.right(),
                span.bottom() - outer.bottom(),
            ]
            .iter()
            .any(|d| d.abs() > 0.25)
        {
            return;
        }
        let mark = |(k, bbox): (usize, Rect)| Mark {
            paint: ColorBox { bbox, rgb },
            address: *address,
            length,
            subpath: k as u32,
        };
        if neutral {
            if !self.neutral_full && rgb.iter().any(|&c| (8..246).contains(&c)) {
                if self.neutral.len() + path.complete.len() > LIMIT {
                    self.neutral_full = true;
                    self.neutral.clear();
                } else {
                    self.neutral
                        .extend(path.complete.into_iter().enumerate().map(mark));
                }
            }
            return;
        }
        // A partial page can lose a competing key or a bar. Drop the evidence as a unit.
        if self.squares.len() + path.complete.len() > LIMIT {
            self.full = true;
            self.squares.clear();
            return;
        }
        self.squares
            .extend(path.complete.into_iter().enumerate().map(mark));
    }

    pub(super) fn incomplete(&mut self) {
        self.full = true;
        self.squares.clear();
        self.neutral_full = true;
        self.neutral.clear();
    }

    pub(super) fn finish(
        self,
        page: &PdfPage<'_>,
        display: Display,
        words: &[Word],
    ) -> (Vec<ColorBox>, Vec<ColorBox>, Vec<PaintObservation>) {
        let mut keys = BTreeMap::<_, (usize, bool)>::new();
        for mark in &self.squares {
            let a = mark.paint;
            let (count, key) = keys.entry(a.rgb).or_default();
            *count += 1;
            *key |= a.swatch();
        }
        let named = keys.values().filter(|(n, k)| *n >= 3 && *k).count() >= 2;
        // Stacked panels can use a single source tint plus neutral ink.
        // Require the geometry of a multi-panel legend before rendering.
        let total = self.squares.len() + self.neutral.len();
        let marks = self.squares.iter().chain(&self.neutral);
        // A shared legend can put the unit in the title, leaving only
        // integers at the ends of the bars. This only requests a bounded
        // pixel survey; layout must independently prove every association.
        let visible = |w: &&Word| !w.hidden && w.excluded.is_none();
        let unit_in_title = named
            && words
                .iter()
                .filter(visible)
                .any(|w| w.text.ends_with("(%)"))
            && words
                .iter()
                .filter(visible)
                .filter(|w| {
                    w.text.len() <= 3
                        && !w.text.is_empty()
                        && w.text.bytes().all(|b| b.is_ascii_digit())
                })
                .take(12)
                .count()
                == 12;
        // Several bars per paint operation with decimal labels
        // can be horizontal comparisons. Request the same bounded
        // pixel confirmation even without a square legend.
        let decimal_panels = self
            .squares
            .iter()
            .filter(|m| {
                let r = m.paint.bbox;
                m.subpath == 2 && r.h >= 4. && r.w > r.h
            })
            .nth(1)
            .is_some()
            && words
                .iter()
                .filter(visible)
                .filter(|w| {
                    w.text.strip_prefix("0.").is_some_and(|dec| {
                        (3..=6).contains(&dec.len()) && dec.bytes().all(|b| b.is_ascii_digit())
                    })
                })
                .nth(5)
                .is_some();
        let mut observed = Vec::new();
        let mut survey = Vec::new();
        if !self.full
            && !self.neutral_full
            && !self.squares.is_empty()
            && (8..=LIMIT).contains(&total)
            && (total >= 12 || decimal_panels)
            && (unit_in_title
                || decimal_panels
                || words
                    .iter()
                    .filter(visible)
                    .filter(|w| w.text.ends_with('%'))
                    .take(6)
                    .count()
                    == 6)
            && (unit_in_title
                || decimal_panels
                || marks
                    .clone()
                    .filter(|m| {
                        let r = m.paint.bbox;
                        r.h >= 2. && r.w >= 1. && r.w <= r.h * 1.45
                    })
                    .take(4)
                    .count()
                    == 4)
        {
            survey = marks
                .map(|m| PaintObservation {
                    object_path: m.address[..m.length].to_vec(),
                    subpath: m.subpath,
                    declared: m.paint,
                    outcome: PaintOutcome::NoFrame,
                    measured: None,
                    samples: 0,
                    matching: 0,
                    rows: 0,
                    left: 0,
                    right: 0,
                })
                .collect();
            observed = observe(page, display, &mut survey).unwrap_or_default();
        }
        let original = if named {
            self.squares.into_iter().map(|m| m.paint).collect()
        } else {
            Vec::new()
        };
        (original, observed, survey)
    }
}

fn observe(
    page: &PdfPage<'_>,
    display: Display,
    survey: &mut [PaintObservation],
) -> Option<Vec<ColorBox>> {
    if !display.verified_bounds
        || !display.upright
        || display.rotation != 0
        || !page.annotations().is_empty()
    {
        return None;
    }
    let width = page.width().value;
    let height = page.height().value;
    let w = (width * 2.).ceil() as i32;
    let h = (height * 2.).ceil() as i32;
    if !(1..=4096).contains(&w)
        || !(1..=4096).contains(&h)
        || i64::from(w) * i64::from(h) > 3_000_000
    {
        return None;
    }
    let config = PdfRenderConfig::new()
        .set_target_size(w, h)
        .render_form_data(false)
        .limit_render_image_cache_size(true);
    let frame = page.render_with_config(&config).ok()?;
    if frame.width() != w || frame.height() != h {
        return None;
    }
    let bytes = frame.as_rgba_bytes();
    if bytes.len() != w as usize * h as usize * 4 {
        return None;
    }
    let mut out = Vec::new();
    for check in survey {
        let bbox = check.declared.bbox;
        check.outcome = if bbox.right() > width || bbox.bottom() > height {
            PaintOutcome::OutsidePage
        } else {
            sample(
                check,
                &bytes,
                w as usize,
                h as usize,
                w as f32 / width,
                h as f32 / height,
            )
        };
        if check.outcome == PaintOutcome::Observed {
            out.push(ColorBox {
                bbox,
                rgb: check.measured?,
            });
        }
    }
    Some(out)
}

// Sample the painted interior, never the anti-aliased outline. A parent
// transparency group may change the composited shade of each subpath.
fn sample(
    check: &mut PaintObservation,
    data: &[u8],
    stride: usize,
    height: usize,
    sx: f32,
    sy: f32,
) -> PaintOutcome {
    use PaintOutcome::*;
    let r = check.declared.bbox;
    let x0 = (r.x * sx).ceil() as usize;
    let x1 = (r.right() * sx).floor() as usize;
    let y0 = (r.y * sy).ceil() as usize;
    let y1 = (r.bottom() * sy).floor() as usize;
    if !r.finite() || r.x < 0. || r.y < 0. || x1 > stride || y1 > height {
        return OutsidePage;
    }
    if x1 <= x0 + 1 || y1 <= y0 + 1 {
        return InsufficientPixels;
    }
    // The frame length and both bounds have been checked. At most
    // 96 x 32 interior samples and 4 x 32 endpoint samples per mark.
    let pixel = |x: usize, y: usize| {
        let i = (y * stride + x) * 4;
        (data[i + 3] == 255).then(|| [data[i], data[i + 1], data[i + 2]])
    };
    let lines = (y0..y1).step_by((y1 - y0).div_ceil(32));
    let mut counts = BTreeMap::<[u8; 3], u32>::new();
    for y in lines.clone() {
        for x in (x0..x1).step_by((x1 - x0).div_ceil(96)) {
            let Some(rgb) = pixel(x, y) else {
                return NonOpaque;
            };
            *counts.entry(rgb).or_default() += 1;
            check.samples += 1;
        }
    }
    let Some((rgb, n)) = counts.into_iter().max_by_key(|&(_, n)| n) else {
        return InsufficientPixels;
    };
    check.measured = Some(rgb);
    check.matching = n;
    let mut edge = [0; 4];
    for y in lines {
        check.rows += 1;
        for (hits, x) in edge.iter_mut().zip([x0, x1 - 1, x0 + 1, x1 - 2]) {
            let Some(c) = pixel(x, y) else {
                return NonOpaque;
            };
            *hits += u32::from(c == rgb);
        }
    }
    check.left = edge[0].max(edge[2]);
    check.right = edge[1].max(edge[3]);
    if n * 5 <= check.samples * 3 {
        Mixed
    } else if rgb.iter().all(|&v| v >= 246) {
        Pale
    } else if check.left.min(check.right) * 5 < check.rows * 2 {
        ObscuredEnd
    } else {
        Observed
    }
}
