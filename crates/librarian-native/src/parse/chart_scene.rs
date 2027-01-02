//! Describes the visible drawing of a PDF page for the chart reader.
use super::{Display, apply};
use librarian_charts::{Chart, Dot, Frame, Run, Scene, Shape};
use librarian_core::layout::{Evidence, Origin, Rect};
use librarian_core::layout::{Font, PageInput};
use pdfium_render::prelude::*;
#[cfg(test)]
use serde::Serialize;
#[cfg(test)]
use std::fmt::Write;

/// Points of all shapes of a page. A map or a technical drawing exceeds it, and
/// the page is then read without charts.
const POINTS: usize = 400_000;
const SHAPES: usize = 60_000;
const PIECES: usize = 6;
/// Width of the picture from which the colours of gradients are taken.
const SWATCH: f32 = 1000.0;

#[derive(Default)]
pub struct Sketch {
    pub shapes: Vec<Shape>,
    points: usize,
    pub overflow: bool,
    /// Shapes filled with a gradient. The file does not name one colour for them.
    blends: Vec<usize>,
    // A missing drawing operation need not prevent an exploratory
    // chart proposal. It can prevent an independent measurement.
    gaps: PaintGaps,
}

#[derive(Default)]
pub(crate) struct PaintGaps {
    pub(crate) opaque_backdrops: Vec<usize>,
    pub(crate) opaque_strokes: Vec<usize>,
    unknown: bool,
    bounds: Vec<Frame>,
}
impl PaintGaps {
    fn note(&mut self, clip: Option<Frame>) {
        if self.unknown {
            return;
        }
        if let Some(frame) = clip.filter(Frame::finite)
            && self.bounds.len() < SHAPES
        {
            self.bounds.push(frame);
        } else {
            self.unknown = true;
        }
    }
    pub(crate) fn regions(&self) -> Option<&[Frame]> {
        (!self.unknown).then_some(self.bounds.as_slice())
    }
}

pub(super) fn ink(color: PdfColor) -> Option<[u8; 3]> {
    let alpha = f32::from(color.alpha()) / 255.0;
    // A pale tint and a transparent colour look the same on white paper.
    let over = |v: u8| (f32::from(v) * alpha + 255.0 * (1.0 - alpha)).round() as u8;
    (color.alpha() >= 8).then(|| [over(color.red()), over(color.green()), over(color.blue())])
}

impl Sketch {
    /// The window of a clip path in page points, within that of the form around
    /// the object. The outer `None` means that nothing of the object can be seen.
    pub(super) fn window(
        object: &PdfPageObject<'_>,
        chain: &[PdfMatrix],
        display: &Display,
        around: Option<Frame>,
    ) -> Option<Option<Frame>> {
        let Some(paths) = object.get_clip_path().filter(|paths| !paths.is_empty()) else {
            return Some(around);
        };
        let mut window = around;
        for path in paths.iter() {
            let points = path.iter().map(|at| {
                let (x, y) = apply(chain, at.x().value, at.y().value);
                display.point(x, y)
            });
            let Some(area) = Frame::around(points).filter(Frame::finite) else {
                continue;
            };
            let area = window.map_or(area, |window| window.meet(&area));
            if area.w() < 0.0 || area.h() < 0.0 {
                return None;
            }
            window = Some(area);
        }
        Some(window)
    }

