//! Finds the numeric axes of a page. A row or column of printed numbers is an
//! axis when the numbers are a straight-line function of their positions, or
//! their logarithms are. Grid lines and tick marks then give the exact places
//! the labels stand for.
//!
//! Everything here is written for a vertical axis. A horizontal axis is found
//! on the page mirrored on its diagonal.
use crate::{
    marks::Seg,
    num::{self, Num, Style},
    scene::Frame,
};

/// A printed number that could label an axis.
#[derive(Debug, Clone)]
pub struct Token {
    pub phrase: usize,
    pub frame: Frame,
    /// Position along the axis.
    pub at: f32,
    pub size: f32,
    pub nums: Vec<Num>,
}

#[derive(Debug, Clone)]
pub struct Tick {
    pub at: f32,
    pub value: f64,
    pub phrase: usize,
    /// Whether a line or tick mark confirms the position.
    pub drawn: bool,
}

#[derive(Debug, Clone)]
pub struct Scale {
    pub ticks: Vec<Tick>,
    pub log: bool,
    /// value = base + slope * position, or its power of ten.
    base: f64,
    slope: f64,
    /// Box of the labels.
    pub lane: Frame,
    pub size: f32,
    pub style: Style,
    pub decimals: u8,
    /// Extent of the grid lines across the axis, if there are any.
    pub grid: Option<(f32, f32)>,
    /// Grid lines, tick marks or bars fix the scale, not just the labels.
    pub exact: bool,
    /// Distance from the labels to the lines they stand for.
    pub shift: f32,
    /// The unit in words that only the last label carries: "12 million".
    pub unit: Option<String>,
}

impl Scale {
    pub fn value(&self, at: f32) -> f64 {
        let v = self.base + self.slope * f64::from(at);
        if self.log { 10f64.powf(v) } else { v }
    }

    pub fn at(&self, value: f64) -> f32 {
        let v = if self.log {
            value.max(1e-12).log10()
        } else {
            value
        };
        ((v - self.base) / self.slope) as f32
    }

    /// Change of value over one point near a position.
    pub fn grain(&self, at: f32) -> f64 {
        (self.value(at + 0.5) - self.value(at - 0.5)).abs()
    }

    pub fn low(&self) -> f32 {
        self.ticks.iter().map(|t| t.at).fold(f32::MAX, f32::min)
    }
    pub fn high(&self) -> f32 {
        self.ticks.iter().map(|t| t.at).fold(f32::MIN, f32::max)
    }
    pub fn min(&self) -> f64 {
        self.ticks.iter().map(|t| t.value).fold(f64::MAX, f64::min)
    }
    pub fn max(&self) -> f64 {
        self.ticks.iter().map(|t| t.value).fold(f64::MIN, f64::max)
    }
    /// Distance between neighbouring labels.
    pub fn pitch(&self) -> f32 {
        (self.high() - self.low()) / (self.ticks.len().max(2) - 1) as f32
    }

    /// Plain whole numbers in the range of calendar years, close to each other.
    pub fn years(&self) -> bool {
        let range = self.max() - self.min();
        // "2010.1", "2010.7": the month after a point.
        let month = |v: f64| {
            let rest = (v.fract() * 10f64.powi(i32::from(self.decimals))).round();
            (1.0..=12.0).contains(&rest)
        };
        if !self.log
            && (1..=2).contains(&self.decimals)
            && self.style == Style::default()
            && self
                .ticks
                .iter()
                .all(|t| (1900.0..=2110.0).contains(&t.value) && month(t.value))
        {
            return true;
        }
        !self.log
            && range <= 10.0 * (self.ticks.len().max(2) - 1) as f64
            && self.decimals == 0
            && self.style == Style::default()
            && self
                .ticks
                .iter()
                .all(|t| (1700.0..=2110.0).contains(&t.value))
    }

    /// Moves the scale so that a value stands at a position.
    pub fn pin(&mut self, at: f32) {
        for tick in &mut self.ticks {
            tick.at += at;
        }
        self.base -= self.slope * f64::from(at);
        self.shift += at;
    }
}

