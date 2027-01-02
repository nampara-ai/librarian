//! Leader strokes between a line and its displaced percent labels. A pair
//! of short strokes must not become a series just because the pens match.
use crate::{
    chart::Kind,
    legend::{Entry, Sample},
    plot::Plot,
    printed::Hit,
    scene::{Dot, Frame, Scene, Shape},
    view::{Number, View},
};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Lead {
    guide: usize,
    host: usize,
    point: Dot,
    target: Target,
}

// A single printed value can supply a citation. A compact group of
// adjoining labels is structural evidence only. Do not assign an
// individual value, or consume any part of the group as a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Number(usize),
    Group(usize),
}

fn solid(s: &Shape) -> Option<&[Dot]> {
    let [r] = s.runs.as_slice() else { return None };
    if r.closed
        || s.traced
        || s.sheer
        || s.fill.is_some()
        || s.stroke.is_none()
        || !s.dash.is_empty()
        || !(s.width.is_finite() && s.width > 0.0)
        || r.dots.iter().any(|d| {
            !d.node
                || !d.x.is_finite()
                || !d.y.is_finite()
                || s.clip.is_some_and(|c| !c.holds(d.x, d.y))
        })
    {
        return None;
    }
    Some(&r.dots)
}

fn single<T>(mut items: impl Iterator<Item = T>) -> Option<T> {
    let first = items.next()?;
    items.next().is_none().then_some(first)
}

fn distance(a: Dot, b: Dot) -> f32 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn label(scene: &Scene, numbers: &[Number], before: Dot, tail: Dot) -> Option<Target> {
    // Keep alternative destinations, even when their text cannot be read.
    let tip = Frame::new(tail.x, tail.y, tail.x, tail.y);
    let (word, w) = single(scene.words.iter().enumerate().filter(|(_, w)| {
        let (x, y) = w.frame.gap(&tip);
        // A nearby word fully behind the end plane cannot be its
        // destination. Keep every other word, including unreadable ones.
        let dx = tail.x - before.x;
        let dy = tail.y - before.y;
        let far_x = if dx < 0.0 { w.frame.x0 } else { w.frame.x1 };
        let far_y = if dy < 0.0 { w.frame.y0 } else { w.frame.y1 };
        // Proximity is measured in line height. A turned amount
        // can have a long vertical advance, even over several bars.
        let em = if (w.angle.abs() - 90.0).abs() <= 1.0 || (w.angle.abs() - 270.0).abs() <= 1.0 {
            w.frame.w()
        } else {
            w.frame.h()
        };
        x.hypot(y) <= 0.75 * em && dx * (far_x - tail.x) + dy * (far_y - tail.y) >= 0.0
    }))?;
    if w.frame.h() <= 0.0 || !w.size.is_finite() || w.size <= 0.0 || w.angle.abs() > 1.0 {
        return None;
    }
    // The final segment must point into the word.
    let length = distance(before, tail);
    if length <= 0.0 {
        return None;
    }
    let step = w.frame.h() / length;
    let dx = step * (tail.x - before.x);
    let dy = step * (tail.y - before.y);
    // Only accept a group that has no separate reading in the
    // ordinary number pool. Check syntax without attributing the
    // component spellings to any vertex.
    if w.text.matches('%').nth(1).is_some() {
        // Only two adjoining unsigned percentages. A dash between
        // labels can express a range, even when parsed as a minus sign.
        if w.text.len() > 96
            || w.text.matches('%').count() != 2
            || !w.text.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b',' | b'%'))
            || !w.text.split_inclusive('%').all(|part| {
                matches!(crate::scale::number(part).as_slice(), [v] if v.style.suffix=="%" && v.style.prefix.is_empty() && !v.power && !v.loose && v.value.is_finite())
            })
            || numbers.iter().any(|n| n.words.contains(&word))
        {
            return None;
        }
        // A compact group cannot certify a number. Require the outgoing
        // ray to pass through its interior within two line heights.
        let (mut near, mut far) = (0.0_f32, 2.0_f32);
        for (x, d, lo, hi) in [
            (tail.x, dx, w.frame.x0, w.frame.x1),
            (tail.y, dy, w.frame.y0, w.frame.y1),
        ] {
            if d == 0.0 {
                if x <= lo || x >= hi {
                    return None;
                }
            } else {
                let (a, b) = ((lo - x) / d, (hi - x) / d);
                near = near.max(a.min(b));
                far = far.min(a.max(b));
            }
        }
        return (far - near >= 0.5).then_some(Target::Group(word));
    }
    if !w.frame.holds(tail.x + dx, tail.y + dy) {
        return None;
    }
    let (i, n) = single(
        numbers
            .iter()
            .enumerate()
            .filter(|(_, n)| n.words.as_slice() == [word]),
    )?;
    let [v] = n.nums.as_slice() else { return None };
    (!n.turned
        && n.text == w.text
        && v.style.suffix == "%"
        && v.style.prefix.is_empty()
        && !v.loose
        && !v.power
        && v.value.is_finite())
    .then_some(Target::Number(i))
}