    /// `chain` ends with the matrices of the parents, `own` is the matrix of
    /// the path itself.
    pub(super) fn add(
        &mut self,
        object: &PdfPageObject<'_>,
        path: &PdfPagePathObject<'_>,
        (filled, stroked): (bool, bool),
        chain: &mut Vec<PdfMatrix>,
        display: &Display,
        clip: Option<Frame>,
    ) {
        if self.overflow || self.shapes.len() >= SHAPES {
            self.overflow = true;
            return;
        }
        let colour = filled.then(|| object.fill_color());
        let blend = matches!(colour, Some(Err(_)));
        let fill = match colour {
            Some(Ok(colour)) => ink(colour),
            Some(Err(_)) => Some([128; 3]),
            None => None,
        };
        let sheer = match colour {
            Some(Ok(colour)) => colour.alpha() < 250,
            other => other.is_some(),
        };
        let stroke = stroked
            .then(|| object.stroke_color().ok().and_then(ink))
            .flatten();
        if stroked && stroke.is_none() || filled && fill.is_none() {
            self.gaps.note(clip);
        }
        if fill.is_none() && stroke.is_none() {
            return;
        }
        let Ok(own) = object.matrix() else {
            self.gaps.note(clip);
            return;
        };
        chain.push(own);
        // Run.closed records that a close occurred, not where it occurred.
        // For an outer frame the original path must stop at that close.
        let mut began = false;
        let mut closed = false;
        let mut simple = true;
        let runs = self.runs(
            path.segments().iter().inspect(|segment| {
                simple &= !closed
                    && matches!(
                        (began, segment.segment_type()),
                        (false, PdfPathSegmentType::MoveTo) | (true, PdfPathSegmentType::LineTo)
                    );
                began = true;
                closed = segment.is_close();
            }),
            chain,
            display,
        );
        let (ox, oy) = apply(chain, 0.0, 0.0);
        let (ux, uy) = apply(chain, 1.0, 0.0);
        let (vx, vy) = apply(chain, 0.0, 1.0);
        chain.pop();
        let form = fill
            .is_some()
            .then(|| self.form(object, &runs, clip.as_ref(), chain, display));
        let runs = form.flatten().unwrap_or(runs);
        let scale = ((ux - ox) * (vy - oy) - (uy - oy) * (vx - ox)).abs().sqrt();
        if runs.is_empty() {
            self.gaps.note(clip);
            return;
        }
        let (width, dash) = if stroke.is_some() {
            let dash = object.dash_array();
            let width = object.stroke_width();
            if width.is_err() || dash.is_err() || !scale.is_finite() {
                self.gaps.note(clip);
            }
            let dash = dash.unwrap_or_default();
            (
                width.map_or(0.0, |w| w.value) * scale,
                dash.iter().map(|d| d.value * scale).collect(),
            )
        } else {
            (0.0, Vec::new())
        };
        // The chart proposal uses a scalar pen. Its area-equivalent
        // width can dramatically understate one direction under shear or
        // unequal scale. Do not let such a stroke certify either a guide
        // or a clear plot. Keep ordinary drawing proposals unchanged.
        if stroke.is_some() {
            let (a, b, c, d) = (ux - ox, uy - oy, vx - ox, vy - oy);
            // Largest singular value of the linear part.
            let stretch = 0.5 * ((a + d).hypot(b - c) + (a - d).hypot(b + c));
            let pen = object.stroke_width().ok().map(|w| w.value * stretch);
            if pen.is_none_or(|v| !v.is_finite() || v < 0. || v > width + 0.01) {
                self.gaps.note(clip);
            }
        }
        // Retain source ordinals only while paint order is unchanged.
        // Stroke alpha is lost in the RGB proposal.
        if simple
            && closed
            && stroked
            && !filled
            && chain.is_empty()
            && clip.is_none()
            && dash.is_empty()
            && runs.len() == 1
            && object.stroke_color().is_ok_and(|c| c.alpha() == 255)
            && simple_clips(object, chain, display)
        {
            self.gaps.opaque_strokes.push(self.shapes.len());
        }
        if blend {
            self.blends.push(self.shapes.len());
        }
        self.shapes.push(Shape {
            runs,
            fill,
            stroke,
            width,
            dash,
            clip,
            sheer,
            ..Shape::default()
        });
        self.overflow |= self.points > POINTS || self.shapes.len() > SHAPES;
    }

    /// The form of the window, where a rectangle fills all of it: some programs
    /// paint every area of a chart so.
    fn form(
        &mut self,
        object: &PdfPageObject<'_>,
        runs: &[Run],
        clip: Option<&Frame>,
        chain: &[PdfMatrix],
        display: &Display,
    ) -> Option<Vec<Run>> {
        let clip = clip?;
        let [run] = runs else { return None };
        let square = |run: &Run| {
            let frame = Frame::around(run.dots.iter().map(|d| (d.x, d.y)))?;
            let near = |v: f32, a: f32, b: f32| (v - a).abs() < 0.1 || (v - b).abs() < 0.1;
            let corner = |d: &Dot| near(d.x, frame.x0, frame.x1) && near(d.y, frame.y0, frame.y1);
            run.dots.iter().all(corner).then_some(frame)
        };
        if !square(run)?.grow(0.5).contains(clip) {
            return None;
        }
        let paths = object.get_clip_path()?;
        for path in paths.iter().collect::<Vec<_>>().into_iter().rev() {
            let mut form = self.runs(path.iter(), chain, display);
            form.retain(|run| run.dots.len() >= 3);
            if form.is_empty() || form.iter().all(|run| square(run).is_some()) {
                continue;
            }
            for run in &mut form {
                run.closed = true;
            }
            return Some(form);
        }
        None
    }

    /// A gradient that is painted through a window: the window is the shape.
    pub(super) fn shade(
        &mut self,
        object: &PdfPageObject<'_>,
        chain: &[PdfMatrix],
        display: &Display,
        clip: Option<Frame>,
    ) {
        if self.overflow || self.shapes.len() >= SHAPES {
            self.overflow = true;
            return;
        }
        let Some(paths) = object.get_clip_path() else {
            return;
        };
        let Some(clip) = clip else {
            return;
        };
        let Some(last) = paths.iter().last() else {
            return;
        };
        let mut runs = self.runs(last.iter(), chain, display);
        runs.retain(|run| run.dots.len() >= 3);
        for run in &mut runs {
            run.closed = true;
        }
        if runs.is_empty() || clip.w() < 0.3 || clip.h() < 0.3 {
            return;
        }
        self.blends.push(self.shapes.len());
        self.shapes.push(Shape {
            runs,
            fill: Some([128; 3]),
            clip: Some(clip),
            sheer: true,
            ..Shape::default()
        });
    }

