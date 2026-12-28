//! Describes the visible drawing of a PDF page for the chart reader.
use super::{Display, apply};
use librarian_charts::{Dot, Frame, Run, Scene, Shape};
use librarian_core::layout::{Font, PageInput};
use pdfium_render::prelude::*;

/// Points of all shapes of a page. A map or a technical drawing exceeds it, and
/// the page is then read without charts.
const POINTS: usize = 400_000;
const SHAPES: usize = 60_000;
const PIECES: usize = 6;

#[derive(Default)]
pub struct Sketch {
    pub shapes: Vec<Shape>,
    points: usize,
    pub overflow: bool,
}

pub(super) fn ink(color: PdfColor) -> Option<[u8; 3]> {
    let alpha = f32::from(color.alpha()) / 255.0;
    // A pale tint and a transparent colour look the same on white paper.
    let over = |v: u8| (f32::from(v) * alpha + 255.0 * (1.0 - alpha)).round() as u8;
    (color.alpha() >= 8).then(|| [over(color.red()), over(color.green()), over(color.blue())])
}

impl Sketch {
    /// The shapes, if the page is one on which charts are looked for.
    pub fn finish(self, skip: bool) -> Option<Vec<Shape>> {
        (!skip && !self.overflow && !self.shapes.is_empty()).then_some(self.shapes)
    }

    /// The window of a clip path in page points. The outer `None` means that
    /// nothing of the object can be seen.
    fn window(
        object: &PdfPageObject<'_>,
        chain: &[PdfMatrix],
        display: &Display,
    ) -> Option<Option<Frame>> {
        let Some(paths) = object.get_clip_path().filter(|paths| !paths.is_empty()) else {
            return Some(None);
        };
        let mut window: Option<Frame> = None;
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
        filled: bool,
        stroked: bool,
        chain: &mut Vec<PdfMatrix>,
        display: &Display,
    ) {
        if self.overflow {
            return;
        }
        let fill = filled
            .then(|| object.fill_color().ok().and_then(ink))
            .flatten();
        let stroke = stroked
            .then(|| object.stroke_color().ok().and_then(ink))
            .flatten();
        if fill.is_none() && stroke.is_none() {
            return;
        }
        let Some(clip) = Self::window(object, chain, display) else {
            return;
        };
        let Ok(own) = object.matrix() else {
            return;
        };
        chain.push(own);
        let runs = self.runs(path, chain, display);
        let (ox, oy) = apply(chain, 0.0, 0.0);
        let (ux, uy) = apply(chain, 1.0, 0.0);
        let (vx, vy) = apply(chain, 0.0, 1.0);
        chain.pop();
        let scale = ((ux - ox) * (vy - oy) - (uy - oy) * (vx - ox)).abs().sqrt();
        if runs.is_empty() {
            return;
        }
        let (width, dash) = if stroke.is_some() {
            let dash = object.dash_array().unwrap_or_default();
            (
                object.stroke_width().map_or(0.0, |w| w.value) * scale,
                dash.iter().map(|d| d.value * scale).collect(),
            )
        } else {
            (0.0, Vec::new())
        };
        self.shapes.push(Shape {
            runs,
            fill,
            stroke,
            width,
            dash,
            clip,
        });
        self.overflow = self.points > POINTS || self.shapes.len() > SHAPES;
    }

    fn runs(
        &mut self,
        path: &PdfPagePathObject<'_>,
        chain: &[PdfMatrix],
        display: &Display,
    ) -> Vec<Run> {
        let mut runs: Vec<Run> = Vec::new();
        let mut bend: Vec<(f32, f32)> = Vec::new();
        for segment in path.segments().iter() {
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

/// Which shapes stay in memory after the charts of a page were read.
pub enum Hold {
    All,
    /// Those of pages on which local OCR may still find or replace words, up to
    /// this number of points over all pages.
    Points(usize),
}

impl Default for Hold {
    fn default() -> Self {
        Hold::Points(4_000_000)
    }
}

impl Hold {
    fn keeps(&mut self, page: &PageInput, size: usize) -> bool {
        match self {
            Hold::All => true,
            Hold::Points(_) if page.images.is_empty() && page.outlined.is_empty() => false,
            Hold::Points(left) if *left < size => false,
            Hold::Points(left) => {
                *left -= size;
                true
            }
        }
    }
}

/// Reads the charts of a page.
pub fn chart(page: &mut PageInput, fonts: &[Font], hold: &mut Hold) {
    let Some(shapes) = page.shapes.take() else {
        return;
    };
    let scene = describe(page, fonts, shapes);
    page.charts = librarian_charts::charts(&scene);
    if hold.keeps(page, scene.points()) {
        page.shapes = Some(scene.shapes);
    }
}

/// Reads the charts again where local OCR has changed the words. `counts` holds
/// the number of words each page had before.
pub fn again(pages: &mut [PageInput], fonts: &[Font], counts: &[usize]) {
    for (page, count) in pages.iter_mut().zip(counts) {
        if page.words.len() == *count {
            page.shapes = None;
            continue;
        }
        // Word numbers of the first reading no longer hold.
        page.charts.clear();
        if let Some(shapes) = page.shapes.take() {
            page.charts = librarian_charts::charts(&describe(page, fonts, shapes));
        }
    }
}

/// The page as the chart reader sees it.
pub fn describe(page: &PageInput, fonts: &[Font], shapes: Vec<Shape>) -> Scene {
    let frame = |r: &librarian_core::layout::Rect| Frame::new(r.x, r.y, r.right(), r.bottom());
    let words = page
        .words
        .iter()
        .enumerate()
        .filter(|(_, w)| w.excluded.is_none() && !w.hidden && w.bbox.finite())
        .map(|(id, w)| librarian_charts::Word {
            id: id as u32,
            text: w.text.clone(),
            frame: frame(&w.bbox),
            angle: w.angle,
            base: (!w.rotated && w.baseline > 0.0).then_some(w.baseline),
            size: w.size,
            bold: fonts.get(w.font as usize).is_some_and(|f| f.bold),
            ink: w.ink,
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