/// A number printed at a mark: the position of the mark, the value and how far
/// rounding may have moved it.
#[derive(Debug, Clone, Copy)]
pub struct Reading {
    pub mark: usize,
    pub number: usize,
    pub at: f32,
    pub value: f64,
    pub slack: f64,
}

impl Scale {
    /// Fits the scale to numbers printed at the marks. The labels of an axis
    /// without lines tell positions only to within a part of their height.
    pub fn gauge(&self, readings: &[Reading], base: Option<f32>) -> Option<Scale> {
        if self.ticks.iter().filter(|t| t.drawn).count() >= 2 {
            return None;
        }
        let form = |v: f64| if self.log { v.log10() } else { v };
        let reach = 1.4 * self.size;
        let near: Vec<&Reading> = readings
            .iter()
            .filter(|r| {
                (!self.log || r.value > 0.0) && {
                    let slack = r.slack / self.grain(r.at).max(1e-12);
                    f64::from((self.at(r.value) - r.at).abs()) <= f64::from(reach) + slack
                }
            })
            .collect();
        let shifts: Vec<f32> = match base {
            Some(_) => vec![0.0],
            None => near.iter().map(|r| r.at - self.at(r.value)).collect(),
        };
        // Marks with a number, each number counted once.
        let marks = |list: &[&Reading]| {
            [|r: &Reading| r.mark, |r: &Reading| r.number]
                .map(|key| {
                    let mut out: Vec<usize> = list.iter().map(|r| key(r)).collect();
                    out.sort_unstable();
                    out.dedup();
                    out.len()
                })
                .into_iter()
                .min()
                .unwrap_or(0)
        };
        let mut best: Option<(usize, f32, Vec<&Reading>)> = None;
        for &shift in &shifts {
            let hits: Vec<&Reading> = near
                .iter()
                .copied()
                .filter(|r| {
                    let off = f64::from((self.at(r.value) + shift - r.at).abs());
                    // The slope is known to a few per cent of the length.
                    let far = base.map_or(0.0, |b| 0.03 * f64::from((r.at - b).abs()));
                    off <= 0.7 + far + r.slack / self.grain(r.at).max(1e-12)
                })
                .collect();
            let count = marks(&hits);
            if best
                .as_ref()
                .is_none_or(|(n, s, _)| count > *n || count == *n && shift.abs() < s.abs())
            {
                best = Some((count, shift, hits));
            }
        }
        let (_, shift, mut hits) = best?;
        // One reading for each mark, the nearest.
        let off = |r: &Reading| (self.at(r.value) + shift - r.at).abs();
        hits.sort_by(|a, b| a.mark.cmp(&b.mark).then(off(a).total_cmp(&off(b))));
        hits.dedup_by_key(|r| r.mark);
        hits.sort_by(|a, b| a.number.cmp(&b.number).then(off(a).total_cmp(&off(b))));
        hits.dedup_by_key(|r| r.number);
        // Three marks and three labels are insufficient if one label
        // is the only reading for several marks.
        let count = hits.len();
        if count < 3 || count * 10 < marks(&near) * 7 {
            return None;
        }
        let mut points: Vec<(f64, f64)> = hits
            .iter()
            .map(|r| (f64::from(r.at), form(r.value)))
            .collect();
        let far = |list: &[(f64, f64)]| {
            let low = list.iter().map(|p| p.0).fold(f64::MAX, f64::min);
            let high = list.iter().map(|p| p.0).fold(f64::MIN, f64::max);
            high - low
        };
        let mut out = self.clone();
        let length = f64::from(self.high() - self.low());
        if let Some(b) = base {
            // The bars stand on a known value, which holds.
            let foot = self.base + self.slope * f64::from(b);
            let (mut top, mut bottom) = (0.0, 0.0);
            for (x, y) in &points {
                let run = x - f64::from(b);
                top += run * (y - foot);
                bottom += run * run;
            }
            points.push((f64::from(b), foot));
            if bottom <= 0.0 || far(&points) < 0.25 * length {
                return None;
            }
            out.slope = top / bottom;
            out.base = foot - out.slope * f64::from(b);
        } else if far(&points) > 0.4 * length && points.len() >= 4 {
            let (b, slope) = line(&points)?;
            (out.base, out.slope) = (b, slope);
        } else {
            let mean =
                points.iter().map(|(x, y)| y - self.slope * x).sum::<f64>() / points.len() as f64;
            out.base = mean;
        }
        if out.slope * self.slope <= 0.0 || (out.slope / self.slope - 1.0).abs() > 0.05 {
            return None;
        }
        let fits = hits.iter().all(|r| {
            let off = f64::from((out.at(r.value) - r.at).abs());
            off <= 0.7 + r.slack / out.grain(r.at).max(1e-12)
        });
        if !fits {
            return None;
        }
        for tick in &mut out.ticks {
            let v = form(tick.value);
            let corrected = ((v - out.base) / out.slope) as f32;
            if !corrected.is_finite() || tick.drawn && (tick.at - corrected).abs() > 0.5 {
                return None;
            }
            if !tick.drawn {
                tick.at = corrected;
            }
        }
        out.exact = true;
        Some(out)
    }
}