    /// Takes the colours of gradients from a small picture of the page. Bars
    /// and wedges of one series look alike there. A single gradient, or one
    /// that fills most of the page, is a decoration.
    pub fn colour(&mut self, page: &PdfPage<'_>, width: f32, height: f32) {
        let blends = std::mem::take(&mut self.blends);
        if blends.is_empty() || self.overflow {
            return;
        }
        let frame = |shape: &Shape| {
            let around = Frame::around(shape.runs.iter().flat_map(|r| &r.dots).map(|d| (d.x, d.y)));
            around.map(|f| shape.clip.map_or(f, |c| c.meet(&f)))
        };
        let part = |i: &usize| {
            frame(&self.shapes[*i])
                .is_some_and(|f| f.w() > 0.0 && f.h() > 0.0 && f.area() < 0.3 * width * height)
        };
        let parts: Vec<usize> = blends.iter().copied().filter(part).collect();
        let picture = (2..=5000)
            .contains(&parts.len())
            .then(|| super::pictures::render_target(page, SWATCH as i32).ok())
            .flatten()
            .map(|p| p.to_rgb8());
        let mut known: Vec<[u8; 3]> = Vec::new();
        for i in blends {
            let ink = picture
                .as_ref()
                .filter(|_| parts.contains(&i))
                .and_then(|p| middle(&self.shapes[i], &frame(&self.shapes[i])?, p, width, height));
            let ink = ink.map(|ink| {
                let near = known
                    .iter()
                    .find(|k| k.iter().zip(ink).all(|(a, b)| a.abs_diff(b) < 12));
                near.copied().unwrap_or_else(|| {
                    known.push(ink);
                    ink
                })
            });
            if ink.is_none() {
                self.gaps.note(frame(&self.shapes[i]));
            }
            self.shapes[i].fill = ink;
        }
        let before = self.shapes.len();
        self.shapes
            .retain(|s| s.fill.is_some() || s.stroke.is_some());
        if before != self.shapes.len() {
            // Dropping a failed gradient can shift the shape ordinals.
            // Never transfer opacity evidence to the next path.
            self.gaps.opaque_strokes.clear();
            self.gaps.opaque_backdrops.clear();
        }
    }

    fn runs<'a>(
        &mut self,
        segments: impl Iterator<Item = PdfPathSegment<'a>>,
        chain: &[PdfMatrix],
        display: &Display,
    ) -> Vec<Run> {
        let mut runs: Vec<Run> = Vec::new();
        let mut bend: Vec<(f32, f32)> = Vec::new();
        for segment in segments {
            if self.points >= POINTS {
                self.overflow = true;
                return Vec::new();
            }
            let (x, y) = apply(chain, segment.x().value, segment.y().value);
            let (x, y) = display.point(x, y);
            if !x.is_finite() || !y.is_finite() {
                return Vec::new();
            }
            self.points += 1;
            match segment.segment_type() {
                PdfPathSegmentType::MoveTo => {
                    bend.clear();
                    runs.push(Run {
                        dots: vec![Dot { x, y, node: true }],
                        closed: false,
                    });
                }
                PdfPathSegmentType::LineTo => {
                    if let Some(run) = runs.last_mut() {
                        run.dots.push(Dot { x, y, node: true });
                    }
                }
                PdfPathSegmentType::BezierTo => {
                    bend.push((x, y));
                    if let ([b, c, d], Some(run)) = (&bend[..], runs.last_mut()) {
                        if let Some(a) = run.dots.last().copied() {
                            for i in 1..=PIECES {
                                let t = i as f32 / PIECES as f32;
                                let s = 1.0 - t;
                                let mix = |a: f32, b: f32, c: f32, d: f32| {
                                    s * s * s * a
                                        + 3.0 * s * s * t * b
                                        + 3.0 * s * t * t * c
                                        + t * t * t * d
                                };
                                run.dots.push(Dot {
                                    x: mix(a.x, b.0, c.0, d.0),
                                    y: mix(a.y, b.1, c.1, d.1),
                                    node: i == PIECES,
                                });
                            }
                            self.points += PIECES;
                        }
                        bend.clear();
                    }
                }
                _ => {}
            }
            if segment.is_close()
                && let Some(run) = runs.last_mut()
            {
                run.closed = true;
            }
        }
        runs
    }
}

/// The usual colour inside a shape.
fn middle(
    shape: &Shape,
    frame: &Frame,
    picture: &image::RgbImage,
    width: f32,
    height: f32,
) -> Option<[u8; 3]> {
    let inside = |x: f32, y: f32| {
        let mut odd = false;
        for run in &shape.runs {
            for (k, a) in run.dots.iter().enumerate() {
                let b = run.dots[(k + 1) % run.dots.len()];
                if (a.y > y) != (b.y > y) && x < a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x) {
                    odd = !odd;
                }
            }
        }
        odd
    };
    let mut seen: [Vec<u8>; 3] = Default::default();
    for v in 1..12 {
        for u in 1..12 {
            let (x, y) = (
                frame.x0 + frame.w() * u as f32 / 12.0,
                frame.y0 + frame.h() * v as f32 / 12.0,
            );
            if !inside(x, y) {
                continue;
            }
            let (px, py) = (
                x / width * picture.width() as f32,
                y / height * picture.height() as f32,
            );
            if let Some(pixel) = picture.get_pixel_checked(px as u32, py as u32) {
                for (all, v) in seen.iter_mut().zip(pixel.0) {
                    all.push(v);
                }
            }
        }
    }
    let half = seen[0].len() / 2;
    (!seen[0].is_empty()).then(|| {
        seen.map(|mut all| {
            all.sort_unstable();
            all[half]
        })
    })
}

