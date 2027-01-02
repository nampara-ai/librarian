//! Finds the plotting areas that belong to the numeric axes of a page.
use crate::{
    band::{self, Side},
    marks::white,
    scale::{self, Scale},
    scene::Frame,
    view::View,
};

#[derive(Debug, Clone)]
pub struct Region {
    pub frame: Frame,
    pub main: usize,
    pub other: Option<usize>,
    // Exclude these tick words locally, but leave ownership to the next panel.
    pub neighbour: Option<usize>,
    /// Grid lines, an axis line or a frame give the extent.
    pub drawn: bool,
}

/// Axes of the view, moved to their grid lines.
pub fn scales(view: &View<'_>) -> Vec<Scale> {
    let mut scales = view.scales();
    for scale in &mut scales {
        scale::settle(scale, &view.marks.segs);
    }
    ruled(view, &mut scales);
    scales.retain(|s| !s.years() && s.high() - s.low() > 1.5 * s.size);
    scales
}

/// Goes on along the grid lines beyond the labels that stand in a straight row:
/// labels set by hand are out of place, but the lines are not.
fn ruled(view: &View<'_>, scales: &mut Vec<Scale>) {
    let mut order: Vec<usize> = (0..scales.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(scales[i].ticks.len()));
    let mut gone = vec![false; scales.len()];
    for at in order {
        let scale = &scales[at];
        let drawn = scale.ticks.iter().filter(|t| t.drawn).count();
        let Some(grid) = scale.grid.filter(|_| !scale.log && drawn >= 3 && !gone[at]) else {
            continue;
        };
        let line = |y: f32| {
            view.marks.segs.iter().any(|s| {
                let f = &s.frame;
                s.flat() && (f.cy() - y).abs() < 0.6 && f.x0 < grid.0 + 2.0 && f.x1 > grid.1 - 2.0
            })
        };
        let mut added: Vec<(bool, scale::Tick, Frame)> = Vec::new();
        for first in [true, false] {
            let n = scale.ticks.len();
            let (a, b) = match first {
                true => (&scale.ticks[1], &scale.ticks[0]),
                false => (&scale.ticks[n - 2], &scale.ticks[n - 1]),
            };
            let step = b.value - a.value;
            for k in 1..40 {
                let value = b.value + f64::from(k) * step;
                let place = scale.at(value);
                let half = 0.5 * scale.pitch();
                let found = view.numbers.iter().enumerate().find(|(i, n)| {
                    n.nums
                        .iter()
                        .any(|v| (v.value - value).abs() < 1e-6 * step.abs())
                        && (n.at + scale.shift - place).abs() < half.min(1.2 * n.size)
                        && (n.size - scale.size).abs() < 0.07 * n.size
                        && n.frame.x0 < scale.lane.x1 + 0.3 * n.size
                        && n.frame.x1 > scale.lane.x0 - 0.3 * n.size
                        && !scale.ticks.iter().any(|t| t.phrase == *i)
                });
                let Some((phrase, number)) = found.filter(|_| line(place)) else {
                    break;
                };
                let tick = scale::Tick {
                    at: place,
                    value,
                    phrase,
                    drawn: true,
                };
                added.push((first, tick, number.frame));
            }
        }
        for (first, tick, frame) in added {
            for (o, other) in scales.iter().enumerate() {
                gone[o] |= o != at && other.ticks.iter().any(|t| t.phrase == tick.phrase);
            }
            let scale = &mut scales[at];
            scale.lane = scale.lane.union(&frame);
            match first {
                true => scale.ticks.insert(0, tick),
                false => scale.ticks.push(tick),
            }
        }
    }
    let mut gone = gone.into_iter();
    scales.retain(|_| !gone.next().unwrap_or(false));
}

/// How far the drawn line of the axis goes beyond its outer labels.
fn reach(view: &View<'_>, scale: &Scale) -> (f32, f32) {
    let (top, bottom) = (scale.low(), scale.high());
    let far = 1.3 * scale.pitch();
    let line = view
        .marks
        .segs
        .iter()
        .filter(|s| {
            let f = &s.frame;
            f.w() < 0.6
                && f.gap(&scale.lane).0 < 3.0 * scale.size
                && f.y0 < top + 1.5
                && f.y1 > bottom - 1.5
                && f.y0 > top - far
                && f.y1 < bottom + far
        })
        .min_by(|a, b| {
            let away = |s: &crate::marks::Seg| s.frame.gap(&scale.lane).0;
            away(a).total_cmp(&away(b))
        });
    line.map_or((top, bottom), |s| {
        (s.frame.y0.min(top), s.frame.y1.max(bottom))
    })
}

