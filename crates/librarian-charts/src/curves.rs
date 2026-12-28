//! Lines, areas and rows of markers as functions of the position along the
//! category axis.
use crate::{
    legend::Sample,
    marks::{self, apart, same_line, white},
    scene::{Frame, Ink},
    view::View,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Line,
    Area,
    Dots,
    /// A straight line across the whole chart.
    Level,
}

#[derive(Debug, Clone)]
pub struct Curve {
    pub shape: Shape,
    pub ink: Ink,
    pub width: f32,
    pub dashed: bool,
    pub sample: Sample,
    /// Vertices from left to right. An area has the lower edge as well.
    pub dots: Vec<(f32, f32)>,
    pub foot: Vec<(f32, f32)>,
    /// Position in painting order.
    pub order: usize,
    /// Places of the markers on the line: the data between which it was
    /// smoothed.
    pub knots: Vec<f32>,
    /// Followed in a picture: the vertices are not the data.
    pub soft: bool,
}

fn along(dots: &[(f32, f32)], x: f32) -> Option<f32> {
    // Places are means of several marks and may lie a little outside.
    let (first, last) = (dots.first()?.0, dots.last()?.0);
    let x = if x > first - 0.7 && x < last + 0.7 {
        x.clamp(first, last)
    } else {
        x
    };
    let i = dots.partition_point(|d| d.0 < x);
    if let Some(d) = dots.get(i)
        && (d.0 - x).abs() < 0.05
    {
        return Some(d.1);
    }
    let (a, b) = (dots.get(i.checked_sub(1)?)?, dots.get(i)?);
    let run = b.0 - a.0;
    Some(if run < 1e-3 {
        b.1
    } else {
        a.1 + (b.1 - a.1) * (x - a.0) / run
    })
}

impl Curve {
    pub fn x0(&self) -> f32 {
        self.dots.first().map_or(0.0, |d| d.0)
    }
    pub fn x1(&self) -> f32 {
        self.dots.last().map_or(0.0, |d| d.0)
    }

    /// The vertex at a position, if there is one.
    pub fn node(&self, x: f32, slack: f32) -> Option<f32> {
        let i = self.dots.partition_point(|d| d.0 < x - slack);
        self.dots[i..]
            .iter()
            .take_while(|d| d.0 <= x + slack)
            .min_by(|a, b| (a.0 - x).abs().total_cmp(&(b.0 - x).abs()))
            .map(|d| d.1)
    }

    pub fn value(&self, x: f32) -> Option<f32> {
        along(&self.dots, x)
    }

    pub fn floor(&self, x: f32) -> Option<f32> {
        along(&self.foot, x)
    }

    pub fn frame(&self) -> Frame {
        Frame::around(self.dots.iter().copied()).unwrap_or_default()
    }
}

/// Vertices from left to right; `None` when the line runs back and forth.
fn onward(dots: &[(f32, f32)]) -> Option<Vec<(f32, f32)>> {
    let forward = dots.last()?.0 >= dots.first()?.0;
    let mut out: Vec<(f32, f32)> = dots.to_vec();
    if !forward {
        out.reverse();
    }
    let mut high = f32::MIN;
    for d in &mut out {
        if d.0 < high - 0.6 {
            return None;
        }
        d.0 = d.0.max(high);
        high = d.0;
    }
    Some(out)
}