/// The text of a word, with the exponent of a power of ten written as one:
/// "10³" where the page shows a raised 3 after 10.
fn raised(text: &str, start: Option<u32>) -> String {
    let start = start.map_or(0, |b| b as usize);
    match text.split_at_checked(start) {
        Some((head, tail)) if head.ends_with("10") => {
            const DIGITS: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
            let up = |c: char| match c {
                '-' | '\u{2212}' => '⁻',
                _ => c.to_digit(10).map_or(c, |d| DIGITS[d as usize]),
            };
            head.chars().chain(tail.chars().map(up)).collect()
        }
        _ => text.to_owned(),
    }
}

/// Whether the last digits of a number that begins with 10 stand higher than
/// the first two: its box is taller than those of the other numbers in its font.
fn towers(word: &librarian_core::layout::Word, others: &[(u32, f32)]) -> bool {
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let tail = word.text.strip_prefix("10").unwrap_or_default();
    let tail = tail.strip_prefix(['-', '\u{2212}']).unwrap_or(tail);
    if !(digits(tail) && tail.len() < 3) || word.rotated || word.size <= 0.0 {
        return false;
    }
    let own = word.bbox.h / word.size;
    let usual = others
        .iter()
        .filter(|(font, _)| *font == word.font)
        .map(|(_, high)| *high)
        .reduce(f32::min)
        .unwrap_or(0.76);
    own > 1.17 * usual && own < 1.7 * usual
}

/// Apply the same visibility rule before inference and when reading
/// references back. An adjacent panel can use a name without owning it.
pub(crate) fn usable_word(w: &librarian_core::layout::Word) -> bool {
    w.origin == Origin::Native
        && !w.hidden
        && w.excluded.is_none()
        && !w.lacks_visible_support()
        && !w.repeated_paint()
        && w.bbox.finite()
        && w.bbox.h > 0.
        && w.bbox.w > 0.
        && w.size.is_finite()
        && !w.text.trim().is_empty()
}

/// The page as the chart reader sees it.
pub fn describe(page: &PageInput, fonts: &[Font], shapes: Vec<Shape>) -> Scene {
    let frame = |r: &librarian_core::layout::Rect| Frame::new(r.x, r.y, r.right(), r.bottom());
    let digits: Vec<(u32, f32)> = page
        .words
        .iter()
        .filter(|w| usable_word(w) && !w.rotated && w.size > 0.0)
        .filter(|w| w.text.bytes().all(|b| b.is_ascii_digit()))
        .map(|w| (w.font, w.bbox.h / w.size))
        .collect();
    let words = page
        .words
        .iter()
        .enumerate()
        .filter(|(_, w)| usable_word(w))
        .map(|(id, w)| librarian_charts::Word {
            id: id as u32,
            text: raised(
                &w.text,
                w.superscript_start
                    .or_else(|| towers(w, &digits).then_some(2)),
            ),
            frame: frame(&w.bbox),
            angle: 90.0 * (w.quarter_turns % 4) as f32,
            base: (!w.rotated && w.baseline > 0.0).then_some(w.baseline),
            size: w.size,
            bold: fonts.get(w.font as usize).is_some_and(|f| f.bold),
            ink: None,
        })
        .collect();
    Scene {
        width: page.width,
        height: page.height,
        words,
        shapes,
        images: page.images.iter().map(frame).collect(),
    }
}

#[cfg(test)]
#[derive(Debug, Serialize)]
pub struct ChartReading {
    pub page: u32,
    pub chart: Chart,
}

// A clip's bounding box can include invisible corners, disconnected
// paths and holes. Require a single axis-parallel rectangle at each
// clipping step for the additional check. Retain ordinary proposals.
fn simple_clips(object: &PdfPageObject<'_>, chain: &[PdfMatrix], display: &Display) -> bool {
    let Some(paths) = object.get_clip_path() else {
        return true;
    };
    for (index, path) in paths.iter().enumerate() {
        if index >= POINTS {
            return false;
        }
        let mut corners = [(0.0, 0.0); 4];
        let mut n = 0;
        for (i, at) in path.iter().enumerate() {
            if !matches!(
                (i, at.segment_type()),
                (0, PdfPathSegmentType::MoveTo) | (1..=4, PdfPathSegmentType::LineTo)
            ) {
                return false;
            }
            let (x, y) = apply(chain, at.x().value, at.y().value);
            let pt = display.point(x, y);
            if !pt.0.is_finite() || !pt.1.is_finite() {
                return false;
            }
            if i == 4 {
                if pt != corners[0] {
                    return false;
                }
            } else {
                corners[i] = pt;
            }
            n = i + 1;
            if at.is_close() && n < 4 {
                return false;
            }
        }
        if n < 4 {
            return false;
        }
        let [a, b, c, d] = corners;
        if a.0 == c.0
            || a.1 == c.1
            || !((b == (a.0, c.1) && d == (c.0, a.1)) || (d == (a.0, c.1) && b == (c.0, a.1)))
        {
            return false;
        }
    }
    true
}
// A page may start with a footer or a title outside the panel. Retain
// all preceding bounds, including text and images absent from the shape
// stream. Compare in PDF page space before any cropping or projection.
fn paint_bounds(object: &PdfPageObject<'_>) -> Option<Frame> {
    if !matches!(
        object,
        PdfPageObject::Text(_) | PdfPageObject::Image(_) | PdfPageObject::Path(_)
    ) {
        return None;
    }
    let q = object.bounds().ok()?;
    let corners = [
        (q.x1().value, q.y1().value),
        (q.x2().value, q.y2().value),
        (q.x3().value, q.y3().value),
        (q.x4().value, q.y4().value),
    ];
    if !corners.iter().all(|(x, y)| x.is_finite() && y.is_finite()) {
        return None;
    }
    Frame::around(corners.into_iter())
}