impl Scale {
    /// A scale without labels, known from the numbers printed at the marks.
    pub fn bare(base: f64, slope: f64, size: f32) -> Scale {
        Scale {
            ticks: Vec::new(),
            log: false,
            base,
            slope,
            lane: Frame::default(),
            size,
            style: Style::default(),
            decimals: 0,
            grid: None,
            exact: true,
            shift: 0.0,
            unit: None,
        }
    }

    /// The scale with zero at a position and another value per point, where
    /// the bars say that the labels are not in their place.
    pub fn through(&self, zero: f32, slope: f64) -> Scale {
        let mut out = self.clone();
        out.slope = slope.abs() * self.slope.signum();
        out.base = -out.slope * f64::from(zero);
        out.log = false;
        for tick in &mut out.ticks {
            tick.at = ((tick.value - out.base) / out.slope) as f32;
        }
        out
    }

    /// Whether another scale has the same values in the same places.
    pub fn same(&self, other: &Scale) -> bool {
        self.log == other.log
            // A short value may omit its unit. That does not establish that
            // two aligned axes carry the same unit or multiplier.
            && self.style.prefix == other.style.prefix
            && self.style.suffix == other.style.suffix
            && self.unit == other.unit
            && other
                .ticks
                .iter()
                .all(|t| (self.at(t.value) - other.at(t.value)).abs() < 1.2 * self.size)
    }
}

/// Least squares of value against position.
fn line(points: &[(f64, f64)]) -> Option<(f64, f64)> {
    let n = points.len() as f64;
    let (mx, my) = points
        .iter()
        .fold((0.0, 0.0), |(a, b), (x, y)| (a + x / n, b + y / n));
    let (mut sxx, mut sxy) = (0.0, 0.0);
    for (x, y) in points {
        sxx += (x - mx) * (x - mx);
        sxy += (x - mx) * (y - my);
    }
    (sxx > 1e-6).then(|| {
        let slope = sxy / sxx;
        (my - slope * mx, slope)
    })
}

struct Fit {
    log: bool,
    /// Token and the chosen reading.
    hits: Vec<(usize, usize)>,
}