/// Stretches along the category axis where lines cross at the ticks of a scale.
fn spans(view: &View<'_>, scale: &Scale) -> Vec<(f32, f32)> {
    let ticks: Vec<f32> = scale.ticks.iter().map(|t| scale.at(t.value)).collect();
    let mut lines: Vec<(f32, f32, usize)> = Vec::new();
    for seg in &view.marks.segs {
        if seg.frame.h() > 0.6 || seg.frame.w() < 3.0 * scale.size {
            continue;
        }
        let y = seg.frame.cy();
        if let Some(i) = ticks.iter().position(|t| (t - y).abs() < 0.6) {
            lines.push((seg.frame.x0, seg.frame.x1, i));
        }
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f32, f32, Vec<usize>)> = Vec::new();
    for (x0, x1, tick) in lines {
        match out.last_mut() {
            Some((_, end, seen)) if x0 < *end - 1.0 => {
                *end = end.max(x1);
                if !seen.contains(&tick) {
                    seen.push(tick);
                }
            }
            _ => out.push((x0, x1, vec![tick])),
        }
    }
    let need = if ticks.len() <= 3 { 1 } else { 2 };
    out.retain(|(_, _, seen)| seen.len() >= need);
    out.into_iter().map(|(a, b, _)| (a, b)).collect()
}

/// A drawn rectangle that spans the axis.
fn frames(view: &View<'_>, scale: &Scale) -> Vec<(f32, f32)> {
    let (top, bottom) = (scale.low(), scale.high());
    let pitch = scale.pitch();
    // One of several bars of the same width on one line is no frame.
    let twin = |f: &Frame| {
        view.marks.bars.iter().any(|o| {
            let o = &o.frame;
            (o.y1 - f.y1).abs() < 0.3 && (o.w() - f.w()).abs() < 0.3 && f.gap(o).0 > 0.0
        })
    };
    let mut out: Vec<(f32, f32)> = view
        .marks
        .bars
        .iter()
        .filter(|b| {
            let f = &b.frame;
            f.w() > 6.0 * scale.size
                && !twin(f)
                && f.y0 < top + 1.5
                && f.y0 > top - 1.3 * pitch
                && f.y1 > bottom - 1.5
                && f.y1 < bottom + 1.3 * pitch
                && (b.hollow || !white(b.ink))
        })
        .map(|b| (b.frame.x0, b.frame.x1))
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.dedup_by(|a, b| (a.0 - b.0).abs() < 2.0);
    out
}

