//! Sorts the painted shapes into the marks charts are made of.
use crate::scene::{Dot, Frame, Ink, Run, Scene, Shape};

/// A rectangle: a bar, a swatch, a cell shade or a background.
#[derive(Debug, Clone)]
pub struct Bar {
    pub frame: Frame,
    pub ink: Ink,
    /// Drawn as an outline without a filling.
    pub hollow: bool,
    /// Weight of the outline.
    pub line: f32,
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
    dotted(&mut marks);
    markers(&mut marks);
    strokes(&mut marks);
    marks
}

/// Small squares that return in one size and colour are markers, not bars.
fn markers(marks: &mut Marks) {
    let square = |b: &Bar| {
        let (w, h) = (b.frame.w(), b.frame.h());
        (1.2..=9.0).contains(&w) && (w - h).abs() < 0.06 * w
    };
    let same = |a: &Bar, b: &Bar| {
        a.ink == b.ink && a.hollow == b.hollow && (a.frame.w() - b.frame.w()).abs() < 0.03 * a.frame.w()
    };
    let mut kinds: Vec<(Bar, Vec<usize>)> = Vec::new();
    for (i, bar) in marks.bars.iter().enumerate() {
        if !square(bar) {
            continue;
        }
        match kinds.iter().position(|(k, _)| same(k, bar)) {
            Some(at) => kinds[at].1.push(i),
            None if kinds.len() < 64 => kinds.push((bar.clone(), vec![i])),
            None => return,
        }
    }
    let mut gone = vec![false; marks.bars.len()];
    for (_, all) in kinds.iter().filter(|(_, all)| all.len() >= 4) {
        for &i in all {
            let b = &marks.bars[i];
            gone[i] = true;
            marks.spots.push(Spot {
                frame: b.frame,
                ink: b.ink,
                hollow: b.hollow,
                form: 10,
                shape: b.shape,
            });
        }
    }
    let mut at = 0;
    marks.bars.retain(|_| {
        at += 1;
        !gone[at - 1]
    });
    // Crosses and stars are painted as open strokes.
    let tiny = |t: &Trace| t.frame.w().max(t.frame.h()) <= 9.0 && t.dots.len() <= 8;
    let alike = |a: &Trace, b: &Trace| {
        a.ink == b.ink
            && a.dots.len() == b.dots.len()
            && (a.frame.w() - b.frame.w()).abs() < 0.1
            && (a.frame.h() - b.frame.h()).abs() < 0.1
    };
    let small: Vec<usize> = (0..marks.traces.len())
        .filter(|&i| tiny(&marks.traces[i]))
        .collect();
    let mut gone = vec![false; marks.traces.len()];
    if small.len() >= 4 && small.len() < 3000 {
        for &i in &small {
            let t = &marks.traces[i];
            if small.iter().filter(|&&j| alike(t, &marks.traces[j])).count() < 4 {
                continue;
            }
            gone[i] = true;
            // The strokes of one cross share their middle.
            let twin = marks.spots.iter().rev().take(4).any(|s| {
                (s.frame.cx() - t.frame.cx()).abs() < 0.3 && (s.frame.cy() - t.frame.cy()).abs() < 0.3
            });
            if !twin {
                marks.spots.push(Spot {
                    frame: t.frame,
                    ink: t.ink,
                    hollow: true,
                    form: 0,
                    shape: t.shape,
                });
            }
        }
    }
    let mut at = 0;
    marks.traces.retain(|_| {
        at += 1;
        !gone[at - 1]
    });
}

/// Short strokes of one length that are scattered in both directions mark
/// values. Those of an axis or a grid stand on one line.
fn strokes(marks: &mut Marks) {
    let long = |s: &Seg| s.frame.w().max(s.frame.h());
    let mut kinds: Vec<Vec<usize>> = Vec::new();
    for (i, s) in marks.segs.iter().enumerate() {
        if s.dashed || !(3.0..=22.0).contains(&long(s)) {
            continue;
        }
        let same = |k: &Vec<usize>| {
            let o = &marks.segs[k[0]];
            o.ink == s.ink && o.flat() == s.flat() && (long(o) - long(s)).abs() < 0.03 * long(s) + 0.05
        };
        match kinds.iter().position(same) {
            Some(at) => kinds[at].push(i),
            None if kinds.len() < 64 => kinds.push(vec![i]),
            None => return,
        }
    }
    let mut gone = vec![false; marks.segs.len()];
    for all in kinds.iter().filter(|k| k.len() >= 4 && k.len() < 3000) {
        let distinct = |of: &dyn Fn(&Frame) -> f32| {
            let mut at: Vec<f32> = all.iter().map(|&i| of(&marks.segs[i].frame)).collect();
            at.sort_by(f32::total_cmp);
            at.dedup_by(|a, b| (*a - *b).abs() < 0.5);
            at.len()
        };
        let (x, y) = (distinct(&Frame::cx), distinct(&Frame::cy));
        let most = all.len();
        // Marks of one kind take a place of their own in one direction and many
        // in the other. The caps of error bars touch a stem.
        if x.max(y) * 10 < most * 8 || x.min(y) * 2 < most || x.min(y) < 4 {
            continue;
        }
        let stem = all
            .iter()
            .filter(|&&i| {
                let f = &marks.segs[i].frame;
                marks.segs.iter().enumerate().any(|(j, o)| {
                    j != i
                        && o.flat() != marks.segs[i].flat()
                        && o.frame.grow(0.4).holds(f.cx(), f.cy())
                        && long(o) < 200.0
                })
            })
            .count();
        if stem * 2 > most {
            continue;
        }
        for &i in all {
            let s = &marks.segs[i];
            gone[i] = true;
            marks.spots.push(Spot {
                frame: s.frame,
                ink: s.ink,
                hollow: false,
                form: 10,
                shape: s.shape,
            });
        }
    }
    let mut at = 0;
    marks.segs.retain(|_| {
        at += 1;
        !gone[at - 1]
    });
}