fn clear_background(prefix: &[Frame], ordinal: usize) -> bool {
    let Some((panel, prior)) = prefix.split_last() else {
        return false;
    };
    // Never infer a clear background across a missing object. Keep a
    // point of clearance for edges, including zero-area text bounds.
    if prior.len() != ordinal || panel.w() <= 0. || panel.h() <= 0. {
        return false;
    }
    let b = panel.grow(1.);
    prior
        .iter()
        .all(|r| r.x1 < b.x0 || b.x1 < r.x0 || r.y1 < b.y0 || b.y1 < r.y0)
}

impl Sketch {
    fn collect<'a>(
        &mut self,
        objects: impl Iterator<Item = PdfPageObject<'a>>,
        chain: &mut Vec<PdfMatrix>,
        display: &Display,
        around: Option<Frame>,
        budget: &mut usize,
    ) {
        // Bound the extra work even on dense vector pages. At most
        // 1,024 object queries and 523,776 rectangle comparisons.
        let mut prefix = Vec::new();
        for (ordinal, object) in objects.enumerate() {
            if self.overflow || *budget == 0 {
                self.overflow = true;
                return;
            }
            *budget -= 1;
            if chain.is_empty()
                && ordinal < 1024
                && prefix.len() == ordinal
                && let Some(b) = paint_bounds(&object)
            {
                prefix.push(b);
            }
            if matches!(object, PdfPageObject::Text(_)) {
                // A valid rectangular clip can still hide part of a
                // number. Locate the text in page space before skipping it.
                if around.is_some() || object.get_clip_path().is_some_and(|p| !p.is_empty()) {
                    let bounds = object.bounds().ok().and_then(|q| {
                        let r = q.to_rect();
                        let (x, y, u, v) = (
                            r.left().value,
                            r.bottom().value,
                            r.right().value,
                            r.top().value,
                        );
                        Frame::around([(x, y), (u, y), (x, v), (u, v)].into_iter().map(|(x, y)| {
                            let (x, y) = apply(chain, x, y);
                            display.point(x, y)
                        }))
                    });
                    let clear = bounds.is_some_and(|b| {
                        b.finite()
                            && simple_clips(&object, chain, display)
                            && Self::window(&object, chain, display, around)
                                .is_some_and(|w| w.is_some_and(|f| f.contains(&b)))
                    });
                    if !clear {
                        self.gaps.note(bounds)
                    }
                }
                continue;
            }
            if matches!(object, PdfPageObject::Image(_)) {
                continue;
            }
            let Some(clip) = Self::window(&object, chain, display, around) else {
                continue;
            };
            if !simple_clips(&object, chain, display) {
                self.gaps.note(clip)
            }
            match &object {
                PdfPageObject::XObjectForm(form) => {
                    let Ok(matrix) = object.matrix() else {
                        self.overflow = true;
                        return;
                    };
                    if chain.len() >= 8 {
                        self.overflow = true;
                        return;
                    }
                    chain.push(matrix);
                    self.collect(form.iter(), chain, display, clip, budget);
                    chain.pop();
                }
                PdfPageObject::Path(path) => {
                    let stroke = path.is_stroked();
                    let fill = path.fill_mode();
                    if stroke.is_err() || fill.is_err() {
                        self.gaps.note(clip)
                    }
                    let stroked = stroke.unwrap_or(false);
                    let filled = !matches!(fill, Ok(PdfPathFillMode::None) | Err(_));
                    if stroked || filled {
                        let before = self.shapes.len();
                        self.add(&object, path, (filled, stroked), chain, display, clip);
                        // Use a shape ordinal only after verifying the earlier
                        // page objects. An empty clipped path adds no shape.
                        if chain.is_empty()
                            && self.shapes.len() == before + 1
                            && filled
                            && !stroked
                            && clear_background(&prefix, ordinal)
                            && !object.has_transparency()
                            && simple_clips(&object, chain, display)
                            && object.fill_color().is_ok_and(|c| c.alpha() == 255)
                        {
                            self.gaps.opaque_backdrops.push(before);
                        }
                    }
                }
                PdfPageObject::Shading(_) => {
                    let before = self.shapes.len();
                    self.shade(&object, chain, display, clip);
                    if self.shapes.len() == before {
                        self.gaps.note(clip);
                    }
                }
                _ => self.gaps.note(clip),
            }
        }
    }
}