/// Neighbouring charts can carry the same grid at the same height. Require
/// an independent left rule, labelled grid and grounded columns on each side
/// before treating a second lane as part of the next plot. A shared zero
/// or a change of unit alone says nothing about ownership.
fn separate_panels(view: &View<'_>, scales: &[Scale], regions: &mut [Region]) {
    if view.flip || !(2..=64).contains(&regions.len()) || !regions.iter().any(|r| r.other.is_some())
    {
        return;
    }
    let marks = &view.marks;
    let lane_ticks = regions
        .iter()
        .map(|r| scales[r.main].ticks.len().min(128))
        .sum::<usize>();
    let strokes = marks.segs.len()
        + marks.traces.len()
        + marks.blobs.len()
        + marks.bars.len()
        + marks.spots.len();
    if strokes.saturating_mul(lane_ticks) > 4_000_000 {
        return;
    }
    let anchored = |r: &Region| {
        let f = r.frame;
        let axis = &scales[r.main];
        let gap = f.x0 - axis.lane.x1;
        if !r.drawn || axis.ticks.len() < 3 || gap < 0.0 || gap > 1.5 * axis.size {
            return false;
        }
        // Either panel might use a second scale in a mixed plot. Require
        // independent left-facing tick strokes and ruling on both frames.
        let inside = |b: Frame| b.x0 < f.x1 && b.x1 > f.x0 && b.y0 < f.y1 && b.y1 > f.y0;
        if !axis.exact
            || axis.ticks.len() > 128
            || marks
                .traces
                .iter()
                .any(|m| inside(m.frame) && !white(m.ink))
            || marks.spots.iter().any(|m| inside(m.frame) && !white(m.ink))
            || marks.blobs.iter().any(|m| inside(m.frame) && !white(m.ink))
        {
            return false;
        }
        let mut left = false;
        let mut paired = vec![(false, false); axis.ticks.len()];
        for seg in &marks.segs {
            let b = seg.frame;
            if white(seg.ink)
                || b.y1 < f.y0 - 1.0
                || b.y0 > f.y1 + 1.0
                || b.x1 < f.x0 - 1.5 * axis.size
                || b.x0 > f.x1 + 1.5
            {
                continue;
            }
            if !seg.flat() {
                if b.w() < 0.6
                    && (b.cx() - f.x0).abs() < 1.5
                    && (b.y0 - f.y0).abs() < 1.5
                    && (b.y1 - f.y1).abs() < 1.5
                {
                    left = true;
                } else if b.y1 > f.y0 + 1.5 && b.y0 < f.y1 - 1.5 {
                    return false;
                }
                continue;
            }
            let grid = (b.x0 - f.x0).abs() < 1.5 && (b.x1 - f.x1).abs() < 1.5;
            let tick = (b.x1 - f.x0).abs() < 0.6 && b.x0 < f.x0 && b.x0 > axis.lane.x1;
            // Inward or outward ticks on the right, stepped lines and
            // grids continuing into the gutter all block reassignment.
            if !grid && !tick {
                return false;
            }
            if let Some(idx) = axis
                .ticks
                .iter()
                .position(|t| (b.cy() - axis.at(t.value)).abs() < 0.6)
            {
                paired[idx].0 |= grid;
                paired[idx].1 |= tick;
            }
        }
        if !left || paired.iter().filter(|p| p.0 && p.1).count() < 3 {
            return false;
        }
        let mut columns = view.marks.bars.iter().filter(|bar| {
            let b = bar.frame;
            b.x0 > f.x0
                && b.x1 < f.x1
                && b.y0 >= f.y0 - 1.0
                && b.h() > 1.0
                && (b.y1 - f.y1).abs() < 1.0
                && !bar.hollow
                && !white(bar.ink)
        });
        columns
            .next()
            .is_some_and(|a| columns.any(|b| a.frame.gap(&b.frame).0 > 1.0))
    };
    let anchored: Vec<bool> = regions.iter().map(anchored).collect();
    for i in 0..regions.len() {
        let here = &regions[i];
        let Some(other) = here.other else { continue };
        let axis = &scales[other];
        let f = here.frame;
        let away = axis.lane.x0 - f.x1;
        if !anchored[i]
            || away < axis.size
            || scales.iter().enumerate().any(|(k, s)| {
                k != other
                    && k != here.main
                    && s.lane.cx() > f.cx()
                    && f.gap(&s.lane).0 < 5.0 * s.size
                    && s.low() < f.y1
                    && s.high() > f.y0
            })
        {
            continue;
        }
        let mut siblings = regions.iter().enumerate().filter(|(j, r)| {
            anchored[*j]
                && r.main == other
                && r.other.is_none()
                && (r.frame.y0 - f.y0).abs() < 1.5
                && (r.frame.y1 - f.y1).abs() < 1.5
                && 2.0 * (r.frame.x0 - axis.lane.x1).max(f.x0 - scales[here.main].lane.x1) < away
        });
        if siblings.next().is_some() && siblings.next().is_none() {
            let r = &mut regions[i];
            r.neighbour = r.other.take();
        }
    }
}

pub fn find(view: &View<'_>, scales: &[Scale]) -> Vec<Region> {
    // For each stretch, the axis whose labels stand nearest to it.
    let mut claims: Vec<(Region, f32)> = Vec::new();
    for (index, scale) in scales.iter().enumerate() {
        let (top, bottom) = reach(view, scale);
        let mut drawn = spans(view, scale);
        if drawn.is_empty() {
            drawn = frames(view, scale);
        }
        let lane = scale.lane;
        for (x0, x1) in &drawn {
            let frame = Frame::new(*x0, top, *x1, bottom);
            let away = frame.gap(&lane).0;
            claims.push((
                Region {
                    frame,
                    main: index,
                    other: None,
                    neighbour: None,
                    drawn: true,
                },
                away,
            ));
        }
        if drawn.is_empty() {
            // Up to the next axis on either side.
            let page = view.page();
            let beside = |other: &Scale| {
                other.low() < bottom && other.high() > top && !std::ptr::eq(other, scale)
            };
            let right = scales
                .iter()
                .filter(|o| beside(o) && o.lane.x0 > lane.x1)
                .map(|o| o.lane.x0)
                .fold(page.x1, f32::min);
            let left = scales
                .iter()
                .filter(|o| beside(o) && o.lane.x1 < lane.x0)
                .map(|o| o.lane.x1)
                .fold(page.x0, f32::max);
            for (x0, x1) in [(lane.x1, right), (left, lane.x0)] {
                if x1 - x0 > 3.0 * scale.size {
                    claims.push((
                        Region {
                            frame: Frame::new(x0, top, x1, bottom),
                            main: index,
                            other: None,
                            neighbour: None,
                            drawn: false,
                        },
                        0.0,
                    ));
                }
            }
        }
    }
    let mut out: Vec<Region> = Vec::new();
    claims.sort_by(|a, b| {
        b.0.drawn
            .cmp(&a.0.drawn)
            .then((scales[b.0.main].ticks.len().min(3)).cmp(&scales[a.0.main].ticks.len().min(3)))
            .then(a.1.total_cmp(&b.1))
    });
    for (mut region, away) in claims {
        let same = out.iter().position(|o| {
            let shared = o.frame.meet(&region.frame);
            shared.w() > 0.6 * region.frame.w().min(o.frame.w())
                && shared.h() > 0.5 * region.frame.h().min(o.frame.h())
        });
        if let Some(at) = same {
            // The labels on the other side give a second axis.
            let first = &mut out[at];
            let (a, b) = (&scales[first.main].lane, &scales[region.main].lane);
            let sides = (a.cx() - first.frame.cx()) * (b.cx() - first.frame.cx()) < 0.0;
            if sides
                && first.other.is_none()
                && first.main != region.main
                && first.frame.gap(b).0 < 5.0 * scales[region.main].size
            {
                first.other = Some(region.main);
            }
            continue;
        }
        if !region.drawn && away > 0.0 {
            continue;
        }
        // A second axis without lines of its own.
        let main = &scales[region.main];
        region.other = scales
            .iter()
            .enumerate()
            .filter(|(i, o)| {
                *i != region.main
                    && o.low() < region.frame.y1
                    && o.high() > region.frame.y0
                    && (o.high().min(region.frame.y1) - o.low().max(region.frame.y0))
                        > 0.5 * region.frame.h().max(o.high() - o.low())
                    && region.frame.gap(&o.lane).0 < 3.0 * o.size
                    && (o.lane.cx() - region.frame.cx()) * (main.lane.cx() - region.frame.cx())
                        < 0.0
            })
            .map(|(i, _)| i)
            .next()
            .filter(|_| region.drawn);
        out.push(region);
    }
    // The axis on the left or at the foot is the main one.
    for region in &mut out {
        let Some(other) = region.other else { continue };
        let (a, b) = (scales[region.main].lane.cx(), scales[other].lane.cx());
        if (b < a) != view.flip {
            region.other = Some(region.main);
            region.main = other;
        }
    }
    separate_panels(view, scales, &mut out);
    out
}

