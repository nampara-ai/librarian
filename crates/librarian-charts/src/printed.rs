//! Numbers printed beside the marks. They are taken instead of the measured
//! value when both agree, and they calibrate a chart that has no axis.
use crate::{scale::Reading, scene::Frame, view::View};

/// A bar, a part of one or a point of a line that may have a printed value.
#[derive(Debug, Clone)]
pub struct Rod {
    pub frame: Frame,
    /// Coordinate along the values where the mark ends, and where it begins.
    pub end: f32,
    pub start: f32,
    /// Reach of the mark across the values, for bars set close together.
    pub half: f32,
    /// Measured value and the change of value over one point.
    pub value: Option<(f64, f64)>,
}

#[derive(Debug, Clone, Copy)]
pub struct Hit {
    pub number: usize,
    pub value: f64,
    pub decimals: u8,
    /// The number agrees with the size or place of the mark.
    pub firm: bool,
}

/// Printed numbers near a rod with their distance in text heights.
pub fn near(view: &View<'_>, rod: &Rod, free: &[bool], pool: &[usize]) -> Vec<(usize, f32)> {
    let mut out = Vec::new();
    let at = rod.frame.cx();
    for &i in pool {
        if !free[i] {
            continue;
        }
        let n = &view.numbers[i];
        let f = &n.frame;
        let across = (f.cx() - at).abs();
        if across > rod.half.max(0.55 * n.size) {
            continue;
        }
        let (low, high) = (rod.start.min(rod.end), rod.start.max(rod.end));
        let gap = (f.y0 - high).max(low - f.y1).max(0.0);
        if gap > 2.2 * n.size {
            continue;
        }
        // Beyond the end is usual, before the start is not.
        let behind = if rod.end <= rod.start {
            f.y0 >= rod.start - 0.5
        } else {
            f.y1 <= rod.start + 0.5
        };
        let miss = (gap + across * 0.5) / n.size + if behind { 1.5 } else { 0.0 };
        out.push((i, miss));
    }
    out
}

/// The printed numbers near a mark as readings of its position.
pub fn readings(
    view: &View<'_>,
    rod: &Rod,
    free: &[bool],
    pool: &[usize],
    mark: usize,
) -> Vec<Reading> {
    near(view, rod, free, pool)
        .into_iter()
        .flat_map(|(i, _)| view.numbers[i].nums.iter().map(move |num| (i, num)))
        .map(|(number, num)| Reading {
            mark,
            number,
            at: rod.end,
            value: num.value,
            slack: num.slack(),
        })
        .collect()
}

pub fn pool(view: &View<'_>, region: &Frame, free: &[bool]) -> Vec<usize> {
    let reach = region.grow(40.0);
    (0..view.numbers.len())
        .filter(|&i| free[i] && reach.touches(&view.numbers[i].frame))
        .collect()
}

/// Confirms measured values by printed ones.
pub fn confirm(
    view: &View<'_>,
    rods: &[Rod],
    free: &mut [bool],
    pool: &[usize],
) -> Vec<Option<Hit>> {
    let mut pairs: Vec<(f64, usize, Hit)> = Vec::new();
    for (r, rod) in rods.iter().enumerate() {
        let Some((value, grain)) = rod.value else {
            continue;
        };
        for (i, miss) in near(view, rod, free, pool) {
            for num in &view.numbers[i].nums {
                for number in [num.value, -num.value] {
                    if number < 0.0 && num.value > 0.0 && value >= 0.0 {
                        continue;
                    }
                    let slack = num.slack() + 1.3 * grain;
                    let off = (number - value).abs();
                    if off <= slack {
                        pairs.push((
                            off / slack + f64::from(miss) * 0.4,
                            r,
                            Hit {
                                number: i,
                                value: number,
                                decimals: num.decimals,
                                firm: true,
                            },
                        ));
                    }
                }
            }
        }
    }
    let mut out = vec![None; rods.len()];
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, r, hit) in pairs {
        if out[r].is_none() && free[hit.number] {
            free[hit.number] = false;
            out[r] = Some(hit);
        }
    }
    out
}