/// Dotted lines painted dot by dot, or dash by dash.
fn dotted(marks: &mut Marks) {
    #[derive(Clone, Copy)]
    struct Dash {
        frame: Frame,
        ink: Ink,
        spot: Option<usize>,
        bar: Option<usize>,
        shape: usize,
    }
    let mut dashes: Vec<Dash> = Vec::new();
    for (i, s) in marks.spots.iter().enumerate() {
        if s.frame.w().max(s.frame.h()) <= 4.0 {
            dashes.push(Dash {
                frame: s.frame,
                ink: s.ink,
                spot: Some(i),
                bar: None,
                shape: s.shape,
            });
        }
    }
    for (i, b) in marks.bars.iter().enumerate() {
        if b.frame.w().max(b.frame.h()) <= 4.0 && !b.hollow {
            dashes.push(Dash {
                frame: b.frame,
                ink: b.ink,
                spot: None,
                bar: Some(i),
                shape: b.shape,
            });
        }
    }
    if dashes.len() < 4 {
        return;
    }
    let mut gone_spots = vec![false; marks.spots.len()];
    let mut gone_bars = vec![false; marks.bars.len()];
    for flat in [true, false] {
        let place = |d: &Dash| if flat { (d.frame.cy(), d.frame.cx()) } else { (d.frame.cx(), d.frame.cy()) };
        let mut order: Vec<Dash> = dashes
            .iter()
            .copied()
            .filter(|d| {
                d.spot.is_none_or(|i| !gone_spots[i]) && d.bar.is_none_or(|i| !gone_bars[i])
            })
            .collect();
        order.sort_by(|a, b| {
            let (a, b) = (place(a), place(b));
            ((a.0 * 5.0).round() as i64)
                .cmp(&((b.0 * 5.0).round() as i64))
                .then(a.1.total_cmp(&b.1))
        });
        let mut start = 0;
        for i in 1..=order.len() {
            let goes_on = i < order.len() && {
                let (a, b) = (&order[i - 1], &order[i]);
                let (p, q) = (place(a), place(b));
                let size = a.frame.w().max(a.frame.h());
                a.ink == b.ink
                    && (p.0 - q.0).abs() < 0.3
                    && (size - b.frame.w().max(b.frame.h())).abs() < 0.3 * size.max(0.3)
                    && q.1 - p.1 < 3.2 * size.max(0.6)
                    && (i < 2 || start + 1 >= i || {
                        let before = p.1 - place(&order[i - 2]).1;
                        ((q.1 - p.1) - before).abs() < 0.35 * before.max(0.4)
                    })
            };
            if goes_on {
                continue;
            }
            let run = &order[start..i];
            start = i;
            if run.len() < 4 {
                continue;
            }
            let Some(frame) = run.iter().map(|d| d.frame).reduce(|a, b| a.union(&b)) else {
                continue;
            };
            for d in run {
                if let Some(i) = d.spot {
                    gone_spots[i] = true;
                }
                if let Some(i) = d.bar {
                    gone_bars[i] = true;
                }
            }
            marks.segs.push(Seg {
                frame,
                ink: run[0].ink,
                width: frame.w().min(frame.h()),
                dashed: true,
                shape: run[0].shape,
            });
        }
    }
    let mut at = 0;
    marks.spots.retain(|_| {
        at += 1;
        !gone_spots[at - 1]
    });
    at = 0;
    marks.bars.retain(|_| {
        at += 1;
        !gone_bars[at - 1]
    });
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
                line: shape.width,
                shape: index,
            });
        } else if full.w().max(full.h()) <= SPOT {
            marks.spots.push(spot(&dots, full, ink, hollow, index));
        } else if !hollow {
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
                line: 0.0,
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
            line: shape.width,
            shape: index,
        });
        return;
    }
    if closed && full.w().max(full.h()) <= SPOT && dots.len() >= 3 {
        marks.spots.push(spot(&dots, full, ink, true, index));
        return;
    }
    // A larger closed outline is a frame around something.
    if dots.len() >= 2 && !closed {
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