/// The longest regular run of labels in a lane sorted by position.
fn fit(lane: &[&Token], log: bool) -> Option<Fit> {
    let n = lane.len();
    let form = |v: f64| if log { v.log10() } else { v };
    let usable = |v: f64| !log || v > 0.0;
    let mut best: Option<Fit> = None;
    let reach = if n > 40 { 4 } else { n };
    for i in 0..n {
        for j in i + 1..n.min(i + 1 + reach) {
            let run = lane[j].at - lane[i].at;
            if run < 3.0 {
                continue;
            }
            for a in &lane[i].nums {
                for b in &lane[j].nums {
                    if a.value == b.value
                        || (lane[i].size - lane[j].size).abs() > 0.07 * lane[i].size
                        || !usable(a.value)
                        || !usable(b.value)
                        || a.style.comma != b.style.comma && a.decimals > 0 && b.decimals > 0
                    {
                        continue;
                    }
                    let slope = (form(b.value) - form(a.value)) / f64::from(run);
                    let mut hits = Vec::new();
                    for (k, t) in lane.iter().enumerate() {
                        let expect = form(a.value) + slope * f64::from(t.at - lane[i].at);
                        let near = t.nums.iter().position(|num| {
                            if !usable(num.value) || (t.size - lane[i].size).abs() > 0.07 * t.size {
                                return false;
                            }
                            let slack = if log { 0.02 } else { num.slack() * 1.02 };
                            let drift = slope.abs() * f64::from(0.22 * t.size).max(0.8);
                            (form(num.value) - expect).abs()
                                <= if num.decimals == 0 && !log && slack > drift {
                                    // Whole numbers are rounded only on fine scales.
                                    drift.max(slack.min(0.35 * slope.abs() * f64::from(t.size)))
                                } else {
                                    drift.max(slack)
                                }
                        });
                        if let Some(r) = near {
                            hits.push((k, r));
                        }
                    }
                    let hits = if log {
                        stepped(lane, hits)
                    } else {
                        regular(lane, hits)
                    };
                    if !plain(lane, &hits, log) {
                        continue;
                    }
                    if hits.len() >= 2 && best.as_ref().is_none_or(|b| hits.len() > b.hits.len()) {
                        best = Some(Fit { log, hits });
                    }
                }
            }
        }
        if best.as_ref().is_some_and(|b| b.hits.len() + i >= n) {
            break;
        }
    }
    best
}

/// The longest stretch of hits without a foreign number or an uneven step.
fn regular(lane: &[&Token], hits: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    if hits.len() < 2 {
        return hits;
    }
    let mut steps: Vec<f32> = hits
        .windows(2)
        .map(|w| lane[w[1].0].at - lane[w[0].0].at)
        .collect();
    steps.sort_by(f32::total_cmp);
    let step = steps[steps.len() / 2];
    let mut best: &[(usize, usize)] = &[];
    let mut start = 0;
    for i in 1..=hits.len() {
        let breaks = i == hits.len() || {
            let gap = lane[hits[i].0].at - lane[hits[i - 1].0].at;
            let times = (gap / step).round();
            hits[i].0 != hits[i - 1].0 + 1
                || !(1.0..=4.0).contains(&times)
                || (gap / step - times).abs() > 0.12 * times.max(1.0)
        };
        if breaks {
            if i - start > best.len() {
                best = &hits[start..i];
            }
            start = i;
        }
    }
    best.to_vec()
}

/// On a logarithmic axis 1, 2 and 5 or 1 and 3 stand at uneven distances. Then
/// only a foreign number breaks the run.
fn stepped(lane: &[&Token], hits: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    let whole = hits.windows(2).all(|w| w[1].0 == w[0].0 + 1);
    let lead = |(k, r): &(usize, usize)| {
        let v = lane[*k].nums[*r].value;
        v / 10f64.powf((v.log10() + 1e-9).floor())
    };
    let plain = hits.iter().all(|h| {
        [1.0, 2.0, 3.0, 5.0]
            .iter()
            .any(|x| (lead(h) - x).abs() < 1e-6)
    });
    if hits.len() >= 4 && whole && plain {
        return hits;
    }
    regular(lane, hits)
}

/// Whether a number is a multiple of 1, 2, 2.5 or 5 at some power of ten.
fn round(value: f64) -> bool {
    let value = value.abs();
    if value < 1e-12 {
        return true;
    }
    let lead = value / 10f64.powf(value.log10().floor());
    let tenth = lead * 10.0;
    (tenth - tenth.round()).abs() < 1e-6
        && ((tenth.round() as i64) % 5 == 0 || lead.fract().abs() < 1e-9)
}

