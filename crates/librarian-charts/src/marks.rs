//! Sorts the painted shapes into the marks charts are made of.
use crate::scene::{Dot, Frame, Ink, Run, Scene, Shape};
use std::collections::{HashMap, HashSet};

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
    /// Followed in a picture.
    pub soft: bool,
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
    /// Followed in a picture.
    pub soft: bool,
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
    a.iter().zip(b).map(|(x, y)| u32::from(x.abs_diff(y))).sum()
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
    // The outline may begin in the middle of a side.
    let mut corners: Vec<Dot> = dots.to_vec();
    if let (Some(a), Some(b)) = (dots.first(), dots.last())
        && (a.x - b.x).abs() < 0.005
        && (a.y - b.y).abs() < 0.005
    {
        corners.pop();
    }
    if corners.len() > 4 && corners.iter().all(|d| d.node) {
        let n = corners.len();
        let ring = corners.clone();
        let mut keep = (0..n).map(|i| {
            let (a, b, c) = (&ring[(i + n - 1) % n], &ring[i], &ring[(i + 1) % n]);
            let cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
            let ahead = (b.x - a.x) * (c.x - b.x) + (b.y - a.y) * (c.y - b.y);
            cross.abs() > 0.01 || ahead <= 0.0
        });
        corners.retain(|_| keep.next().unwrap_or(true));
    }
    let dots = &corners[..];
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
    let rings = rings(scene, &mut marks);
    for (index, run) in chained(scene, &rings) {
        let window = scene.shapes[index]
            .clip
            .map_or(page, |clip| clip.meet(&page));
        sort(&mut marks, scene, index, &run, &window);
    }
    // A clipped bounding box does not clip the original path nodes.
    // A broken visible run cannot be represented as one continuous
    // series. Retain the page drawing but withhold such series rather
    // than interpolating through the invisible part or clamping it.
    let visible = |shape: usize, dots: &[Dot]| {
        let clip = scene
            .shapes
            .get(shape)
            .and_then(|s| s.clip)
            .map_or(page, |f| page.meet(&f));
        dots.iter().all(|d| clip.holds(d.x, d.y))
    };
    marks.traces.retain(|t| visible(t.shape, &t.dots));
    marks.blobs.retain(|b| visible(b.shape, &b.dots));
    marks.spots.retain(|s| {
        let clip = scene
            .shapes
            .get(s.shape)
            .and_then(|s| s.clip)
            .map_or(page, |f| page.meet(&f));
        clip.contains(&s.frame) && !arrowhead(scene, s)
    });
    hidden(scene, &mut marks);
    edged(&mut marks);
    ticks(&mut marks);
    pictures(scene, &mut marks);
    beads(&mut marks);
    dotted(&mut marks);
    markers(&mut marks);
    strokes(&mut marks);
    whole(&mut marks);
    links(&mut marks);
    marks
}

/// Whether a bar hides what was painted before it in the same place.
pub fn hides(scene: &Scene, bar: &Bar) -> bool {
    !bar.hollow && scene.shapes.get(bar.shape).is_some_and(|s| !s.sheer)
}

/// Bars that a later one covers cannot be seen, but for a hair at an edge. A
/// bar without height is a zero and stays.
fn hidden(scene: &Scene, marks: &mut Marks) {
    if marks.bars.len() > 4000 {
        return;
    }
    let bars = &marks.bars;
    let seen: Vec<bool> = bars
        .iter()
        .map(|b| {
            let f = &b.frame;
            let least = f.w().min(f.h());
            let hair = (0.1 * least).min(0.3);
            least < 0.8
                || !bars
                    .iter()
                    .any(|o| o.shape > b.shape && o.frame.grow(hair).contains(f) && hides(scene, o))
        })
        .collect();
    let mut seen = seen.into_iter();
    marks.bars.retain(|_| seen.next().unwrap_or(true));
}

/// Tick marks that are painted as small rectangles: many of one size on one line.
fn ticks(marks: &mut Marks) {
    let small = |b: &Bar| {
        let (w, h) = (b.frame.w(), b.frame.h());
        !b.hollow && w.min(h) <= 2.2 && w.max(h) <= 6.0 && w.max(h) > 1.2 * w.min(h)
    };
    let mut groups: HashMap<(Ink, [i32; 3], bool), Vec<usize>> = HashMap::new();
    for (i, b) in marks.bars.iter().enumerate().filter(|(_, b)| small(b)) {
        let f = &b.frame;
        let size = [(4.0 * f.w()).round() as i32, (4.0 * f.h()).round() as i32];
        let flat = f.w() > f.h();
        let line = if flat { f.x0 } else { f.y0 };
        let key = [size[0], size[1], (2.0 * line).round() as i32];
        groups.entry((b.ink, key, flat)).or_default().push(i);
    }
    let mut out: Vec<usize> = groups
        .into_values()
        .filter(|g| g.len() >= 4)
        .flatten()
        .collect();
    out.sort_unstable();
    for i in out.into_iter().rev() {
        let bar = marks.bars.remove(i);
        let (w, h) = (bar.frame.w(), bar.frame.h());
        // Those that are thin enough are among the strokes already.
        if w.min(h) > 1.3 {
            marks.segs.push(Seg {
                frame: bar.frame,
                ink: bar.ink,
                width: w.min(h),
                dashed: false,
                shape: bar.shape,
            });
        }
    }
}