/// Lines that stay inside the frame.
pub fn lines(view: &View<'_>, frame: &Frame) -> Vec<Curve> {
    let window = Frame::new(
        frame.x0 - 2.5,
        frame.y0 - 0.12 * frame.h() - 3.0,
        frame.x1 + 2.5,
        frame.y1 + 0.06 * frame.h() + 3.0,
    );
    struct Part {
        dots: Vec<(f32, f32)>,
        ink: Ink,
        width: f32,
        dash: Vec<f32>,
        order: usize,
        soft: bool,
    }
    let mut parts: Vec<Part> = Vec::new();
    for t in &view.marks.traces {
        if white(t.ink) || !window.contains(&t.frame) || t.frame.w() < 3.0 {
            continue;
        }
        let sample = |e: &crate::legend::Entry| {
            e.inks.contains(&t.ink) && e.frame.grow(2.0).contains(&t.frame)
        };
        if t.soft && view.entries.iter().any(sample) {
            continue;
        }
        // The frame around the drawing, or a part of it.
        let f = &t.frame;
        let corner = |d: &crate::scene::Dot| {
            (d.x - f.x0).min(f.x1 - d.x) < 0.3 && (d.y - f.y0).min(f.y1 - d.y) < 0.3
        };
        let square = |w: &[crate::scene::Dot]| {
            (w[0].x - w[1].x).abs() < 0.3 || (w[0].y - w[1].y).abs() < 0.3
        };
        if f.w() > 0.6 * frame.w()
            && f.h() > 0.6 * frame.h()
            && t.dots.iter().all(corner)
            && t.dots.windows(2).all(square)
        {
            continue;
        }
        let dots: Vec<(f32, f32)> = t.dots.iter().map(|d| (d.x, d.y)).collect();
        let Some(dots) = onward(&dots) else { continue };
        parts.push(Part {
            dots,
            ink: t.ink,
            width: t.width,
            dash: t.dash.clone(),
            order: t.shape,
            soft: t.soft,
        });
    }
    for s in marks::pieces(&view.marks) {
        let s = &view.marks.segs[s];
        if window.contains(&s.frame) {
            parts.push(Part {
                dots: vec![(s.frame.x0, s.frame.cy()), (s.frame.x1, s.frame.cy())],
                ink: s.ink,
                width: s.width,
                dash: Vec::new(),
                order: s.shape,
                soft: false,
            });
        }
    }
    // A line with gaps, or one painted in several pieces.
    parts.sort_by(|a, b| a.dots[0].0.total_cmp(&b.dots[0].0));
    let mut joined: Vec<Part> = Vec::new();
    for part in parts {
        let start = part.dots[0];
        let home = joined
            .iter_mut()
            .filter(|p| {
                p.ink == part.ink
                    && same_line(p.width, &p.dash, part.width, &part.dash)
                    && p.dots.last().is_some_and(|d| {
                        // The ends of two pieces may cross under a marker.
                        d.0 <= start.0 + 0.4
                            || d.0 <= start.0 + 2.5
                                && (d.1 - start.1).abs() < 2.5
                                && part.dots.last().is_some_and(|e| e.0 > d.0 + 2.5)
                    })
            })
            .min_by(|a, b| {
                let far = |p: &Part| {
                    p.dots.last().map_or(f32::MAX, |d| {
                        (d.0 - start.0).abs() + 0.5 * (d.1 - start.1).abs()
                    })
                };
                far(a).total_cmp(&far(b))
            });
        match home {
            Some(home) => {
                let end = home.dots.len() - 1;
                let last = home.dots[end];
                let meets = (last.0 - start.0).abs() < 2.5 && (last.1 - start.1).abs() < 2.5;
                if meets && last != start {
                    home.dots[end] = ((last.0 + start.0) / 2.0, (last.1 + start.1) / 2.0);
                    home.dots
                        .extend(part.dots.into_iter().skip(1).filter(|d| d.0 > last.0));
                } else {
                    home.dots.extend(part.dots);
                }
            }
            None => joined.push(part),
        }
    }
    // A line painted twice, first with a wide pen or in another shade.
    let mut single: Vec<Part> = Vec::new();
    joined.sort_by_key(|p| p.order);
    for part in joined {
        let twin = single.iter().position(|o| {
            o.dots.len() == part.dots.len()
                && o.dots
                    .iter()
                    .zip(&part.dots)
                    .all(|(a, b)| (a.0 - b.0).abs() < 0.3 && (a.1 - b.1).abs() < 0.3)
        });
        match twin {
            // What was painted last is seen.
            Some(at) => single[at] = part,
            None => single.push(part),
        }
    }
    single
        .into_iter()
        .filter(|p| {
            let w = p.dots[p.dots.len() - 1].0 - p.dots[0].0;
            w > 0.08 * frame.w() || p.dots.len() >= 4
        })
        .map(|p| Curve {
            shape: Shape::Line,
            ink: p.ink,
            width: p.width,
            dashed: p.dash.iter().any(|d| *d > 0.0),
            sample: Sample::Line,
            dots: p.dots,
            foot: Vec::new(),
            order: p.order,
            knots: Vec::new(),
            soft: p.soft,
        })
        .collect()
}