pub(crate) fn find(scene: &Scene, numbers: &[Number], entries: &[Entry]) -> Vec<Lead> {
    if numbers.len() < 2 || scene.shapes.len() > 6000 {
        return Vec::new();
    }
    let mut strokes = Vec::new();
    let mut nodes = Vec::new();
    let mut ends = Vec::new();
    for (i, s) in scene.shapes.iter().enumerate() {
        // marks::chained can extend a line using one run of a complex path
        // and keep just its first shape number. Count those endpoints even
        // when the path itself could never be a guide or host.
        for run in &s.runs {
            if let (Some(a), Some(b)) = (run.dots.first(), run.dots.last()) {
                if ends.len() >= 24_000 {
                    return Vec::new();
                }
                ends.extend([(i, *a), (i, *b)]);
            }
        }
        let Some(ds) = solid(s) else { continue };
        if (2..=3).contains(&ds.len()) {
            strokes.push((i, ds));
        } else if ds.len() >= 4
            && ds.windows(2).all(|w| w[1].x > w[0].x)
            && let Some(span) = Frame::around(ds.iter().map(|d| (d.x, d.y)))
            && span.h() > s.width
        {
            nodes.extend(ds.iter().map(|&d| (i, d)));
        }
    }
    // Skip crowded drawings where matching the ends would dominate reading.
    if nodes.is_empty()
        || strokes.len() < 2
        || strokes.len().saturating_mul(
            nodes.len()
                + ends.len()
                + scene.words.len()
                + numbers.len()
                + entries.len()
                + strokes.len(),
        ) > 500_000
    {
        return Vec::new();
    }
    let mut found = Vec::new();
    for (guide, ds) in strokes {
        let s = &scene.shapes[guide];
        if entries.iter().any(|e| {
            s.stroke
                .is_some_and(|ink| e.distance(ink, Sample::Line, false, s.width).is_some())
        }) {
            continue;
        }
        let a = ds[0];
        let b = ds[ds.len() - 1];
        let touch = |end| {
            nodes
                .iter()
                .copied()
                .filter(move |(_, p)| distance(*p, end) <= 0.25)
        };
        let Some(((host, point), tail)) =
            single(touch(a).map(|n| (n, b)).chain(touch(b).map(|n| (n, a))))
        else {
            continue;
        };
        let line = &scene.shapes[host];
        if line.stroke == s.stroke || line.width < 1.5 * s.width || guide <= host {
            continue;
        }
        // Veto paired stems and caps drawn as a separate stroke. A
        // single terminal stroke at a right angle may be a whisker.
        let linked = ends.iter().any(|&(i, e)| {
            i != guide
                && i != host
                && (distance(a, e) <= 0.25 || distance(b, e) <= 0.25 || distance(point, e) <= 0.25)
        });
        if linked {
            continue;
        }
        if let [a, m, b] = ds {
            let dot = (m.x - a.x) * (b.x - m.x) + (m.y - a.y) * (b.y - m.y);
            if dot <= 0.1 * distance(*m, *a) * distance(*b, *m) {
                continue;
            }
        }
        let before = if a == tail { ds[1] } else { ds[ds.len() - 2] };
        let Some(target) = label(scene, numbers, before, tail) else {
            continue;
        };
        let frame = match target {
            Target::Number(i) => numbers[i].frame,
            Target::Group(i) => scene.words[i].frame,
        };
        let length: f32 = ds.windows(2).map(|w| distance(w[0], w[1])).sum();
        if length > 8.0 * frame.h()
            || distance(a, b) < 0.75 * frame.h()
            || frame.grow(0.75 * frame.h()).holds(point.x, point.y)
        {
            continue;
        }
        found.push(Lead {
            guide,
            host,
            point,
            target,
        });
    }
    found
        .iter()
        .copied()
        .filter(|l| {
            !found.iter().any(|other| {
                other.guide != l.guide
                    && (other.target == l.target
                        || (other.host == l.host && other.point == l.point))
            })
        })
        .collect()
}