/// Verify the given capture's own slots against the original page. This
/// also checks vertical ink, which can require temporarily muting objects.
/// Discard this PDF after any vertical check, even if verification fails.
pub(crate) fn check_chart_page(
    pdf: &PdfDocument<'_>,
    p: &mut PageInput,
    vertical: &[u32],
    check: &mut dyn FnMut() -> anyhow::Result<()>,
) -> anyhow::Result<bool> {
    use anyhow::Context;
    use librarian_core::layout::OverlayKind;
    let index = i32::try_from(
        p.number
            .checked_sub(1)
            .context("Page numbers start at one")?,
    )?;
    let page = pdf.pages().get(index)?;
    let (w, h, display) = super::page_geometry(&page);
    if !display.verified_bounds
        || (w, h) != (p.width, p.height)
        || p.pdf_to_view != Some(display.matrix())
    {
        return Ok(false);
    }
    let survey = super::pdf_overlays(&page, display, w, super::OverlayScope::All);
    if !survey.complete
        || survey
            .items
            .iter()
            .any(|s| s.kind == OverlayKind::Redaction)
        || !super::paint::inspect(&page, display, p.number, check)?.is_empty()
    {
        return Ok(false);
    }
    let marks = survey
        .items
        .iter()
        .filter(|a| !a.hidden && a.kind == OverlayKind::Markup)
        .filter_map(|a| a.bbox)
        .collect::<Vec<_>>();
    if !super::covered_slots(
        &page,
        p.number,
        (w, h),
        &p.words,
        &marks,
        |_, word| word.excluded.is_none(),
        check,
    )?
    .is_empty()
    {
        return Ok(false);
    }
    if !vertical.is_empty() {
        let labels = vertical
            .iter()
            .map(|&i| p.words.get(i as usize).context("Unknown vertical label"))
            .collect::<anyhow::Result<Vec<_>>>()?;
        // No unlocated markup or partial cover of an upright sign.
        if survey.items.iter().any(|item| {
            !item.hidden
                && item.bbox.is_none_or(|r| {
                    !r.finite()
                        || labels
                            .iter()
                            .any(|w| w.bbox.grow(w.size).intersection_area(&r) > 0.)
                })
        }) {
            return Ok(false);
        }
        super::paint::check_chart_ink(
            super::paint::ChartInk::VerticalLabel,
            &page,
            display,
            p.number,
            &labels,
            check,
        )?;
    }
    // Bar measurement must consult this same survey for markup and
    // occlusion. Only the private in-memory copy receives these objects.
    p.overlays = Some(survey);
    Ok(true)
}

pub(crate) fn eligible(page: &PageInput) -> bool {
    !page.unopened
        && !page.blank_text_preview
        && !page.has_covered_text()
        && page.covered_text.is_empty()
        && page.omitted_printable_widgets.unwrap_or_default() == 0
        && page.omitted_clipped_runs.unwrap_or_default() == 0
        && page.words.len() <= 12_000
        && page
            .words
            .iter()
            .filter(|w| {
                w.excluded.is_none()
                    && !w.hidden
                    && w.origin == Origin::Native
                    && w.text.bytes().any(|c| c.is_ascii_digit())
            })
            .take(2)
            .count()
            == 2
}

pub(crate) fn supported(
    chart: &Chart,
    page: &PageInput,
    tables: &[&librarian_core::layout::Element],
) -> bool {
    let f = chart.frame;
    let panel = Rect::from_edges(f.x0, f.y0, f.x1, f.y1);
    if !f.finite()
        || panel.w <= 0.
        || panel.h <= 0.
        || !chart.confidence.is_finite()
        || !Rect::new(0., 0., page.width, page.height).contains_center(&panel)
        || chart.points().saturating_add(chart.markers.len()) < 2
        || chart.markers.len() > 16_384
        || chart
            .markers
            .iter()
            .any(|m| !m.frame.finite() || m.frame.area() <= 0. || !f.contains(&m.frame))
        || chart.series.len().saturating_mul(chart.categories.len()) > 16_384
        || chart.words.is_empty()
        || (chart.markers.is_empty()
            && chart
                .categories
                .iter()
                .all(|v| v.label.text.trim().is_empty()))
        || chart.series.iter().any(|s| {
            s.values.len() != chart.categories.len()
                || s.values
                    .iter()
                    .flatten()
                    .any(|v| !v.number.is_finite() || v.text.trim().is_empty())
        })
        || chart.words.iter().any(|id| {
            page.words
                .get(*id as usize)
                .is_none_or(|w| w.hidden || w.excluded.is_some() || w.origin != Origin::Native)
        })
    {
        return false;
    }
    !tables.iter().any(|e| {
        (e.evidence == Evidence::Declared || (!chart.proven && e.rows > 1 && e.cols > 1))
            && e.bbox.intersection_area(&panel) > 0.
            && e.words.iter().any(|id| chart.words.contains(id))
    })
}

pub(crate) struct SurveyPage {
    pub charts: Vec<Chart>,
    pub rejected: usize,
    pub scene: Scene,
    pub gaps: PaintGaps,
}

/// Final operation on a disposable PDF. No rendered images, handles or
/// text from the muted version leave the inspection.
pub(crate) fn inspect_ink(
    pdf: &PdfDocument<'_>,
    page: &PageInput,
    slots: &std::collections::BTreeSet<u32>,
    check: &mut dyn FnMut() -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    use anyhow::{Context, ensure};
    let index = i32::try_from(
        page.number
            .checked_sub(1)
            .context("Page numbers start at one")?,
    )?;
    let source = pdf.pages().get(index)?;
    let (width, height, display) = super::page_geometry(&source);
    ensure!(
        (width, height) == (page.width, page.height) && page.pdf_to_view == Some(display.matrix()),
        "Chart scale coordinate mismatch"
    );
    let labels = slots
        .iter()
        .map(|&i| page.words.get(i as usize).context("Unknown scale word"))
        .collect::<anyhow::Result<Vec<_>>>()?;
    super::paint::check_chart_ink(
        super::paint::ChartInk::Ticks,
        &source,
        display,
        page.number,
        &labels,
        check,
    )
}