/// The outline of a bar that was filled before is no bar of its own.
fn edged(marks: &mut Marks) {
    let mut solid: Vec<Frame> = marks
        .bars
        .iter()
        .filter(|b| !b.hollow && !white(b.ink))
        .map(|b| b.frame)
        .collect();
    solid.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    marks.bars.retain(|b| {
        let slack = b.line / 2.0 + 0.3;
        let from = solid.partition_point(|f| f.x0 < b.frame.x0 - slack);
        let mut near = solid[from..]
            .iter()
            .take_while(|f| f.x0 <= b.frame.x0 + slack);
        let same = |f: &Frame| {
            (f.y0 - b.frame.y0).abs() <= slack
                && (f.x1 - b.frame.x1).abs() <= slack
                && (f.y1 - b.frame.y1).abs() <= slack
        };
        !b.hollow || !near.any(same)
    });
}

/// Bars with a texture are small pictures: several of one width on one line, with
/// different heights, or the same for rows.
fn pictures(scene: &Scene, marks: &mut Marks) {
    if !(3..=400).contains(&scene.images.len()) {
        return;
    }
    for flip in [false, true] {
        let turn = |f: &Frame| if flip { f.flip() } else { *f };
        let frames: Vec<Frame> = scene.images.iter().map(turn).collect();
        let kin = |a: &Frame, b: &Frame| {
            (a.w() - b.w()).abs() < 0.06 * a.w().max(b.w())
                && ((a.y1 - b.y1).abs() < 0.8 || (a.y0 - b.y0).abs() < 0.8)
        };
        let mut found = Vec::new();
        for (i, f) in frames.iter().enumerate() {
            let row: Vec<&Frame> = frames.iter().filter(|o| kin(f, o)).collect();
            let mut heights: Vec<f32> = row.iter().map(|o| o.h()).collect();
            heights.sort_by(f32::total_cmp);
            heights.dedup_by(|a, b| (*a - *b).abs() < 1.0);
            if row.len() >= 3 && heights.len() >= 3 && f.w() > 2.0 && f.w() < 120.0 {
                found.push(i);
            }
        }
        if found.len() * 2 < frames.len() {
            continue;
        }
        for i in found {
            marks.bars.push(Bar {
                frame: scene.images[i],
                ink: [128; 3],
                hollow: false,
                line: 0.0,
                shape: scene.shapes.len(),
            });
        }
        return;
    }
}

/// Outlines that are painted as a filling between two rectangles. Returns the
/// runs that are used up.
fn rings(scene: &Scene, marks: &mut Marks) -> HashSet<(usize, usize)> {
    let mut used = HashSet::new();
    for (index, shape) in scene.shapes.iter().enumerate() {
        let Some(ink) = shape.fill.filter(|_| (2..=400).contains(&shape.runs.len())) else {
            continue;
        };
        let frames: Vec<Option<Frame>> = shape
            .runs
            .iter()
            .map(|run| {
                let frame = Frame::around(run.dots.iter().map(|d| (d.x, d.y)))?;
                // The corners may be cut, rounded or crossed.
                let edge = |d: &Dot| {
                    let x = (d.x - frame.x0).min(frame.x1 - d.x);
                    x.min(d.y - frame.y0).min(frame.y1 - d.y) < 0.6
                };
                let corner = |d: &Dot| {
                    (d.x - frame.x0).min(frame.x1 - d.x) < 1.6
                        && (d.y - frame.y0).min(frame.y1 - d.y) < 1.6
                };
                let square = |d: &Dot| edge(d) && corner(d);
                (run.dots.len() >= 4 && run.dots.iter().all(square)).then_some(frame)
            })
            .collect();
        for (i, outer) in frames.iter().enumerate() {
            let Some(outer) = outer else { continue };
            let inner = frames.iter().enumerate().find_map(|(j, f)| {
                let f = f.filter(|_| j != i && !used.contains(&(index, j)))?;
                let edges = [
                    f.x0 - outer.x0,
                    f.y0 - outer.y0,
                    outer.x1 - f.x1,
                    outer.y1 - f.y1,
                ];
                let thin = edges.iter().all(|e| (0.05..=2.2).contains(e));
                let even = edges.iter().all(|e| (e - edges[0]).abs() < 0.3);
                (thin && even && f.w() > 1.0 && f.h() > 1.0).then_some((j, edges[0]))
            });
            let Some((j, line)) = inner.filter(|_| !used.contains(&(index, i))) else {
                continue;
            };
            used.extend([(index, i), (index, j)]);
            let frame = outer.grow(-line / 2.0);
            marks.bars.push(Bar {
                frame: shape.clip.map_or(frame, |c| c.meet(&frame)),
                ink,
                hollow: true,
                line,
                shape: index,
            });
        }
    }
    used
}