/// Lines anywhere on the page, joined only where one piece begins at the end of
/// another.
pub fn chains(view: &View<'_>) -> Vec<Curve> {
    let traces = &view.marks.traces;
    if traces.len() > 1500 || view.marks.segs.len() > 6000 {
        return Vec::new();
    }
    // A level piece of a line that was painted piece by piece.
    let segs = view
        .marks
        .segs
        .iter()
        .filter(|s| s.flat() && s.frame.w() > 3.0 && !white(s.ink));
    let mut parts: Vec<Curve> = Vec::new();
    let line = |dots: Vec<(f32, f32)>, ink: Ink, width: f32, dashed: bool, order: usize| Curve {
        shape: Shape::Line,
        ink,
        width,
        dashed,
        sample: Sample::Line,
        dots,
        foot: Vec::new(),
        order,
        knots: Vec::new(),
        soft: false,
    };
    for t in traces
        .iter()
        .filter(|t| !white(t.ink) && t.frame.w() >= 3.0)
    {
        let dots: Vec<(f32, f32)> = t.dots.iter().map(|d| (d.x, d.y)).collect();
        if let Some(dots) = onward(&dots) {
            parts.push(line(
                dots,
                t.ink,
                t.width,
                t.dash.iter().any(|d| *d > 0.0),
                t.shape,
            ));
        }
    }
    for s in segs {
        let ends = vec![(s.frame.x0, s.frame.cy()), (s.frame.x1, s.frame.cy())];
        parts.push(line(ends, s.ink, s.width, s.dashed, s.shape));
    }
    parts.sort_by(|a, b| a.x0().total_cmp(&b.x0()));
    let mut out: Vec<Curve> = Vec::new();
    for part in parts {
        let start = part.dots[0];
        let home = out.iter_mut().find(|c| {
            c.ink == part.ink
                && (c.width - part.width).abs() < 0.1
                && c.dots
                    .last()
                    .is_some_and(|d| (d.0 - start.0).abs() < 0.4 && (d.1 - start.1).abs() < 0.4)
        });
        match home {
            Some(home) => home.dots.extend(part.dots.into_iter().skip(1)),
            None => out.push(part),
        }
    }
    // Level pieces alone are an axis with its tick marks.
    let bent = |c: &Curve| c.dots.iter().any(|d| (d.1 - c.dots[0].1).abs() > 0.3);
    out.retain(|c| c.dots.len() >= 3 && bent(c));
    out
}

/// Straight lines across the chart that are no grid: they differ from the grid
/// in colour, width or dash, or a legend names them.
pub fn levels(
    view: &View<'_>,
    frame: &Frame,
    ticks: &[f32],
    known: &dyn Fn(Ink) -> bool,
) -> Vec<Curve> {
    let wide: Vec<_> = view
        .marks
        .segs
        .iter()
        .filter(|s| {
            s.flat()
                && s.frame.w() > 0.45 * frame.w()
                && s.frame.x0 > frame.x0 - 6.0
                && s.frame.x1 < frame.x1 + 6.0
                && s.frame.cy() > frame.y0 - 2.0
                && s.frame.cy() < frame.y1 + 2.0
                && !white(s.ink)
        })
        .collect();
    let mut out: Vec<Curve> = Vec::new();
    for seg in &wide {
        let y = seg.frame.cy();
        let twins = wide
            .iter()
            .filter(|o| o.ink == seg.ink && (o.width - seg.width).abs() < 0.05)
            .count();
        // The frame of the drawing counts as a grid line.
        let edges = [frame.y0, frame.y1];
        let slack = 0.6 + 0.5 * seg.width.min(3.0);
        let on_tick = ticks.iter().chain(&edges).any(|t| (t - y).abs() < slack);
        let grey = seg
            .ink
            .iter()
            .max()
            .zip(seg.ink.iter().min())
            .is_none_or(|(a, b)| a - b < 25);
        if twins > 2 || !known(seg.ink) && (on_tick || grey && !seg.dashed) || on_tick && grey {
            continue;
        }
        if out
            .iter()
            .any(|c| c.ink == seg.ink && (c.dots[0].1 - y).abs() < 0.5)
        {
            continue;
        }
        out.push(Curve {
            shape: Shape::Level,
            ink: seg.ink,
            width: seg.width,
            dashed: seg.dashed,
            sample: Sample::Line,
            dots: vec![(seg.frame.x0, y), (seg.frame.x1, y)],
            foot: Vec::new(),
            order: seg.shape,
            knots: Vec::new(),
            soft: false,
        });
    }
    out
}