/// Whether the values are such as an axis has. Two numbers always lie on a
/// line, so two labels need round values and one way of writing.
fn plain(lane: &[&Token], hits: &[(usize, usize)], log: bool) -> bool {
    let nums: Vec<&Num> = hits.iter().map(|&(k, r)| &lane[k].nums[r]).collect();
    if log {
        let ratios: Vec<f64> = nums
            .windows(2)
            .map(|w| (w[1].value / w[0].value).log10().abs())
            .collect();
        let even = ratios
            .iter()
            .all(|r| (r - ratios[0]).abs() < 0.02 && *r > 0.1);
        let steps = nums.iter().all(|n| {
            let lead = n.value / 10f64.powf(n.value.log10().floor() + 1e-12);
            [1.0, 2.0, 3.0, 5.0].iter().any(|x| (lead - x).abs() < 1e-6)
        });
        // Two powers of ten written as such are a logarithmic axis.
        let powers = nums.len() == 2 && nums.iter().all(|n| n.power);
        return powers || nums.len() >= 3 && (even || steps);
    }
    if nums.len() > 2 {
        return true;
    }
    let [a, b] = nums[..] else { return false };
    let step = (a.value - b.value).abs();
    let zero = a.value == 0.0 || b.value == 0.0;
    let alike = a.style.suffix == b.style.suffix && a.style.prefix == b.style.prefix;
    round(step)
        && (zero
            || alike && a.decimals == b.decimals && {
                let times = a.value / step;
                (times - times.round()).abs() < 1e-6
            })
}

fn build(lane: &[&Token], fit: &Fit) -> Option<Scale> {
    let form = |v: f64| if fit.log { v.log10() } else { v };
    let points: Vec<(f64, f64)> = fit
        .hits
        .iter()
        .map(|&(k, r)| (f64::from(lane[k].at), form(lane[k].nums[r].value)))
        .collect();
    let (base, slope) = line(&points)?;
    let frame = fit
        .hits
        .iter()
        .map(|&(k, _)| lane[k].frame)
        .reduce(|a, b| a.union(&b))?;
    // The style of the label that shows most of it: "0" may stand without unit.
    let shown = fit
        .hits
        .iter()
        .map(|&(k, r)| &lane[k].nums[r])
        .max_by_key(|n| {
            (
                n.style.group.is_some(),
                n.style.prefix.len() + n.style.suffix.len(),
            )
        })?;
    Some(Scale {
        ticks: fit
            .hits
            .iter()
            .map(|&(k, r)| Tick {
                at: lane[k].at,
                value: lane[k].nums[r].value,
                phrase: lane[k].phrase,
                drawn: false,
            })
            .collect(),
        log: fit.log,
        base,
        slope,
        lane: frame,
        size: lane[fit.hits[0].0].size,
        style: shown.style.clone(),
        decimals: fit
            .hits
            .iter()
            .map(|&(k, r)| lane[k].nums[r].decimals)
            .max()
            .unwrap_or(0),
        grid: None,
        exact: false,
        shift: 0.0,
        unit: None,
    })
}

/// All axes whose labels stand in lanes. `edges` gives the coordinates by which
/// labels can be aligned: right, left and centre for a vertical axis, the
/// baseline for a horizontal one.
pub fn find(tokens: &[Token], edges: &[fn(&Token) -> f32]) -> Vec<Scale> {
    let mut found: Vec<(Scale, Vec<usize>)> = Vec::new();
    for edge in edges {
        let mut order: Vec<usize> = (0..tokens.len()).collect();
        order.sort_by(|&a, &b| edge(&tokens[a]).total_cmp(&edge(&tokens[b])));
        let mut start = 0;
        for i in 1..=order.len() {
            let ends = i == order.len() || {
                let (a, b) = (&tokens[order[i - 1]], &tokens[order[i]]);
                edge(b) - edge(a) > (0.16 * b.size).max(0.7)
            };
            if !ends {
                continue;
            }
            let mut lane: Vec<usize> = order[start..i].to_vec();
            start = i;
            if !(2..=400).contains(&lane.len()) {
                continue;
            }
            lane.sort_by(|&a, &b| tokens[a].at.total_cmp(&tokens[b].at));
            while lane.len() >= 2 {
                let refs: Vec<&Token> = lane.iter().map(|&t| &tokens[t]).collect();
                let plain = fit(&refs, false);
                let power = fit(&refs, true).filter(|f| f.hits.len() >= 3);
                let count = |f: &Option<Fit>| f.as_ref().map_or(0, |f| f.hits.len());
                let chosen = if count(&power) > count(&plain).max(2) {
                    power
                } else {
                    plain
                };
                let Some(chosen) = chosen else { break };
                let taken: Vec<usize> = chosen.hits.iter().map(|&(k, _)| lane[k]).collect();
                if let Some(scale) = build(&refs, &chosen) {
                    found.push((scale, taken.clone()));
                }
                lane.retain(|t| !taken.contains(t));
            }
        }
    }
    // One label serves one axis: the longest run of labels keeps it.
    found.sort_by_key(|f| std::cmp::Reverse(f.1.len()));
    let mut used = vec![false; tokens.len()];
    let mut out = Vec::new();
    for (scale, taken) in found {
        if taken.iter().any(|&t| used[t]) {
            continue;
        }
        for &t in &taken {
            used[t] = true;
        }
        out.push(scale);
    }
    for scale in &mut out {
        lengthen(scale, tokens, &mut used);
    }
    out
}