/// Finds the scale of bars without an axis from the numbers printed at them.
/// Returns value per point of length.
pub fn calibrate(
    view: &View<'_>,
    rods: &[Rod],
    free: &[bool],
    pool: &[usize],
) -> Option<(f64, usize)> {
    let mut choices: Vec<(usize, f64, f64, f64)> = Vec::new();
    for (r, rod) in rods.iter().enumerate() {
        let length = f64::from((rod.end - rod.start).abs());
        for (i, _) in near(view, rod, free, pool) {
            for num in &view.numbers[i].nums {
                choices.push((r, length, num.value.abs(), num.slack()));
            }
        }
    }
    let labelled: std::collections::BTreeSet<usize> = choices.iter().map(|c| c.0).collect();
    let mut best: Option<(usize, f64, f64)> = None;
    let longest = choices.iter().map(|c| c.1).fold(0.0, f64::max);
    for &(_, length, value, _) in &choices {
        if length < 0.25 * longest || length < 4.0 || value <= 0.0 {
            continue;
        }
        let slope = value / length;
        let mut hit: Vec<usize> = Vec::new();
        let mut miss = 0.0;
        for &(r, l, v, slack) in &choices {
            let off = (v - slope * l).abs();
            if off <= slack + slope * 0.9 + 0.004 * v && !hit.contains(&r) {
                hit.push(r);
                miss += off / (slope * longest);
            }
        }
        if best.is_none_or(|(n, _, m)| hit.len() > n || hit.len() == n && miss < m) {
            best = Some((hit.len(), slope, miss));
        }
    }
    let (count, slope, _) = best?;
    // Refine with all numbers that agree.
    let (mut top, mut bottom) = (0.0, 0.0);
    let mut lengths: Vec<f64> = Vec::new();
    for &(_, l, v, slack) in &choices {
        if (v - slope * l).abs() <= slack + slope * 0.9 + 0.004 * v {
            top += v * l;
            bottom += l * l;
            lengths.push(l);
        }
    }
    let low = lengths.iter().copied().fold(f64::MAX, f64::min);
    let high = lengths.iter().copied().fold(0.0, f64::max);
    let varied = high - low > 0.04 * high + 2.0;
    let enough = count >= 3 && count * 10 >= labelled.len() * 7;
    (enough && varied && bottom > 0.0).then(|| (top / bottom, count))
}

/// A straight-line function from position to value that the numbers printed at
/// the points of a line agree with. Returns base, slope and how many agree.
pub fn fit(
    view: &View<'_>,
    nodes: &[(f32, f32)],
    half: f32,
    free: &[bool],
    pool: &[usize],
) -> Option<(f64, f64, usize)> {
    if !(3..=60).contains(&nodes.len()) {
        return None;
    }
    let mut readings: Vec<Reading> = Vec::new();
    for (mark, &(x, y)) in nodes.iter().enumerate() {
        let rod = Rod {
            frame: Frame::new(x, y, x, y),
            end: y,
            start: y,
            half,
            value: None,
        };
        readings.extend(self::readings(view, &rod, free, pool, mark));
    }
    let slope_of = |a: &Reading, b: &Reading| (b.value - a.value) / f64::from(b.at - a.at);
    let agree = |base: f64, slope: f64| -> Vec<&Reading> {
        let mut out: Vec<&Reading> = Vec::new();
        for r in &readings {
            let off = (base + slope * f64::from(r.at) - r.value).abs();
            if off <= r.slack + 0.9 * slope.abs()
                && !out.iter().any(|o| o.mark == r.mark || o.number == r.number)
            {
                out.push(r);
            }
        }
        out
    };
    let mut best: Vec<&Reading> = Vec::new();
    for (i, a) in readings.iter().enumerate() {
        for b in &readings[i + 1..] {
            if a.mark == b.mark || a.number == b.number || (a.at - b.at).abs() < 3.0 {
                continue;
            }
            // Larger values stand higher.
            let slope = slope_of(a, b);
            if slope >= 0.0 {
                continue;
            }
            let hits = agree(a.value - slope * f64::from(a.at), slope);
            if hits.len() > best.len() {
                best = hits;
            }
        }
    }
    let count = best.len();
    if count < 3 || count * 10 < nodes.len() * 8 {
        return None;
    }
    let n = count as f64;
    let mx = best.iter().map(|r| f64::from(r.at)).sum::<f64>() / n;
    let my = best.iter().map(|r| r.value).sum::<f64>() / n;
    let sxx: f64 = best.iter().map(|r| (f64::from(r.at) - mx).powi(2)).sum();
    let sxy: f64 = best
        .iter()
        .map(|r| (f64::from(r.at) - mx) * (r.value - my))
        .sum();
    let slope = sxy / sxx.max(1e-9);
    let mut inks: Vec<Option<crate::scene::Ink>> =
        best.iter().map(|r| view.numbers[r.number].ink).collect();
    inks.dedup();
    let alike = inks.len() == 1;
    (slope < 0.0 && (count > 3 || alike && count == nodes.len())).then_some((
        my - slope * mx,
        slope,
        count,
    ))
}