/// Filled areas: closed outlines whose upper and lower edges run from left to
/// right.
pub fn areas(view: &View<'_>, frame: &Frame) -> Vec<Curve> {
    let window = frame.grow(3.0);
    let mut out = Vec::new();
    for blob in &view.marks.blobs {
        if !window.contains(&blob.frame) || blob.frame.w() < 0.25 * frame.w() || white(blob.ink) {
            continue;
        }
        let mut dots: Vec<(f32, f32)> = blob.dots.iter().map(|d| (d.x, d.y)).collect();
        // The outline may end where it began.
        dots.dedup_by(|a, b| (a.0 - b.0).abs() < 0.02 && (a.1 - b.1).abs() < 0.02);
        while dots.len() > 1
            && dots
                .first()
                .zip(dots.last())
                .is_some_and(|(a, b)| (a.0 - b.0).abs() < 0.02 && (a.1 - b.1).abs() < 0.02)
        {
            dots.pop();
        }
        let n = dots.len();
        if n < 4 {
            continue;
        }
        let left = blob.frame.x0;
        let right = blob.frame.x1;
        // Cut the outline where it first reaches each end.
        let Some(a) = dots.iter().position(|d| (d.0 - left).abs() < 0.1) else {
            continue;
        };
        let turned: Vec<(f32, f32)> = (0..n).map(|i| dots[(a + i) % n]).collect();
        let Some(b) = turned.iter().position(|d| (d.0 - right).abs() < 0.1) else {
            continue;
        };
        let one = onward(&turned[..=b]);
        let mut rest = turned[b..].to_vec();
        rest.push(turned[0]);
        let two = onward(&rest);
        let (Some(mut one), Some(mut two)) = (one, two) else {
            continue;
        };
        // The upright ends of the outline belong to neither edge.
        trim(&mut one, &two);
        trim(&mut two, &one);
        let middle = |d: &[(f32, f32)]| {
            let xs = [0.25, 0.5, 0.75].map(|f| left + f * (right - left));
            xs.iter().filter_map(|x| along(d, *x)).sum::<f32>()
        };
        // A level edge is the line on which the area stands, even where most of
        // the values lie below it.
        let level = |d: &[(f32, f32)]| d.iter().all(|p| (p.1 - d[0].1).abs() < 0.3);
        let (dots, foot) = if level(&two) != level(&one) && level(&two)
            || level(&one) == level(&two) && middle(&one) <= middle(&two)
        {
            (one, two)
        } else {
            (two, one)
        };
        out.push(Curve {
            shape: Shape::Area,
            ink: blob.ink,
            width: 0.0,
            dashed: false,
            sample: Sample::Box,
            dots,
            foot,
            order: blob.shape,
            knots: Vec::new(),
            soft: blob.soft,
        });
    }
    out
}

/// Takes away the first and the last point of an edge where the next one stands
/// at the same place and the point itself lies on the other edge.
fn trim(edge: &mut Vec<(f32, f32)>, other: &[(f32, f32)]) {
    let doubled = |edge: &[(f32, f32)], at: usize, next: usize| {
        let (p, q) = (edge[at], edge[next]);
        let near = |y: f32| {
            [other.first(), other.last()]
                .into_iter()
                .flatten()
                .any(|d| (d.0 - p.0).abs() < 0.1 && (d.1 - y).abs() < 0.3)
        };
        (p.0 - q.0).abs() < 0.05 && (p.1 - q.1).abs() > 0.3 && near(p.1)
    };
    if edge.len() > 2 && doubled(edge, 0, 1) {
        edge.remove(0);
    }
    if edge.len() > 2 && doubled(edge, edge.len() - 1, edge.len() - 2) {
        edge.pop();
    }
}