/// Small squares that return in one size and colour are markers, not bars.
fn markers(marks: &mut Marks) {
    let square = |b: &Bar| {
        let (w, h) = (b.frame.w(), b.frame.h());
        (1.2..=SPOT).contains(&w) && (w - h).abs() < 0.06 * w
    };
    // The samples of a legend stand in a row or a column; the large markers of a
    // line do not.
    let scattered = |all: &[usize], bars: &[Bar]| {
        let distinct = |of: fn(&Frame) -> f32| {
            let mut at: Vec<f32> = all.iter().map(|&i| of(&bars[i].frame)).collect();
            at.sort_by(f32::total_cmp);
            at.dedup_by(|a, b| (*a - *b).abs() < 0.5);
            at.len()
        };
        distinct(Frame::cx) > 2 && distinct(Frame::cy) > 2
    };
    let same = |a: &Bar, b: &Bar| {
        a.ink == b.ink
            && a.hollow == b.hollow
            && (a.frame.w() - b.frame.w()).abs() < 0.03 * a.frame.w()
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
    let kinds = kinds.iter().filter(|(kind, all)| {
        all.len() >= 4 && (kind.frame.w() <= 9.0 || scattered(all, &marks.bars))
    });
    for (_, all) in kinds {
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
    let mut small: Vec<usize> = (0..marks.traces.len())
        .filter(|&i| tiny(&marks.traces[i]))
        .collect();
    if small.len() >= 4 && small.len() < 3000 {
        let linked = linked(marks);
        small.retain(|i| !linked[*i]);
    }
    let mut gone = vec![false; marks.traces.len()];
    if small.len() >= 4 && small.len() < 3000 {
        for &i in &small {
            let t = &marks.traces[i];
            if small
                .iter()
                .filter(|&&j| alike(t, &marks.traces[j]))
                .count()
                < 4
            {
                continue;
            }
            gone[i] = true;
            // The strokes of one cross share their middle.
            let twin = marks.spots.iter().rev().take(4).any(|s| {
                (s.frame.cx() - t.frame.cx()).abs() < 0.3
                    && (s.frame.cy() - t.frame.cy()).abs() < 0.3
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

/// Which open lines are pieces of a longer one: others of the same colour go on
/// at both of their ends, or they go on from such a piece.
fn linked(marks: &Marks) -> Vec<bool> {
    let count = marks.traces.len();
    let mut ends: Vec<(f32, f32, Ink, usize)> = Vec::new();
    for (i, t) in marks.traces.iter().enumerate() {
        ends.extend(t.dots.first().map(|d| (d.x, d.y, t.ink, i)));
        ends.extend(t.dots.last().map(|d| (d.x, d.y, t.ink, i)));
    }
    for (i, s) in marks.segs.iter().enumerate().filter(|(_, s)| s.flat()) {
        let y = s.frame.cy();
        ends.extend([s.frame.x0, s.frame.x1].map(|x| (x, y, s.ink, count + i)));
    }
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    let next = |d: Option<&Dot>, i: usize| {
        let d = d?;
        let from = ends.partition_point(|e| e.0 < d.x - 0.1);
        let near = ends[from..].iter().take_while(|e| e.0 < d.x + 0.1);
        let mut near = near.filter(|e| {
            let slack = if e.3 < count { 0.1 } else { 0.4 };
            e.3 != i && e.2 == marks.traces[i].ink && (e.1 - d.y).abs() < slack
        });
        near.next().map(|e| e.3)
    };
    let sides: Vec<[Option<usize>; 2]> = (0..count)
        .map(|i| {
            let dots = &marks.traces[i].dots;
            [next(dots.first(), i), next(dots.last(), i)]
        })
        .collect();
    let inner = |i: usize| i >= count || sides[i].iter().all(Option::is_some);
    (0..count)
        .map(|i| inner(i) || sides[i].iter().flatten().any(|&j| j < count && inner(j)))
        .collect()
}

/// Puts markers together that are painted in several pieces, such as a cross of
/// four squares. All of them then have the same number of pieces.
fn whole(marks: &mut Marks) {
    let size = |s: &Spot| s.frame.w().max(s.frame.h());
    let mut kinds: Vec<Vec<usize>> = Vec::new();
    for (i, s) in marks.spots.iter().enumerate() {
        let same = |k: &Vec<usize>| {
            let o = &marks.spots[k[0]];
            o.ink == s.ink && o.form == s.form && (size(o) - size(s)).abs() < 0.12 * size(s)
        };
        match kinds.iter().position(same) {
            Some(at) => kinds[at].push(i),
            None if kinds.len() < 64 => kinds.push(vec![i]),
            None => return,
        }
    }
    let mut gone = vec![false; marks.spots.len()];
    let mut made = Vec::new();
    for all in kinds.iter().filter(|k| k.len() >= 6 && k.len() < 3000) {
        // The pieces of one marker follow each other in the file.
        let mut groups: Vec<(Frame, Vec<usize>)> = Vec::new();
        for &i in all {
            let f = &marks.spots[i].frame;
            let reach = 0.35 * size(&marks.spots[i]) + 0.1;
            match groups.last_mut() {
                Some((around, group)) if around.grow(reach).touches(f) => {
                    *around = around.union(f);
                    group.push(i);
                }
                _ => groups.push((*f, vec![i])),
            }
        }
        let (first, count) = (groups[0].0, groups[0].1.len());
        let alike = |(f, g): &(Frame, Vec<usize>)| {
            g.len() == count && (f.w() - first.w()).abs() < 0.3 && (f.h() - first.h()).abs() < 0.3
        };
        if !(2..=9).contains(&count) || groups.len() < 3 || !groups.iter().all(alike) {
            continue;
        }
        for (frame, group) in groups {
            for &i in &group {
                gone[i] = true;
            }
            made.push(Spot {
                frame,
                ..marks.spots[group[0]].clone()
            });
        }
    }
    let mut at = 0;
    marks.spots.retain(|_| {
        at += 1;
        !gone[at - 1]
    });
    marks.spots.extend(made);
}

/// Level pieces of lines that were painted piece by piece: they begin or end
/// where a slanted piece of the same pen does, or another level one.
pub fn pieces(marks: &Marks) -> Vec<usize> {
    let mut left: Vec<usize> = (0..marks.segs.len())
        .filter(|&i| {
            let s = &marks.segs[i];
            s.flat() && s.frame.w() > 3.0 && !s.dashed && !white(s.ink)
        })
        .collect();
    if left.is_empty() || marks.traces.len() > 1500 || left.len() > 6000 {
        return Vec::new();
    }
    let slanted = |w: &[Dot]| (w[0].x - w[1].x).abs() > 0.3 && (w[0].y - w[1].y).abs() > 0.3;
    let mut ends: Vec<(f32, f32, Ink, f32)> = marks
        .traces
        .iter()
        .filter(|t| !t.soft && t.dots.windows(2).any(slanted))
        .flat_map(|t| {
            let ends = t.dots.first().into_iter().chain(t.dots.last());
            ends.map(|d| (d.x, d.y, t.ink, t.width))
        })
        .collect();
    let mut out = Vec::new();
    // Each round follows the lines by one piece.
    for _ in 0..200 {
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (more, rest): (Vec<usize>, Vec<usize>) = left.iter().partition(|&&i| {
            let s = &marks.segs[i];
            [s.frame.x0, s.frame.x1].iter().any(|x| {
                let from = ends.partition_point(|e| e.0 < x - 0.4);
                let near = ends[from..].iter().take_while(|e| e.0 < x + 0.4);
                near.into_iter().any(|e| {
                    (e.1 - s.frame.cy()).abs() < 0.4 && e.2 == s.ink && (e.3 - s.width).abs() < 0.1
                })
            })
        });
        if more.is_empty() {
            break;
        }
        ends = more
            .iter()
            .map(|&i| &marks.segs[i])
            .flat_map(|s| [s.frame.x0, s.frame.x1].map(|x| (x, s.frame.cy(), s.ink, s.width)))
            .collect();
        out.extend(more);
        left = rest;
    }
    out
}

/// Short strokes of one length that are scattered in both directions mark
/// values. Those of an axis or a grid stand on one line.
fn strokes(marks: &mut Marks) {
    let long = |s: &Seg| s.frame.w().max(s.frame.h());
    let mut kinds: Vec<Vec<usize>> = Vec::new();
    let mut lines = pieces(marks);
    lines.sort_unstable();
    for (i, s) in marks.segs.iter().enumerate() {
        if s.dashed || !(3.0..=22.0).contains(&long(s)) || lines.binary_search(&i).is_ok() {
            continue;
        }
        let same = |k: &Vec<usize>| {
            let o = &marks.segs[k[0]];
            o.ink == s.ink
                && o.flat() == s.flat()
                && (long(o) - long(s)).abs() < 0.03 * long(s) + 0.05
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
        let place = |d: &Dash| {
            if flat {
                (d.frame.cy(), d.frame.cx())
            } else {
                (d.frame.cx(), d.frame.cy())
            }
        };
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
fn chained(scene: &Scene, rings: &HashSet<(usize, usize)>) -> Vec<(usize, Run)> {
    let mut out: Vec<(usize, Run)> = Vec::new();
    // Chains that may go on: the next piece follows soon after, but charts
    // with several lines paint them in turn.
    let mut open: Vec<usize> = Vec::new();
    // The pieces that were added to each chain.
    let mut parts: Vec<(usize, Vec<(usize, Run)>)> = Vec::new();
    for (index, shape) in scene.shapes.iter().enumerate() {
        for (at, run) in shape.runs.iter().enumerate() {
            if rings.contains(&(index, at)) {
                continue;
            }
            let piece = shape.fill.is_none() && !run.closed && run.dots.len() >= 2;
            if !piece {
                out.push((index, run.clone()));
                continue;
            }
            let head = run.dots[0];
            let found = open.iter().rposition(|&at| {
                let (other, chain) = &out[at];
                chain
                    .dots
                    .last()
                    .is_some_and(|d| (d.x - head.x).abs() < 0.06 && (d.y - head.y).abs() < 0.06)
                    && scene.shapes[*other].clip == shape.clip
                    && same_pen(&scene.shapes[*other], shape)
            });
            if let Some(slot) = found {
                out[open[slot]].1.dots.extend_from_slice(&run.dots[1..]);
                if let Some((_, tail)) = parts.iter_mut().find(|(at, _)| *at == open[slot]) {
                    tail.push((index, run.clone()));
                }
                let at = open.remove(slot);
                open.push(at);
            } else {
                open.push(out.len());
                parts.push((out.len(), Vec::new()));
                out.push((index, run.clone()));
                if open.len() > 24 {
                    open.remove(0);
                }
            }
        }
    }
    // An axis and its tick marks also meet end to end: everything level lies on
    // one height, and the rest is upright.
    let mut axes: Vec<(usize, Vec<(usize, Run)>)> = Vec::new();
    for (at, tail) in parts {
        let dots = &out[at].1.dots;
        let mut level: Option<f32> = None;
        let axis = !tail.is_empty()
            && dots.windows(2).all(|w| {
                let (dx, dy) = ((w[0].x - w[1].x).abs(), (w[0].y - w[1].y).abs());
                if dy < 0.1 {
                    (*level.get_or_insert(w[0].y) - w[0].y).abs() < 0.1
                } else {
                    dx < 0.1
                }
            });
        if axis {
            axes.push((at, tail));
        }
    }
    for (at, tail) in axes.into_iter().rev() {
        let first = tail[0].1.dots.first().copied();
        let run = &mut out[at].1;
        if let Some(end) = first
            && let Some(cut) = run
                .dots
                .iter()
                .position(|d| (d.x - end.x).abs() < 0.06 && (d.y - end.y).abs() < 0.06)
        {
            run.dots.truncate(cut.max(1) + 1);
        }
        out.splice(at + 1..at + 1, tail);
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
        } else if dots.len() <= 6
            && full.w().min(full.h()) <= 2.2
            && full.w().max(full.h()) > 40.0 * full.w().min(full.h()).max(1.5)
            && !hollow
        {
            // An axis or a rule that is not quite straight.
            marks.segs.push(Seg {
                frame: seen,
                ink,
                width: full.w().min(full.h()),
                dashed: false,
                shape: index,
            });
        } else if full.w().max(full.h()) <= SPOT {
            marks.spots.push(spot(&dots, full, ink, hollow, index));
        } else if let Some((middle, width)) = (!hollow).then(|| ribbon(&dots)).flatten() {
            if straight(&middle) {
                marks.segs.push(Seg {
                    frame: seen,
                    ink,
                    width,
                    dashed: false,
                    shape: index,
                });
            } else {
                // The middle of an outlined ribbon is constructed geometry.
                // None of these points was supplied as a vertex of the series.
                marks.traces.push(Trace {
                    dots: middle
                        .into_iter()
                        .map(|d| Dot { node: false, ..d })
                        .collect(),
                    frame: seen,
                    ink,
                    width,
                    dash: Vec::new(),
                    shape: index,
                    soft: shape.traced,
                });
            }
        } else if !hollow {
            marks.blobs.push(Blob {
                dots,
                frame: seen,
                ink,
                shape: index,
                soft: shape.traced,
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
    // An axis with its line, or a frame that is open on one side.
    if !closed && (3..=5).contains(&dots.len()) && sides(&dots, &full) {
        for pair in dots.windows(2) {
            let side = Frame::around(pair.iter().map(|d| (d.x, d.y))).unwrap_or(full);
            marks.segs.push(Seg {
                frame: side.meet(&window.grow(0.3)),
                ink,
                width: shape.width,
                dashed,
                shape: index,
            });
        }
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
            soft: shape.traced,
        });
    }
}

/// Every part of the path runs along one side of its frame.
fn sides(dots: &[Dot], frame: &Frame) -> bool {
    let on = |a: f32, b: f32, low: f32, high: f32| {
        (a - b).abs() < 0.1 && ((a - low).abs() < 0.1 || (a - high).abs() < 0.1)
    };
    frame.w().min(frame.h()) >= 12.0
        && dots.windows(2).all(|w| {
            on(w[0].x, w[1].x, frame.x0, frame.x1) || on(w[0].y, w[1].y, frame.y0, frame.y1)
        })
}

/// Lines that stop short of their markers: the pieces from one marker to the
/// next become one line in the colour of the markers.
fn links(marks: &mut Marks) {
    struct Piece {
        a: (f32, f32),
        b: (f32, f32),
        width: f32,
        dash: Vec<f32>,
        trace: Option<usize>,
        seg: Option<usize>,
    }
    let mut pieces: Vec<Piece> = Vec::new();
    for (i, t) in marks.traces.iter().enumerate() {
        if let [p, q] = &t.dots[..] {
            let (p, q) = if p.x <= q.x { (p, q) } else { (q, p) };
            pieces.push(Piece {
                a: (p.x, p.y),
                b: (q.x, q.y),
                width: t.width,
                dash: t.dash.clone(),
                trace: Some(i),
                seg: None,
            });
        }
    }
    for (i, s) in marks.segs.iter().enumerate() {
        if s.flat() && s.frame.w() > 2.0 {
            pieces.push(Piece {
                a: (s.frame.x0, s.frame.cy()),
                b: (s.frame.x1, s.frame.cy()),
                width: s.width,
                dash: if s.dashed { vec![1.0] } else { Vec::new() },
                trace: None,
                seg: Some(i),
            });
        }
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, s) in marks.spots.iter().enumerate() {
        let size = s.frame.w().max(s.frame.h());
        let same = |g: &Vec<usize>| {
            let o = &marks.spots[g[0]];
            let other = o.frame.w().max(o.frame.h());
            o.ink == s.ink && o.form.abs_diff(s.form) <= 1 && (other - size).abs() < 0.12 * size
        };
        match groups.iter().position(same) {
            Some(at) => groups[at].push(i),
            None if groups.len() < 40 => groups.push(vec![i]),
            None => return,
        }
    }
    if pieces.len() < 2 || pieces.len() > 3000 {
        return;
    }
    let mut gone_traces = vec![false; marks.traces.len()];
    let mut gone_segs = vec![false; marks.segs.len()];
    let mut made: Vec<Trace> = Vec::new();
    for mut group in groups {
        if !(3..=400).contains(&group.len()) {
            continue;
        }
        group.sort_by(|&a, &b| {
            marks.spots[a]
                .frame
                .cx()
                .total_cmp(&marks.spots[b].frame.cx())
        });
        let mut found: Vec<usize> = Vec::new();
        for pair in group.windows(2) {
            let (a, b) = (&marks.spots[pair[0]].frame, &marks.spots[pair[1]].frame);
            let reach = 1.6 * a.w().max(a.h()) + 1.0;
            let run = b.cx() - a.cx();
            let off = |p: (f32, f32)| {
                (p.1 - a.cy() - (p.0 - a.cx()) / run.max(0.1) * (b.cy() - a.cy())).abs()
            };
            let hit = pieces.iter().position(|p| {
                let near = |x: f32, y: f32, f: &Frame| (x - f.cx()).hypot(y - f.cy()) < reach;
                p.a.0 > a.cx() - 0.3
                    && p.b.0 < b.cx() + 0.3
                    && near(p.a.0, p.a.1, a)
                    && near(p.b.0, p.b.1, b)
                    && off(p.a) < 0.8
                    && off(p.b) < 0.8
            });
            found.extend(hit);
        }
        // Pieces that reach the middle of the markers join by themselves.
        let short = |i: &&usize| {
            let p = &pieces[**i];
            group.iter().all(|&s| {
                let f = &marks.spots[s].frame;
                (f.cx() - p.a.0).hypot(f.cy() - p.a.1) > 0.3
            })
        };
        if found.len() * 10 < (group.len() - 1) * 7
            || found.iter().filter(short).count() * 2 < found.len()
        {
            continue;
        }
        for &i in &found {
            if let Some(t) = pieces[i].trace {
                gone_traces[t] = true;
            }
            if let Some(s) = pieces[i].seg {
                gone_segs[s] = true;
            }
        }
        let first = &pieces[found[0]];
        let spots: Vec<&Spot> = group.iter().map(|&i| &marks.spots[i]).collect();
        let dots: Vec<Dot> = spots
            .iter()
            .map(|s| Dot {
                x: s.frame.cx(),
                y: s.frame.cy(),
                node: true,
            })
            .collect();
        let Some(frame) = Frame::around(dots.iter().map(|d| (d.x, d.y))) else {
            continue;
        };
        made.push(Trace {
            dots,
            frame,
            ink: spots[0].ink,
            width: first.width,
            dash: first.dash.clone(),
            shape: spots[0].shape,
            soft: false,
        });
    }
    let mut at = 0;
    marks.traces.retain(|_| {
        at += 1;
        !gone_traces[at - 1]
    });
    at = 0;
    marks.segs.retain(|_| {
        at += 1;
        !gone_segs[at - 1]
    });
    marks.traces.extend(made);
}

/// The middle and the width of a line that was painted as the outline of its
/// stroke. Both sides must run from left to right.
fn ribbon(dots: &[Dot]) -> Option<(Vec<Dot>, f32)> {
    let n = dots.len();
    let hop = |a: Dot, b: Dot| (a.x - b.x).hypot(a.y - b.y);
    let round: f32 = (0..n).map(|i| hop(dots[i], dots[(i + 1) % n])).sum();
    let long = round / 2.0;
    let width = area(dots) / long.max(0.01);
    if n < 5 || width > 4.0 || long < 15.0 * width || long < 15.0 {
        return None;
    }
    let first = (0..n).min_by(|&a, &b| dots[a].x.total_cmp(&dots[b].x))?;
    let last = (0..n).max_by(|&a, &b| dots[a].x.total_cmp(&dots[b].x))?;
    if dots[last].x - dots[first].x < 6.0 {
        return None;
    }
    let walk = |from: usize, to: usize| -> Vec<Dot> {
        let count = (to + n - from) % n;
        (0..=count).map(|k| dots[(from + k) % n]).collect()
    };
    let one = walk(first, last);
    let mut two = walk(last, first);
    two.reverse();
    let onward = |side: &[Dot]| {
        side.windows(2)
            .all(|w| w[1].x > w[0].x - 1.2 * width.max(0.5))
    };
    if one.len() < 2 || two.len() < 2 || !onward(&one) || !onward(&two) {
        return None;
    }
    let lengths = [&one, &two].map(|s| s.windows(2).map(|w| hop(w[0], w[1])).sum::<f32>());
    if lengths[0].min(lengths[1]) < 0.7 * lengths[0].max(lengths[1]) {
        return None;
    }
    // A line is equally thick everywhere; a thin part of a stack is not.
    let (from, to) = (dots[first].x, dots[last].x);
    let mut thick: Vec<f32> = (1..20)
        .filter_map(|k| {
            let x = from + (to - from) * k as f32 / 20.0;
            let d = 0.01 * (to - from);
            let (a, b) = (height(&one, x)?, height(&two, x)?);
            let slope = (height(&one, x + d)? - height(&one, x - d)?) / (2.0 * d);
            Some((a - b).abs() / (1.0 + slope * slope).sqrt())
        })
        .collect();
    thick.sort_by(f32::total_cmp);
    let half = thick.get(thick.len() / 2).copied()?;
    if thick
        .iter()
        .filter(|t| (**t - half).abs() < 0.3 * half)
        .count()
        * 4
        < thick.len() * 3
    {
        return None;
    }
    // A long edge lies half the width beside the line, so that the edges of one
    // side moved inwards meet in the vertices of the line.
    let inward = |side: &[Dot], other: &[Dot]| -> Option<Vec<Dot>> {
        let edges: Vec<(Dot, Dot)> = side
            .windows(2)
            .map(|w| (w[0], w[1]))
            .filter(|(a, b)| hop(*a, *b) > 2.0 * width)
            .collect();
        let covered: f32 = edges.iter().map(|(a, b)| hop(*a, *b)).sum();
        let whole: f32 = side.windows(2).map(|w| hop(w[0], w[1])).sum();
        if covered < 0.85 * whole {
            return None;
        }
        // Which way is inwards shows the other side.
        let (a, b) = edges
            .iter()
            .max_by(|a, b| hop(a.0, a.1).total_cmp(&hop(b.0, b.1)))?;
        let (mx, my) = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        let across = height(other, mx)?;
        let down = if across > my { 0.5 } else { -0.5 };
        let moved: Vec<(Dot, Dot)> = edges
            .iter()
            .map(|(a, b)| {
                let long = hop(*a, *b);
                let (nx, ny) = (-(b.y - a.y) / long, (b.x - a.x) / long);
                let k = down * width;
                let shift = |d: &Dot| Dot {
                    x: d.x + nx * k,
                    y: d.y + ny * k,
                    node: true,
                };
                (shift(a), shift(b))
            })
            .collect();
        let mut out = vec![moved.first()?.0];
        for pair in moved.windows(2) {
            let ((a, b), (c, d)) = (pair[0], pair[1]);
            let (ux, uy, vx, vy) = (b.x - a.x, b.y - a.y, d.x - c.x, d.y - c.y);
            let cross = ux * vy - uy * vx;
            let t = ((c.x - a.x) * vy - (c.y - a.y) * vx) / cross;
            let meet = Dot {
                x: a.x + t * ux,
                y: a.y + t * uy,
                node: true,
            };
            if cross.abs() > 1e-3
                && hop(meet, b) < 3.0 * width + 0.5
                && hop(meet, c) < 3.0 * width + 0.5
            {
                out.push(meet);
            } else if cross.abs() > 0.02 * hop(a, b) * hop(c, d) || hop(b, c) > 3.0 * width + 0.5 {
                out.extend([b, c]);
            }
        }
        out.push(moved.last()?.1);
        Some(out)
    };
    if let Some(line) = inward(&one, &two).or_else(|| inward(&two, &one)) {
        return Some((line, width));
    }
    // Curves and dense lines: halfway between the sides.
    let mut at: Vec<(f32, bool)> = one.iter().chain(&two).map(|d| (d.x, d.node)).collect();
    at.sort_by(|a, b| a.0.total_cmp(&b.0));
    at.dedup_by(|a, b| (a.0 - b.0).abs() < 0.3 * width.max(0.1));
    let middle: Vec<Dot> = at
        .into_iter()
        .filter_map(|(x, node)| {
            Some(Dot {
                x,
                y: (height(&one, x)? + height(&two, x)?) / 2.0,
                node,
            })
        })
        .collect();
    (middle.len() > 2).then_some((middle, width))
}

fn height(side: &[Dot], x: f32) -> Option<f32> {
    let pair = side
        .windows(2)
        .find(|w| w[0].x.min(w[1].x) <= x && w[0].x.max(w[1].x) >= x)?;
    let (a, b) = (pair[0], pair[1]);
    let run = b.x - a.x;
    Some(if run.abs() < 1e-4 {
        (a.y + b.y) / 2.0
    } else {
        a.y + (x - a.x) / run * (b.y - a.y)
    })
}

/// A dashed line whose dashes were painted as outlines: many small closed
/// pieces of one shape that follow each other from left to right.
fn beads(marks: &mut Marks) {
    let mut out: Vec<Trace> = Vec::new();
    let mut gone = vec![false; marks.spots.len()];
    let mut start = 0;
    for i in 1..=marks.spots.len() {
        let goes_on = i < marks.spots.len() && {
            let (a, b) = (&marks.spots[i - 1], &marks.spots[i]);
            let size = a
                .frame
                .w()
                .max(a.frame.h())
                .max(b.frame.w().max(b.frame.h()));
            let (dx, dy) = a.frame.gap(&b.frame);
            a.shape == b.shape
                && b.frame.cx() > a.frame.cx()
                && dx.hypot(dy) < 1.6 * size
                && size <= 8.0
        };
        if goes_on {
            continue;
        }
        let run = &marks.spots[start..i];
        let from = start;
        start = i;
        if run.len() < 8 || run[run.len() - 1].frame.cx() - run[0].frame.cx() < 20.0 {
            continue;
        }
        // A level row is left to the search for dotted lines.
        let tops = run.iter().map(|s| s.frame.cy());
        if tops.clone().fold(f32::MIN, f32::max) - tops.fold(f32::MAX, f32::min) < 0.4 {
            continue;
        }
        let Some(frame) = run.iter().map(|s| s.frame).reduce(|a, b| a.union(&b)) else {
            continue;
        };
        let thin = run
            .iter()
            .map(|s| s.frame.w().min(s.frame.h()))
            .fold(f32::MAX, f32::min);
        let dots = run.iter().enumerate().map(|(k, s)| Dot {
            x: match k {
                0 => s.frame.x0,
                k if k + 1 == run.len() => s.frame.x1,
                _ => s.frame.cx(),
            },
            y: s.frame.cy(),
            node: false,
        });
        out.push(Trace {
            dots: dots.collect(),
            frame,
            ink: run[0].ink,
            width: thin,
            dash: vec![1.0],
            shape: run[0].shape,
            soft: false,
        });
        gone[from..i].fill(true);
    }
    marks.traces.extend(out);
    let mut at = 0;
    marks.spots.retain(|_| {
        at += 1;
        !gone[at - 1]
    });
}

/// A filled triangle touching a narrow rectangular stem in the same
/// painted shape is part of an arrow, not an independent scatter point.
/// Test the actual primitive in page space. A triangle alone still counts.
fn arrowhead(scene: &Scene, spot: &Spot) -> bool {
    if spot.hollow || !(4..=6).contains(&spot.form) {
        return false;
    }
    let Some(shape) = scene.shapes.get(spot.shape) else {
        return false;
    };
    if shape.fill != Some(spot.ink) || !(2..=8).contains(&shape.runs.len()) {
        return false;
    }
    let frame = |r: &Run| Frame::around(r.dots.iter().map(|d| (d.x, d.y)));
    let triangle = shape.runs.iter().any(|r| {
        r.closed
            && (3..=4).contains(&r.dots.len())
            && frame(r) == Some(spot.frame)
            && (r.dots.len() == 3 || (r.dots[0].x, r.dots[0].y) == (r.dots[3].x, r.dots[3].y))
    });
    let stem = |a: Frame, b: Frame| {
        (a.cx() - b.cx()).abs() < 0.08 * a.w()
            && b.w() < 0.5 * a.w()
            && b.gap(&a).1 < 0.2
            && (b.y1 - a.y1).max(a.y0 - b.y0) > 0.25 * a.h()
    };
    triangle
        && shape.runs.iter().any(|r| {
            r.closed
                && (4..=5).contains(&r.dots.len())
                && frame(r).is_some_and(|f| {
                    boxy(&r.dots, &f) && (stem(spot.frame, f) || stem(spot.frame.flip(), f.flip()))
                })
        })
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