/// The last label of an axis often carries the unit, "60%" above "40" or
/// "12 million" above "10", and is then not aligned with the others.
fn lengthen(scale: &mut Scale, tokens: &[Token], used: &mut [bool]) {
    if scale.log || scale.ticks.len() < 2 {
        return;
    }
    for first in [true, false] {
        let end = if first { 0 } else { scale.ticks.len() - 1 };
        let next = if first { 1 } else { end - 1 };
        let (a, b) = (&scale.ticks[next], &scale.ticks[end]);
        let (at, value) = (2.0 * b.at - a.at, 2.0 * b.value - a.value);
        let step = (b.value - a.value).abs();
        // The outer labels may be moved inwards to stay within the drawing.
        let flush = tokens.iter().enumerate().find_map(|(i, t)| {
            let reading = t
                .nums
                .iter()
                .find(|n| (n.value - value).abs() < 1e-6 * step && n.decimals <= scale.decimals)?;
            let fits = !used[i]
                && t.frame.y0 - 0.5 < at
                && at < t.frame.y1 + 0.5
                && (t.size - scale.size).abs() < 0.03 * t.size
                && t.frame.x0 < scale.lane.x1
                && t.frame.x1 > scale.lane.x0;
            fits.then_some((i, reading))
        });
        if let Some((i, _)) = flush
            && scale.ticks.len() > 2
        {
            used[i] = true;
            let token = &tokens[i];
            scale.lane.y0 = scale.lane.y0.min(token.frame.y0);
            scale.lane.y1 = scale.lane.y1.max(token.frame.y1);
            let tick = Tick {
                at,
                value,
                phrase: token.phrase,
                drawn: false,
            };
            if first {
                scale.ticks.insert(0, tick);
            } else {
                scale.ticks.push(tick);
            }
            continue;
        }
        let found = tokens.iter().enumerate().find_map(|(i, t)| {
            let reading = t.nums.iter().find(|n| {
                (n.value - value).abs() < 1e-6 * step
                    && !(n.style.prefix.is_empty() && n.style.suffix.is_empty())
            })?;
            let fits = !used[i]
                && (t.at - at).abs() < 0.25 * t.size
                && (t.size - scale.size).abs() < 0.07 * t.size
                && t.frame.x0 < scale.lane.x1 + 0.3 * t.size
                && t.frame.x1 > scale.lane.x0 - 0.3 * t.size;
            fits.then_some((i, reading))
        });
        let Some((i, reading)) = found else { continue };
        let plain = scale.style.prefix.is_empty() && scale.style.suffix.is_empty();
        let worded = reading
            .style
            .suffix
            .chars()
            .filter(|c| c.is_alphabetic())
            .count()
            > 2;
        if worded {
            scale.unit = Some(reading.style.suffix.clone());
        } else if plain {
            scale.style.prefix = reading.style.prefix.clone();
            scale.style.suffix = reading.style.suffix.clone();
        }
        used[i] = true;
        let token = &tokens[i];
        let tick = Tick {
            at: token.at,
            value,
            phrase: token.phrase,
            drawn: false,
        };
        // The lane stays as narrow as the aligned labels are.
        scale.lane.y0 = scale.lane.y0.min(token.frame.y0);
        scale.lane.y1 = scale.lane.y1.max(token.frame.y1);
        if first {
            scale.ticks.insert(0, tick);
        } else {
            scale.ticks.push(tick);
        }
        return;
    }
}

