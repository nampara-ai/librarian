//! Read the printed dividers above a run of independently located columns.

use super::{Heading, Mark, Rect};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

const MAX_WORDS: usize = 1024;
// Bound repeated scans across all six baselines and count every copy of a
// shared word in the returned paths.
const MAX_ACTIVE: usize = 256;
const MAX_RAIL_VISITS: usize = 131_072;
const MAX_SLOTS: usize = 8192;

// Compact sorted coordinates in place. Each cluster is measured from its
// first stroke, so a chain of close strokes cannot bridge two dividers.
fn cuts(points: &mut Vec<f32>, tol: f32) -> Option<()> {
    let mut start = 0;
    let mut count = 0;
    while let Some(&first) = points.get(start) {
        let mut end = start + 1;
        while points.get(end).is_some_and(|&x| x - first <= tol) {
            end += 1;
        }
        let a = *points.get((start + end - 1) / 2)?;
        let b = *points.get((start + end) / 2)?;
        *points.get_mut(count)? = a.midpoint(b);
        count += 1;
        start = end;
    }
    points.truncate(count);
    Some(())
}

// Both inputs run left to right. Separate strokes can cover successive
// centers, but a stroke ending at a center does not cover it.
fn covered(bars: &[&Rect], xs: &[f32], bottom: f32, tol: f32) -> bool {
    let mut pending = xs.iter().copied().peekable();
    for r in bars.iter().filter(|r| (r.y - bottom).abs() < tol) {
        while pending.next_if(|&x| r.x < x && x < r.x + r.w).is_some() {}
    }
    pending.next().is_none()
}

fn cells<'a>(cuts: &'a [f32], xs: &[f32]) -> Option<&'a [f32]> {
    let first = *xs.first()?;
    let start = cuts.partition_point(|&x| x <= first).checked_sub(1)?;
    let edges = cuts.get(start..=start + xs.len())?;
    edges
        .windows(2)
        .zip(xs)
        .all(|(pair, x)| matches!(pair, [l, r] if l < x && x < r))
        .then_some(edges)
}

// Half-open column ranges. At a shared left edge the parent sorts first.
type Span = (usize, Reverse<usize>);

fn span(div: &[f32], w: &Mark<'_>, xs: &[f32], tol: f32) -> Option<Span> {
    let k = div.partition_point(|&x| x <= w.x());
    let left = *div.get(k.checked_sub(1)?)?;
    let right = *div.get(k)?;
    if w.x() == left || w.left < left - tol || w.right > right + tol {
        return None;
    }
    let from = xs.partition_point(|&x| x < left);
    let to = xs.partition_point(|&x| x < right);
    if from >= to || xs.get(from) == Some(&left) || xs.get(to) == Some(&right) {
        return None;
    }
    Some((from, Reverse(to)))
}

fn paths(groups: BTreeMap<Span, Vec<u32>>, n: usize) -> Option<Vec<Vec<Vec<u32>>>> {
    let mut levels = vec![Vec::new(); n];
    let mut ends = Vec::new();
    let mut slots = MAX_SLOTS;
    for ((from, Reverse(to)), ids) in groups {
        // Retire disjoint groups. The nearest open parent must contain this one.
        while ends.last().is_some_and(|&end| end <= from) {
            ends.pop();
        }
        if ends.last().is_some_and(|&end| to > end) {
            return None;
        }
        ends.push(to);
        let columns = levels.get_mut(from..to)?;
        slots = slots.checked_sub(columns.len().checked_mul(ids.len())?)?;
        let (last, others) = columns.split_last_mut()?;
        for column in others {
            column.push(ids.clone());
        }
        last.push(ids);
    }
    Some(levels)
}

fn window<'a>(
    lines: &[Vec<Mark<'a>>],
    start: usize,
    xs: &[f32],
    low: f32,
    y: f32,
) -> Option<Vec<(usize, Mark<'a>)>> {
    let mut words = Vec::new();
    let mut seen = BTreeSet::new();
    let mut remaining = 20_000usize;
    // The ruled frame sets the horizontal limits. A gap in the heading
    // may be narrower than its text, or wider than the spacing of the amounts.
    let begin = 0;
    for (offset, line) in lines.get(begin..start)?.iter().enumerate() {
        remaining = remaining.checked_sub(line.len())?;
        for &w in line {
            if !w.y.is_finite() || !w.x().is_finite() {
                return None;
            }
            if low <= w.y && w.y <= y {
                if words.len() == MAX_WORDS
                    || w.left >= w.right
                    || !w.em.is_finite()
                    || w.em <= 0.0
                    || w.text.trim().is_empty()
                    || !seen.insert(w.id)
                {
                    return None;
                }
                words.push((begin + offset, w));
            }
        }
    }
    (words.len() >= xs.len()).then_some(words)
}

