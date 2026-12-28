//! Pies and rings: wedges around a common centre whose angles are the values.
use crate::{
    band::{Band, Name, Side},
    chart::Kind,
    legend::Sample,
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
}

impl Round {
    fn frame(&self) -> Frame {
        Frame::new(
            self.x - self.outer,
            self.y - self.outer,
            self.x + self.outer,
            self.y + self.outer,
        )
    }
    fn far(&self, x: f32, y: f32) -> f32 {
        ((x - self.x).powi(2) + (y - self.y).powi(2)).sqrt()
    }
    fn angle(&self, x: f32, y: f32) -> f32 {
        // Clockwise from the top; y grows downwards.
        (x - self.x).atan2(self.y - y).rem_euclid(TAU)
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
    for (from, to) in spans {
        if to - from < 3 {
            continue;
        }
        let at = |i: usize| (dots[i % count].x, dots[i % count].y);
        let Some((x, y, r)) = circle(at(from), at((from + to) / 2), at(to)) else {
            continue;
        };
        if !(4.0..2000.0).contains(&r) {
            continue;
        }
        let even = (from..=to).all(|i| {
            let (px, py) = at(i);
            (((px - x).powi(2) + (py - y).powi(2)).sqrt() - r).abs() < 0.012 * r + 0.08
        });
        if !even {
            continue;
        }
        let (a, b) = (at(from), at(to));
        let chord = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
        out.push((x, y, r, 2.0 * (chord / 2.0 / r).clamp(0.0, 1.0).asin()));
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

fn rounds(scene: &Scene) -> Vec<Round> {
    let outlines = outlines(scene);
    // Circles that arcs lie on, weighted by the angle they cover.
    let mut circles: Vec<(f32, f32, f32, f32)> = Vec::new();
    for outline in &outlines {
        for (x, y, r, span) in arcs(outline.dots, outline.closed) {
            let r = r + outline.pen / 2.0;
            if r < 14.0 || span < 0.12 || r > scene.width.max(scene.height) {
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
                return Vec::new();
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
                Some(w) => *w = own,
                None => wedges.push(own),
            }
        }
        if wedges.is_empty() {
            continue;
        }
        wedges.sort_by(|a, b| a.from.total_cmp(&b.from));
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
            let near = step > 0.5 * phrase.size && step < 1.45 * phrase.size.max(last.size);
            let lined = (phrase.frame.x0 - last.frame.x0).abs() < 1.5
                || (phrase.frame.x1 - last.frame.x1).abs() < 1.5
                || (phrase.frame.cx() - last.frame.cx()).abs() < 2.5
                || alone(p)
                    && phrase.frame.x0 > last.frame.x0 - 2.0
                    && phrase.frame.x1 < last.frame.x1 + 2.0;
            // A number closes its note, unless it stood first.
            let shut = n.number.is_some()
                && !(n.phrases.len() == 1 && alone(n.phrases[0]) && numbers[p].is_none());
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
                    if miss > 0.55 * unit + 0.006 * whole {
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
        });
        busy[note] = true;
        names[w] = name(view, &notes[note], number);
    }
    // A legend that knows the colours.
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
    };
    let mut inks: Vec<Ink> = wedges.iter().map(|w| w.ink).collect();
    inks.sort_unstable();
    inks.dedup();
    let known = wedges.iter().filter(|w| entry(w.ink).is_some()).count();
    let legend = inks.len() == wedges.len() && known * 10 >= wedges.len() * 7;
    if legend {
        for (i, w) in wedges.iter().enumerate() {
            if let Some(e) = entry(w.ink) {
                names[i] = Some(Name {
                    text: e.text.clone(),
                    words: e.words.clone(),
                });
            }
        }
    } else if names.iter().flatten().count() * 2 < wedges.len() {
        // Names outside and numbers inside the wedges.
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
                    if turn < 0.7 {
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
                round.y - 0.7 * round.outer * w.middle().cos(),
            );
            Some(Point {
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
    // Shares measured beside printed sums would mix two units.
    if printed > 0 && printed < wedges.len() {
        let shares = hits
            .iter()
            .zip(wedges)
            .all(|(h, w)| h.is_none_or(|h| (h.value - 100.0 * share(w)).abs() < 1.2));
        if !shares {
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