/// Cuts a plotting area where the labels of the categories begin anew: charts
/// side by side that share one numeric axis.
pub fn panels(view: &View<'_>, scales: &[Scale], regions: Vec<Region>) -> Vec<Region> {
    if view.flip {
        return regions;
    }
    let mut taken = vec![false; view.phrases.len()];
    for scale in scales {
        for tick in &scale.ticks {
            taken[view.numbers[tick.phrase].phrase] = true;
        }
    }
    let mut out = Vec::new();
    for region in regions {
        let rows = band::rows(view, &region.frame, Side::After, &taken, 40.0);
        let cuts = rows.first().map(restarts).unwrap_or_default();
        // A line that runs through shows that it is one chart.
        let through = |x: f32| {
            view.marks.segs.iter().any(|s| {
                s.flat()
                    && s.frame.x0 < x - 2.0
                    && s.frame.x1 > x + 2.0
                    && s.frame.cy() > region.frame.y0 - 2.0
                    && s.frame.cy() < region.frame.y1 + 2.0
            })
        };
        if cuts.is_empty() || cuts.iter().any(|x| through(*x)) {
            out.push(region);
            continue;
        }
        let mut from = region.frame.x0;
        for to in cuts.into_iter().chain([region.frame.x1]) {
            let mut part = region.clone();
            part.frame.x0 = from;
            part.frame.x1 = to;
            out.push(part);
            from = to;
        }
    }
    out
}

fn restarts(row: &band::Row) -> Vec<f32> {
    let steps: Vec<Option<i64>> = row
        .items
        .iter()
        .map(|i| crate::calendar::read(&i.text).map(|(_, n)| n))
        .collect();
    let first = row
        .items
        .first()
        .map(|i| i.text.as_str())
        .unwrap_or_default();
    let mut starts = vec![0];
    for i in 1..row.items.len() {
        let anew = match (steps[i - 1], steps[i]) {
            (Some(a), Some(b)) => b <= a,
            _ => row.items[i].text == first,
        };
        if anew {
            starts.push(i);
        }
    }
    if starts.len() < 2 {
        return Vec::new();
    }
    starts.push(row.items.len());
    let gap = |i: usize| row.items[i].at - row.items[i - 1].at;
    let mut inner: Vec<f32> = Vec::new();
    for w in starts.windows(2) {
        if w[1] - w[0] < 2 {
            return Vec::new();
        }
        inner.extend((w[0] + 1..w[1]).map(gap));
    }
    inner.sort_by(f32::total_cmp);
    let step = inner[inner.len() / 2];
    // Quarters under years begin anew without a break.
    let breaks = starts[1..starts.len() - 1]
        .iter()
        .all(|&i| (gap(i) - step).abs() > 0.25 * step);
    if !breaks {
        return Vec::new();
    }
    starts[1..starts.len() - 1]
        .iter()
        .map(|&i| {
            let (a, b) = (&row.items[i - 1], &row.items[i]);
            (a.frame.x1 + b.frame.x0) / 2.0
        })
        .collect()
}
