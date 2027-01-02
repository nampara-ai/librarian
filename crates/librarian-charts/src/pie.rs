//! Pies and rings: wedges around a common centre whose angles are the values.
use crate::{
    band::{Band, Name, Side},
    chart::Kind,
    legend::{Entry, Sample},
    marks::{apart, white},
    num,
    plot::{Plot, Point, Strand},
    printed::{Hit, Rod},
    scene::{Dot, Frame, Ink, Scene},
    text::join,
    view::View,
};
use std::f32::consts::TAU;

#[derive(Debug, Clone)]
struct Wedge {
    /// Clockwise from the top, in radians.
    from: f32,
    span: f32,
    ink: Ink,
    shape: usize,
}

impl Wedge {
    fn middle(&self) -> f32 {
        self.from + self.span / 2.0
    }
}

#[derive(Debug, Clone)]
struct Round {
    x: f32,
    y: f32,
    outer: f32,
    inner: f32,
    wedges: Vec<Wedge>,
    /// How much wider than high a pie is that is seen from the side.
    tilt: f32,
    /// The outer edge is no circle.
    loose: bool,
}

impl Round {
    /// Drawn with depth, often in a perspective, or not round.
    fn vague(&self) -> bool {
        self.tilt > 1.2 || self.loose
    }
    fn frame(&self) -> Frame {
        let high = self.outer / self.tilt;
        Frame::new(
            self.x - self.outer,
            self.y - high,
            self.x + self.outer,
            self.y + high,
        )
    }
    fn far(&self, x: f32, y: f32) -> f32 {
        (x - self.x).hypot((y - self.y) * self.tilt)
    }
    fn angle(&self, x: f32, y: f32) -> f32 {
        // Clockwise from the top; y grows downwards.
        (x - self.x).atan2((self.y - y) * self.tilt).rem_euclid(TAU)
    }
}

/// The circle through three points.
fn circle(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> Option<(f32, f32, f32)> {
    let (ax, ay) = (f64::from(a.0), f64::from(a.1));
    let (bx, by) = (f64::from(b.0) - ax, f64::from(b.1) - ay);
    let (cx, cy) = (f64::from(c.0) - ax, f64::from(c.1) - ay);
    let d = 2.0 * (bx * cy - by * cx);
    if d.abs() < 1e-4 {
        return None;
    }
    let (b2, c2) = (bx * bx + by * by, cx * cx + cy * cy);
    let ux = (cy * b2 - by * c2) / d;
    let uy = (bx * c2 - cx * b2) / d;
    Some((
        (ux + ax) as f32,
        (uy + ay) as f32,
        (ux * ux + uy * uy).sqrt() as f32,
    ))
}

#[derive(Clone)]
struct Outline<'a> {
    dots: &'a [Dot],
    closed: bool,
    ink: Ink,
    /// Width of the pen for rings drawn as thick arcs.
    pen: f32,
    shape: usize,
}

/// Arcs of an outline, as circles with the angle they cover.
fn arcs(dots: &[Dot], closed: bool) -> Vec<(f32, f32, f32, f32)> {
    let mut out = Vec::new();
    let count = dots.len();
    let ends: Vec<usize> = (0..count).filter(|&i| dots[i].node).collect();
    let mut spans: Vec<(usize, usize)> = ends.windows(2).map(|w| (w[0], w[1])).collect();
    if closed && let (Some(first), Some(last)) = (ends.first(), ends.last()) {
        spans.push((*last, first + count));
    }
    let at = |i: usize| (dots[i % count].x, dots[i % count].y);
    let round = |from: usize, to: usize, slack: f32| {
        let (x, y, r) = circle(at(from), at((from + to) / 2), at(to))?;
        let even = (from..=to).all(|i| {
            let (px, py) = at(i);
            (((px - x).powi(2) + (py - y).powi(2)).sqrt() - r).abs() < slack * r + 0.08
        });
        (even && (4.0..2000.0).contains(&r)).then_some((x, y, r))
    };
    let mut next = 0;
    while let Some(&(from, mut to)) = spans.get(next) {
        next += 1;
        if to - from < 3 {
            continue;
        }
        let Some(mut found) = round(from, to, 0.012) else {
            continue;
        };
        let part = |(x, y, r): (f32, f32, f32), i: usize, j: usize| {
            let ((ax, ay), (bx, by)) = (at(i), at(j));
            let cross = (ax - x) * (by - y) - (ay - y) * (bx - x);
            let dot = (ax - x) * (bx - x) + (ay - y) * (by - y);
            (cross.atan2(dot), r)
        };
        let mut span = part(found, from, to).0;
        // An arc may consist of many short curves.
        while let Some(&(a, b)) = spans.get(next)
            && a == to
            && b - a >= 3
            && let Some(longer) = round(from, b, 0.004)
        {
            let more = part(longer, a, b).0;
            if more * span <= 0.0 || (more + span).abs() > 0.95 * TAU {
                break;
            }
            span += more;
            to = b;
            found = longer;
            next += 1;
        }
        out.push((found.0, found.1, found.2, span.abs()));
    }
    out
}

fn outlines(scene: &Scene) -> Vec<Outline<'_>> {
    let mut out = Vec::new();
    for (index, shape) in scene.shapes.iter().enumerate() {
        for run in &shape.runs {
            if run.dots.len() < 3 {
                continue;
            }
            if let Some(ink) = shape.fill {
                out.push(Outline {
                    dots: &run.dots,
                    closed: true,
                    ink,
                    pen: 0.0,
                    shape: index,
                });
            } else if let Some(ink) = shape.stroke
                && shape.width >= 3.0
            {
                out.push(Outline {
                    dots: &run.dots,
                    closed: run.closed,
                    ink,
                    pen: shape.width,
                    shape: index,
                });
            }
        }
    }
    out
}