/// Keep solid text colour only when the visible word in the layout has
/// an exact one-to-one glyph match at this position on the same page.
/// There is no positional fallback for a partial match or an overprint.
/// The colour helps disambiguate adjacent line labels. It cannot verify
/// what the PDF paints over the text.
fn labelled_inks(
    source: &PdfPage<'_>,
    display: Display,
    scene: &Scene,
) -> Option<Vec<Option<librarian_charts::Ink>>> {
    if !display.upright || display.rotation != 0 {
        return None;
    }
    let text = source.text().ok()?;
    let chars = text.chars();
    if chars.len() > 32_000 {
        return None;
    }
    let mut glyphs = Vec::new();
    for ch in chars.iter() {
        let Some(c) = ch.unicode_char() else {
            continue;
        };
        if c.is_whitespace() || ch.is_generated().ok()? {
            continue;
        }
        let r = ch.tight_bounds().ok()?;
        let (l, b, r, t) = (
            r.left().value,
            r.bottom().value,
            r.right().value,
            r.top().value,
        );
        let f = display.rect([(l, b), (l, t), (r, t), (r, b)]);
        if !f.finite() || f.w <= 0. || f.h <= 0. {
            continue;
        }
        let rgb = ch
            .fill_color()
            .ok()
            .filter(|color| {
                color.alpha() == 255
                    && matches!(ch.render_mode(), Ok(PdfPageTextRenderMode::FilledUnstroked))
            })
            .and_then(ink);
        let frame = Frame::new(f.x, f.y, f.right(), f.bottom());
        glyphs.push((frame, c, rgb));
    }
    glyphs.sort_by(|a, b| {
        a.0.cy()
            .total_cmp(&b.0.cy())
            .then(a.0.cx().total_cmp(&b.0.cx()))
    });
    let mut budget = 1_000_000usize;
    let mut colours = vec![None; scene.words.len()];
    for (id, word) in scene.words.iter().enumerate() {
        if word.angle != 0. || !word.text.chars().any(char::is_alphabetic) || word.text.len() > 160
        {
            continue;
        }
        let outer = word.frame.grow(0.25);
        let a = glyphs.partition_point(|g| g.0.cy() < outer.y0);
        let b = glyphs.partition_point(|g| g.0.cy() <= outer.y1);
        budget = budget.checked_sub(b - a)?;
        let mut row = glyphs[a..b]
            .iter()
            .filter(|(g, _, _)| outer.x0 <= g.cx() && g.cx() <= outer.x1)
            .collect::<Vec<_>>();
        if row.len() != word.text.chars().count() {
            continue;
        }
        row.sort_by(|a, b| a.0.cx().total_cmp(&b.0.cx()));
        let Some(rgb) = row.first().and_then(|g| g.2) else {
            continue;
        };
        if rgb.iter().max()?.abs_diff(*rgb.iter().min()?) < 36 {
            continue;
        }
        if row
            .iter()
            .zip(word.text.chars())
            .all(|((g, c, tone), v)| *tone == Some(rgb) && *c == v && outer.contains(g))
            && row
                .iter()
                .map(|g| g.0)
                .reduce(|a, b| a.union(&b))
                .is_some_and(|f| f.grow(0.4).contains(&word.frame))
        {
            colours[id] = Some(rgb);
        }
    }
    Some(colours)
}

/// Read one verified source page. No mutable document data, Markdown
/// insertion, guessed table layout or cross-page series association.
pub(crate) fn read_page(
    pdf: &PdfDocument<'_>,
    page: &PageInput,
    fonts: &[Font],
    tables: &[&librarian_core::layout::Element],
) -> anyhow::Result<SurveyPage> {
    use anyhow::{Context, ensure};
    ensure!(
        eligible(page),
        "This page cannot support native chart inspection"
    );
    ensure!(
        page.scan_frame
            .as_ref()
            .is_none_or(|v| v.deskew_degrees == 0.),
        "Chart inspection requires an unrotated source frame"
    );
    let index = i32::try_from(
        page.number
            .checked_sub(1)
            .context("Page numbers start at one")?,
    )?;
    let source = pdf.pages().get(index)?;
    let (width, height, display) = super::page_geometry(&source);
    ensure!(
        display.verified_bounds
            && (width, height) == (page.width, page.height)
            && page.pdf_to_view == Some(display.matrix()),
        "Unverified PDF chart coordinates"
    );
    let survey = super::pdf_overlays(&source, display, width, super::OverlayScope::Redactions);
    ensure!(
        survey.complete && survey.items.is_empty(),
        "Cannot inspect chart geometry on a page with a redaction or incomplete coverage"
    );
    let mut sketch = Sketch::default();
    let mut budget = 120_000;
    sketch.collect(
        source.objects().iter(),
        &mut Vec::new(),
        &display,
        None,
        &mut budget,
    );
    sketch.colour(&source, width, height);
    let gaps = std::mem::take(&mut sketch.gaps);
    ensure!(
        !sketch.overflow,
        "The drawing is incomplete or exceeds chart inspection limits"
    );
    // A page made solely of images or text can be a valid input. Preserve
    // the empty inventory, but never infer a plot from words alone.
    let scene = describe(page, fonts, sketch.shapes);
    if scene.shapes.is_empty() {
        return Ok(SurveyPage {
            charts: Vec::new(),
            rejected: 0,
            scene,
            gaps,
        });
    }
    let inks = labelled_inks(&source, display, &scene).unwrap_or_default();
    let mut slots = 100_000usize;
    let mut found = Vec::new();
    let mut rejected = 0;
    for chart in librarian_charts::charts_with_paint(&scene, &inks, &gaps.opaque_backdrops) {
        if !supported(&chart, page, tables) {
            rejected += 1;
            continue;
        }
        let size = chart
            .categories
            .len()
            .saturating_mul(chart.series.len())
            .saturating_add(chart.markers.len());
        slots = slots
            .checked_sub(size)
            .context("This page exceeds the chart value limit")?;
        found.push(chart);
    }
    Ok(SurveyPage {
        charts: found,
        rejected,
        scene,
        gaps,
    })
}