pub(super) fn read(
    lines: &[Vec<Mark<'_>>],
    rules: &[Rect],
    start: usize,
    xs: &[f32],
    em: f32,
    y: f32,
    lower: f32,
) -> Option<Heading> {
    if !(2..=64).contains(&xs.len())
        || !xs.iter().all(|x| x.is_finite())
        || !xs.is_sorted_by(|a, b| a < b)
        || !em.is_finite()
        || em <= 0.0
        || !(y - 14.0 * em).is_finite()
        || !lower.is_finite()
        || lines.len() > 1500
        || rules.len() > 20_000
    {
        return None;
    }
    let low = lower.max(y - 14.0 * em);
    let tol = 0.15 * em;
    let words = window(lines, start, xs, low, y)?;
    let mut rails = Vec::new();
    let mut bars = Vec::new();
    for r in rules {
        if r.w < 0.0 || r.h < 0.0 || !(r.x + r.w).is_finite() || !(r.y + r.h).is_finite() {
            return None;
        }
        if r.h > r.w && r.h > 0.0 {
            rails.push(r);
        }
        if r.w > em && r.h < 0.4 * em && low < r.y && r.y < y {
            bars.push(r);
        }
        if rails.len() > 1024 || bars.len() > 512 {
            return None;
        }
    }
    if bars.is_empty() || rails.len() <= xs.len() {
        return None;
    }
    rails.sort_unstable_by(|a, b| a.x.total_cmp(&b.x));
    bars.sort_unstable_by(|a, b| a.x.total_cmp(&b.x));
    let mut bottoms: Vec<_> = bars.iter().map(|r| r.y).collect();
    bottoms.sort_unstable_by(f32::total_cmp);
    cuts(&mut bottoms, tol)?;

    let mut visits = MAX_RAIL_VISITS;
    let mut div = Vec::new();
    'baseline: for bottom in bottoms.into_iter().rev().take(6) {
        if y - bottom > 6.0 * em || !covered(&bars, xs, bottom, tol) {
            continue;
        }
        let mut active: Vec<_> = rails
            .iter()
            .copied()
            .filter(|r| r.y < bottom - 0.45 * em && r.y + r.h >= bottom - tol)
            .collect();
        let mut all: Vec<_> = active.iter().map(|r| r.x).collect();
        cuts(&mut all, tol)?;
        let Some(edges) = cells(&all, xs) else {
            continue;
        };
        let left = *edges.first()?;
        let right = *edges.last()?;
        active.retain(|r| left - tol <= r.x && r.x <= right + tol);
        let top = lower.max(active.iter().map(|r| r.y).reduce(f32::min)?);
        if top >= bottom || top < y - 14.0 * em {
            continue;
        }
        if active.len() > MAX_ACTIVE {
            return None;
        }

        // A disconnected stroke can mark a real divider that ends above
        // the bottom rule. Never merge the words on either side just
        // because a second segment finished the stroke. Allow duplicate
        // ink only when a through rail covers it at the same position.
        for r in rails.iter().filter(|r| {
            r.x >= left - tol
                && r.x <= right + tol
                && r.y < bottom - tol
                && r.bottom() >= top - tol
                && r.h > 0.45 * em
        }) {
            visits = visits.checked_sub(active.len())?;
            if !active
                .iter()
                .any(|a| (a.x - r.x).abs() <= tol && a.y <= r.y + tol)
            {
                return None;
            }
        }
        let mut groups = BTreeMap::<Span, Vec<u32>>::new();
        let mut positions = BTreeSet::new();
        let mut first_line = start;
        let mut last_line = 0;
        let mut last_y = None;
        for &(i, w) in &words {
            let x = w.x();
            // An outside word that crosses into the frame beyond the same
            // tolerance as an inside word also makes the assignment ambiguous.
            if w.y < top
                || w.y > bottom
                || (x < left && w.right <= left + tol)
                || (x > right && w.left >= right - tol)
            {
                continue;
            }
            if w.y == top
                || w.y == bottom
                || x <= left
                || x >= right
                || !positions.insert((w.y.to_bits(), x.to_bits()))
            {
                return None;
            }
            // Keep the raw strokes in x order. A stroke that starts lower
            // must not influence the median of a merged cell above it.
            if last_y != Some(w.y) {
                visits = visits.checked_sub(active.len())?;
                div.clear();
                div.extend(active.iter().filter(|r| r.y < w.y).map(|r| r.x));
                cuts(&mut div, tol)?;
                last_y = Some(w.y);
            }
            let Some(key) = span(&div, &w, xs, tol) else {
                continue 'baseline;
            };
            groups.entry(key).or_default().push(w.id);
            first_line = first_line.min(i);
            last_line = last_line.max(i);
        }
        if (0..xs.len()).any(|j| !groups.contains_key(&(j, Reverse(j + 1)))) {
            continue;
        }
        return Some(Heading {
            levels: paths(groups, xs.len())?,
            edges: edges.to_vec(),
            first_line,
            last_line,
        });
    }
    None
}