/// The part of a circle that an outline covers, if it is a wedge of it.
fn wedge(outline: &Outline<'_>, x: f32, y: f32, outer: f32) -> Option<(f32, f32, f32)> {
    let slack = 0.012 * outer + 0.35;
    let mut dots: Vec<(f32, f32)> = outline.dots.iter().map(|d| (d.x, d.y)).collect();
    dots.dedup_by(|a, b| (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01);
    if outline.closed {
        dots.push(*dots.first()?);
    }
    let far = |d: &(f32, f32)| ((d.0 - x).powi(2) + (d.1 - y).powi(2)).sqrt();
    let turn = |a: &(f32, f32), b: &(f32, f32)| {
        let (u, v) = ((a.0 - x).atan2(y - a.1), (b.0 - x).atan2(y - b.1));
        (v - u + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0
    };
    let edge = if outline.pen > 0.0 {
        outer - outline.pen / 2.0
    } else {
        outer
    };
    let mut inner: Option<f32> = None;
    let mut span = 0f32;
    let mut on = 0;
    let mut start: Option<(f32, f32)> = None;
    let mut signs = (0f32, 0f32);
    for (i, d) in dots.iter().enumerate() {
        let r = far(d);
        if (r - edge).abs() <= slack {
            on += 1;
            if let Some(prev) = i.checked_sub(1).map(|p| &dots[p])
                && (far(prev) - edge).abs() <= slack
            {
                let by = turn(prev, d);
                span += by;
                if by > 0.0 {
                    signs.0 += by;
                } else {
                    signs.1 -= by;
                }
            }
            continue;
        }
        if outline.pen > 0.0 {
            return None;
        }
        // Everything else lies on the inner circle, or is the centre.
        match inner {
            _ if r <= slack.max(0.03 * outer) => inner = Some(inner.unwrap_or(0.0)),
            None | Some(0.0) if r < 0.96 * outer => inner = Some(r),
            Some(known) if (known - r).abs() <= slack => {}
            _ => return None,
        }
    }
    if on < 2 || signs.0.min(signs.1) > 0.02 * signs.0.max(signs.1) {
        return None;
    }
    // The end from which the arc runs clockwise.
    let ring: Vec<&(f32, f32)> = dots
        .iter()
        .filter(|d| (far(d) - edge).abs() <= slack)
        .collect();
    let whole = span.abs() > 0.995 * TAU;
    if whole {
        start = Some(*ring[0]);
    } else {
        // Of the outer points, the one with the free side behind it.
        for (i, d) in dots.iter().enumerate() {
            if (far(d) - edge).abs() > slack {
                continue;
            }
            let count = dots.len();
            let (before, after) = if outline.closed {
                (
                    &dots[(i + count - 2) % (count - 1)],
                    &dots[(i + 1) % (count - 1)],
                )
            } else {
                (&dots[i.saturating_sub(1)], &dots[(i + 1).min(count - 1)])
            };
            let other = if span > 0.0 { before } else { after };
            let own = if span > 0.0 { after } else { before };
            let off = |p: &(f32, f32)| (far(p) - edge).abs() > slack || std::ptr::eq(p, d);
            if off(other) && !off(own) {
                start = Some(*d);
            }
        }
    }
    let start = start?;
    if inner.is_none() && !whole && outline.pen == 0.0 {
        // A piece cut off by its chord.
        return None;
    }
    let from = (start.0 - x).atan2(y - start.1).rem_euclid(TAU);
    let inner = if outline.pen > 0.0 {
        outer - outline.pen
    } else {
        inner.unwrap_or(0.0)
    };
    (span.abs() > 0.004).then_some((from, span.abs(), inner))
}

/// Where wedges lap over each other a little, the one painted later is seen.
fn cover(wedges: &mut [Wedge]) {
    let count = wedges.len();
    if count < 2 {
        return;
    }
    for i in 0..count {
        let next = (i + 1) % count;
        let apart = (wedges[next].from - wedges[i].from).rem_euclid(TAU);
        let lap = wedges[i].span - apart;
        let least = wedges[i].span.min(wedges[next].span);
        if lap <= 0.0 || lap > 0.12 || lap > 0.5 * least {
            continue;
        }
        if wedges[next].shape > wedges[i].shape {
            wedges[i].span -= lap;
        } else {
            wedges[next].from = (wedges[next].from + lap).rem_euclid(TAU);
            wedges[next].span -= lap;
        }
    }
}

fn rounds(scene: &Scene) -> Vec<Round> {
    let outlines = outlines(scene);
    let reach = scene.width.max(scene.height);
    let (mut out, used) = circles(&outlines, reach);
    let hubs = hubs(&outlines, &used);
    out.extend(pulled(&outlines, &used));
    for more in [tilted(&outlines, &hubs, reach), fans(&outlines, &hubs)] {
        for round in more {
            if out.iter().all(|r| !r.frame().holds(round.x, round.y)) {
                out.push(round);
            }
        }
    }
    // Of two pies on one place the later one is seen.
    let depth = |r: &Round| r.wedges.iter().map(|w| w.shape).max();
    let hidden: Vec<bool> = out
        .iter()
        .map(|r| {
            out.iter().any(|o| {
                let apart = o.far(r.x, r.y);
                depth(o) > depth(r) && apart > 0.05 * o.outer && apart < 0.5 * o.outer
            })
        })
        .collect();
    let mut hidden = hidden.into_iter();
    out.retain(|_| !hidden.next().unwrap_or_default());
    // A splinter in the colour of a real wedge is a piece of its edge.
    for round in &mut out {
        let whole: Vec<(Ink, f32)> = round.wedges.iter().map(|w| (w.ink, w.span)).collect();
        round.wedges.retain(|w| {
            let part = |(ink, span): &(Ink, f32)| *ink == w.ink && *span > 5.0 * w.span;
            w.span > 0.06 || !whole.iter().any(part)
        });
    }
    out
}

/// Points in which corners of several outlines meet, with these outlines.
fn hubs(outlines: &[Outline<'_>], used: &[bool]) -> Vec<((f32, f32), Vec<usize>)> {
    let open: Vec<usize> = (0..outlines.len())
        .filter(|&i| {
            let o = &outlines[i];
            !used[i] && o.pen == 0.0 && !white(o.ink)
        })
        .collect();
    if !(2..=2000).contains(&open.len()) {
        return Vec::new();
    }
    let mut corners: Vec<(i32, i32, usize)> = Vec::new();
    for &i in &open {
        for dot in outlines[i].dots.iter().filter(|d| d.node) {
            corners.push((
                (2.0 * dot.x).round() as i32,
                (2.0 * dot.y).round() as i32,
                i,
            ));
        }
    }
    corners.sort_unstable();
    corners.dedup();
    let mut out: Vec<((f32, f32), Vec<usize>)> = Vec::new();
    for at in corners
        .chunk_by(|a, b| (a.0, a.1) == (b.0, b.1))
        .filter(|c| c.len() >= 2)
    {
        let (x, y) = (at[0].0 as f32 / 2.0, at[0].1 as f32 / 2.0);
        if out
            .iter()
            .any(|((ox, oy), own)| own.len() >= at.len() && (ox - x).hypot(oy - y) < 0.8)
        {
            continue;
        }
        let near = |i: usize| {
            let dots = outlines[i].dots.iter().filter(|d| d.node);
            let far = |d: &Dot| (d.x - x).hypot(d.y - y);
            dots.min_by(|a, b| far(a).total_cmp(&far(b)))
                .filter(|d| far(d) < 1.2)
        };
        let own: Vec<(usize, &Dot)> = open.iter().filter_map(|&i| Some((i, near(i)?))).collect();
        let mean = |of: fn(&Dot) -> f32| {
            own.iter().map(|(_, d)| of(d)).sum::<f32>() / own.len().max(1) as f32
        };
        out.push((
            (mean(|d| d.x), mean(|d| d.y)),
            own.iter().map(|o| o.0).collect(),
        ));
        if out.len() > 200 {
            return Vec::new();
        }
    }
    out.sort_by_key(|c| std::cmp::Reverse(c.1.len()));
    out
}

/// Wedges around one point whose outer edge is no circle: only the angles
/// between their straight edges count.
fn fans(outlines: &[Outline<'_>], hubs: &[((f32, f32), Vec<usize>)]) -> Vec<Round> {
    let mut out: Vec<Round> = Vec::new();
    for ((x, y), own) in hubs.iter().filter(|h| h.1.len() >= 3) {
        if out.iter().any(|r| r.frame().holds(*x, *y)) {
            continue;
        }
        let mut wedges: Vec<Wedge> = Vec::new();
        let mut reach: Vec<f32> = Vec::new();
        for &i in own {
            let o = &outlines[i];
            // Four cells of a table meet in a corner as well.
            let level = |w: &[Dot]| {
                let (dx, dy) = ((w[0].x - w[1].x).abs(), (w[0].y - w[1].y).abs());
                dx < 0.1 || dy < 0.1
            };
            if o.dots.windows(2).all(level) {
                continue;
            }
            let turn = |a: f32, b: f32| (b - a + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
            // The outline starts and ends at the centre.
            let Some(tip) = o.dots.iter().position(|d| (d.x - x).hypot(d.y - y) <= 2.0) else {
                continue;
            };
            let round: Vec<(f32, f32)> = o.dots[tip..]
                .iter()
                .chain(&o.dots[..tip])
                .map(|d| (d.x - x, y - d.y))
                .filter(|(dx, dy)| dx.hypot(*dy) > 2.0)
                .map(|(dx, dy)| (dx.atan2(dy), dx.hypot(dy)))
                .collect();
            let (Some(first), Some(last)) = (round.first(), round.last()) else {
                continue;
            };
            let span: f32 = round.windows(2).map(|w| turn(w[0].0, w[1].0)).sum();
            let from = if span < 0.0 { last.0 } else { first.0 };
            reach.push(round.iter().map(|p| p.1).fold(f32::MAX, f32::min));
            if span.abs() < 0.02 || span.abs() > 0.99 * TAU {
                continue;
            }
            let from = from.rem_euclid(TAU);
            let own = Wedge {
                from,
                span: span.abs(),
                ink: o.ink,
                shape: o.shape,
            };
            match wedges
                .iter_mut()
                .find(|w| turn(w.from, from).abs() < 0.03 && (w.span - own.span).abs() < 0.03)
            {
                Some(w) => *w = own,
                None => wedges.push(own),
            }
        }
        wedges.sort_by(|a, b| a.from.total_cmp(&b.from));
        let whole: f32 = wedges.iter().map(|w| w.span).sum();
        let lapped = wedges
            .windows(2)
            .any(|w| w[0].from + w[0].span > w[1].from + 0.04);
        reach.sort_by(f32::total_cmp);
        let Some(&outer) = reach.get(reach.len() / 2) else {
            continue;
        };
        if wedges.len() < 3 || lapped || (whole - TAU).abs() > 0.03 * TAU || outer < 14.0 {
            continue;
        }
        out.push(Round {
            x: *x,
            y: *y,
            outer,
            inner: 0.0,
            wedges,
            tilt: 1.0,
            loose: true,
        });
    }
    out
}

/// Pies drawn with depth or stretched: a circle pressed flat. The wedges meet
/// in one point, and their other points lie on one ellipse around it.
fn tilted(outlines: &[Outline<'_>], hubs: &[((f32, f32), Vec<usize>)], reach: f32) -> Vec<Round> {
    let mut out: Vec<Round> = Vec::new();
    for ((x, y), own) in hubs {
        let (x, y) = (*x, *y);
        if out.iter().any(|r| r.frame().holds(x, y))
            || own.iter().map(|&i| outlines[i].dots.len()).sum::<usize>() < 12
        {
            continue;
        }
        // The ellipse a dx^2 + b dy^2 = 1 through the points. Walls below the
        // face meet the centre as well; their points are left out.
        let (mut a, mut b) = (0f64, 0f64);
        let off = |dots: &[Dot], a: f64, b: f64| {
            let far = dots.iter().filter_map(|d| {
                let (dx, dy) = (f64::from(d.x - x), f64::from(d.y - y));
                (dx.hypot(dy) > 2.0).then(|| ((a * dx * dx + b * dy * dy).sqrt() - 1.0).abs())
            });
            far.fold(0.0, f64::max)
        };
        let mut own = own.clone();
        for slack in [f64::MAX, 0.3, 0.1] {
            if slack < 1.0 {
                own.retain(|&i| off(outlines[i].dots, a, b) < slack);
            }
            let (mut xx, mut xy, mut yy, mut sx, mut sy) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for d in own.iter().flat_map(|&i| outlines[i].dots) {
                let (dx, dy) = (f64::from(d.x - x), f64::from(d.y - y));
                if dx.hypot(dy) > 2.0 {
                    let (p, q) = (dx * dx, dy * dy);
                    (xx, xy, yy) = (xx + p * p, xy + p * q, yy + q * q);
                    (sx, sy) = (sx + p, sy + q);
                }
            }
            let whole = xx * yy - xy * xy;
            (a, b) = ((sx * yy - sy * xy) / whole, (sy * xx - sx * xy) / whole);
        }
        own.retain(|&i| off(outlines[i].dots, a, b) < 0.04);
        if !(a > 0.0 && b > 0.0) || own.len() < 2 {
            continue;
        }
        let tilt = (b / a).sqrt();
        if !(0.4..4.0).contains(&tilt) || (0.985..1.015).contains(&tilt) {
            continue;
        }
        let tilt = tilt as f32;
        let dots: Vec<Vec<Dot>> = own
            .iter()
            .map(|&i| {
                let mut dots = outlines[i].dots.to_vec();
                for dot in &mut dots {
                    dot.y = y + (dot.y - y) * tilt;
                }
                dots
            })
            .collect();
        let raised: Vec<Outline<'_>> = own
            .iter()
            .zip(&dots)
            .map(|(&i, dots)| Outline {
                dots,
                ..outlines[i].clone()
            })
            .collect();
        for mut round in circles(&raised, reach).0 {
            if (round.x - x).hypot(round.y - y) < 0.1 * round.outer {
                round.y = y + (round.y - y) / tilt;
                round.tilt = tilt;
                out.push(round);
            }
        }
    }
    out
}

/// Pies seen from above, and the outlines they are made of.
fn circles(outlines: &[Outline<'_>], reach: f32) -> (Vec<Round>, Vec<bool>) {
    // Circles that arcs lie on, weighted by the angle they cover.
    let mut circles: Vec<(f32, f32, f32, f32)> = Vec::new();
    for outline in outlines {
        for (x, y, r, span) in arcs(outline.dots, outline.closed) {
            let r = r + outline.pen / 2.0;
            if r < 14.0 || span < 0.12 || r > reach {
                continue;
            }
            // The centre of a short arc is uncertain.
            let slack = (0.02 * r / span.min(1.0)).max(0.6);
            match circles.iter_mut().find(|c| {
                (c.0 - x).abs() < slack && (c.1 - y).abs() < slack && (c.2 - r).abs() < slack
            }) {
                Some(c) => {
                    let whole = c.3 + span;
                    let mix = |a: f32, b: f32| (a * c.3 + b * span) / whole;
                    *c = (mix(c.0, x), mix(c.1, y), mix(c.2, r), whole);
                }
                None => circles.push((x, y, r, span)),
            }
            if circles.len() > 400 {
                return (Vec::new(), vec![false; outlines.len()]);
            }
        }
    }
    circles.sort_by(|a, b| b.2.total_cmp(&a.2));
    let mut out: Vec<Round> = Vec::new();
    let mut used = vec![false; outlines.len()];
    for (x, y, outer, weight) in circles {
        if weight < 1.0 {
            continue;
        }
        let mut found: Vec<(usize, f32, f32, f32)> = Vec::new();
        for (i, outline) in outlines.iter().enumerate() {
            if used[i] {
                continue;
            }
            if let Some((from, span, inner)) = wedge(outline, x, y, outer) {
                found.push((i, from, span, inner));
            }
        }
        let mut wedges: Vec<Wedge> = Vec::new();
        let mut inner = 0f32;
        let mut ground: Option<Wedge> = None;
        for &(i, from, span, hole) in &found {
            let o = &outlines[i];
            let own = Wedge {
                from,
                span,
                ink: o.ink,
                shape: o.shape,
            };
            if span > 0.995 * TAU {
                if !white(o.ink) || hole > 0.0 {
                    ground = Some(own);
                    inner = inner.max(hole);
                }
                continue;
            }
            inner = inner.max(hole);
            // Painted twice, or a shadow under it.
            match wedges.iter_mut().find(|w| {
                let off = (w.from - from).rem_euclid(TAU);
                off.min(TAU - off) < 0.02 && (w.span - span).abs() < 0.02
            }) {
                // A white edge is not the colour of the wedge.
                Some(w) if white(own.ink) => w.shape = w.shape.max(own.shape),
                Some(w) => *w = own,
                None => wedges.push(own),
            }
        }
        if wedges.is_empty() {
            continue;
        }
        wedges.sort_by(|a, b| a.from.total_cmp(&b.from));
        cover(&mut wedges);
        let whole: f32 = wedges.iter().map(|w| w.span).sum();
        if let Some(ground) = ground
            && whole < 0.985 * TAU
        {
            // The rest of the disc behind the wedges.
            let mut gaps: Vec<(f32, f32)> = Vec::new();
            for i in 0..wedges.len() {
                let end = wedges[i].from + wedges[i].span;
                let next = if i + 1 < wedges.len() {
                    wedges[i + 1].from
                } else {
                    wedges[0].from + TAU
                };
                if next - end > 0.01 {
                    gaps.push((end, next - end));
                }
            }
            if gaps.len() == 1 {
                wedges.push(Wedge {
                    from: gaps[0].0.rem_euclid(TAU),
                    span: gaps[0].1,
                    ink: ground.ink,
                    shape: ground.shape,
                });
                wedges.sort_by(|a, b| a.from.total_cmp(&b.from));
            }
        }
        let whole: f32 = wedges.iter().map(|w| w.span).sum();
        // White lines between the wedges take a little of the angle.
        let full = (whole - TAU).abs() < 0.035 * TAU;
        let half = (whole - TAU / 2.0).abs() < 0.02 * TAU && wedges.len() > 1;
        if !(full || half) || wedges.len() < 2 && inner == 0.0 {
            continue;
        }
        let overlap = wedges
            .windows(2)
            .any(|w| w[0].from + w[0].span > w[1].from + 0.03);
        if overlap {
            continue;
        }
        for (i, ..) in &found {
            used[*i] = true;
        }
        for w in &mut wedges {
            w.span *= TAU * if full { 1.0 } else { 0.5 } / whole;
        }
        out.push(Round {
            x,
            y,
            outer,
            inner,
            wedges,
            tilt: 1.0,
            loose: false,
        });
    }
    (out, used)
}

/// Wedges that are pulled apart, each around a point of its own.
fn pulled(outlines: &[Outline<'_>], used: &[bool]) -> Vec<Round> {
    struct Piece {
        x: f32,
        y: f32,
        r: f32,
        wedge: Wedge,
    }
    let mut pieces: Vec<Piece> = Vec::new();
    for (outline, _) in outlines.iter().zip(used).filter(|(_, used)| !**used) {
        if outline.pen > 0.0 || white(outline.ink) {
            continue;
        }
        let arc = arcs(outline.dots, outline.closed)
            .into_iter()
            .max_by(|a, b| (a.2 * a.3).total_cmp(&(b.2 * b.3)));
        let Some((x, y, r, span)) = arc.filter(|a| a.2 >= 14.0 && a.3 > 0.1) else {
            continue;
        };
        let tip = outline
            .dots
            .iter()
            .any(|d| d.node && (d.x - x).hypot(d.y - y) < 0.06 * r);
        if !tip {
            continue;
        }
        let Some((from, span, _)) = wedge(outline, x, y, r).filter(|w| (w.1 - span).abs() < 0.3)
        else {
            continue;
        };
        // Of a wedge painted twice, the later one is seen.
        pieces.retain(|p| {
            (p.x - x).hypot(p.y - y) > 0.6
                || (p.wedge.from - from).abs() + (p.wedge.span - span).abs() > 0.05
        });
        let wedge = Wedge {
            from,
            span,
            ink: outline.ink,
            shape: outline.shape,
        };
        pieces.push(Piece { x, y, r, wedge });
        if pieces.len() > 400 {
            return Vec::new();
        }
    }
    let mut out = Vec::new();
    while let Some(first) = pieces.pop() {
        let mut group = vec![first];
        let mut rest = Vec::new();
        for piece in pieces {
            let near = |o: &Piece| {
                (o.x - piece.x).hypot(o.y - piece.y) < 0.25 * o.r
                    && (o.r - piece.r).abs() < 0.05 * o.r
            };
            if near(&group[0]) {
                group.push(piece);
            } else {
                rest.push(piece);
            }
        }
        pieces = rest;
        let whole: f32 = group.iter().map(|p| p.wedge.span).sum();
        if group.len() < 2 || (whole - TAU).abs() > 0.035 * TAU {
            continue;
        }
        group.sort_by(|a, b| a.wedge.from.total_cmp(&b.wedge.from));
        let lap = group
            .windows(2)
            .any(|w| w[0].wedge.from + w[0].wedge.span > w[1].wedge.from + 0.08);
        if lap {
            continue;
        }
        let count = group.len() as f32;
        let mean = |of: fn(&Piece) -> f32| group.iter().map(of).sum::<f32>() / count;
        let (x, y, r) = (mean(|p| p.x), mean(|p| p.y), mean(|p| p.r));
        let far = |p: &Piece| (p.x - x).hypot(p.y - y);
        let outer = r + group.iter().map(far).fold(0.0, f32::max);
        for piece in &mut group {
            piece.wedge.span *= TAU / whole;
        }
        out.push(Round {
            x,
            y,
            outer,
            inner: 0.0,
            wedges: group.into_iter().map(|p| p.wedge).collect(),
            tilt: 1.0,
            loose: false,
        });
    }
    out
}

/// Lines of text standing close to each other.
struct Note {
    phrases: Vec<usize>,
    frame: Frame,
    number: Option<usize>,
}

fn notes(view: &View<'_>, round: &Round, free: &[bool], open: &[bool]) -> Vec<Note> {
    let reach = round.frame().grow((0.9 * round.outer).max(50.0));
    let numbers: Vec<Option<usize>> = (0..view.phrases.len())
        .map(|p| {
            let own: Vec<usize> = (0..view.numbers.len())
                .filter(|&n| view.numbers[n].phrase == p && open[n])
                .collect();
            // A share is written with its sign; of several numbers it is meant.
            own.iter()
                .copied()
                .find(|&n| view.numbers[n].text.contains('%'))
                .or(match own[..] {
                    [one] => Some(one),
                    _ => own.last().copied(),
                })
        })
        .collect();
    let mut order: Vec<usize> = (0..view.phrases.len())
        .filter(|&p| {
            let phrase = &view.phrases[p];
            free[p]
                && phrase.upright()
                && reach.contains(&phrase.frame)
                && phrase.text.chars().count() < 60
        })
        .collect();
    order.sort_by(|&a, &b| view.phrases[a].mid.total_cmp(&view.phrases[b].mid));
    let alone = |p: usize| num::read(&view.phrases[p].text).is_some();
    let mut out: Vec<Note> = Vec::new();
    for p in order {
        let phrase = &view.phrases[p];
        let home = out.iter_mut().find(|n| {
            let last = &view.phrases[n.phrases[n.phrases.len() - 1]];
            let step = phrase.mid - last.mid;
            // A word that is broken at a hyphen covers two lines.
            let below = phrase.frame.y0 - last.frame.y1;
            let near = step > 0.5 * phrase.size && step < 1.45 * phrase.size.max(last.size)
                || last.frame.h() > 1.6 * last.size
                    && (-0.35 * last.size..0.6 * last.size).contains(&below);
            let lined = (phrase.frame.x0 - last.frame.x0).abs() < 1.5
                || (phrase.frame.x1 - last.frame.x1).abs() < 1.5
                || (phrase.frame.cx() - last.frame.cx()).abs() < 2.5
                || alone(p)
                    && phrase.frame.x0 > last.frame.x0 - 2.0
                    && phrase.frame.x1 < last.frame.x1 + 2.0;
            // A number closes its note, unless it stood first.
            let first = n.phrases[0];
            let leads = || {
                let word = n.number.and_then(|i| view.numbers[i].words.first());
                word == view.phrases[first].words.first()
            };
            let even = (phrase.size - last.size).abs() < 0.1 * last.size;
            let shut = n.number.is_some()
                && !(numbers[p].is_none()
                    && leads()
                    && (n.phrases.len() == 1 && alone(first) || n.phrases.len() < 5 && even));
            near && lined && !shut
        });
        match home {
            Some(n) => {
                n.phrases.push(p);
                n.frame = n.frame.union(&phrase.frame);
                n.number = n.number.or(numbers[p]);
            }
            None => out.push(Note {
                phrases: vec![p],
                frame: phrase.frame,
                number: numbers[p],
            }),
        }
    }
    out
}

/// How far a direction lies outside a wedge, in radians.
fn off(wedge: &Wedge, angle: f32) -> f32 {
    let t = (angle - wedge.from).rem_euclid(TAU);
    if t <= wedge.span {
        0.0
    } else {
        (t - wedge.span).min(TAU - t)
    }
}

/// Reads the pies of a page. `free` marks phrases, `open` numbers that nothing
/// else uses.
pub fn find(view: &View<'_>, free: &[bool], open: &[bool]) -> Vec<Plot> {
    let rounds = rounds(view.scene);
    let mut out = Vec::new();
    for (index, round) in rounds.iter().enumerate() {
        // Text nearer to another circle belongs there.
        let mut own = free.to_vec();
        for (p, phrase) in view.phrases.iter().enumerate() {
            let (x, y) = (phrase.frame.cx(), phrase.frame.cy());
            let mine = round.far(x, y) - round.outer;
            own[p] &= rounds
                .iter()
                .enumerate()
                .all(|(i, r)| i == index || r.far(x, y) - r.outer > mine);
        }
        if let Some(found) = read(view, round, &own, open) {
            out.push(found);
        }
    }
    out
}

fn read(view: &View<'_>, round: &Round, free: &[bool], open: &[bool]) -> Option<Plot> {
    let wedges = &round.wedges;
    let share = |w: &Wedge| f64::from(w.span / wedges.iter().map(|w| w.span).sum::<f32>());
    let notes = notes(view, round, free, open);
    // What the whole stands for: 100, or the sum behind the printed numbers.
    let mut wholes: Vec<f64> = vec![100.0];
    for note in &notes {
        let Some(n) = note.number else { continue };
        let Some(num) = view.numbers[n].nums.first() else {
            continue;
        };
        let at = round.angle(note.frame.cx(), note.frame.cy());
        for w in wedges
            .iter()
            .filter(|w| off(w, at) < 0.25 && share(w) > 0.04)
        {
            wholes.push(num.value / share(w));
        }
    }
    struct Match {
        cost: f32,
        wedge: usize,
        note: usize,
        number: usize,
        value: f64,
        decimals: u8,
    }
    let pair = |whole: f64| -> Vec<(usize, usize, usize, f64, u8)> {
        let mut all: Vec<Match> = Vec::new();
        for (j, note) in notes.iter().enumerate() {
            let Some(n) = note.number else { continue };
            for num in &view.numbers[n].nums {
                let unit = 10f64.powi(-i32::from(num.decimals));
                let f = &view.numbers[n].frame;
                let at = round.angle(f.cx(), f.cy());
                for (i, w) in wedges.iter().enumerate() {
                    let miss = (num.value - whole * share(w)).abs();
                    // Depth is often drawn with a perspective.
                    let slack = if round.vague() { 0.025 } else { 0.006 };
                    if miss > 0.55 * unit + slack * whole {
                        continue;
                    }
                    let turn = off(w, at);
                    if turn > 0.9 {
                        continue;
                    }
                    let reach = (round.far(f.cx(), f.cy()) - round.outer).max(0.0) / round.outer;
                    all.push(Match {
                        cost: turn + 0.25 * reach + (miss / whole) as f32 * 4.0,
                        wedge: i,
                        note: j,
                        number: n,
                        value: num.value,
                        decimals: num.decimals,
                    });
                }
            }
        }
        all.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        let mut out: Vec<(usize, usize, usize, f64, u8)> = Vec::new();
        for m in all {
            if out.iter().all(|(w, n, ..)| *w != m.wedge && *n != m.note) {
                out.push((m.wedge, m.note, m.number, m.value, m.decimals));
            }
        }
        out
    };
    let mut best: Vec<(usize, usize, usize, f64, u8)> = Vec::new();
    for (i, whole) in wholes.iter().enumerate() {
        if *whole <= 0.0 {
            continue;
        }
        let pairs = pair(*whole);
        // One number always fits a sum worked out from it.
        if pairs.len() > best.len() && (i == 0 || pairs.len() > 1) {
            best = pairs;
        }
    }
    let mut busy = vec![false; notes.len()];
    let mut names: Vec<Option<Name>> = vec![None; wedges.len()];
    let mut hits: Vec<Option<Hit>> = vec![None; wedges.len()];
    for &(w, note, number, value, decimals) in &best {
        hits[w] = Some(Hit {
            number,
            value,
            decimals,
            firm: true,
        });
        busy[note] = true;
        names[w] = name(view, &notes[note], number);
    }
    // A legend that knows the colours. A shade that is a little off belongs to
    // the entry that is much closer than all others beside the pie.
    let shade = |ink: Ink| {
        let mut near: Vec<(u32, &Entry)> = view
            .entries
            .iter()
            .filter(|e| {
                let (x, y) = round.frame().gap(&e.frame);
                x + y < 2.0 * round.outer
            })
            .filter_map(|e| Some((e.inks.iter().map(|i| apart(*i, ink)).min()?, e)))
            .collect();
        near.sort_by_key(|(far, _)| *far);
        let next = near.get(1).map_or(u32::MAX, |n| n.0);
        near.first()
            .filter(|(far, _)| *far <= 60 && next > 3 * far)
            .map(|(_, e)| *e)
    };
    let entry = |ink: Ink| {
        view.entries
            .iter()
            .filter(|e| e.inks.iter().any(|i| apart(*i, ink) < 12))
            .min_by(|a, b| {
                let far = |f: &Frame| {
                    let (x, y) = round.frame().gap(f);
                    x + y
                };
                far(&a.frame).total_cmp(&far(&b.frame))
            })
            .or_else(|| shade(ink))
    };
    let mut inks: Vec<Ink> = wedges.iter().map(|w| w.ink).collect();
    inks.sort_unstable();
    inks.dedup();
    let known = wedges.iter().filter(|w| entry(w.ink).is_some()).count();
    let legend = inks.len() == wedges.len() && known * 10 >= wedges.len() * 7;
    let sequence = if legend { None } else { sequence(view, wedges) };
    if legend {
        for (i, w) in wedges.iter().enumerate() {
            if let Some(e) = entry(w.ink) {
                names[i] = Some(Name {
                    text: e.text.clone(),
                    words: e.words.clone(),
                });
            }
        }
    } else if let Some(entries) = sequence {
        for (i, e) in entries {
            names[i] = Some(Name {
                text: view.entries[e].text.clone(),
                words: view.entries[e].words.clone(),
            });
        }
    } else if names.iter().any(Option::is_none) {
        // Names outside and numbers inside the wedges.
        let few = names.iter().flatten().count() * 2 >= wedges.len();
        let mut all: Vec<(f32, usize, usize)> = Vec::new();
        for (j, note) in notes.iter().enumerate() {
            let f = &note.frame;
            let middle = round.far(f.cx(), f.cy()) < 0.5 * round.inner.max(0.1 * round.outer);
            if busy[j]
                || middle
                || note.number.is_some() && num::read(&view.phrases[note.phrases[0]].text).is_some()
            {
                continue;
            }
            // The point of the note nearest to the pie.
            let (x, y) = (round.x.clamp(f.x0, f.x1), round.y.clamp(f.y0, f.y1));
            let reach = (round.far(x, y) - round.outer).max(0.0) / round.outer;
            if reach > 0.6 {
                continue;
            }
            for (i, w) in wedges.iter().enumerate() {
                if names[i].is_none() {
                    let turn = off(w, round.angle(x, y)).min(off(w, round.angle(f.cx(), f.cy())));
                    if turn < if few { 0.35 } else { 0.7 } {
                        all.push((turn + 0.4 * reach, i, j));
                    }
                }
            }
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, w, j) in all {
            if names[w].is_none() && !busy[j] {
                busy[j] = true;
                names[w] = name(view, &notes[j], usize::MAX);
            }
        }
    }
    let named = names.iter().flatten().count();
    // A ring without any text is a decoration.
    if named == 0 || named * 2 < wedges.len() {
        return None;
    }
    let printed = hits.iter().flatten().count();
    let middle = notes
        .iter()
        .find(|n| {
            round.inner > 0.0
                && round.far(n.frame.cx(), n.frame.cy()) < 0.45 * round.inner
                && round.far(n.frame.x0, n.frame.cy()) < round.inner
        })
        .map(|n| Name {
            text: join(n.phrases.iter().map(|&p| view.phrases[p].text.clone())),
            words: n
                .phrases
                .iter()
                .flat_map(|&p| view.phrases[p].words.clone())
                .collect(),
        });
    // The first wedge begins at the top.
    let mut order: Vec<usize> = (0..wedges.len()).collect();
    let begin = |w: &Wedge| {
        let t = (w.from + 0.03).rem_euclid(TAU);
        if t < 0.06 { 0.0 } else { t }
    };
    order.sort_by(|&a, &b| begin(&wedges[a]).total_cmp(&begin(&wedges[b])));
    let grain = 100.0 / f64::from(TAU * round.outer);
    let points = order
        .iter()
        .map(|&i| {
            let w = &wedges[i];
            let (x, y) = (
                round.x + 0.7 * round.outer * w.middle().sin(),
                round.y - 0.7 * round.outer * w.middle().cos() / round.tilt,
            );
            Some(Point {
                bar: None,
                basis: crate::plot::Basis::Segment,
                value: 100.0 * share(w),
                grain,
                rod: Rod {
                    frame: Frame::new(x, y, x, y),
                    end: y,
                    start: y,
                    half: 0.0,
                    value: None,
                },
                hit: hits[i],
            })
        })
        .collect();
    // What a perspective shows cannot be measured well.
    if round.vague() && printed * 10 < wedges.len() * 7 {
        return None;
    }
    // Shares measured beside printed sums would mix two units.
    if printed > 0 && printed < wedges.len() {
        let shares = hits
            .iter()
            .zip(wedges)
            .all(|(h, w)| h.is_none_or(|h| (h.value - 100.0 * share(w)).abs() < 1.2));
        let mut explicit = false;
        for hit in hits.iter().flatten() {
            explicit |= hit.percentage(view)?;
        }
        if !shares || !explicit {
            return None;
        }
    }
    let plot = Plot {
        flip: false,
        region: round.frame(),
        scale: None,
        second: None,
        across: None,
        slots: (0..wedges.len()).map(|i| i as f32).collect(),
        pitch: 1.0,
        names: order.iter().map(|&i| names[i].clone()).collect(),
        band: Band::default(),
        side: Side::After,
        strands: vec![Strand {
            kind: Kind::Pie,
            ink: wedges[order[0]].ink,
            sample: Sample::Box,
            hollow: false,
            dashed: false,
            width: 0.0,
            second: false,
            own: None,
            share: false,
            points,
            order: wedges[0].shape,
            inks: wedges.iter().map(|w| w.ink).collect(),
            soft: false,
        }],
        base: None,
        bars: Vec::new(),
        score: 100.0,
        confidence: if printed * 10 >= wedges.len() * 7 {
            0.95
        } else {
            0.8
        },
        sampled: false,
        missed: 0,
        label: middle,
        track: false,
        total: None,
        tags: Vec::new(),
    };
    Some(plot)
}

/// Wedges and the entries of a legend in which a colour comes twice, when both
/// have the same sequence of colours.
fn sequence(view: &View<'_>, wedges: &[Wedge]) -> Option<Vec<(usize, usize)>> {
    let mut blocks: Vec<usize> = view.entries.iter().map(|e| e.block).collect();
    blocks.sort_unstable();
    blocks.dedup();
    let mut round: Vec<usize> = (0..wedges.len()).collect();
    round.sort_by(|&a, &b| wedges[a].from.total_cmp(&wedges[b].from));
    blocks.into_iter().find_map(|block| {
        let mut own: Vec<usize> = (0..view.entries.len())
            .filter(|&e| view.entries[e].block == block)
            .collect();
        // Row by row. A tolerance inside the comparison would be no order, and
        // the sort of the standard library stops on one.
        let mark = |entry: usize| &view.entries[entry].mark;
        own.sort_by(|&a, &b| mark(a).cy().total_cmp(&mark(b).cy()));
        let mut from = 0;
        while from < own.len() {
            let first = mark(own[from]);
            let lowest = first.cy() + 0.5 * first.h().max(4.0);
            let level = own[from..].partition_point(|&e| mark(e).cy() < lowest);
            let end = from + level.max(1);
            own[from..end].sort_by(|&a, &b| mark(a).x0.total_cmp(&mark(b).x0));
            from = end;
        }
        if own.len() != wedges.len() || own.len() < 3 {
            return None;
        }
        let n = own.len();
        let mut fits = Vec::new();
        for back in [false, true] {
            for shift in 0..n {
                let pairs: Vec<(usize, usize)> = (0..n)
                    .map(|i| {
                        let w = if back { n - 1 - i } else { i };
                        (round[(w + shift) % n], own[i])
                    })
                    .collect();
                let same = |(w, e): &(usize, usize)| {
                    view.entries[*e]
                        .inks
                        .iter()
                        .any(|i| apart(*i, wedges[*w].ink) < 12)
                };
                if pairs.iter().all(same) {
                    fits.push(pairs);
                }
            }
        }
        // Two ways of pairing would be a guess.
        (fits.len() == 1).then(|| fits.remove(0))
    })
}

/// The text of a note without its number.
fn name(view: &View<'_>, note: &Note, number: usize) -> Option<Name> {
    let skip: &[usize] = view.numbers.get(number).map_or(&[], |n| &n.words);
    let words: Vec<usize> = note
        .phrases
        .iter()
        .flat_map(|&p| view.phrases[p].words.iter().copied())
        .filter(|w| !skip.contains(w))
        .collect();
    let lines = note.phrases.iter().map(|&p| {
        let own: Vec<&str> = view.phrases[p]
            .words
            .iter()
            .filter(|w| !skip.contains(w))
            .map(|&w| view.scene.words[w].text.as_str())
            .collect();
        own.join(" ")
    });
    let text = join(lines.filter(|l| !l.is_empty()));
    let text = text
        .trim_end_matches([',', ':', '-', '\u{2013}', ' ', '(', '|', ';'])
        .trim_start_matches([',', ':', ')', ' ', '|', ';'])
        .to_owned();
    text.chars()
        .any(char::is_alphanumeric)
        .then_some(Name { text, words })
}

#[cfg(feature = "explain")]
pub fn explain(scene: &Scene) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for o in outlines(scene) {
        for (x, y, r, span) in arcs(o.dots, o.closed) {
            if r > 14.0 {
                let _ = writeln!(
                    out,
                    "arc {x:.2} {y:.2} r {r:.2} span {span:.2} {:?} wedge {:?}",
                    o.ink,
                    wedge(&o, x, y, r)
                );
            }
        }
    }
    for r in rounds(scene) {
        let _ = writeln!(out, "round {:.1?} wedges {}", r.frame(), r.wedges.len());
    }
    out
}