/// Whether a line runs along the upper edge of an area in its colour. It
/// belongs to the area and has no values of its own.
pub fn rim(line: &Curve, areas: &[Curve]) -> bool {
    const AT: [f32; 5] = [0.05, 0.3, 0.5, 0.7, 0.95];
    areas.iter().any(|a| {
        let along = |edge: &[(f32, f32)]| {
            AT.iter().all(|f| {
                let x = a.x0() + f * (a.x1() - a.x0());
                along(edge, x)
                    .zip(line.value(x))
                    .is_some_and(|(p, q)| (p - q).abs() < 0.5 * line.width + 0.6)
            })
        };
        apart(a.ink, line.ink) < 90 && (along(&a.dots) || along(&a.foot))
    })
}

/// Areas that stand on the base or on another area. What hovers shades the
/// space between two lines, or is an arrow.
pub fn grounded(areas: Vec<Curve>, floors: &[f32]) -> Vec<Curve> {
    const AT: [f32; 5] = [0.1, 0.3, 0.5, 0.7, 0.9];
    let on = |a: &Curve, line: &[(f32, f32)], other: &dyn Fn(f32) -> Option<f32>| {
        let near = |f: &f32| {
            let x = a.x0() + f * (a.x1() - a.x0());
            along(line, x)
                .zip(other(x))
                .is_some_and(|(p, q)| (p - q).abs() < 1.5)
        };
        AT.iter().filter(|f| near(f)).count() >= 4
    };
    let mut kept: Vec<bool> = areas
        .iter()
        .map(|a| {
            floors
                .iter()
                .any(|y| on(a, &a.foot, &|_| Some(*y)) || on(a, &a.dots, &|_| Some(*y)))
        })
        .collect();
    loop {
        let next = (0..areas.len()).find(|&i| {
            !kept[i]
                && (0..areas.len()).any(|j| {
                    j != i && kept[j] && {
                        let (a, b) = (&areas[i], &areas[j]);
                        on(a, &a.foot, &|x| along(&b.dots, x))
                            || on(a, &a.dots, &|x| along(&b.foot, x))
                    }
                })
        });
        let Some(next) = next else { break };
        kept[next] = true;
    }
    // A part of the stack may be missing, for example one with a pattern.
    let touch: Vec<bool> = (0..areas.len())
        .map(|i| {
            (0..areas.len()).any(|j| {
                let (a, b) = (&areas[i], &areas[j]);
                j != i
                    && (on(a, &a.foot, &|x| along(&b.dots, x))
                        || on(a, &a.dots, &|x| along(&b.foot, x)))
            })
        })
        .collect();
    if kept.iter().any(|k| *k) {
        for (k, t) in kept.iter_mut().zip(touch) {
            *k |= t;
        }
    }
    let mut at = 0;
    let mut areas = areas;
    areas.retain(|_| {
        at += 1;
        kept[at - 1]
    });
    areas
}