fn repeated(l: &Lead, o: &Lead, scene: &Scene) -> bool {
    let s = &scene.shapes[l.guide];
    let t = &scene.shapes[o.guide];
    let a = &s.runs[0].dots;
    let b = &t.runs[0].dots;
    let diagonal = |ds: &[Dot]| {
        ds.windows(2).any(|w| {
            (w[0].x - w[1].x).abs() >= 0.25 * distance(w[0], w[1])
                && (w[0].y - w[1].y).abs() >= 0.25 * distance(w[0], w[1])
        })
    };
    o.guide != l.guide
        && o.host == l.host
        && s.stroke == t.stroke
        && (s.width - t.width).abs() < 0.01
        && (diagonal(a) || diagonal(b))
}

/// Associate only within an independently solved plot. Do not use a leader
/// to choose a scale, change a sign or replace an existing association.
pub(crate) fn cite(
    view: &View<'_>,
    plot: &mut Plot,
    free: &mut [bool],
    pool: &[usize],
    curves: &[crate::curves::Curve],
) -> usize {
    if view.flip
        || plot.sampled
        || view.leads.len() < 2
        || plot.total.is_some()
        || !plot.tags.is_empty()
    {
        return 0;
    }
    let compatible_unit = |number: usize| {
        let values = &view.numbers[number].nums;
        !values.is_empty()
            && values
                .iter()
                .all(|v| v.style.prefix.is_empty() && matches!(v.style.suffix.as_str(), "" | "%"))
    };
    let mut candidates = Vec::new();
    for l in &view.leads {
        let word = match l.target {
            Target::Group(word) => word,
            Target::Number(i) => view.numbers[i].words[0],
        };
        if view.entries.iter().any(|e| e.words.contains(&word))
            || plot
                .names
                .iter()
                .chain(&plot.band.groups)
                .flatten()
                .any(|name| name.words.contains(&word))
        {
            continue;
        }
        let Some((strand, s)) = single(plot.strands.iter().enumerate().filter(|(_, s)| {
            s.order == l.host
                && s.kind == Kind::Line
                && !s.soft
                && !s.dashed
                && s.own.is_none()
                && !s.share
                && Some(s.ink) == view.scene.shapes[l.host].stroke
        })) else {
            continue;
        };
        let Some(axis) = (if s.second {
            plot.second.as_ref()
        } else {
            plot.scale.as_ref()
        }) else {
            continue;
        };
        let measured = axis.value(l.point.y);
        if axis.log
            || axis.ticks.len() < 3
            || axis.style.suffix != "%"
            || !axis.style.prefix.is_empty()
            || axis.unit.is_some()
            || axis.ticks.iter().any(|t| !compatible_unit(t.phrase))
            || s.points
                .iter()
                .flatten()
                .filter_map(|p| p.hit)
                .any(|h| !compatible_unit(h.number))
            || !measured.is_finite()
        {
            continue;
        }
        let Some((slot, p)) = single(
            s.points
                .iter()
                .enumerate()
                .filter_map(|(i, p)| p.as_ref().map(|p| (i, p)))
                .filter(|(_, p)| {
                    (p.rod.frame.cx() - l.point.x).abs() <= 0.1 * plot.pitch
                        && (p.rod.end - l.point.y).abs() <= 0.25
                }),
        ) else {
            continue;
        };
        if p.hit.is_some() || !p.value.is_finite() {
            continue;
        }
        match l.target {
            Target::Number(number) => {
                let n = &view.numbers[number];
                // Never turn a qualified phrase like "< 10%" into an exact value.
                if !free[number]
                    || !pool.contains(&number)
                    || view.phrases[n.phrase].words != n.words
                    || axis.ticks.iter().any(|t| t.phrase == number)
                {
                    continue;
                }
                let v = &n.nums[0];
                if [p.value, measured].into_iter().any(|value| {
                    value.signum() != v.value.signum() || (value - v.value).abs() > v.slack()
                }) {
                    continue;
                }
            }
            Target::Group(word) => {
                // The undivided word must be compatible with this
                // vertex. Do not infer which characters or which part
                // to quote. Ambiguous numerical support cannot erase a
                // different stroke from the hypothesis.
                let w = &view.scene.words[word];
                let compatible = w
                    .text
                    .split_inclusive('%')
                    .filter(|part| {
                        matches!(crate::scale::number(part).as_slice(), [v]
                        if [p.value, measured].into_iter().all(|value|
                             value.signum()==v.value.signum() && (value-v.value).abs()<=v.slack()))
                    })
                    .count();
                if compatible != 1 || !view.phrases.iter().any(|v| v.words.as_slice() == [word]) {
                    continue;
                }
            }
        }
        candidates.push((l, strand, slot));
    }
    // Remove collisions before looking for independent support. A disputed
    // slot cannot vouch for another, even if both spellings fit the axis.
    let unique: Vec<_> = candidates
        .iter()
        .copied()
        .filter(|&(l, strand, slot)| {
            !candidates
                .iter()
                .any(|&(o, other, k)| other == strand && k == slot && o.guide != l.guide)
        })
        .collect();
    let numeric: Vec<_> = unique
        .iter()
        .copied()
        .filter(|(l, _, _)| matches!(l.target, Target::Number(_)))
        .collect();
    let supported: Vec<_> = numeric
        .iter()
        .copied()
        .filter(|&(l, strand, slot)| {
            numeric
                .iter()
                .any(|&(o, other, k)| strand == other && slot != k && repeated(l, o, view.scene))
        })
        .collect();
    if supported.len() < 2 {
        return 0;
    }

    // An unreadable group cannot support even one other pointer.
    // It may only explain a stroke on an already supported host.
    let explained: Vec<_> = supported
        .iter()
        .copied()
        .chain(unique.iter().copied().filter(|&(l, strand, slot)| {
            matches!(l.target, Target::Group(_))
                && supported.iter().any(|&(o, other, k)| {
                    strand == other && slot != k && repeated(l, o, view.scene)
                })
        }))
        .collect();

    // A line assembly can lose a short but genuine piece if the join is
    // repeated without the pointers. Require positive proof for *every*
    // contributing stroke instead, before modifying a single word or point.
    let mut discard = Vec::new();
    for (i, s) in plot.strands.iter().enumerate() {
        let Some(curve) = single(
            curves
                .iter()
                .filter(|c| c.order == s.order && c.ink == s.ink),
        ) else {
            continue;
        };
        let explains = |shape| single(explained.iter().filter(|(l, _, _)| l.guide == shape));
        let Some(&(_, host, _)) = curve.sources.iter().find_map(|&id| explains(id)) else {
            continue;
        };
        if s.kind != Kind::Line
            || curve.markers
            // A group alone can never account for an entire series.
            || !supported.iter().any(|(l, _, _)| curve.sources.contains(&l.guide))
            || s.dashed
            || s.soft
            || s.own.is_some()
            || s.share
            || view.entries.iter().any(|e| {
                s.inks
                    .iter()
                    .any(|&ink| e.distance(ink, s.sample, s.dashed, s.width).is_some())
            })
            || curve
                .sources
                .iter()
                .any(|&id| explains(id).is_none_or(|&(_, owner, _)| owner != host))
            || s.points.iter().flatten().any(|p| p.hit.is_some())
        {
            return 0;
        }
        let owner = &plot.strands[host];
        if host == i || owner.second != s.second || s.points.len() != owner.points.len() {
            return 0;
        }
        for (slot, p) in s
            .points
            .iter()
            .enumerate()
            .filter_map(|(k, p)| p.as_ref().map(|p| (k, p)))
        {
            let Some(q) = &owner.points[slot] else {
                return 0;
            };
            if (p.rod.end - q.rod.end).abs() > 0.25
                || !explained
                    .iter()
                    .any(|&(l, j, k)| j == host && slot == k && curve.sources.contains(&l.guide))
            {
                return 0;
            }
        }
        discard.push(i);
    }

    // Even an uncited group cannot explain a stroke at a point
    // shared with another surviving series.
    for &(l, strand, slot) in &explained {
        if discard.contains(&strand)
            || plot.strands.iter().enumerate().any(|(i, s)| {
                i != strand
                    && !discard.contains(&i)
                    && s.points
                        .get(slot)
                        .and_then(Option::as_ref)
                        .is_some_and(|p| (p.rod.end - l.point.y).abs() <= 0.25)
            })
        {
            return 0;
        }
    }
    for (l, strand, slot) in supported {
        let p = plot.strands[strand].points[slot]
            .as_mut()
            .expect("matched line point");
        let Target::Number(number) = l.target else {
            continue;
        };
        let v = &view.numbers[number].nums[0];
        p.hit = Some(Hit {
            number,
            value: v.value,
            decimals: v.decimals,
            firm: true,
        });
        free[number] = false;
    }
    let mut removed = 0;
    for i in discard.into_iter().rev() {
        removed += plot.strands.remove(i).points.iter().flatten().count();
    }
    removed
}
