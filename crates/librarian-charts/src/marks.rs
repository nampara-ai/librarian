//! Sorts the painted shapes into the marks charts are made of.
use crate::scene::{Dot, Frame, Ink, Run, Scene, Shape};

/// A rectangle: a bar, a swatch, a cell shade or a background.
#[derive(Debug, Clone)]
pub struct Bar {
    pub frame: Frame,
    pub ink: Ink,
    /// Drawn as an outline without a filling.
    pub hollow: bool,
    pub edge: Option<Ink>,
    pub shape: usize,
}

/// A horizontal or vertical straight line.
#[derive(Debug, Clone)]
pub struct Seg {
    pub frame: Frame,
    pub ink: Ink,
    pub width: f32,
    pub dashed: bool,
    pub shape: usize,
}

impl Seg {
    pub fn flat(&self) -> bool {
        self.frame.w() >= self.frame.h()
    }
}

/// An open line with at least one slanted part or bend.
#[derive(Debug, Clone)]
pub struct Trace {
    pub dots: Vec<Dot>,
    pub frame: Frame,
    pub ink: Ink,
    pub width: f32,
    pub dash: Vec<f32>,
    pub shape: usize,
}

/// A small closed shape.
#[derive(Debug, Clone)]
pub struct Spot {
    pub frame: Frame,
    pub ink: Ink,
    pub hollow: bool,
    /// Share of the frame that the shape fills, in tenths. Tells a square from
    /// a circle, a diamond and a triangle.
    pub form: u8,
    pub shape: usize,
}

/// A larger closed shape that is no rectangle.
#[derive(Debug, Clone)]
pub struct Blob {
    pub dots: Vec<Dot>,
    pub frame: Frame,
    pub ink: Ink,
    pub shape: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Marks {
    pub bars: Vec<Bar>,
    pub segs: Vec<Seg>,
    pub traces: Vec<Trace>,
    pub spots: Vec<Spot>,
    pub blobs: Vec<Blob>,
}

pub const SPOT: f32 = 13.0;

fn turn(dots: &[Dot]) -> Vec<Dot> {
    dots.iter()
        .map(|d| Dot {
            x: d.y,
            y: d.x,
            node: d.node,
        })
        .collect()
}

impl Marks {
    /// The marks mirrored on the diagonal, so that what holds for columns can be
    /// applied to rows.
    pub fn flip(&self) -> Self {
        Self {
            bars: self
                .bars
                .iter()
                .map(|b| Bar {
                    frame: b.frame.flip(),
                    ..b.clone()
                })
                .collect(),
            segs: self
                .segs
                .iter()
                .map(|s| Seg {
                    frame: s.frame.flip(),
                    ..s.clone()
                })
                .collect(),
            traces: self
                .traces
                .iter()
                .map(|t| Trace {
                    dots: turn(&t.dots),
                    frame: t.frame.flip(),
                    ..t.clone()
                })
                .collect(),
            spots: self
                .spots
                .iter()
                .map(|s| Spot {
                    frame: s.frame.flip(),
                    ..s.clone()
                })
                .collect(),
            blobs: self
                .blobs
                .iter()
                .map(|b| Blob {
                    dots: turn(&b.dots),
                    frame: b.frame.flip(),
                    ..b.clone()
                })
                .collect(),
        }
    }
}

pub fn white(ink: Ink) -> bool {
    ink.iter().all(|v| *v >= 250)
}

/// Sum of the differences of the three channels.
pub fn apart(a: Ink, b: Ink) -> u32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| u32::from(x.abs_diff(y)))
        .sum()
}

fn area(dots: &[Dot]) -> f32 {
    let mut sum = 0.0;
    for i in 0..dots.len() {
        let (a, b) = (dots[i], dots[(i + 1) % dots.len()]);
        sum += a.x * b.y - b.x * a.y;
    }
    (sum / 2.0).abs()
}

/// Every edge runs along a side of the frame, apart from short corner arcs.
fn boxy(dots: &[Dot], frame: &Frame) -> bool {
    let near = |v: f32, a: f32, b: f32| {
        let slack = 0.06 + 0.01 * (b - a);
        (v - a).abs() <= slack.min(0.4) || (v - b).abs() <= slack.min(0.4)
    };
    if dots
        .iter()
        .all(|d| near(d.x, frame.x0, frame.x1) && near(d.y, frame.y0, frame.y1))
    {
        // Four corners, or a flat rectangle without height.
        return frame.w() < 0.1 || frame.h() < 0.1 || area(dots) > 0.97 * frame.area();
    }
    let sharp = dots.iter().all(|d| d.node);
    if sharp {
        return false;
    }
    let side = frame.w().min(frame.h());
    side > 1.0
        && area(dots) > 0.9 * frame.area().max(0.0)
        && dots.iter().enumerate().all(|(i, a)| {
            let b = dots[(i + 1) % dots.len()];
            let (dx, dy) = ((a.x - b.x).abs(), (a.y - b.y).abs());
            dx < 0.05 || dy < 0.05 || dx.max(dy) <= 0.5 * side
        })
}

fn straight(dots: &[Dot]) -> bool {
    let Some(frame) = Frame::around(dots.iter().map(|d| (d.x, d.y))) else {
        return false;
    };
    frame.w().min(frame.h()) <= 0.35 && frame.w().max(frame.h()) >= 0.5
}

pub fn collect(scene: &Scene) -> Marks {
    let mut marks = Marks::default();
    let page = Frame::new(0.0, 0.0, scene.width, scene.height);
    for (index, run) in chained(scene) {
        let window = scene.shapes[index]
            .clip
            .map_or(page, |clip| clip.meet(&page));
        sort(&mut marks, scene, index, &run, &window);
    }
    marks
}

