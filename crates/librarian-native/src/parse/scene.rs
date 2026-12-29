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
/// Width of the picture from which the colours of gradients are taken.
const SWATCH: f32 = 1000.0;

#[derive(Default)]
pub struct Sketch {
    pub shapes: Vec<Shape>,
    points: usize,
    pub overflow: bool,
    /// Shapes filled with a gradient. The file does not name one colour for them.
    blends: Vec<usize>,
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
        let runs = self.runs(path.segments().iter(), chain, display);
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
        self.overflow = self.points > POINTS || self.shapes.len() > SHAPES;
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
    ) {
        if self.overflow {
            return;
        }
        let Some(paths) = object.get_clip_path() else {
            return;
        };
        let Some(Some(clip)) = Self::window(object, chain, display) else {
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
            .then(|| super::pictures::render_page(page, SWATCH).ok())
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
            self.shapes[i].fill = ink;
        }
        self.shapes
            .retain(|s| s.fill.is_some() || s.stroke.is_some());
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
    read(page, &scene);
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
            let scene = describe(page, fonts, shapes);
            read(page, &scene);
        }
    }
}

/// Reads the charts. Where one of them took a part of a known table, the page
/// is read again without the words and the lines of that table. Returns the
/// scene that was read in the end if it is not the given one.
pub fn read(page: &mut PageInput, scene: &Scene) -> Option<Scene> {
    page.charts = librarian_charts::charts(scene);
    // Without one table the charts may reach into another. Every round takes the
    // words of at least one more table away, so this comes to an end.
    let mut last = None;
    while let Some(rest) = without_tables(page, last.as_ref().unwrap_or(scene)) {
        page.charts = librarian_charts::charts(&rest);
        last = Some(rest);
    }
    last
}

/// The scene without the tables that the charts of the page reach into.
fn without_tables(page: &PageInput, scene: &Scene) -> Option<Scene> {
    let (words, areas) = librarian_core::layout::barred(page)?;
    let mut rest = scene.clone();
    rest.words.retain(|w| !words[w.id as usize]);
    rest.shapes.retain(|shape| {
        let dots = shape.runs.iter().flat_map(|run| &run.dots);
        let held = |x: f32, y: f32| {
            areas.iter().any(|a| {
                let a = a.grow(1.0);
                x >= a.x && x <= a.right() && y >= a.y && y <= a.bottom()
            })
        };
        !dots.into_iter().all(|d| held(d.x, d.y))
    });
    Some(rest)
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

/// The page as the chart reader sees it.
pub fn describe(page: &PageInput, fonts: &[Font], shapes: Vec<Shape>) -> Scene {
    let frame = |r: &librarian_core::layout::Rect| Frame::new(r.x, r.y, r.right(), r.bottom());
    let digits: Vec<(u32, f32)> = page
        .words
        .iter()
        .filter(|w| w.excluded.is_none() && !w.hidden && !w.rotated && w.size > 0.0)
        .filter(|w| w.text.bytes().all(|b| b.is_ascii_digit()) && w.bbox.finite())
        .map(|w| (w.font, w.bbox.h / w.size))
        .collect();
    let words = page
        .words
        .iter()
        .enumerate()
        .filter(|(_, w)| w.excluded.is_none() && !w.hidden && w.bbox.finite())
        .map(|(id, w)| librarian_charts::Word {
            id: id as u32,
            text: raised(
                &w.text,
                w.superscript_start
                    .or_else(|| towers(w, &digits).then_some(2)),
            ),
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

#[cfg(test)]
mod tests {
    use super::raised;

    #[test]
    fn a_raised_digit_after_ten_is_an_exponent_and_a_footnote_mark_is_not() {
        assert_eq!(raised("103", Some(2)), "10³");
        assert_eq!(raised("10\u{2212}4", Some(2)), "10⁻⁴");
        assert_eq!(raised("103", None), "103");
        assert_eq!(raised("Total2", Some(5)), "Total2");
    }
}