/// Rows of markers that do not lie on a line of their own.
pub fn dots(view: &View<'_>, frame: &Frame, lines: &mut [Curve]) -> Vec<Curve> {
    let window = frame.grow(4.0);
    struct Group {
        ink: Ink,
        form: u8,
        size: f32,
        order: usize,
        at: Vec<(f32, f32)>,
    }
    let mut groups: Vec<Group> = Vec::new();
    let sample = |f: &Frame| {
        let mut entries = view.entries.iter().filter(|e| !e.inner);
        entries.any(|e| view.turn(&e.mark).holds(f.cx(), f.cy()))
    };
    for spot in &view.marks.spots {
        if !window.holds(spot.frame.cx(), spot.frame.cy())
            || sample(&spot.frame)
            || spot.frame.w().max(spot.frame.h()) < 1.2
        {
            continue;
        }
        let size = spot.frame.w().max(spot.frame.h());
        let at = (spot.frame.cx(), spot.frame.cy());
        match groups.iter_mut().find(|g| {
            g.ink == spot.ink
                && g.form.abs_diff(spot.form) <= 1
                && (g.size - size).abs() < 0.12 * size
        }) {
            Some(group) => group.at.push(at),
            None => groups.push(Group {
                ink: spot.ink,
                form: spot.form,
                size,
                order: spot.shape,
                at: vec![at],
            }),
        }
    }
    // Square markers are painted as small rectangles.
    let bars: Vec<_> = view
        .marks
        .bars
        .iter()
        .filter(|b| {
            let f = &b.frame;
            (2.0..=9.0).contains(&f.w())
                && (f.w() - f.h()).abs() < 0.15 * f.w()
                && window.holds(f.cx(), f.cy())
                && !sample(f)
                && !white(b.ink)
        })
        .collect();
    for bar in bars {
        let size = bar.frame.w();
        let at = (bar.frame.cx(), bar.frame.cy());
        match groups
            .iter_mut()
            .find(|g| g.ink == bar.ink && g.form == 10 && (g.size - size).abs() < 0.12 * size)
        {
            Some(group) => group.at.push(at),
            None => groups.push(Group {
                ink: bar.ink,
                form: 10,
                size,
                order: bar.shape,
                at: vec![at],
            }),
        }
    }
    let mut out: Vec<Curve> = Vec::new();
    for mut group in groups {
        group.at.sort_by(|a, b| a.0.total_cmp(&b.0));
        group
            .at
            .dedup_by(|a, b| (a.0 - b.0).abs() < 0.3 && (a.1 - b.1).abs() < 0.3);
        if group.at.len() < 2 {
            continue;
        }
        let on_line = lines.iter().position(|l| {
            let hits = group
                .at
                .iter()
                .filter(|(x, y)| l.value(*x).is_some_and(|v| (v - y).abs() < 0.6))
                .count();
            hits * 10 >= group.at.len() * 9 && (hits >= 3 || apart(l.ink, group.ink) < 30)
        });
        if let Some(line) = on_line {
            let line = &mut lines[line];
            let (from, to) = (line.x0(), line.x1());
            // Markers at the two ends alone say nothing about those between.
            if line.knots.is_empty()
                && group.at.len() > 2
                && (group.at[0].0 - from).abs() < 1.0
                && (group.at[group.at.len() - 1].0 - to).abs() < 1.0
            {
                line.knots = group.at.iter().map(|d| d.0).collect();
            }
            continue;
        }
        if white(group.ink) {
            continue;
        }
        // The filling and the outline of one marker are two shapes.
        let twin = out.iter().any(|c| {
            c.dots.len() == group.at.len()
                && c.dots
                    .iter()
                    .zip(&group.at)
                    .all(|(a, b)| (a.0 - b.0).abs() < 0.4 && (a.1 - b.1).abs() < 0.4)
        });
        if twin {
            continue;
        }
        out.push(Curve {
            shape: Shape::Dots,
            ink: group.ink,
            width: 0.0,
            dashed: false,
            sample: Sample::Spot,
            dots: group.at,
            foot: Vec::new(),
            order: group.order,
            knots: Vec::new(),
            soft: false,
        });
    }
    out
}

/// Leaves out the points that lie within `slack` of the line between those
/// that are kept.
pub fn simple(dots: &[(f32, f32)], slack: f32) -> Vec<(f32, f32)> {
    if dots.len() < 3 {
        return dots.to_vec();
    }
    let mut keep = vec![false; dots.len()];
    keep[0] = true;
    keep[dots.len() - 1] = true;
    let mut open = vec![(0, dots.len() - 1)];
    while let Some((a, b)) = open.pop() {
        let (p, q) = (dots[a], dots[b]);
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let long = dx.hypot(dy);
        let far = |d: &(f32, f32)| {
            if long < 1e-3 {
                (d.0 - p.0).hypot(d.1 - p.1)
            } else {
                ((d.0 - p.0) * dy - (d.1 - p.1) * dx).abs() / long
            }
        };
        let Some((at, most)) = (a + 1..b)
            .map(|i| (i, far(&dots[i])))
            .max_by(|x, y| x.1.total_cmp(&y.1))
        else {
            continue;
        };
        if most > slack {
            keep[at] = true;
            open.extend([(a, at), (at, b)]);
        }
    }
    dots.iter()
        .zip(keep)
        .filter_map(|(d, k)| k.then_some(*d))
        .collect()
}