/// The outlines of the page in painting order. A line that was painted piece
/// by piece comes as one.
fn chained(scene: &Scene) -> Vec<(usize, Run)> {
    let mut out: Vec<(usize, Run)> = Vec::new();
    // Chains that may go on: the next piece follows soon after, but charts
    // with several lines paint them in turn.
    let mut open: Vec<usize> = Vec::new();
    for (index, shape) in scene.shapes.iter().enumerate() {
        for run in &shape.runs {
            let piece = shape.fill.is_none() && !run.closed && run.dots.len() >= 2;
            if !piece {
                out.push((index, run.clone()));
                continue;
            }
            let head = run.dots[0];
            let found = open.iter().rposition(|&at| {
                let (other, chain) = &out[at];
                chain.dots.last().is_some_and(|d| {
                    (d.x - head.x).abs() < 0.06 && (d.y - head.y).abs() < 0.06
                }) && same_pen(&scene.shapes[*other], shape)
            });
            if let Some(slot) = found {
                out[open[slot]].1.dots.extend_from_slice(&run.dots[1..]);
                let at = open.remove(slot);
                open.push(at);
            } else {
                open.push(out.len());
                out.push((index, run.clone()));
                if open.len() > 24 {
                    open.remove(0);
                }
            }
        }
    }
    out
}

fn sort(marks: &mut Marks, scene: &Scene, index: usize, run: &Run, window: &Frame) {
    let shape = &scene.shapes[index];
    let mut dots = run.dots.clone();
    dots.dedup_by(|a, b| (a.x - b.x).abs() < 0.005 && (a.y - b.y).abs() < 0.005);
    let closed = run.closed
        || dots.len() > 3
            && dots
                .first()
                .zip(dots.last())
                .is_some_and(|(a, b)| (a.x - b.x).abs() < 0.02 && (a.y - b.y).abs() < 0.02);
    let Some(full) = Frame::around(dots.iter().map(|d| (d.x, d.y))) else {
        return;
    };
    let seen = full.meet(&window.grow(0.3));
    if seen.w() < 0.0 || seen.h() < 0.0 || !seen.finite() {
        return;
    }
    if let Some(fill) = shape.fill {
        let edge = shape.stroke;
        // A white filling with a coloured edge shows its edge.
        let hollow = white(fill) && edge.is_some_and(|e| !white(e));
        let ink = if hollow { edge.unwrap_or(fill) } else { fill };
        if boxy(&dots, &full) || dots.len() < 3 {
            let (w, h) = (seen.w(), seen.h());
            if w.min(h) <= 1.3 && w.max(h) >= 1.0 {
                marks.segs.push(Seg {
                    frame: seen,
                    ink,
                    width: w.min(h),
                    dashed: false,
                    shape: index,
                });
            }
            marks.bars.push(Bar {
                frame: seen,
                ink,
                hollow,
                edge,
                shape: index,
            });
        } else if full.w().max(full.h()) <= SPOT {
            marks.spots.push(spot(&dots, full, ink, hollow, index));
        } else {
            marks.blobs.push(Blob {
                dots,
                frame: seen,
                ink,
                shape: index,
            });
        }
        return;
    }
    let Some(ink) = shape.stroke else {
        return;
    };
    let dashed = shape.dash.iter().any(|d| *d > 0.0);
    if straight(&dots) {
        let flat = full.w() >= full.h();
        let thick = shape.width;
        let long = full.w().max(full.h());
        if thick >= 3.5 && long > 0.0 && !dashed {
            // A bar drawn as one thick stroke.
            let half = thick / 2.0;
            let frame = if flat {
                Frame::new(full.x0, full.cy() - half, full.x1, full.cy() + half)
            } else {
                Frame::new(full.cx() - half, full.y0, full.cx() + half, full.y1)
            };
            marks.bars.push(Bar {
                frame: frame.meet(window),
                ink,
                hollow: false,
                edge: None,
                shape: index,
            });
        }
        marks.segs.push(Seg {
            frame: seen,
            ink,
            width: thick,
            dashed,
            shape: index,
        });
        return;
    }
    if closed && boxy(&dots, &full) {
        marks.bars.push(Bar {
            frame: seen,
            ink,
            hollow: true,
            edge: Some(ink),
            shape: index,
        });
        return;
    }
    if closed && full.w().max(full.h()) <= SPOT && dots.len() >= 3 {
        marks.spots.push(spot(&dots, full, ink, true, index));
        return;
    }
    if dots.len() >= 2 {
        marks.traces.push(Trace {
            dots,
            frame: seen,
            ink,
            width: shape.width,
            dash: shape.dash.clone(),
            shape: index,
        });
    }
}

fn spot(dots: &[Dot], frame: Frame, ink: Ink, hollow: bool, shape: usize) -> Spot {
    let share = area(dots) / frame.area().max(0.01);
    Spot {
        frame,
        ink,
        hollow,
        form: (share * 10.0).round().clamp(0.0, 10.0) as u8,
        shape,
    }
}

pub fn same_pen(a: &Shape, b: &Shape) -> bool {
    a.stroke == b.stroke && same_line(a.width, &a.dash, b.width, &b.dash)
}

pub fn same_line(width: f32, dash: &[f32], other: f32, gaps: &[f32]) -> bool {
    (width - other).abs() <= 0.02 + 0.02 * width
        && dash.len() == gaps.len()
        && dash.iter().zip(gaps).all(|(x, y)| (x - y).abs() < 0.05)
}