// Preserve the upstream comparison fixture. The chart review command
// never splices inferred tables into published Markdown.
#[cfg(test)]
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace(['\n', '\r'], " ")
}

#[cfg(test)]
pub fn with_chart_tables(mut out: String, readings: &[ChartReading]) -> String {
    for reading in readings {
        let chart = &reading.chart;
        let _ = writeln!(out, "\n\nChart data (page {})\n", reading.page);
        for label in chart.axes.iter().filter_map(|a| a.title.as_ref()) {
            let _ = writeln!(out, "<p>{}</p>\n", escaped(&label.text));
        }
        out.push_str("<table>\n");
        if let Some(title) = &chart.title {
            let _ = writeln!(out, "<caption>{}</caption>", escaped(&title.text));
        }
        for row in chart.table() {
            out.push_str("<tr>");
            for c in row {
                let tag = if c.header { "th" } else { "td" };
                let _ = write!(out, "<{tag}");
                if c.rows > 1 {
                    let _ = write!(out, " rowspan=\"{}\"", c.rows);
                }
                if c.columns > 1 {
                    let _ = write!(out, " colspan=\"{}\"", c.columns);
                }
                let _ = write!(out, ">{}</{tag}>", escaped(&c.text));
            }
            out.push_str("</tr>\n");
        }
        out.push_str("</table>\n");
        if chart.sources().1 > 0 {
            out.push_str("\nValues marked ~ are estimates measured from the drawing.\n");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use librarian_core::layout::{Exclusion, Word};

    fn bars() -> (PageInput, Vec<Shape>) {
        let mut page = PageInput {
            number: 1,
            width: 480.,
            height: 340.,
            ..Default::default()
        };
        let mut shapes = Vec::new();
        let mut word = |cx: f32, cy: f32, text: String| {
            let w = text.chars().count() as f32 * 5.;
            page.words.push(Word {
                text,
                bbox: Rect::new(cx - w / 2., cy - 5., w, 10.),
                size: 10.,
                baseline: cy + 4.,
                ..Default::default()
            });
        };
        let path = |points: &[(f32, f32)], closed| Run {
            dots: points
                .iter()
                .map(|&(x, y)| Dot { x, y, node: true })
                .collect(),
            closed,
        };
        for i in 0..=5 {
            let y = 280. - i as f32 * 40.;
            word(40., y, (10 * i).to_string());
            shapes.push(Shape {
                stroke: Some([170; 3]),
                width: 1.,
                runs: vec![path(&[(60., y), (420., y)], false)],
                ..Default::default()
            });
        }
        for (i, (name, val)) in [("East", 10.), ("West", 15.), ("North", 30.), ("South", 45.)]
            .iter()
            .enumerate()
        {
            let x = 105. + 90. * i as f32;
            let y = 280. - 4. * val;
            word(x, 295., name.to_string());
            shapes.push(Shape {
                fill: Some([42, 86, 194]),
                runs: vec![path(
                    &[(x - 26., 280.), (x - 26., y), (x + 26., y), (x + 26., 280.)],
                    true,
                )],
                ..Default::default()
            });
        }
        (page, shapes)
    }

    #[test]
    fn chart_geometry_has_an_axis_witness_and_keeps_the_original_text() {
        let (mut page, shapes) = bars();
        assert!(eligible(&page));
        assert!(librarian_charts::charts(&describe(&page, &[], Vec::new())).is_empty());
        let mut charts = librarian_charts::charts(&describe(&page, &[], shapes));
        assert_eq!(charts.len(), 1);
        let mut chart = charts.pop().unwrap();
        assert!(supported(&chart, &page, &[]));
        assert_eq!(chart.sources(), (0, 4));
        for (cell, value) in chart.series[0].values.iter().zip([10., 15., 30., 45.]) {
            assert!((cell.as_ref().unwrap().number - value).abs() < 0.001);
        }
        page.words[chart.words[0] as usize].excluded = Some(Exclusion::Covered);
        assert!(!eligible(&page));
        assert!(!supported(&chart, &page, &[]));
        chart.series[0].values[0] = None;
        chart.categories[0].label.text = "East <img> & West".to_string();
        let out = with_chart_tables("Original".into(), &[ChartReading { page: 1, chart }]);
        assert!(out.starts_with("Original\n"));
        assert!(out.contains("East &lt;img&gt; &amp; West</th><td></td>"));
        assert!(out.contains("<td>~15"));
    }
}