/// Moves the scale from the labels to the grid lines or tick marks beside them.
/// Returns whether such lines were found.
pub fn settle(scale: &mut Scale, segs: &[Seg]) -> bool {
    let reach = 1.35 * scale.size;
    let lane = scale.lane;
    // Lines across the axis that start or end near the labels, or pass them.
    let mut near: Vec<&Seg> = segs
        .iter()
        .filter(|s| {
            s.frame.h() <= 0.4
                && s.frame.w() >= 1.5
                && s.frame.cy() > lane.y0 - reach
                && s.frame.cy() < lane.y1 + reach
                && s.frame.gap(&lane).0 <= 4.0 * scale.size
        })
        .collect();
    near.sort_by(|a, b| a.frame.cy().total_cmp(&b.frame.cy()));
    let nearest = |y: f32| -> Option<f32> {
        let i = near.partition_point(|s| s.frame.cy() < y);
        [i.checked_sub(1), Some(i)]
            .into_iter()
            .flatten()
            .filter_map(|i| near.get(i))
            .map(|s| s.frame.cy())
            .min_by(|a, b| (a - y).abs().total_cmp(&(b - y).abs()))
    };
    let expected: Vec<f32> = scale.ticks.iter().map(|t| scale.at(t.value)).collect();
    let mut best: Option<(usize, f32)> = None;
    for y in &expected {
        for seg in &near {
            let shift = seg.frame.cy() - y;
            if shift.abs() > reach {
                continue;
            }
            let hits = expected
                .iter()
                .filter(|e| nearest(*e + shift).is_some_and(|s| (s - *e - shift).abs() < 0.45))
                .count();
            if best.is_none_or(|(n, d)| hits > n || hits == n && shift.abs() < d.abs()) {
                best = Some((hits, shift));
            }
        }
    }
    let Some((hits, shift)) = best else {
        return false;
    };
    if hits < 2 || hits * 5 < expected.len() * 3 {
        return false;
    }
    let form = |v: f64| if scale.log { v.log10() } else { v };
    let mut points = Vec::new();
    let mut spans: Vec<(f32, f32)> = Vec::new();
    for (tick, e) in scale.ticks.iter_mut().zip(&expected) {
        let Some(y) = nearest(e + shift).filter(|s| (s - e - shift).abs() < 0.45) else {
            tick.at = e + shift;
            continue;
        };
        tick.at = y;
        tick.drawn = true;
        points.push((f64::from(y), form(tick.value)));
        spans.extend(
            near.iter()
                .filter(|s| (s.frame.cy() - y).abs() < 0.3 && s.frame.w() > 3.0 * scale.size)
                .map(|s| (s.frame.x0, s.frame.x1)),
        );
    }
    let Some((base, slope)) = line(&points) else {
        return false;
    };
    scale.base = base;
    scale.slope = slope;
    scale.shift = shift;
    scale.exact = true;
    if spans.len() >= 2 || spans.len() == 1 && scale.ticks.len() <= 3 {
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let left = spans[spans.len() / 2].0;
        spans.sort_by(|a, b| a.1.total_cmp(&b.1));
        let right = spans[spans.len() / 2].1;
        if right - left > 3.0 * scale.size {
            scale.grid = Some((left, right));
        }
    }
    true
}

/// Reads the tokens of a list of phrases; words that are numbers on their own
/// count when their phrase is none.
pub fn number(text: &str) -> Vec<Num> {
    // A lone dash is zero in the axis of a balance sheet: "$-".
    let bare = text.trim();
    if matches!(bare, "$-" | "$ -" | "€-" | "$—") {
        return vec![Num {
            value: 0.0,
            decimals: 0,
            style: Style {
                prefix: bare.chars().take(1).collect(),
                ..Default::default()
            },
            loose: false,
            power: false,
        }];
    }
    num::readings(bare)
        .into_iter()
        .filter(|n| !n.loose)
        .collect()
}
