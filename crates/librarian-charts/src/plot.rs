//! Puts bars, lines and markers of one plotting area on a common row of
//! categories and turns their places into values.
use crate::{
    band::{self, Band, Side},
    bars::Set,
    calendar::Calendar,
    chart::Kind,
    curves::{self, Curve, Shape},
    lattice::{self, Post},
    legend::{Entry, Sample},
    marks::{apart, hides, white},
    names,
    num::Num,
    printed::{self, Hit, Rod},
    region::Region,
    scale::{Reading, Scale},
    scene::{Frame, Ink},
    view::{Number, View},
};
use std::collections::BTreeMap;

/// What a numeric axis measures at this mark. Screen length alone cannot
/// distinguish a bar on a raised baseline from a stack component.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Basis {
    Endpoint,
    FromZero,
    Segment,
}

impl Basis {
    fn read(self, scale: &Scale, start: f32, end: f32) -> f64 {
        match self {
            Self::Endpoint => scale.value(end),
            Self::FromZero | Self::Segment => scale.value(end) - scale.value(start),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Point {
    /// Source rectangle in this view. An inferred zero, a total or a line
    /// is not a drawn bar, even when the series is drawn with bars.
    pub bar: Option<usize>,
    pub(crate) basis: Basis,
    pub value: f64,
    /// Change of the value over one point of length.
    pub grain: f64,
    pub rod: Rod,
    pub hit: Option<Hit>,
}

#[derive(Debug, Clone)]
pub struct Strand {
    pub kind: Kind,
    pub ink: Ink,
    pub sample: Sample,
    /// Only the outline is drawn.
    pub hollow: bool,
    pub dashed: bool,
    pub width: f32,
    pub second: bool,
    /// The numbers printed at the marks follow a scale of their own.
    pub own: Option<Scale>,
    /// Values are per cent of the stack, not on the axis.
    pub share: bool,
    pub points: Vec<Option<Point>>,
    pub order: usize,
    /// All colours of the marks.
    pub inks: Vec<Ink>,
    /// Followed in a picture.
    pub soft: bool,
}

impl Strand {
    pub fn varied_bars(&self) -> bool {
        matches!(self.kind, Kind::Bar | Kind::StackedBar)
            && self.inks.iter().any(|&ink| ink != self.ink)
    }
}

#[derive(Debug, Clone)]
pub struct Plot {
    pub flip: bool,
    /// Extent of the marks and the grid in view coordinates.
    pub region: Frame,
    pub scale: Option<Scale>,
    pub second: Option<Scale>,
    /// Numeric axis along the categories.
    pub across: Option<Scale>,
    pub slots: Vec<f32>,
    pub pitch: f32,
    pub names: Vec<Option<band::Name>>,
    pub band: Band,
    pub side: Side,
    pub strands: Vec<Strand>,
    pub base: Option<f32>,
    /// Rectangles read as bars, by position in the marks.
    pub bars: Vec<usize>,
    pub score: f32,
    pub confidence: f32,
    /// Rows are samples of a continuous line, not printed categories.
    pub sampled: bool,
    /// Vertices of lines that do not fit the categories.
    pub missed: usize,
    /// Name of the only series, where the drawing carries it.
    pub label: Option<band::Name>,
    /// The bars lie on grey tracks of one length.
    pub track: bool,
    /// Position of the series that holds the sums of the stacks.
    pub total: Option<usize>,
    /// Names of the series that every category prints anew beside its bars.
    pub tags: Vec<Option<band::Name>>,
}

impl Plot {
    pub(crate) fn shared_bar_base(&self) -> bool {
        let (Some(a), Some(b), Some(base)) = (&self.scale, &self.second, self.base) else {
            return false;
        };
        pin(&mut a.clone(), base).is_some() && pin(&mut b.clone(), base).is_some()
    }

    pub fn points(&self) -> usize {
        self.strands
            .iter()
            .map(|s| s.points.iter().flatten().count())
            .sum()
    }
    fn inks(&self) -> Vec<Ink> {
        self.strands.iter().flat_map(|s| s.inks.clone()).collect()
    }
    pub fn hits(&self) -> usize {
        self.strands
            .iter()
            .flat_map(|s| s.points.iter().flatten())
            .filter(|p| p.hit.is_some_and(|h| h.firm))
            .count()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Ground {
    /// Bars stand on zero.
    Zero,
    /// Bars stand on the lowest value of an axis that does not begin at zero.
    Edge,
}

/// Whether bars standing at a position agree with the scale. A scale known
/// from its labels only is moved to the bars.
fn pin(scale: &mut Scale, base: f32) -> Option<Ground> {
    let slack = if scale.exact { 1.3 } else { 1.15 * scale.size };
    let least = scale.at(scale.min());
    let edge = (least - base).abs() <= slack;
    if !scale.log {
        let zero = scale.at(0.0);
        let within =
            zero > scale.low() - 1.6 * scale.pitch() && zero < scale.high() + 1.6 * scale.pitch();
        if within && (zero - base).abs() <= slack {
            // Do not snap a raised minimum to zero just because the two
            // are within one label height. Abstain on a physical tie.
            let separation = (least - base).abs() - (zero - base).abs();
            if edge && scale.min() > 0.0 && separation.abs() <= 0.25 {
                return None;
            }
            if !edge || scale.min() <= 0.0 || separation > 0.0 {
                if !scale.exact {
                    scale.pin(base - zero);
                    scale.exact = true;
                }
                return Some(Ground::Zero);
            }
        }
    }
    if edge {
        if !scale.exact {
            scale.pin(base - least);
            scale.exact = true;
        }
        return Some(Ground::Edge);
    }
    // The axis goes on for less than a step below its lowest label.
    let beyond = (scale.value(base) - scale.min()) / (scale.max() - scale.min());
    let step = 1.05 / (scale.ticks.len().max(2) - 1) as f64;
    (scale.exact && beyond < 0.0 && beyond > -step && scale.min() > 0.0).then_some(Ground::Edge)
}

#[derive(Clone)]
struct Block {
    bars: Vec<usize>,
    slots: Vec<f32>,
    pitch: f32,
    strands: Vec<Strand>,
}

/// If two scales can both explain the baseline, use only bars whose
/// printed labels independently settle the choice. Require agreement at
/// distinct heights. The competing scale must miss every plausible reading
/// even with two points of placement slack and half a printed digit.
fn printed_axis(plot: &Plot, view: &View<'_>, second: bool, alternate: &Scale) -> bool {
    let Some(axis) = (if second {
        plot.second.as_ref()
    } else {
        plot.scale.as_ref()
    }) else {
        return false;
    };
    if axis.log || alternate.log {
        return false;
    }
    let mut observed = false;
    for strand in &plot.strands {
        if !matches!(strand.kind, Kind::Bar | Kind::StackedBar) {
            continue;
        }
        if strand.kind != Kind::Bar
            || strand.second != second
            || strand.share
            || strand.own.is_some()
        {
            return false;
        }
        let mut extent = (f32::INFINITY, f32::NEG_INFINITY);
        for p in strand.points.iter().flatten() {
            let Some(hit) = p.hit.filter(|h| h.firm) else {
                return false;
            };
            if p.bar.is_none() || p.basis == Basis::Segment {
                return false;
            }
            let y = p.rod.end;
            let readings = &view.numbers[hit.number].nums;
            let fits = |n: &Num, s: &Scale, slack: f64| {
                let offset = (s.value(y) - n.value).abs();
                offset.is_finite() && offset <= n.slack() + slack * s.grain(y)
            };
            if !readings
                .iter()
                .any(|n| !n.loose && n.value == hit.value && fits(n, axis, 1.0))
                || readings.iter().any(|n| fits(n, alternate, 2.0))
            {
                return false;
            }
            extent = (extent.0.min(y), extent.1.max(y));
        }
        if extent.1 - extent.0 <= 2.0 {
            return false;
        }
        observed = true;
    }
    observed
}

enum Measure<'a> {
    Scale(&'a Scale, Ground),
    /// Value per point of length.
    Slope(f64),
}

/// A PDF writer may draw the last two segments from the same seam,
/// then cover part of the longer fill. Only reorder for overlaps() if
/// two other categories show a conventional join in the same colours
/// and direction and finish at the same outer edge.
fn shared_seam(
    view: &View<'_>,
    own: &mut [usize],
    cells: &BTreeMap<(usize, usize), Vec<usize>>,
    slot: usize,
    place: usize,
    near: impl Fn(usize) -> f32,
) {
    let [.., prev, a, b] = own else { return };
    let (prev, a, b) = (*prev, *a, *b);
    let all = &view.marks.bars;
    let (back, front) = (&all[a], &all[b]);
    let (x, y) = (&back.frame, &front.frame);
    let far = |i: usize| near(i) + all[i].frame.h();
    if (near(a) - near(b)).abs() > 0.01
        || (far(prev) - near(a)).abs() > 0.5
        || near(prev) + 0.5 >= near(a)
        || back.ink == front.ink
        || front.shape <= back.shape
        || !hides(view.scene, front)
        || !hides(view.scene, back)
        || (x.x0 - y.x0).abs() > 0.01
        || (x.x1 - y.x1).abs() > 0.01
        || x.h() <= y.h() + 0.5
        || y.h() <= 0.5
    {
        return;
    }
    let corroborates = |bars: &[usize]| {
        let find = |color| {
            bars.iter()
                .copied()
                .find(|&i| all[i].ink == color && near(i) > 0.8 && hides(view.scene, &all[i]))
        };
        let (Some(inner), Some(outer)) = (find(front.ink), find(back.ink)) else {
            return false;
        };
        (far(inner) - near(outer)).abs() <= 0.5
            && (far(outer) - far(a)).abs() <= 0.5
            && bars.iter().all(|&i| far(i) <= far(a) + 0.5)
    };
    if cells
        .iter()
        .filter(|&(&(s, p), others)| s != slot && p == place && corroborates(others))
        .nth(1)
        .is_some()
    {
        let n = own.len();
        own.swap(n - 2, n - 1);
    }
}

/// Parts of a stack that overlap: each counts as far as it can be seen.
fn overlaps(view: &View<'_>, own: &[usize], spans: &mut [(f32, f32)]) {
    let all = &view.marks.bars;
    for i in 1..own.len() {
        let (below, above) = (spans[i - 1], spans[i]);
        // The way outwards from the base.
        let out = |a: f32, b: f32| if above.1 < above.0 { a - b } else { b - a };
        if out(above.0, below.1) < 0.5 {
            continue;
        }
        let (a, b) = (&all[own[i - 1]], &all[own[i]]);
        if b.shape > a.shape && hides(view.scene, b) {
            if out(below.1, above.1) > -0.5 && out(below.0, above.0) > 0.5 {
                spans[i - 1].1 = above.0;
            }
        } else if a.shape > b.shape && hides(view.scene, a) && out(below.1, above.1) > 0.5 {
            spans[i].0 = below.1;
        }
    }
}

/// Joins what is one series in two colours: shades that differ by rounding,
/// two colours beside one name in the legend, or a colour without a name close
/// to one that has a name. They never meet in a category.
fn kin(view: &View<'_>, strands: &mut Vec<((usize, Ink, usize), Strand)>) {
    const ROUNDING: u32 = 6;
    let entry = |ink: Ink| {
        let far = |i: usize| view.entries[i].inks.iter().map(|o| apart(*o, ink)).min();
        (0..view.entries.len())
            .filter_map(|i| far(i).map(|d| (d, i)))
            .min()
            .filter(|(d, _)| *d <= ROUNDING)
            .map(|(_, i)| i)
    };
    let one = |a: &Strand, b: &Strand| {
        let gap = apart(a.ink, b.ink);
        match (entry(a.ink), entry(b.ink)) {
            (Some(x), Some(y)) => x == y,
            (None, None) => gap <= ROUNDING,
            (Some(x), None) | (None, Some(x)) => {
                let ink = if entry(a.ink).is_some() { b.ink } else { a.ink };
                let others = view.entries.iter().enumerate().filter(|(i, _)| *i != x);
                let next = others.flat_map(|(_, e)| e.inks.iter().map(|o| apart(*o, ink)));
                gap <= 48 && next.min().is_none_or(|next| next > 2 * gap)
            }
        }
    };
    let mut at = 0;
    while at < strands.len() {
        let found = (at + 1..strands.len()).find(|&o| {
            let ((place, _, nth), a) = &strands[at];
            let ((other, _, turn), b) = &strands[o];
            let mut both = a.points.iter().zip(&b.points);
            place == other
                && nth == turn
                && a.hollow == b.hollow
                && !both.any(|(p, q)| p.is_some() && q.is_some())
                && one(a, b)
        });
        let Some(o) = found else {
            at += 1;
            continue;
        };
        let (_, b) = strands.remove(o);
        let a = &mut strands[at].1;
        if entry(a.ink).is_none() && entry(b.ink).is_some() {
            a.ink = b.ink;
        }
        if b.kind == Kind::StackedBar {
            a.kind = b.kind;
        }
        a.order = a.order.min(b.order);
        for (p, q) in a.points.iter_mut().zip(b.points) {
            if p.is_none() {
                *p = q;
            }
        }
        a.inks.extend(b.inks);
        a.inks.sort_unstable();
        a.inks.dedup();
    }
}

// Working candidates can contain several alternatives to one output
// series. Bound the dense vectors before filling them or comparing pairs.
const DENSE_PLOT: &str = "too many candidate series or slots";
fn within_budget(series: usize, slots: usize) -> bool {
    series <= 512 && series.saturating_mul(slots) <= 65_536
}

/// Reads the bars that stand on one line.
fn blocks(
    view: &View<'_>,
    columns: &[crate::bars::Column],
    base: f32,
    measure: &Measure<'_>,
    named: &dyn Fn(Ink) -> bool,
    labels: &[f32],
) -> Result<Block, &'static str> {
    let all = &view.marks.bars;
    // Columns of different width in one place belong together.
    // Outlines of different weight are different series.
    let heavy = |b: &usize| (all[*b].line * 8.0).round().min(250.0) as u8;
    let mut looks: Vec<(Ink, u8, bool)> = columns
        .iter()
        .flat_map(|c| &c.bars)
        .map(|b| (all[*b].ink, heavy(b), all[*b].hollow))
        .collect();
    looks.sort_unstable();
    looks.dedup();
    let weighed = looks.len() > 1 && looks.iter().all(|l| l.2 && l.0 == looks[0].0);
    let posts: Vec<Post> = columns
        .iter()
        .map(|c| {
            let mut inks: Vec<Ink> = c
                .bars
                .iter()
                .map(|&b| all[b].ink)
                .filter(|_| !weighed)
                .collect();
            inks.extend(
                c.bars
                    .iter()
                    .filter(|b| all[**b].hollow)
                    .map(|b| [255, 255, heavy(b)]),
            );
            inks.sort_unstable();
            inks.dedup();
            Post {
                at: c.at(),
                w: c.w(),
                inks,
            }
        })
        .collect();
    let mut own: Vec<Ink> = posts.iter().flat_map(|p| p.inks.clone()).collect();
    own.sort_unstable();
    own.dedup();
    let keyed = own.iter().filter(|i| named(**i)).count() > 1;
    let lattice = lattice::find(&posts, keyed);
    let lattice = lattice::printed(&posts, labels, &lattice).unwrap_or(lattice);
    // Everything in one column, whatever its width.
    let mut cells: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (column, place) in columns.iter().zip(&lattice.place) {
        cells.entry(*place).or_default().extend(&column.bars);
    }
    // The line under the bars, painted as a flat rectangle, is no zero: its
    // colour is that of no bar, and a bar stands in its place.
    let flat = |b: &usize| all[*b].frame.h() < 0.8;
    let mut solid: Vec<Ink> = columns
        .iter()
        .flat_map(|c| &c.bars)
        .copied()
        .filter(|b| !flat(b))
        .map(|b| all[b].ink)
        .collect();
    solid.sort_unstable();
    solid.dedup();
    for bars in cells.values_mut() {
        if !bars.iter().all(flat) {
            bars.retain(|b| {
                !flat(b) || solid.binary_search(&all[*b].ink).is_ok() || named(all[*b].ink)
            });
        }
    }
    struct Item {
        slot: usize,
        place: usize,
        bar: usize,
        start: f32,
        end: f32,
        level: usize,
        stacked: bool,
        grounded: bool,
        count: usize,
    }
    let mut items: Vec<Item> = Vec::new();
    for ((slot, place), bars) in &cells {
        for up in [true, false] {
            let mut own: Vec<usize> = bars
                .iter()
                .copied()
                .filter(|&b| {
                    let f = &all[b].frame;
                    let above = f.cy() < base;
                    if f.h() < 0.8 && (f.cy() - base).abs() < 0.8 {
                        // A bar without length counts once.
                        up != view.flip
                    } else {
                        above == up
                    }
                })
                .collect();
            let near = |b: usize| {
                let f = &all[b].frame;
                if up { base - f.y1 } else { f.y0 - base }
            };
            own.sort_by(|&a, &b| near(a).total_cmp(&near(b)));
            let feet = own.iter().filter(|&&b| near(b) < 0.8).count();
            let count = own.len();
            if feet == 1 && count > 2 {
                shared_seam(view, &mut own, &cells, *slot, *place, near);
            }
            let mut spans: Vec<(f32, f32)> = own
                .iter()
                .map(|&b| {
                    let f = &all[b].frame;
                    if up { (f.y1, f.y0) } else { (f.y0, f.y1) }
                })
                .collect();
            if feet == 1 {
                overlaps(view, &own, &mut spans);
            }
            for (level, &b) in own.iter().enumerate() {
                let (start, end) = spans[level];
                let foot = near(b) < 0.8;
                items.push(Item {
                    slot: *slot,
                    place: *place,
                    bar: b,
                    start: if foot { base } else { start },
                    end,
                    grounded: near(b).abs() <= 0.8,
                    level: if feet > 1 { 0 } else { level },
                    stacked: !foot || feet == 1 && count > 1,
                    count,
                });
            }
        }
    }
    let multi = items.iter().any(|i| i.count > 1);
    let mut inks: Vec<Ink> = items.iter().map(|i| all[i.bar].ink).collect();
    inks.sort_unstable();
    inks.dedup();
    let known = inks.iter().filter(|i| named(**i)).count();
    // Colours stand for classes only if they return.
    let single = lattice.places == 1 && !multi && (known < 2 || inks.len() * 5 > items.len() * 3);
    // Within a group, a category may be painted in other colours.
    let varied = |place: usize| {
        let mut own: Vec<Ink> = items
            .iter()
            .filter(|i| i.place == place)
            .map(|i| all[i.bar].ink)
            .collect();
        own.sort_unstable();
        own.dedup();
        own.len() > 1 && own.iter().filter(|i| named(**i)).count() < 2
    };
    let by_place: Vec<bool> = (0..lattice.places)
        .map(|p| !multi && (single || lattice.places > 1 && varied(p)))
        .collect();
    let mut strands: BTreeMap<(usize, Ink, usize), Strand> = BTreeMap::new();
    let mut seen: BTreeMap<(usize, usize, Ink, bool), usize> = BTreeMap::new();
    for item in &items {
        let bar = &all[item.bar];
        let basis = match measure {
            _ if !item.grounded => Basis::Segment,
            Measure::Scale(_, Ground::Edge) => Basis::Endpoint,
            _ => Basis::FromZero,
        };
        let value = match measure {
            Measure::Scale(scale, _) => basis.read(scale, item.start, item.end),
            Measure::Slope(k) => {
                let sign = if (item.end > item.start) == view.flip {
                    1.0
                } else {
                    -1.0
                };
                sign * k * f64::from((item.end - item.start).abs())
            }
        };
        let grain = match measure {
            Measure::Scale(scale, _) => scale.grain(item.end),
            Measure::Slope(k) => *k,
        };
        let (y0, y1) = (item.start.min(item.end), item.start.max(item.end));
        let point = Point {
            bar: Some(item.bar),
            basis,
            value,
            grain,
            rod: Rod {
                frame: Frame::new(bar.frame.x0, y0, bar.frame.x1, y1),
                end: item.end,
                start: item.start,
                half: if lattice.places == 1 {
                    0.45 * lattice.pitch
                } else {
                    0.62 * bar.frame.w()
                },
                value: matches!(measure, Measure::Scale(..)).then_some((value, grain)),
            },
            hit: None,
        };
        let ink = if by_place[item.place] {
            [0, 0, 0]
        } else {
            bar.ink
        };
        // The same colour twice in one stack.
        let nth = seen
            .entry((item.slot, item.place, ink, item.end <= base))
            .or_insert(0);
        let key = (item.place, ink, *nth);
        *nth += 1;
        if !strands.contains_key(&key) && !within_budget(strands.len() + 1, lattice.slots.len()) {
            return Err(DENSE_PLOT);
        }
        let strand = strands.entry(key).or_insert_with(|| Strand {
            kind: if item.stacked && item.count > 1 {
                Kind::StackedBar
            } else {
                Kind::Bar
            },
            ink: bar.ink,
            sample: Sample::Box,
            hollow: bar.hollow,
            dashed: false,
            width: 0.0,
            second: false,
            own: None,
            share: false,
            points: vec![None; lattice.slots.len()],
            order: bar.shape,
            inks: Vec::new(),
            soft: false,
        });
        if !strand.inks.contains(&bar.ink) {
            strand.inks.push(bar.ink);
        }
        if strand.points[item.slot].is_none() {
            strand.points[item.slot] = Some(point);
        }
    }
    // Stacks whose colours change from one category to the next: what counts is
    // the place in the stack.
    if multi && lattice.places == 1 {
        let most = items.iter().map(|i| i.count).max().unwrap_or(1);
        let slots = cells.len();
        let scattered = strands.len() * slots > 2 * items.len() && strands.len() > most;
        let even = items.iter().filter(|i| i.count == most).count() * 10 >= items.len() * 8;
        if scattered && even && known < 2 {
            if !within_budget(most, lattice.slots.len()) {
                return Err(DENSE_PLOT);
            }
            let mut levels: BTreeMap<(usize, Ink, usize), Strand> = BTreeMap::new();
            for ((_, ink, _), strand) in strands {
                for (slot, point) in strand.points.iter().enumerate() {
                    let Some(point) = point else { continue };
                    let Some(item) = items.iter().find(|i| {
                        i.slot == slot && i.end == point.rod.end && i.start == point.rod.start
                    }) else {
                        continue;
                    };
                    let home = levels
                        .entry((0, [0, 0, 0], item.level))
                        .or_insert_with(|| Strand {
                            points: vec![None; lattice.slots.len()],
                            inks: Vec::new(),
                            ..strand.clone()
                        });
                    home.points[slot] = Some(point.clone());
                    home.inks.push(ink);
                }
            }
            strands = levels;
        }
    }
    let mut strands: Vec<((usize, Ink, usize), Strand)> = strands.into_iter().collect();
    kin(view, &mut strands);
    // From left to right, and in a stack from the base outwards.
    let away = |s: &Strand| {
        let mut far: Vec<f32> = s
            .points
            .iter()
            .flatten()
            .map(|p| (p.rod.start - base).abs())
            .collect();
        far.sort_by(f32::total_cmp);
        far[far.len() / 2]
    };
    // Distances are nonnegative, so their bit patterns sort numerically.
    // Compute the median once per strand.
    strands.sort_by_cached_key(|(key, s)| (key.0, away(s).to_bits(), s.order));
    Ok(Block {
        bars: items.iter().map(|i| i.bar).collect(),
        slots: lattice.slots,
        pitch: lattice.pitch,
        strands: strands.into_iter().map(|(_, s)| s).collect(),
    })
}

/// Bars of all sets that stand on one line inside a frame.
fn gather(view: &View<'_>, sets: &[Set], frame: &Frame, used: &[bool]) -> Vec<Set> {
    let mut out: Vec<Set> = Vec::new();
    for set in sets {
        if set.base < frame.y0 || set.base > frame.y1 {
            continue;
        }
        let columns: Vec<_> = set
            .columns
            .iter()
            .filter(|c| {
                c.at() > frame.x0
                    && c.at() < frame.x1
                    && c.w() < 0.7 * frame.w().max(1.0)
                    && !c.bars.iter().all(|&b| used[b])
                    && c.bars.iter().all(|&b| {
                        let f = &view.marks.bars[b].frame;
                        f.y0 > frame.y0 - 0.15 * frame.h() && f.y1 < frame.y1 + 0.15 * frame.h()
                    })
            })
            .cloned()
            .collect();
        if columns.is_empty() {
            continue;
        }
        match out.iter_mut().find(|o| (o.base - set.base).abs() < 0.8) {
            Some(home) => home.columns.extend(columns),
            None => out.push(Set {
                columns,
                base: set.base,
            }),
        }
    }
    for set in &mut out {
        // Parts of icons stand beside the bars, thin and out of step.
        let ink = |c: &crate::bars::Column| -> f32 {
            c.bars
                .iter()
                .map(|&b| view.marks.bars[b].frame.h())
                .sum::<f32>()
                * c.w()
        };
        let main = set
            .columns
            .iter()
            .max_by(|a, b| ink(a).total_cmp(&ink(b)))
            .map_or(0.0, |c| c.w());
        let wide: Vec<f32> = set
            .columns
            .iter()
            .filter(|c| c.w() > 0.45 * main)
            .map(|c| c.at())
            .collect();
        if wide.len() >= 2 {
            set.columns.retain(|c| {
                c.w() > 0.45 * main || wide.iter().any(|w| (w - c.at()).abs() < 0.6 * main)
            });
        }
        set.columns.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    }
    out
}

fn lengths(view: &View<'_>, set: &Set) -> Vec<f32> {
    set.columns
        .iter()
        .flat_map(|c| &c.bars)
        .map(|&b| view.marks.bars[b].frame.h())
        .collect()
}

/// Bars that all have one length say nothing.
fn varied(view: &View<'_>, set: &Set) -> bool {
    let all = lengths(view, set);
    let (low, high) = all
        .iter()
        .fold((f32::MAX, 0f32), |(a, b), l| (a.min(*l), b.max(*l)));
    high - low > 0.8 && high > 2.0
}

pub struct Context<'a> {
    pub view: &'a View<'a>,
    pub scales: &'a [Scale],
    /// Axes along the categories, in the same coordinates.
    pub across: &'a [Scale],
    pub cross_view: &'a View<'a>,
    pub sets: &'a [Set],
    pub free: Vec<bool>,
    pub used: Vec<bool>,
}

impl Context<'_> {
    fn named(&self, ink: Ink) -> bool {
        self.view.entries.iter().any(|e| e.inks.contains(&ink))
    }

    /// Lines followed in a picture come in pieces. Pieces of one colour that share
    /// no category are one line; a short one beside a longer one is what that
    /// left over, and so is a short one of a colour that the legend does not have.
    fn mend(&self, strands: &mut Vec<Strand>) {
        let count = |s: &Strand| s.points.iter().flatten().count();
        let loose = |s: &Strand| s.soft && s.kind == Kind::Line;
        let keyed = |ink: Ink| {
            let entries = self.view.entries.iter();
            entries.filter(|e| e.inks.contains(&ink)).count()
        };
        let mut order: Vec<usize> = (0..strands.len()).filter(|&i| loose(&strands[i])).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(count(&strands[i])));
        let mut gone = vec![false; strands.len()];
        for (n, &j) in order.iter().enumerate().skip(1) {
            for &i in &order[..n] {
                let (long, short) = (&strands[i], &strands[j]);
                if gone[i] || long.ink != short.ink || keyed(long.ink) > 1 {
                    continue;
                }
                let pairs = long.points.iter().zip(&short.points);
                let shared = pairs.clone().filter(|(a, b)| a.is_some() && b.is_some());
                let same = shared.clone().all(|(a, b)| {
                    let ends = [a, b].map(|p| p.as_ref().map_or(0.0, |p| p.rod.end));
                    (ends[0] - ends[1]).abs() < 2.5
                });
                if same {
                    let from: Vec<Option<Point>> = short.points.clone();
                    for (to, point) in strands[i].points.iter_mut().zip(from) {
                        if to.is_none() {
                            *to = point;
                        }
                    }
                } else if count(short) * 3 > count(long) {
                    continue;
                }
                gone[j] = true;
                break;
            }
        }
        let known = order.iter().filter(|&&i| keyed(strands[i].ink) > 0).count();
        for &i in &order {
            let strand = &strands[i];
            gone[i] |= known > 1
                && keyed(strand.ink) == 0
                && count(strand) * 2 < strand.points.len().max(4);
        }
        let mut gone = gone.into_iter();
        strands.retain(|_| !gone.next().unwrap_or(false));
    }

    /// Takes out the grey tracks behind the bars: in each place one that reaches as
    /// far as all others, or that fills up what the bar leaves. Returns their end.
    fn untrack(&self, set: &Set) -> (Set, Option<f32>) {
        let view = self.view;
        let all = &view.marks.bars;
        let far = |b: usize| {
            let f = &all[b].frame;
            if (f.y1 - set.base).abs() < (f.y0 - set.base).abs() {
                f.y0
            } else {
                f.y1
            }
        };
        let grey = |ink: Ink| {
            let (a, b) = (
                ink.iter().max().unwrap_or(&0),
                ink.iter().min().unwrap_or(&0),
            );
            a - b < 20 && *b > 120
        };
        let mut ends: Vec<(f32, Ink)> = Vec::new();
        for column in &set.columns {
            let last = column
                .bars
                .iter()
                .copied()
                .filter(|&b| grey(all[b].ink))
                .max_by(|&a, &b| {
                    (far(a) - set.base)
                        .abs()
                        .total_cmp(&(far(b) - set.base).abs())
                });
            if let Some(b) = last {
                ends.push((far(b), all[b].ink));
            }
        }
        let Some(&(end, ink)) = ends.first() else {
            return (set.clone(), None);
        };
        let colours = set
            .columns
            .iter()
            .flat_map(|c| &c.bars)
            .any(|&b| !grey(all[b].ink));
        let slack = (0.015 * (end - set.base).abs()).max(0.8);
        let common = ends
            .iter()
            .all(|(e, i)| (e - end).abs() < slack && *i == ink);
        if set.columns.len() < 2 || !common || !colours || ends.len() * 10 < set.columns.len() * 8 {
            return (set.clone(), None);
        }
        // A part with a number of its own is a value.
        let own = set
            .columns
            .iter()
            .filter(|c| {
                let texts = (0..view.numbers.len())
                    .filter(|&n| {
                        let f = &view.numbers[n].frame;
                        self.free[n]
                            && f.cx() > c.x0
                            && f.cx() < c.x1
                            && f.cy() > set.base.min(end) - 2.0
                            && f.cy() < set.base.max(end) + 2.0
                    })
                    .count();
                texts > c.bars.iter().filter(|&&b| !grey(all[b].ink)).count()
            })
            .count();
        if self.named(ink) || own * 2 > set.columns.len() {
            return (set.clone(), None);
        }
        let mut out = set.clone();
        for column in &mut out.columns {
            column
                .bars
                .retain(|&b| all[b].ink != ink || (far(b) - end).abs() > slack);
        }
        out.columns.retain(|c| !c.bars.is_empty());
        if out.columns.is_empty() {
            return (set.clone(), None);
        }
        (out, Some(end))
    }

    /// Phrases that serve an axis or name one of the colours.
    fn ticks(&self, scales: &[&Scale], inks: &[Ink], bars: &[usize]) -> Vec<bool> {
        let mut taken = vec![false; self.view.phrases.len()];
        for scale in scales {
            for tick in &scale.ticks {
                taken[self.view.numbers[tick.phrase].phrase] = true;
            }
        }
        let entries = self.view.entries;
        let known = |e: &Entry| {
            e.inks
                .iter()
                .any(|i| inks.iter().any(|o| apart(*i, *o) < 40))
        };
        for entry in entries {
            // The others of a legend look like the known ones.
            let legend = || {
                entries.iter().any(|o| {
                    o.block == entry.block
                        && known(o)
                        && (o.mark.w() - entry.mark.w()).abs() < 1.0
                        && (o.mark.h() - entry.mark.h()).abs() < 1.0
                })
            };
            if (known(entry) || legend()) && !names::inside_marks(self.view, bars, entry) {
                for &p in &entry.phrases {
                    taken[p] = true;
                }
            }
        }
        taken
    }

    pub fn region(&self, region: &Region) -> Result<Plot, &'static str> {
        let whole = self.attempt(region, true);
        // Rectangles that belong to something else may hide the lines.
        match &whole {
            Ok(plot) if plot.missed <= plot.points() => whole,
            Err("no marks" | DENSE_PLOT) => whole,
            _ => match (whole, self.attempt(region, false)) {
                (Ok(a), Ok(b)) if a.points() >= b.points() => Ok(a),
                (Err(e), Err(_)) => Err(e),
                (_, Ok(b)) => Ok(b),
                (a, Err(_)) => a,
            },
        }
    }

    fn attempt(&self, region: &Region, bars: bool) -> Result<Plot, &'static str> {
        let view = self.view;
        let mut main = &self.scales[region.main];
        // Numbers at the first points of the lines follow the axis beside them.
        let outside = |s: &&Scale| {
            let gap = (region.frame.cx() - s.lane.cx()).abs();
            let from = (region.frame.cx() - main.lane.cx()).abs();
            (main.lane.cx() < region.frame.cx()) == (s.lane.cx() < region.frame.cx())
                && (from + 0.5 * main.size..from + 8.0 * main.size).contains(&gap)
                && s.min() <= main.min()
                && s.max() >= main.max()
                && main.same(s)
        };
        if let Some(axis) = self.scales.iter().find(outside) {
            main = axis;
        }
        let mut main = main.clone();
        // The axis of the chart above, or labels repeated on the other side.
        let mut other = region
            .other
            .map(|o| self.scales[o].clone())
            .filter(|o| !main.same(o));
        let pitch = main.pitch();
        let open = Frame::new(
            region.frame.x0,
            region.frame.y0 - 1.1 * pitch,
            region.frame.x1,
            region.frame.y1 + 1.1 * pitch,
        );
        // Bars on the line where one of the axes has its zero or its end.
        let sets = if bars {
            gather(view, self.sets, &open, &self.used)
        } else {
            Vec::new()
        };
        let mut best: Option<(usize, bool, Set)> = None;
        for set in sets {
            let mut count = set.columns.iter().map(|c| c.bars.len()).sum::<usize>();
            if set.columns.len() >= 3 && !varied(view, &set) {
                continue;
            }
            // A single marker on the axis is no bar.
            if let [only] = &set.columns[..]
                && only.w() < 0.06 * region.frame.w()
            {
                continue;
            }
            for second in [false, true] {
                let scale = if second {
                    other.as_mut()
                } else {
                    Some(&mut main)
                };
                let Some(scale) = scale else { continue };
                let mut trial = scale.clone();
                if pin(&mut trial, set.base).is_some() {
                    if second {
                        count = count.saturating_sub(1);
                    }
                    let top = set.columns.iter().flat_map(|c| &c.bars).all(|&b| {
                        let f = &view.marks.bars[b].frame;
                        f.y0 > open.y0 - 2.0 && f.y1 < open.y1 + 2.0
                    });
                    if top && best.as_ref().is_none_or(|(n, ..)| count > *n) {
                        best = Some((count, second, set.clone()));
                    }
                }
            }
        }
        let mut free = self.free.clone();
        let neighbour = region.neighbour.map(|i| &self.scales[i]);
        for scale in [Some(&main), other.as_ref(), neighbour]
            .into_iter()
            .flatten()
        {
            for tick in &scale.ticks {
                free[tick.phrase] = false;
            }
        }
        // Both axes write their labels in one manner.
        let level = |main: &mut Scale, other: &mut Option<Scale>| {
            if let Some(other) = other
                && main.exact != other.exact
                && (main.size - other.size).abs() < 0.03 * main.size
            {
                let (known, open) = if main.exact {
                    (main.shift, other)
                } else {
                    (other.shift, main)
                };
                open.pin(known - open.shift);
                open.exact = true;
            }
        };
        level(&mut main, &mut other);
        let mut competing_axis = None;
        let mut block = None;
        let mut track = false;
        let mut base = None;
        if let Some((_, second, set)) = best {
            let main_ticks = self.ticks(
                &[Some(&main), other.as_ref(), neighbour]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>(),
                &[],
                &[],
            );
            let Some(scale) = (if second {
                other.as_mut()
            } else {
                Some(&mut main)
            }) else {
                return Err("no axis");
            };
            // The first trial preceded axis alignment. Only the final
            // pinned axis can establish the origin of this drawing.
            let ground = pin(scale, set.base).ok_or("bar origin no longer fits")?;
            level(&mut main, &mut other);
            // Two distinct scales can share a physical zero. Neither
            // their order nor the number of bars identifies a unit.
            let rival = if second { Some(&main) } else { other.as_ref() };
            if let Some(mut axis) = rival.cloned()
                && pin(&mut axis, set.base).is_some()
            {
                competing_axis = Some((second, axis));
            }
            let scale = if second { other.as_ref() } else { Some(&main) };
            let Some(scale) = scale else {
                return Err("no axis");
            };
            let (set, end) = self.untrack(&set);
            track = end.is_some();
            let measure = Measure::Scale(scale, ground);
            let labels = self.labels(&region.frame, set.base, &main_ticks);
            let mut found = blocks(
                view,
                &set.columns,
                set.base,
                &measure,
                &|ink| self.named(ink),
                &labels,
            )?;
            for strand in &mut found.strands {
                strand.second = second;
            }
            base = Some(set.base);
            block = Some(found);
        }
        let mut frame = region.frame;
        if let Some(block) = &block {
            let extent = block
                .bars
                .iter()
                .map(|&b| view.marks.bars[b].frame)
                .reduce(|a, b| a.union(&b))
                .unwrap_or(region.frame);
            if !region.drawn {
                frame = extent;
                frame.y0 = frame.y0.min(region.frame.y0);
                frame.y1 = frame.y1.max(region.frame.y1);
            }
        }
        let mut curves: Vec<Curve>;
        if !view.flip {
            let mut wide = frame;
            wide.y0 -= 0.5 * pitch;
            wide.y1 += 0.5 * pitch;
            if !region.drawn && block.is_none() {
                wide = open;
            }
            curves = curves::lines(view, &wide);
            let zero = main.at(0.0);
            let floor = if zero > frame.y0 - 2.0 && zero < frame.y1 + 2.0 {
                zero
            } else {
                frame.y1
            };
            let areas = curves::grounded(curves::areas(view, &wide), &[floor, frame.y1]);
            curves.retain(|c| !curves::rim(c, &areas));
            curves.extend(areas);
            let dots = curves::dots(view, &wide, &mut curves);
            curves.extend(dots);
        } else {
            curves = curves::dots(view, &frame.grow(1.0), &mut []);
        }
        if !curves.is_empty() || block.is_some() {
            let ticks: Vec<f32> = main.ticks.iter().map(|t| main.at(t.value)).collect();
            let known = |ink: Ink| {
                let all = || view.entries.iter();
                let legend = |e: &Entry| all().filter(|o| o.block == e.block).count() > 1;
                all().any(|e| e.sample != Sample::Box && e.inks.contains(&ink) && legend(e))
            };
            // Beside bars that a legend names, a line that it does not name is
            // an arrow or another remark.
            let strands = block.iter().flat_map(|b| &b.strands);
            let keyed = strands.filter(|s| self.named(s.ink)).count() > 1;
            let mut levels = curves::levels(view, &frame, &ticks, &known);
            levels.retain(|c| !keyed || known(c.ink));
            curves.extend(levels);
        }
        if block.is_none() && curves.iter().all(|c| c.shape == Shape::Level) {
            return Err("no marks");
        }
        if !region.drawn && block.is_none() {
            frame = curves
                .iter()
                .map(Curve::frame)
                .reduce(|a, b| a.union(&b))
                .unwrap_or(region.frame);
            frame.y0 = frame.y0.min(region.frame.y0);
            frame.y1 = frame.y1.max(region.frame.y1);
            // Without any line the marks must stand right beside the labels.
            let tied = view.marks.segs.iter().any(|s| {
                let f = &s.frame;
                s.flat()
                    && f.gap(&main.lane).0 < 2.0 * main.size
                    && (f.x0 <= frame.x0 + 1.0 && f.x1 >= frame.x1 - 1.0)
                    && (region.frame.y0 - 2.0..region.frame.y1 + 2.0).contains(&f.cy())
            });
            if !tied && frame.gap(&main.lane).0 > 8.0 * main.size {
                return Err("marks far from the axis");
            }
        }
        // An axis known from two labels needs the drawing to agree.
        if main.ticks.len() < 3 && !main.exact {
            return Err("two labels and nothing to confirm them");
        }
        let across = self.across.iter().find(|a| {
            // Mirrored scales have their lane as (y, x).
            let lane = a.lane.flip();
            a.low() > frame.x0 - 2.0 * a.size
                && a.high() < frame.x1 + 2.0 * a.size
                && (lane.y0 - frame.y1).abs() < 3.0 * a.size
                && a.ticks.len() >= 3
                && self.fills(a, &lane, &frame)
        });
        if let Some(scale) = across {
            // An x-axis number can also sit close to a data mark. Reserve its
            // original words before looking for printed values on the plot.
            let words: std::collections::HashSet<_> = scale
                .ticks
                .iter()
                .flat_map(|t| self.cross_view.numbers[t.phrase].words.iter().copied())
                .collect();
            for (available, n) in free.iter_mut().zip(&view.numbers) {
                *available &= !n.words.iter().any(|w| words.contains(w));
            }
        }
        let mut plot = Plot {
            flip: view.flip,
            region: frame,
            scale: None,
            second: None,
            across: across.cloned(),
            slots: Vec::new(),
            pitch: 0.0,
            names: Vec::new(),
            band: Band::default(),
            side: Side::After,
            strands: Vec::new(),
            base,
            bars: Vec::new(),
            score: 0.0,
            confidence: if main.exact { 0.95 } else { 0.75 },
            sampled: false,
            missed: 0,
            label: None,
            track,
            total: None,
            tags: Vec::new(),
        };
        if let Some(block) = block {
            plot.slots = block.slots;
            plot.pitch = block.pitch;
            plot.strands = block.strands;
            plot.bars = block.bars;
        }
        let inks: Vec<Ink> = plot
            .strands
            .iter()
            .flat_map(|s| s.inks.clone())
            .chain(curves.iter().map(|c| c.ink))
            .collect();
        let taken = self.ticks(
            &[Some(&main), other.as_ref(), neighbour]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>(),
            &inks,
            &plot.bars,
        );
        if plot.slots.is_empty() {
            if self.lay(&mut plot, &curves, &taken).is_none() {
                return Err("no categories");
            }
        } else {
            self.name(&mut plot, &taken);
        }
        // Layout can use the spacing of an axis, but an inferred
        // number or date must not supply a category name.
        for name in &mut plot.names {
            if name.as_ref().is_some_and(|n| n.words.is_empty()) {
                *name = None;
            }
        }
        if !within_budget(
            plot.strands.len().saturating_add(curves.len()),
            plot.slots.len(),
        ) {
            return Err(DENSE_PLOT);
        }
        // Curves on the common slots.
        let pool = printed::pool(view, &plot.region, &free);
        for curve in &curves {
            let scale = &main;
            match self.trace(&plot, curve, scale) {
                // Among bars, a few small shapes are decoration.
                Some(strand)
                    if curve.shape == Shape::Dots
                        && plot.base.is_some()
                        && !self.named(curve.ink)
                        && strand.points.iter().flatten().count() * 2 < plot.slots.len() => {}
                Some(strand) => plot.strands.push(strand),
                None => plot.missed += curve.nodes.len(),
            }
        }

        twins(&mut plot.strands);
        self.mend(&mut plot.strands);
        // A pale grey line beside lines that a legend names is the edge of a
        // surface or part of the grid, unless it runs as far as they do or a
        // number stands at one of its ends.
        let count = |s: &Strand| s.points.iter().flatten().count();
        let known = plot.strands.iter().filter(|s| self.named(s.ink));
        let known: Vec<usize> = known.map(count).collect();
        if known.len() > 1 {
            let most = known.into_iter().max().unwrap_or(0);
            let pale = |ink: Ink| {
                let (high, low) = (ink.iter().max(), ink.iter().min());
                high.zip(low).is_some_and(|(a, b)| a - b < 20 && *b > 170)
            };
            plot.strands.retain(|s| {
                s.kind != Kind::Line
                    || self.named(s.ink)
                    || !pale(s.ink)
                    || count(s) >= most
                    || !beside(view, s, &free, &pool).is_empty()
            });
        }
        // The name of a category is no value.
        for (n, number) in view.numbers.iter().enumerate() {
            let named = |name: &band::Name| number.words.iter().any(|w| name.words.contains(w));
            free[n] &= !plot.names.iter().flatten().any(named);
        }
        plot.scale = Some(main);
        plot.second = other;
        self.sides(&mut plot, &free, &pool);
        self.gauge(&mut plot, &free, &pool);
        // Printed numbers.
        for strand in &mut plot.strands {
            confirm(view, strand, &mut free, &pool);
        }
        self.prefer(&mut plot, &mut free, &pool);
        self.loose(&mut plot, &curves, &mut free, &pool);

        let seen = plot.points();
        self.zeros(&mut plot, &mut free, &pool);
        self.tracks(&mut plot);
        self.shares(&mut plot, &mut free, &pool);
        self.totals(&mut plot, &mut free, &pool);
        if !self.settle(&mut plot, &mut free, &pool) {
            return Err("numbers contradict the axis");
        }
        if view.flip && plot.base.is_none() {
            // Dots on rows need rows with names.
            let words = |n: &band::Name| n.text.chars().filter(|c| c.is_alphabetic()).count() > 1;
            let named = plot.names.iter().flatten().filter(|n| words(n)).count();
            if named < 3 || named * 10 < plot.slots.len() * 8 {
                return Err("dots without rows");
            }
        }
        let removed = crate::leaders::cite(view, &mut plot, &mut free, &pool, &curves);
        if let Some((second, alternate)) = competing_axis
            && !printed_axis(&plot, view, second, &alternate)
        {
            return Err("ambiguous bar axis");
        }
        self.tags(&mut plot, &taken);
        plot.score = seen.saturating_sub(removed) as f32 * if region.drawn { 1.0 } else { 0.85 };
        if plot.points() == 0 {
            return Err("no values");
        }
        Ok(plot)
    }

    /// Whether a numeric axis explains its whole row. "128 256 512 768 1.5 4" are
    /// names, though three of them lie on a line.
    fn fills(&self, axis: &Scale, lane: &Frame, frame: &Frame) -> bool {
        let foreign = self.view.numbers.iter().filter(|n| {
            (n.frame.cy() - lane.cy()).abs() < 0.4 * axis.size
                && n.frame.cx() > frame.x0 - axis.size
                && n.frame.cx() < frame.x1 + axis.size
                && !n
                    .nums
                    .iter()
                    .any(|v| (axis.at(v.value) - n.frame.cx()).abs() < 1.5 * axis.size)
        });
        foreign.count() * 4 < axis.ticks.len()
    }

    /// Places of the names that end beside `base`, the zero line of bars that lie.
    /// Lines close to each other are one name.
    fn lines(&self, base: f32, taken: &[bool]) -> Vec<f32> {
        let view = self.view;
        let texts = || {
            let all = view.phrases.iter().enumerate();
            all.filter(|(i, p)| !taken[*i] && p.angle.abs() < 1.0 && p.frame.y1 < base + 0.5)
                .map(|(_, p)| p)
        };
        let Some(edge) = texts().map(|p| p.frame.y1).reduce(f32::max) else {
            return Vec::new();
        };
        let mut spans: Vec<(f32, f32, f32)> = texts()
            .filter(|p| p.frame.y1 > edge - 0.5 * p.size && p.frame.y1 > base - 4.0 * p.size)
            .map(|p| (p.frame.x0, p.frame.x1, p.size))
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut names: Vec<(f32, f32, f32)> = Vec::new();
        for span in spans {
            match names.last_mut() {
                Some(last) if span.0 - last.1 < 0.45 * span.2 => last.1 = last.1.max(span.1),
                _ => names.push(span),
            }
        }
        names.iter().map(|n| 0.5 * (n.0 + n.1)).collect()
    }

    /// Places of the names below columns that stand on `base`.
    fn labels(&self, frame: &Frame, base: f32, taken: &[bool]) -> Vec<f32> {
        if self.view.flip {
            return self.lines(base, taken);
        }
        for edge in [frame.y1, base] {
            let mut at = *frame;
            at.y1 = edge;
            let rows = band::rows(self.view, &at, Side::After, taken, 40.0);
            if let Some(row) = rows.iter().take(2).find(|r| r.items.len() >= 3) {
                return row.items.iter().map(|i| i.at).collect();
            }
        }
        Vec::new()
    }

    /// Corrects the axes by the numbers printed at the marks.
    fn gauge(&self, plot: &mut Plot, free: &[bool], pool: &[usize]) {
        for second in [false, true] {
            let slot = if second { &plot.second } else { &plot.scale };
            let Some(scale) = slot else { continue };
            let on = |s: &&Strand| s.second == second && s.own.is_none();
            let barred = |s: &Strand| matches!(s.kind, Kind::Bar | Kind::StackedBar);
            let base = plot
                .base
                .filter(|_| plot.strands.iter().filter(on).any(barred));
            let mut readings = Vec::new();
            // Never treat a segment's length as a label on the axis, even
            // when it has zero height or the number was printed beside it.
            let fits_axis = |strand: &Strand, point: &Point| {
                let zero = point.basis == Basis::FromZero
                    && !scale.log
                    && (scale.at(0.0) - point.rod.start).abs() < 0.02;
                (point.basis == Basis::Endpoint || zero)
                    && (!barred(strand) || base.is_some_and(|b| (b - point.rod.start).abs() <= 0.8))
            };
            let mut offset = 0;
            for strand in plot.strands.iter().filter(on) {
                let begin = offset;
                offset += strand.points.len();
                for (k, slot) in strand.points.iter().enumerate() {
                    let Some(point) = slot else { continue };
                    let mark = begin + k;
                    if !fits_axis(strand, point) {
                        continue;
                    }
                    readings.extend(printed::readings(self.view, &point.rod, free, pool, mark));
                }
                for (k, number) in beside(self.view, strand, free, pool) {
                    let Some(point) = &strand.points[k] else {
                        continue;
                    };
                    if !fits_axis(strand, point) {
                        continue;
                    }
                    // The side label and the endpoint search represent
                    // the same physical mark.
                    let mark = begin + k;
                    let nums = self.view.numbers[number].nums.iter();
                    readings.extend(nums.map(|num| Reading {
                        mark,
                        number,
                        at: point.rod.end,
                        value: num.value,
                        slack: num.slack(),
                    }));
                }
            }
            let Some(new) = scale.gauge(&readings, base) else {
                continue;
            };
            for strand in plot
                .strands
                .iter_mut()
                .filter(|s| s.second == second && s.own.is_none())
            {
                rescale(strand, &new);
            }
            if second {
                plot.second = Some(new);
            } else {
                plot.scale = Some(new);
            }
        }
    }

    /// Lines whose printed numbers follow a scale of their own, drawn over the
    /// bars without an axis.
    fn loose(&self, plot: &mut Plot, curves: &[Curve], free: &mut [bool], pool: &[usize]) {
        for curve in curves.iter().filter(|c| c.shape == Shape::Line) {
            let at = plot
                .strands
                .iter()
                .position(|s| s.kind == Kind::Line && s.order == curve.order);
            if let Some(at) = at
                && plot.strands[at]
                    .points
                    .iter()
                    .flatten()
                    .any(|p| p.hit.is_some())
            {
                continue;
            }
            let nodes = curve.nodes.as_slice();
            if nodes.len() < 2 {
                continue;
            }
            let half = 0.4 * plot.pitch;
            let Some((base, slope, _)) = printed::fit(self.view, nodes, half, free, pool) else {
                continue;
            };
            let own = Scale::bare(base, slope, 0.0);
            let Some(mut strand) = self.trace(plot, curve, &own) else {
                continue;
            };
            confirm(self.view, &mut strand, free, pool);
            strand.own = Some(own);
            match at {
                Some(at) => plot.strands[at] = strand,
                None => plot.strands.push(strand),
            }
        }
    }

    /// Lines without any axis whose points all carry their value.
    pub fn alone(&self) -> Vec<Plot> {
        let view = self.view;
        let mut out: Vec<Plot> = Vec::new();
        if view.flip {
            return out;
        }
        let mut curves = curves::chains(view);
        curves::dots(view, &view.page(), &mut curves);
        for (at, curve) in curves.iter().enumerate() {
            let nodes = curve.nodes.as_slice();
            if nodes.len() < 2 {
                continue;
            }
            let known = |p: &Plot| p.strands.iter().any(|s| s.order == curve.order);
            if !(3..=60).contains(&nodes.len()) || out.iter().any(known) {
                continue;
            }
            let steps: Vec<f32> = nodes.windows(2).map(|w| w[1].0 - w[0].0).collect();
            let pitch = steps.iter().copied().fold(f32::MAX, f32::min);
            if pitch < 4.0 {
                continue;
            }
            let frame = curve.frame();
            let pool = printed::pool(view, &frame, &self.free);
            if printed::fit(view, nodes, 0.4 * pitch, &self.free, &pool).is_none() {
                continue;
            }
            // Other lines over the same places belong to the chart.
            let group: Vec<Curve> = curves
                .iter()
                .enumerate()
                .filter(|(i, c)| {
                    let f = c.frame();
                    let near = f.gap(&frame).1 < 60.0;
                    *i == at
                        || near && {
                            let hits = nodes.iter().filter(|n| c.node(n.0, 1.0).is_some()).count();
                            hits >= 2
                                && f.x0 > frame.x0 - 2.0 * pitch
                                && f.x1 < frame.x1 + 2.0 * pitch
                        }
                })
                .map(|(_, c)| c.clone())
                .collect();
            if !within_budget(group.len(), nodes.len()) {
                continue;
            }
            let region = group
                .iter()
                .map(Curve::frame)
                .reduce(|a, b| a.union(&b))
                .unwrap_or(frame);
            let mut plot = Plot {
                flip: false,
                region,
                scale: None,
                second: None,
                across: None,
                slots: nodes.iter().map(|n| n.0).collect(),
                pitch,
                names: Vec::new(),
                band: Band::default(),
                side: Side::After,
                strands: Vec::new(),
                base: None,
                bars: Vec::new(),
                score: 0.0,
                confidence: 0.8,
                sampled: false,
                missed: 0,
                label: None,
                track: false,
                total: None,
                tags: Vec::new(),
            };
            let mut free = self.free.clone();
            let pool = printed::pool(view, &region, &free);
            self.loose(&mut plot, &group, &mut free, &pool);
            if plot.strands.is_empty() {
                continue;
            }
            let mut taken = self.ticks(&[], &plot.inks(), &[]);
            for hit in plot
                .strands
                .iter()
                .flat_map(|s| s.points.iter().flatten())
                .filter_map(|p| p.hit)
            {
                taken[view.numbers[hit.number].phrase] = true;
            }
            self.name(&mut plot, &taken);
            let named = plot.names.iter().flatten().count();
            if named * 10 < plot.slots.len() * 8 {
                continue;
            }
            plot.score = 0.8 * plot.points() as f32;
            out.push(plot);
        }
        out
    }

    /// Bars that agree with their numbers but not with the axis: the labels of
    /// the axis were placed by hand.
    fn prefer(&self, plot: &mut Plot, free: &mut [bool], pool: &[usize]) {
        let view = self.view;
        let (Some(base), Some(scale)) = (plot.base, &plot.scale) else {
            return;
        };
        let barred = |s: &Strand| matches!(s.kind, Kind::Bar | Kind::StackedBar) && !s.second;
        if scale.log
            || scale.ticks.len() < 3
            || scale.ticks.iter().any(|t| t.drawn)
            || plot
                .strands
                .iter()
                .flat_map(|s| s.points.iter().flatten())
                .any(|p| p.basis == Basis::Endpoint)
            || !plot.strands.iter().all(barred)
            || (scale.at(0.0) - base).abs() > 1.5
        {
            return;
        }
        let (hits, points) = (plot.hits(), plot.points());
        if points < 6 || hits * 10 > points * 7 {
            return;
        }
        let mut left = free.to_vec();
        for hit in plot
            .strands
            .iter()
            .flat_map(|s| s.points.iter().flatten())
            .filter_map(|p| p.hit)
        {
            left[hit.number] = true;
        }
        let rods: Vec<Rod> = plot
            .strands
            .iter()
            .flat_map(|s| s.points.iter().flatten().map(|p| p.rod.clone()))
            .collect();
        let Some((slope, count)) = printed::calibrate(view, &rods, &left, pool) else {
            return;
        };
        if count * 10 < points * 9 || count < hits + 3 {
            return;
        }
        let new = scale.through(base, slope);
        for strand in &mut plot.strands {
            rescale(strand, &new);
            for point in strand.points.iter_mut().flatten() {
                point.hit = None;
            }
            confirm(view, strand, &mut left, pool);
        }
        plot.scale = Some(new);
        free.copy_from_slice(&left);
    }

    /// The number at the usual place of its mark is its value, whatever the
    /// length of the mark: charts drawn by hand are not always true to scale.
    /// Where most numbers contradict the lengths, the scale is misunderstood,
    /// and only values that agree with their numbers stay. Returns whether
    /// anything is left.
    fn settle(&self, plot: &mut Plot, free: &mut [bool], pool: &[usize]) -> bool {
        let view = self.view;
        let barred = |s: &Strand| matches!(s.kind, Kind::Bar | Kind::StackedBar) && !s.share;
        // How far beyond the end of a bar its number stands, in heights of the
        // text; `None` inside the bar.
        let place = |rod: &Rod, number: usize| -> Option<Option<f32>> {
            let n = &view.numbers[number];
            let f = &n.frame;
            if (f.cx() - rod.frame.cx()).abs() > 0.35 * n.size {
                return None;
            }
            let (low, high) = (rod.start.min(rod.end), rod.start.max(rod.end));
            if f.cy() > low && f.cy() < high {
                return Some(None);
            }
            let gap = if rod.end <= rod.start {
                rod.end - f.y1
            } else {
                f.y0 - rod.end
            } / n.size;
            (-0.5..1.5).contains(&gap).then_some(Some(gap))
        };
        let rods = plot.strands.iter().filter(|s| barred(s));
        let points: Vec<&Point> = rods.flat_map(|s| s.points.iter().flatten()).collect();
        let hits: Vec<(&Rod, usize)> = points
            .iter()
            .filter_map(|p| Some((&p.rod, p.hit.filter(|h| h.firm)?.number)))
            .collect();
        let places: Vec<Option<f32>> = hits.iter().filter_map(|(r, n)| place(r, *n)).collect();
        let mut gaps: Vec<f32> = places.iter().flatten().copied().collect();
        gaps.sort_by(f32::total_cmp);
        let inside = places.iter().filter(|p| p.is_none()).count();
        let style = |n: usize| {
            let style = view.numbers[n].nums.first().map(|n| &n.style);
            style.map(|s| (s.prefix.clone(), s.suffix.clone()))
        };
        let own = match hits.first() {
            Some((_, n)) => style(*n),
            None => plot
                .scale
                .as_ref()
                .map(|s| (s.style.prefix.clone(), s.style.suffix.clone())),
        };
        let usual = |p: Option<f32>| match p {
            None => hits.is_empty() || inside > 1,
            Some(gap) if hits.is_empty() => gap < 1.0,
            Some(gap) => gaps.len() > 1 && (gap - gaps[gaps.len() / 2]).abs() < 0.35,
        };
        // A number that does not fit into its bar is set right behind the end.
        let spilled = |rod: &Rod, n: usize, place: Option<f32>| {
            let room = (rod.start - rod.end).abs();
            inside > 1
                && room < view.numbers[n].frame.h() + 0.7 * view.numbers[n].size
                && place.is_some_and(|gap| gap < 1.0)
        };
        // Marks and the numbers that can only belong to them.
        let mut pairs: Vec<(usize, usize, usize)> = Vec::new();
        let mut marks: BTreeMap<usize, usize> = BTreeMap::new();
        for (i, strand) in plot.strands.iter().enumerate().filter(|(_, s)| barred(s)) {
            for (k, point) in strand.points.iter().enumerate() {
                let Some(point) = point.as_ref().filter(|p| p.hit.is_none()) else {
                    continue;
                };
                let mut near = pool.iter().copied().filter(|&n| {
                    let rod = &point.rod;
                    let fits = |p: Option<f32>| usual(p) || spilled(rod, n, p);
                    free[n] && style(n) == own && place(rod, n).is_some_and(fits)
                });
                let first = near.next();
                for n in first.into_iter().chain(near.by_ref()) {
                    *marks.entry(n).or_default() += 1;
                    pairs.push((i, k, n));
                }
            }
        }
        let clear = |&(i, k, n): &(usize, usize, usize)| {
            marks[&n] == 1 && pairs.iter().filter(|p| (p.0, p.1) == (i, k)).count() == 1
        };
        let sure: Vec<(usize, usize, usize)> = pairs.iter().copied().filter(clear).collect();
        if sure.is_empty() {
            return true;
        }
        if hits.len() * 10 < (hits.len() + sure.len()) * 6 {
            if sure.len() < 3 {
                return true;
            }
            for point in plot.strands.iter_mut().flat_map(|s| &mut s.points) {
                if point.as_ref().is_some_and(|p| p.hit.is_none()) {
                    *point = None;
                }
            }
            return plot.hits() > 0;
        }
        for (i, k, number) in sure {
            let Some(point) = &mut plot.strands[i].points[k] else {
                continue;
            };
            let nums = &view.numbers[number].nums;
            let off = |v: f64| (v - point.value).abs();
            let best = nums
                .iter()
                .min_by(|a, b| off(a.value).total_cmp(&off(b.value)));
            let Some(num) = best else { continue };
            // A bar below the axis may leave the sign to its direction.
            let value =
                if printed::implied_negative(&view.numbers[number].text, num.value, point.value) {
                    -num.value
                } else {
                    num.value
                };
            free[number] = false;
            point.hit = Some(Hit {
                number,
                value,
                decimals: num.decimals,
                firm: false,
            });
        }
        true
    }

    /// Values of zero have no bar. What shows them is a stroke in the colour of
    /// the series on the line where the bar would begin, or their number there.
    /// Where neither is found the value stays empty: it may as well be missing.
    fn zeros(&self, plot: &mut Plot, free: &mut [bool], pool: &[usize]) {
        let Some(base) = plot.base else { return };
        let hits = plot.hits();
        // Where most bars carry their number, a zero has one too.
        let told = hits >= 3 && hits * 10 >= plot.points() * 6;
        if !told {
            // Numbers at the bars that do not agree with the axis.
            let rods = plot.strands.iter().flat_map(|s| s.points.iter().flatten());
            let open = rods.filter(|p| p.hit.is_none());
            let odd = open.filter(|p| !printed::near(self.view, &p.rod, free, pool).is_empty());
            if odd.count() * 4 > plot.points() {
                return;
            }
        }
        let slots = plot.slots.clone();
        for i in 0..plot.strands.len() {
            let strand = &plot.strands[i];
            let stacked = strand.kind == Kind::StackedBar;
            if !(strand.kind == Kind::Bar || stacked) || strand.points.iter().all(Option::is_some) {
                continue;
            }
            let bars: Vec<&Rod> = strand.points.iter().flatten().map(|p| &p.rod).collect();
            // Where the bars of this series stand beside the middle of a slot.
            let mut offs: Vec<f32> = strand
                .points
                .iter()
                .zip(&slots)
                .filter_map(|(p, s)| p.as_ref().map(|p| p.rod.frame.cx() - s))
                .collect();
            offs.sort_by(f32::total_cmp);
            let (Some(&off), Some(half)) = (
                offs.get(offs.len() / 2),
                bars.first().map(|rod| match rod.frame.w() {
                    w if w > 0.0 => 0.5 * w,
                    _ => rod.half,
                }),
            ) else {
                continue;
            };
            let scale = if strand.second {
                &plot.second
            } else {
                &plot.scale
            };
            let scale = scale
                .as_ref()
                .filter(|s| !s.log && (s.at(0.0) - base).abs() < 1.0);
            let place = Place {
                base,
                half,
                up: bars.iter().all(|rod| rod.end <= rod.start),
                down: bars.iter().all(|rod| rod.end >= rod.start),
            };
            let strokes: Vec<f32> = match scale {
                Some(_) if !stacked => {
                    let all = self.strokes(&strand.inks, base, half);
                    // A stroke under every bar says nothing about zeros.
                    let under = |x: &f32| {
                        let mut rods = bars.iter();
                        rods.any(|rod| (rod.frame.cx() - x).abs() < half)
                    };
                    if all.iter().any(under) {
                        Vec::new()
                    } else {
                        all
                    }
                }
                _ => Vec::new(),
            };
            let mut found: Vec<(usize, f32, Option<usize>)> = Vec::new();
            for (k, slot) in slots.iter().enumerate() {
                let at = slot + off;
                if plot.strands[i].points[k].is_some() {
                    continue;
                }
                if strokes.iter().any(|x| (x - at).abs() < 0.3 * half) {
                    let number = self.nought(plot, free, pool, &place, at, false);
                    found.push((k, base, number));
                } else if stacked {
                    if told && let Some(level) = level(&plot.strands, i, k, base) {
                        let number = pool.iter().copied().find(|&n| {
                            let number = &self.view.numbers[n];
                            free[n]
                                && nil(number).is_some()
                                && (number.frame.cy() - level).abs() < 0.4 * number.size
                                && (number.frame.cx() - at).abs() < 0.3 * half
                        });
                        found.extend(number.map(|n| (k, level, Some(n))));
                    }
                } else if told || scale.is_some() {
                    let number = self.nought(plot, free, pool, &place, at, told);
                    found.extend(number.map(|n| (k, base, Some(n))));
                }
            }
            let grain = scale.map_or(0.0, |s| s.grain(base));
            for (k, level, number) in found {
                let num = number.and_then(|n| {
                    free[n] = false;
                    Some((n, nil(&self.view.numbers[n])?))
                });
                let at = slots[k] + off;
                let value = num.as_ref().map_or(0.0, |(_, num)| num.value);
                plot.strands[i].points[k] = Some(Point {
                    bar: None,
                    basis: Basis::Segment,
                    value,
                    grain: if num.is_some() { 0.0 } else { grain },
                    rod: Rod {
                        frame: Frame::new(at, level, at, level),
                        end: level,
                        start: level,
                        half,
                        value: Some((0.0, grain)),
                    },
                    hit: num.map(|(number, num)| Hit {
                        number,
                        value: num.value,
                        decimals: num.decimals,
                        firm: true,
                    }),
                });
            }
        }
    }

    /// Short strokes along the base that are as wide as a bar.
    fn strokes(&self, inks: &[Ink], base: f32, half: f32) -> Vec<f32> {
        let segs = self.view.marks.segs.iter();
        segs.filter(|s| {
            s.flat()
                && inks.contains(&s.ink)
                && (s.frame.cy() - base).abs() <= s.width.max(0.6)
                && (0.5..1.35).contains(&(s.frame.w() / (2.0 * half)))
        })
        .map(|s| s.frame.cx())
        .collect()
    }

    /// The number zero that stands where the bar of a value would begin. The bars
    /// around it may carry their numbers as well (`told`); if not, the number
    /// must be alone and exactly in its place.
    fn nought(
        &self,
        plot: &Plot,
        free: &[bool],
        pool: &[usize],
        place: &Place,
        at: f32,
        told: bool,
    ) -> Option<usize> {
        let view = self.view;
        let gap = |n: &Number| {
            let f = &n.frame;
            let above = place.base - f.y1;
            let below = f.y0 - place.base;
            match (place.up, place.down) {
                (true, false) => above,
                (false, true) => below,
                _ => above.max(below),
            }
        };
        let name = |n: &Number| {
            let mut names = plot.names.iter().flatten();
            names.any(|name| name.words.iter().any(|w| n.words.contains(w)))
        };
        let stands = |n: &Number| {
            let near = (-0.3 * n.size..1.2 * n.size).contains(&gap(n));
            let off = (n.frame.cx() - at).abs();
            let slack = if told {
                0.5 * place.half.max(0.4 * n.size)
            } else {
                0.2 * place.half + 0.1 * n.size
            };
            near && off < slack && nil(n).is_some() && !name(n)
        };
        let found = pool
            .iter()
            .copied()
            .find(|&n| free[n] && stands(&view.numbers[n]))?;
        if told {
            return Some(found);
        }
        let zero = &view.numbers[found];
        let lonely = view.phrases[zero.phrase].words.len() == zero.words.len() && !zero.turned;
        // A row of numbers is a scale, names or a table; a second number at the
        // place leaves open which one is meant.
        let clash = view.numbers.iter().enumerate().any(|(k, n)| {
            let row = (n.frame.cy() - zero.frame.cy()).abs() < 0.3 * zero.size
                && (n.frame.cx() - at).abs() > place.half;
            let rival = (n.frame.cx() - at).abs() < 0.8 * place.half && gap(n) < 3.0 * n.size;
            k != found && free[k] && (row && nil(n).is_none() || rival)
        });
        (lonely && !clash).then_some(found)
    }

    /// Parts of a stack are often labelled with their share of the whole, while
    /// the axis measures the whole itself.
    fn shares(&self, plot: &mut Plot, free: &mut [bool], pool: &[usize]) {
        let stacked = |s: &Strand| s.kind == Kind::StackedBar && !s.second;
        if plot.strands.iter().filter(|s| stacked(s)).count() < 2 {
            return;
        }
        let whole: Vec<f64> = (0..plot.slots.len())
            .map(|i| {
                let parts = plot.strands.iter().filter(|s| stacked(s));
                parts
                    .filter_map(|s| s.points[i].as_ref())
                    .map(|p| p.value.abs())
                    .sum()
            })
            .collect();
        let mut trial = plot.strands.clone();
        let (mut hits, mut all, mut before) = (0, 0, 0);
        let mut left = free.to_vec();
        for strand in trial.iter_mut().filter(|s| stacked(s)) {
            for (i, point) in strand.points.iter_mut().enumerate() {
                let Some(point) = point else { continue };
                if let Some(hit) = &point.hit {
                    before += 1;
                    left[hit.number] = true;
                }
                if whole[i] <= 0.0 {
                    continue;
                }
                let k = 100.0 / whole[i];
                point.value *= k;
                point.grain *= k;
                point.rod.value = Some((point.value, point.grain));
            }
            strand.share = true;
            confirm(self.view, strand, &mut left, pool);
            all += strand.points.iter().flatten().count();
            hits += strand
                .points
                .iter()
                .flatten()
                .filter(|p| p.hit.is_some())
                .count();
        }
        let percent = trial
            .iter()
            .filter(|s| stacked(s))
            .flat_map(|s| s.points.iter().flatten())
            .filter_map(|p| p.hit)
            .try_fold(0_usize, |n, h| {
                Some(n + usize::from(h.percentage(self.view)?))
            });
        let Some(percent) = percent else { return };
        if hits >= 4 && hits * 10 >= all * 6 && percent * 2 >= hits && hits > before + all / 4 {
            plot.strands = trial;
            free.copy_from_slice(&left);
        }
    }

    /// The sum printed beyond the end of a stack.
    fn totals(&self, plot: &mut Plot, free: &mut [bool], pool: &[usize]) {
        let stacked = |s: &Strand| s.kind == Kind::StackedBar;
        let Some(first) = plot.strands.iter().find(|s| stacked(s)) else {
            return;
        };
        if plot
            .strands
            .iter()
            .filter(|s| stacked(s))
            .any(|s| s.second != first.second || s.own.is_some())
        {
            return;
        }
        let (second, half) = (
            first.second,
            first
                .points
                .iter()
                .flatten()
                .map(|p| p.rod.half)
                .fold(0.0, f32::max),
        );
        let view = self.view;
        let Some(base) = plot.base else { return };
        let scale = if second {
            plot.second.as_ref()
        } else {
            plot.scale.as_ref()
        };
        // Value of one point of length where no axis tells it.
        let slope = |points: &[&Point]| -> f64 {
            let length: f32 = points.iter().map(|p| (p.rod.end - p.rod.start).abs()).sum();
            let sum: f64 = points.iter().map(|p| p.value.abs()).sum();
            sum / f64::from(length.max(0.1))
        };
        let mut strand = Strand {
            kind: Kind::Bar,
            points: vec![None; plot.slots.len()],
            order: usize::MAX,
            inks: Vec::new(),
            ink: [0, 0, 0],
            share: false,
            ..first.clone()
        };
        // Commit the reservations only if a total series is retained.
        let mut left = free.to_vec();
        let mut parts = 0;
        for i in 0..plot.slots.len() {
            let mut points: Vec<&Point> = plot
                .strands
                .iter()
                .filter(|s| stacked(s))
                .filter_map(|s| s.points[i].as_ref())
                .filter(|p| (p.rod.end - p.rod.start).abs() > 0.01)
                .collect();
            points.sort_by(|a, b| {
                (a.rod.start - base)
                    .abs()
                    .total_cmp(&(b.rod.start - base).abs())
            });
            let Some(bottom) = points.first() else {
                continue;
            };
            let first = &bottom.rod;
            let direction = (first.end - first.start).signum();
            if bottom.basis == Basis::Segment
                || (first.start - base).abs() > 0.8
                || points.iter().any(|p| {
                    (p.rod.end - p.rod.start) * direction <= 0.0
                        || (p.rod.frame.cx() - first.frame.cx()).abs() > 0.8
                })
                || points.windows(2).any(|w| {
                    w[1].basis != Basis::Segment || (w[0].rod.end - w[1].rod.start).abs() > 0.8
                })
            {
                continue;
            }
            parts = parts.max(points.len());
            for far in [f32::min, f32::max] {
                let end = points.iter().map(|p| p.rod.end).fold(base, far);
                if (end - base).abs() < 0.5 || strand.points[i].is_some() {
                    continue;
                }
                // A total follows the bottom piece on the same side of
                // the baseline. An upper segment alone cannot establish it.
                let basis = if scale.is_some() {
                    bottom.basis
                } else {
                    Basis::FromZero
                };
                let (value, grain) = match scale {
                    Some(scale) => (basis.read(scale, base, end), scale.grain(end)),
                    None => {
                        let k = slope(&points);
                        let sign = points[0].value.signum();
                        (sign * k * f64::from((end - base).abs()), k)
                    }
                };
                let at = points[0].rod.frame.cx();
                let found = pool.iter().copied().find_map(|n| {
                    let number = &view.numbers[n];
                    let f = &number.frame;
                    let gap = if end < base { end - f.y1 } else { f.y0 - end };
                    let near = gap > -0.4 * number.size && gap < 2.6 * number.size;
                    if !left[n] || !near || (f.cx() - at).abs() > half.max(0.55 * number.size) {
                        return None;
                    }
                    let fits = |v: f64, slack: f64| {
                        (v - value).abs() <= slack + 1.6 * grain + 0.012 * value.abs()
                    };
                    let num = number.nums.iter().find(|v| fits(v.value, v.slack()))?;
                    Some((n, num.value, num.decimals))
                });
                let Some((number, value, decimals)) = found else {
                    continue;
                };
                left[number] = false;
                strand.points[i] = Some(Point {
                    bar: None,
                    basis,
                    value,
                    grain,
                    rod: Rod {
                        frame: Frame::new(at, end, at, end),
                        end,
                        start: base,
                        half,
                        value: Some((value, grain)),
                    },
                    hit: Some(Hit {
                        number,
                        value,
                        decimals,
                        firm: true,
                    }),
                });
            }
        }
        let count = strand.points.iter().flatten().count();
        let filled = (0..plot.slots.len())
            .filter(|&i| {
                plot.strands
                    .iter()
                    .any(|s| stacked(s) && s.points[i].is_some())
            })
            .count();
        if parts >= 2 && count >= 2 && count * 10 >= filled * 6 {
            free.copy_from_slice(&left);
            plot.total = Some(plot.strands.len());
            plot.strands.push(strand);
        }
    }

    /// Takes out what only fills up the length of the others to a common whole:
    /// the track behind a progress bar, or the rest of it.
    fn tracks(&self, plot: &mut Plot) {
        let hits = |s: &Strand| {
            s.points
                .iter()
                .flatten()
                .filter(|p| p.hit.is_some())
                .count()
        };
        if plot.strands.len() < 2 || plot.strands.iter().map(hits).sum::<usize>() < 2 {
            return;
        }
        let bars = |s: &Strand| matches!(s.kind, Kind::Bar | Kind::StackedBar);
        let at = plot.strands.iter().position(|s| {
            let ends: Vec<f32> = s.points.iter().flatten().map(|p| p.rod.end).collect();
            let grey = s
                .ink
                .iter()
                .max()
                .zip(s.ink.iter().min())
                .is_some_and(|(a, b)| a - b < 20);
            bars(s) && grey && hits(s) == 0 && !self.named(s.ink) && ends.len() >= 2 && {
                let long = s
                    .points
                    .iter()
                    .flatten()
                    .map(|p| (p.rod.end - plot.base.unwrap_or(p.rod.end)).abs());
                let slack = (0.015 * long.fold(0.0, f32::max)).max(0.8);
                ends.iter().all(|e| (e - ends[0]).abs() < slack)
            }
        });
        if let Some(at) = at {
            plot.track = true;
            plot.strands.remove(at);
            if plot.strands.iter().filter(|s| bars(s)).count() == 1 {
                for s in plot.strands.iter_mut().filter(|s| bars(s)) {
                    s.kind = Kind::Bar;
                }
            }
        }
    }

    /// Chooses the axis of each series of a chart with two.
    fn sides(&self, plot: &mut Plot, free: &[bool], pool: &[usize]) {
        let (Some(main), Some(second)) = (plot.scale.clone(), plot.second.clone()) else {
            return;
        };
        let view = self.view;
        let ink_of = |scale: &Scale| {
            let mut inks: Vec<Option<Ink>> = scale
                .ticks
                .iter()
                .map(|t| view.numbers[t.phrase].ink)
                .collect();
            inks.dedup();
            (inks.len() == 1).then(|| inks[0]).flatten()
        };
        let (ink_a, ink_b) = (ink_of(&main), ink_of(&second));
        // Reading order and the presence of bars do not assign a line
        // to either scale. Keep independent evidence from this panel.
        let panel = if plot.flip {
            plot.region.flip()
        } else {
            plot.region
        };
        let near = panel.grow(40.0);
        plot.strands.retain_mut(|strand| {
            if matches!(strand.kind, Kind::Bar | Kind::StackedBar) {
                return true;
            }
            let mut matches = view.entries.iter().filter(|e| {
                near.touches(&e.mark)
                    && e.inks.contains(&strand.ink)
                    && e.sample == strand.sample
                    && e.dashed == strand.dashed
                    && e.hollow == strand.hollow
            });
            let entry = matches
                .next()
                .filter(|_| matches.next().is_none())
                .map(|e| e.text.to_lowercase());
            let says = |words: &[&str]| {
                entry
                    .as_ref()
                    .is_some_and(|t| words.iter().any(|w| t.contains(w)))
            };
            let hand = |marks: &[&str]| {
                entry.as_ref().is_some_and(|t| {
                    t.split('(').skip(1).any(|part| {
                        let inner = part.split(')').next().unwrap_or("").replace(['.', ' '], "");
                        marks.contains(&inner.as_str())
                    })
                })
            };
            let on_right = says(&[
                "(rhs",
                "right axis",
                "right scale",
                "right-hand",
                "(right",
                "rhs)",
                "right y",
            ]) || hand(&["r", "rh", "rs", "ra", "rha"]);
            let on_left = says(&[
                "(lhs",
                "left axis",
                "left scale",
                "left-hand",
                "(left",
                "lhs)",
                "left y",
            ]) || hand(&["l", "lh", "ls", "la", "lha"]);
            let right_is_second = second.lane.cx() > main.lane.cx();
            let mut trial = strand.clone();
            rescale(&mut trial, &second);
            let hits = |s: &Strand, axis: &Scale| {
                let mut free = free.to_vec();
                for &i in pool {
                    free[i] &= view.numbers[i]
                        .nums
                        .iter()
                        .any(|n| !n.loose && axis.style.allows(&n.style));
                }
                let mut s = s.clone();
                confirm(view, &mut s, &mut free, pool);
                s.points
                    .iter()
                    .flatten()
                    .filter(|p| p.hit.is_some())
                    .count()
            };
            let (a, b) = (hits(strand, &main), hits(&trial, &second));
            let samples = strand.points.iter().flatten().count();
            let printed = (a.abs_diff(b) >= 2 && a.max(b) * 2 >= samples && a.min(b) * 2 < samples)
                .then_some(b > a);
            let key = (on_right != on_left).then_some(on_right == right_is_second);
            let color = (ink_a != ink_b
                && (ink_b == Some(strand.ink) || ink_a == Some(strand.ink)))
            .then_some(ink_b == Some(strand.ink));
            let mut votes = [key, printed, color].into_iter().flatten();
            let Some(choose) = votes.next() else {
                return false;
            };
            if on_right && on_left || votes.any(|v| v != choose) {
                return false;
            }
            if choose {
                *strand = trial;
                strand.second = true;
            }
            true
        });
    }

    /// Slots of a chart without bars.
    fn lay(&self, plot: &mut Plot, curves: &[Curve], taken: &[bool]) -> Option<()> {
        let view = self.view;
        let frame = plot.region;
        let mut own: Vec<Vec<f32>> = curves
            .iter()
            .filter(|c| c.nodes.len() >= 2)
            .map(|c| c.nodes.iter().map(|d| d.0).collect())
            .collect();
        // Where most lines have their vertices in the same places, one with
        // others, such as a line painted dash by dash, does not tell the places.
        let ends = |o: &[f32]| {
            let first = o.iter().copied().fold(f32::MAX, f32::min);
            (first, o.iter().copied().fold(f32::MIN, f32::max))
        };
        let spans: Vec<(f32, f32)> = own.iter().map(|o| ends(o)).collect();
        let shared = |i: usize| {
            let (mut met, mut all) = (0, 0);
            for x in &own[i] {
                // Beyond the ends of the others nothing contradicts.
                let beside = |j: &usize| *j != i && *x > spans[*j].0 && *x < spans[*j].1;
                let mut others = (0..own.len()).filter(beside).peekable();
                if others.peek().is_some() {
                    all += 1;
                    let same = |j: usize| own[j].iter().any(|y| (x - y).abs() < 0.7);
                    met += usize::from(others.any(same));
                }
            }
            met * 2 > all || all == 0
        };
        if (3..=40).contains(&own.len()) && own.iter().map(Vec::len).sum::<usize>() < 4000 {
            let agree: Vec<bool> = (0..own.len()).map(shared).collect();
            if agree.iter().filter(|a| **a).count() * 3 >= own.len() * 2 {
                let mut agree = agree.into_iter();
                own.retain(|_| agree.next().unwrap_or(true));
            }
        }
        let mut xs: Vec<f32> = own.into_iter().flatten().collect();
        xs.sort_by(f32::total_cmp);
        let mut nodes: Vec<(f32, u32)> = Vec::new();
        for x in xs {
            match nodes.last_mut() {
                Some((mean, n)) if x - *mean < 0.7 => {
                    *mean = (*mean * *n as f32 + x) / (*n + 1) as f32;
                    *n += 1;
                }
                _ => nodes.push((x, 1)),
            }
        }
        let nodes: Vec<f32> = nodes.into_iter().map(|n| n.0).collect();
        let (first, last) = (*nodes.first()?, *nodes.last()?);
        // The labels nearest below.
        let mut rows = band::stacked(band::rows(view, &frame, Side::After, taken, 60.0));
        rows.iter_mut().for_each(|r| band::centre(r, &nodes));
        let calendar_row = rows.iter().find(|r| r.items.len() >= 2 || rows.len() == 1);
        let labels: Vec<(f32, &str)> = calendar_row
            .map(|r| r.items.iter().map(|i| (i.at, i.text.as_str())).collect())
            .unwrap_or_default();
        let calendar = Calendar::fit(&labels);
        if curves.iter().any(|c| c.soft) {
            let (slots, pitch, sure) =
                self.steps(plot.across.as_ref(), &labels, calendar.as_ref(), curves)?;
            plot.slots = slots;
            plot.pitch = pitch;
            plot.sampled = !sure;
            self.name(plot, taken);
            if let Some(across) = &plot.across
                && plot.names.iter().flatten().count() < plot.slots.len()
            {
                let names = plot.slots.iter().map(|x| {
                    let slack = 0.1 * f64::from(pitch) * across.grain(*x);
                    let (value, decimals) = crate::num::plainest(across.value(*x), slack);
                    Some(band::Name {
                        text: crate::num::write(value, decimals, &across.style),
                        words: Vec::new(),
                    })
                });
                plot.names = names.collect();
            }
            return (plot.names.iter().flatten().count() * 5 >= plot.slots.len() * 2).then_some(());
        }
        if nodes.len() >= 2 {
            let mut steps: Vec<f32> = nodes.windows(2).map(|w| w[1] - w[0]).collect();
            steps.sort_by(f32::total_cmp);
            let step = steps[steps.len() / 4].max(steps[0]);
            let even = nodes.iter().all(|x| {
                let t = (x - first) / step;
                (t - t.round()).abs() < 0.16
            });
            let count = ((last - first) / step).round() as usize + 1;
            // Smoothed lines have vertices in step, but not in step with time.
            let timely = calendar.as_ref().is_none_or(|c| {
                let years = c.slope().abs() * f64::from(last - first)
                    / (count.max(2) - 1) as f64
                    / f64::from(c.form.rate.max(1));
                // Months, quarters, halves and whole years.
                let months = years * 12.0;
                let usual = |n: &f64| (months / n - 1.0).abs() < 0.03;
                count <= 24
                    || [1.0, 2.0, 3.0, 4.0, 6.0].iter().any(usual)
                    || usual(&(12.0 * years.round().max(1.0)))
            });
            if even && timely && count <= 90 {
                plot.pitch = (last - first) / (count - 1) as f32;
                plot.slots = (0..count).map(|i| first + i as f32 * plot.pitch).collect();
                self.name(plot, taken);
                let named = plot.names.iter().flatten().count();
                if named * 5 >= count * 2 {
                    return Some(());
                }
                plot.slots.clear();
                plot.names.clear();
                plot.band = Band::default();
            }
        }
        // A few vertices on a numeric axis are the data.
        let own = |x: f32| {
            let lines = curves.iter().filter(|c| c.shape != Shape::Level);
            lines.fold((0, 0), |(n, all), c| {
                (n + usize::from(c.node(x, 0.8).is_some()), all + 1)
            })
        };
        if let Some(across) = &plot.across
            && (3..=40).contains(&nodes.len())
            && nodes.iter().all(|x| {
                let (n, all) = own(*x);
                n * 2 >= all
            })
        {
            plot.pitch = nodes
                .windows(2)
                .map(|w| w[1] - w[0])
                .fold(f32::MAX, f32::min);
            plot.names = nodes
                .iter()
                .map(|x| {
                    let slack = 0.4 * across.grain(*x);
                    let (value, decimals) = crate::num::plainest(across.value(*x), slack);
                    Some(band::Name {
                        text: crate::num::write(value, decimals, &across.style),
                        words: Vec::new(),
                    })
                })
                .collect();
            plot.slots = nodes;
            return Some(());
        }
        // Too many or uneven vertices: read the line at regular places.
        if let Some(mut calendar) = calendar {
            let step = calendar.slope().abs();
            if labels.len() >= 2 {
                self.midway(&frame, &labels, &mut calendar);
            }
            let (from, to) = (calendar.step(first), calendar.step(last));
            let span = (to - from).abs();
            let rate = f64::from(calendar.form.rate);
            // Whole steps of the labels, or parts of a year where the line has
            // vertices as close as that.
            let mut gaps: Vec<f32> = nodes.windows(2).map(|w| w[1] - w[0]).collect();
            gaps.sort_by(f32::total_cmp);
            let apart = gaps
                .get(gaps.len() / 2)
                .map_or(1.0, |g| f64::from(*g) * step);
            let mut fine = 1.0;
            if rate > 0.0 {
                // Smoothed lines have vertices between the steps.
                let met = |parts: f64| {
                    let (mut x, mut y) = (0.0, 0.0);
                    for node in &nodes {
                        let turn = calendar.step(*node) * parts / rate * std::f64::consts::TAU;
                        x += turn.cos();
                        y += turn.sin();
                    }
                    apart * parts / rate < 0.4 || x.hypot(y) > 0.6 * nodes.len() as f64
                };
                for parts in [2.0, 4.0, 12.0] {
                    if rate <= parts
                        && met(parts)
                        && apart * parts / rate < 1.4
                        && fine * apart < 0.7
                        && span / rate * parts <= 130.0
                    {
                        fine = parts / rate;
                    }
                }
            }
            // Coarser steps keep the places of the printed labels.
            let mut printed: Vec<f64> = labels
                .iter()
                .map(|l| (calendar.step(l.0) * fine).round())
                .collect();
            printed.sort_by(f64::total_cmp);
            printed.dedup();
            let stride = printed
                .windows(2)
                .map(|w| w[1] - w[0])
                .fold(f64::MAX, f64::min);
            let origin = printed.first().map_or(0, |p| *p as i64);
            let mut every = 1i64;
            while span * fine / every as f64 > 130.0
                || stride < 1e6 && (stride / every as f64).fract() != 0.0 && every < stride as i64
            {
                every += 1;
            }
            let lowest = (from.min(to) * fine - 0.15).ceil() as i64;
            let highest = (from.max(to) * fine + 0.15).floor() as i64;
            let mut n = lowest + (origin - lowest).rem_euclid(every);
            while n <= highest {
                let at = calendar.at(n as f64 / fine);
                if let Some(name) = calendar.name(at, 1.0 / fine) {
                    plot.slots.push(at.clamp(first, last));
                    plot.names.push(Some(band::Name {
                        text: name,
                        words: Vec::new(),
                    }));
                }
                n += every;
            }
            // Cite only the row that supplied the calendar fit. A matching
            // date on another line, or beside another point, is not a citation.
            plot.pitch = (1.0 / (step * fine)) as f32;
            if let Some(row) = calendar_row {
                let margin = 0.4 * plot.pitch;
                for (slot, &at) in plot.names.iter_mut().zip(&plot.slots) {
                    let Some(name) = slot else { continue };
                    let mut nearby = row.items.iter().filter(|i| (i.at - at).abs() < margin);
                    if let Some(item) = nearby.next()
                        && nearby.next().is_none()
                        && item.text.trim() == name.text
                    {
                        name.words = item.words.clone();
                    }
                }
                plot.band.frame = Some(row.frame);
            }
            return (!plot.slots.is_empty()).then_some(());
        }
        if let Some(across) = plot.across.clone() {
            // A numeric axis: the ticks and four places between them.
            let step = across.pitch() / 5.0;
            let mut at = across.low() - 5.0 * step;
            while at <= across.high() + 5.0 * step {
                if at >= first - 0.3 && at <= last + 0.3 {
                    plot.slots.push(at.clamp(first, last));
                    let value = across.value(at);
                    let decimals =
                        decimals(across.grain(at) * f64::from(step) * 0.1).min(across.decimals + 2);
                    plot.names.push(Some(band::Name {
                        text: crate::num::write(value, decimals, &across.style),
                        words: Vec::new(),
                    }));
                }
                at += step;
            }
            plot.pitch = step;
            plot.sampled = true;
            return (!plot.slots.is_empty()).then_some(());
        }
        if labels.len() >= 2 {
            plot.slots = labels
                .iter()
                .map(|l| l.0)
                .filter(|x| *x > first - 2.0 && *x < last + 2.0)
                .collect();
            if plot.slots.len() >= 2 {
                plot.pitch = plot
                    .slots
                    .windows(2)
                    .map(|w| w[1] - w[0])
                    .fold(f32::MAX, f32::min);
                plot.sampled = true;
                self.name(plot, taken);
                return Some(());
            }
        }
        None
    }

    /// The categories of lines that were followed in a picture: the widest steps
    /// along the axis on which nearly all their bends lie. The last value tells
    /// whether there are such steps.
    fn steps(
        &self,
        across: Option<&Scale>,
        labels: &[(f32, &str)],
        calendar: Option<&Calendar>,
        curves: &[Curve],
    ) -> Option<(Vec<f32>, f32, bool)> {
        let soft = || curves.iter().filter(|c| c.soft && c.dots.len() > 1);
        let first = soft().map(Curve::x0).reduce(f32::min)?;
        let last = soft().map(Curve::x1).reduce(f32::max)?;
        // Every bend with its size; the ends of a line are data as well.
        let mut bends: Vec<(f32, f32)> = Vec::new();
        for curve in soft() {
            let dots = curves::simple(&curve.dots, 0.7 + 0.25 * curve.width.min(4.0));
            bends.extend([(dots[0].0, 2.0), (dots[dots.len() - 1].0, 2.0)]);
            for w in dots.windows(3) {
                let run = (w[2].0 - w[0].0).max(1e-3);
                let straight = w[0].1 + (w[2].1 - w[0].1) * (w[1].0 - w[0].0) / run;
                bends.push((w[1].0, (w[1].1 - straight).abs().min(6.0)));
            }
        }
        bends.retain(|b| b.1 > 0.4);
        let whole: f32 = bends.iter().map(|b| b.1).sum();
        // One place on the axis and the steps to try, the widest first.
        let mut tries: Vec<f32> = Vec::new();
        let origin;
        if let Some(calendar) = calendar {
            let step = 1.0 / calendar.slope() as f32;
            let at: Vec<i64> = labels
                .iter()
                .map(|l| calendar.step(l.0).round() as i64)
                .collect();
            let gap = at
                .windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .filter(|g| *g > 0)
                .min()?;
            origin = calendar.at(at[0] as f64);
            tries.extend(
                (1..=gap)
                    .rev()
                    .filter(|n| gap % n == 0)
                    .map(|n| n as f32 * step.abs()),
            );
            let rate = calendar.form.rate as f32;
            let finer = [2.0, 4.0, 12.0]
                .into_iter()
                .filter(|n| rate > 0.0 && *n > rate);
            tries.extend(finer.map(|n| step.abs() * rate / n));
        } else if let Some(across) = across {
            origin = across.at(across.ticks[0].value);
            tries.extend([1.0, 2.0, 4.0, 5.0, 10.0].map(|n| across.pitch() / n));
        } else {
            let n = labels.len();
            if n < 2 {
                return None;
            }
            let step = (labels[n - 1].0 - labels[0].0) / (n - 1) as f32;
            let even = labels
                .iter()
                .enumerate()
                .all(|(i, l)| (l.0 - labels[0].0 - i as f32 * step).abs() < 0.12 * step);
            if !even {
                return None;
            }
            origin = labels[0].0;
            tries.push(step);
        }
        tries.retain(|step| *step >= 2.0 && (last - first) / step <= 130.0);
        let on = |step: f32| {
            let slack = 0.08 * step + 0.6;
            let hit = |x: f32| {
                let t = (x - origin) / step;
                (t - t.round()).abs() * step <= slack
            };
            let sum: f32 = bends.iter().filter(|b| hit(b.0)).map(|b| b.1).sum();
            // What falls on the steps by chance proves nothing.
            let chance = (2.0 * slack / step).min(1.0);
            (sum / whole.max(1e-3) - chance) / (1.0 - chance).max(1e-3)
        };
        let best = tries.iter().map(|step| on(*step)).fold(0.0, f32::max);
        let good = (best > 0.4)
            .then(|| {
                tries
                    .iter()
                    .copied()
                    .find(|step| on(*step) >= 0.85 * best.min(0.88))
            })
            .flatten();
        // Without such steps the line is read where the axis has a label.
        let step = good.or_else(|| tries.first().copied())?;
        let lowest = ((first - origin) / step - 0.3).ceil() as i32;
        let highest = ((last - origin) / step + 0.3).floor() as i32;
        let slots: Vec<f32> = (lowest..=highest)
            .map(|k| origin + k as f32 * step)
            .collect();
        (slots.len() >= 2).then_some((slots, step, good.is_some()))
    }

    /// Year labels in the middle between two tick marks name the time between
    /// them, not the moment.
    fn midway(&self, frame: &Frame, labels: &[(f32, &str)], calendar: &mut Calendar) {
        let marks: Vec<f32> = self
            .view
            .marks
            .segs
            .iter()
            .filter(|s| !s.flat() && s.frame.y0 < frame.y1 + 6.0 && s.frame.y1 > frame.y1 - 3.0)
            .map(|s| s.frame.cx())
            .filter(|x| *x > frame.x0 - 2.0 && *x < frame.x1 + 2.0)
            .collect();
        if marks.len() < labels.len() || calendar.form.rate == 0 {
            return;
        }
        let gap = labels
            .windows(2)
            .map(|w| w[1].0 - w[0].0)
            .fold(f32::MAX, f32::min);
        let off: Vec<f32> = labels
            .iter()
            .filter_map(|(x, _)| {
                marks
                    .iter()
                    .map(|m| m - x)
                    .min_by(|a, b| a.abs().total_cmp(&b.abs()))
            })
            .collect();
        let between = off.iter().filter(|o| o.abs() > 0.4 * gap).count();
        if between * 10 >= off.len() * 8 {
            calendar.shift(0.5);
        }
    }

    /// Names for the slots from the labels beside the axis.
    /// Bars of a group that each have a name of their own, the same in every
    /// group: they name the series, and what stands beyond names the groups.
    fn tags(&self, plot: &mut Plot, taken: &[bool]) {
        let view = self.view;
        let Some(base) = plot.base else { return };
        if plot.strands.len() < 2
            || plot.slots.len() < 2
            || plot.total.is_some()
            || plot.strands.iter().any(|s| s.kind != Kind::Bar)
        {
            return;
        }
        let edge = plot
            .bars
            .iter()
            .map(|&b| &view.marks.bars[b].frame)
            .map(|f| if view.flip { f.y0 } else { f.y1 })
            .fold(base, if view.flip { f32::min } else { f32::max });
        let mut busy = taken.to_vec();
        let mut tags: Vec<Option<band::Name>> = Vec::new();
        for strand in &plot.strands {
            let mut tag = band::Name::default();
            let mut count = 0;
            for point in strand.points.iter().flatten() {
                let (at, half) = (point.rod.frame.cx(), point.rod.half);
                let gap = |p: &crate::text::Phrase| {
                    if view.flip {
                        edge - p.frame.y1
                    } else {
                        p.frame.y0 - edge
                    }
                };
                let found = view
                    .phrases
                    .iter()
                    .enumerate()
                    .filter(|(i, p)| {
                        let middle = if view.flip { p.mid } else { p.frame.cx() };
                        !taken[*i]
                            && p.upright()
                            && (middle - at).abs() < 0.7 * half
                            && (-1.5..60.0).contains(&gap(p))
                            && p.text.chars().any(char::is_alphabetic)
                    })
                    .min_by(|a, b| gap(a.1).total_cmp(&gap(b.1)));
                let Some((i, p)) = found else { return };
                if count == 0 {
                    tag.text = p.text.clone();
                } else if tag.text != p.text {
                    return;
                }
                count += 1;
                busy[i] = true;
                tag.words.extend(&p.words);
            }
            if count < 2 || tags.iter().flatten().any(|t| t.text == tag.text) {
                return;
            }
            tags.push(Some(tag));
        }
        plot.tags = tags;
        self.name(plot, &busy);
    }

    fn name(&self, plot: &mut Plot, taken: &[bool]) {
        let view = self.view;
        let mut band;
        if view.flip {
            let base = plot.base.unwrap_or(plot.region.y0);
            let limit = plot
                .bars
                .iter()
                .map(|&b| view.marks.bars[b].frame.y0)
                .fold(base, f32::min);
            band = band::beside(view, &plot.slots, plot.pitch, limit, Side::Before, taken);
            if band.named() * 2 < plot.slots.len() && limit < base - 1.0 {
                // Names inside the chart, along the zero line.
                let inner = band::beside(view, &plot.slots, plot.pitch, base, Side::Before, taken);
                if inner.named() > band.named() {
                    band = inner;
                }
            }
            let half = 0.5
                * plot
                    .bars
                    .iter()
                    .map(|&b| view.marks.bars[b].frame.w())
                    .fold(0.0, f32::max);
            if half > 0.0
                && band.named() * 10 < plot.slots.len() * 8
                && let Some(over) = band::over(view, &plot.slots, plot.pitch, base, half, taken)
            {
                band = over;
            }
            if band.named() * 2 < plot.slots.len() {
                // Bars that grow towards the left have their names behind them.
                let other = band::beside(view, &plot.slots, plot.pitch, base, Side::After, taken);
                let far = |b: &Band| {
                    b.frame
                        .map_or(f32::MAX, |f| (base - f.y1).max(f.y0 - base).max(0.0))
                };
                let left = plot
                    .bars
                    .iter()
                    .all(|&b| view.marks.bars[b].frame.y1 < base + 1.0);
                if left && other.named() > band.named() && far(&other) < 40.0 {
                    band = other;
                    plot.side = Side::After;
                }
            }
        } else {
            band = band::below(
                view,
                &plot.region,
                &plot.slots,
                plot.pitch,
                Side::After,
                taken,
            );
            let mut others: Vec<(Frame, Side)> = Vec::new();
            if let Some(base) = plot.base {
                let mut at = plot.region;
                at.y1 = base;
                others.push((at, Side::After));
            }
            others.push((plot.region, Side::Before));
            for (frame, side) in others {
                if band.named() * 2 >= plot.slots.len() {
                    break;
                }
                let other = band::below(view, &frame, &plot.slots, plot.pitch, side, taken);
                if other.named() > band.named() {
                    band = other;
                    plot.side = side;
                }
            }
        }
        if !view.flip
            && band.groups.iter().all(Option::is_none)
            && band.named() * 2 >= plot.slots.len()
        {
            // Groups of categories may be named on the opposite side.
            let mut busy = taken.to_vec();
            for name in band.names.iter().flatten() {
                for (i, p) in view.phrases.iter().enumerate() {
                    busy[i] |= p.words.iter().any(|w| name.words.contains(w));
                }
            }
            let other = if plot.side == Side::After {
                Side::Before
            } else {
                Side::After
            };
            if let Some(groups) =
                band::groups(view, &plot.region, &plot.slots, plot.pitch, other, &busy)
            {
                band.groups = groups;
            }
        }
        plot.names = band.names.clone();

        plot.band = band;
    }

    /// The values of a curve at the slots.
    fn trace(&self, plot: &Plot, curve: &Curve, scale: &Scale) -> Option<Strand> {
        if curve.nodes.is_empty() || !plot.pitch.is_finite() || plot.pitch <= 0.0 {
            return None;
        }
        let mut step = plot.pitch;
        for pair in plot.slots.windows(2) {
            let gap = pair[1] - pair[0];
            if !gap.is_finite() || gap <= 0.0 {
                return None;
            }
            step = step.min(gap);
        }
        // Non-overlapping windows. Keep the actual coordinates even
        // when the label and the source vertex are slightly offset.
        let slack = (0.18 * step).min(2.0);
        let filled = curve.shape == Shape::Area;
        // Areas on top of each other start where the lower one ends.
        let foot = curve.foot.first().map(|f| f.1);
        let flat = foot.is_some_and(|y| curve.foot.iter().all(|f| (f.1 - y).abs() < 0.8));
        let points: Vec<Option<Point>> = plot
            .slots
            .iter()
            .map(|&slot| {
                let (x, y) = curve.node(slot, slack)?;
                let (basis, start) = if filled && !flat {
                    (Basis::Segment, curve.floor(x)?)
                } else {
                    (Basis::Endpoint, y)
                };
                let grain = scale.grain(y);
                let value = basis.read(scale, start, y);
                Some(Point {
                    bar: None,
                    basis,
                    value,
                    grain,
                    rod: Rod {
                        frame: Frame::new(x, y, x, y),
                        end: y,
                        start,
                        half: 0.4 * plot.pitch,
                        value: Some((value, grain)),
                    },
                    hit: None,
                })
            })
            .collect();
        let count = points.iter().flatten().count();
        let fits = count * 10 >= curve.nodes.len() * 6;
        (count >= 2 && fits || count == 1 && plot.slots.len() == 1).then(|| Strand {
            kind: match curve.shape {
                Shape::Line | Shape::Level => Kind::Line,
                Shape::Area => Kind::Area,
                Shape::Dots => Kind::Scatter,
            },
            ink: curve.ink,
            sample: curve.sample,
            hollow: false,
            dashed: curve.dashed,
            width: curve.width,
            second: false,
            own: None,
            share: false,
            points,
            order: curve.order,
            inks: vec![curve.ink],
            soft: curve.soft,
        })
    }

    /// Bars without an axis whose lengths agree with the numbers beside them.
    pub fn labelled(&self, set: &Set) -> Result<Plot, &'static str> {
        let view = self.view;
        let (set, end) = &self.untrack(set);
        if !varied(view, set) || set.columns.len() < 2 && set.columns[0].bars.len() < 3 {
            return Err("bars do not vary");
        }
        let frame = set.frame(&view.marks.bars).ok_or("no bars")?;
        let labels = self.labels(&frame, set.base, &vec![false; view.phrases.len()]);
        // The legend of another chart says nothing about these bars.
        let named = |ink: Ink| {
            view.entries.iter().any(|e| {
                let (dx, dy) = frame.gap(&view.turn(&e.frame));
                e.inks.contains(&ink)
                    && dx < 0.6 * frame.w().max(80.0)
                    && dy < 0.6 * frame.h().max(80.0)
            })
        };
        let first = blocks(
            view,
            &set.columns,
            set.base,
            &Measure::Slope(1.0),
            &named,
            &labels,
        )?;
        let rods: Vec<Rod> = first
            .strands
            .iter()
            .flat_map(|s| s.points.iter().flatten().map(|p| p.rod.clone()))
            .collect();
        let mut free = self.free.clone();
        let pool = printed::pool(view, &frame, &free);
        let Some((slope, count)) = printed::calibrate(view, &rods, &free, &pool) else {
            return self
                .wholes(first.clone(), set.base, frame, &pool)
                .or_else(|| self.rough(first, set.base, frame, &pool))
                .ok_or("numbers do not fit the bars");
        };
        let mut block = blocks(
            view,
            &set.columns,
            set.base,
            &Measure::Slope(slope),
            &named,
            &labels,
        )?;
        for strand in &mut block.strands {
            for point in strand.points.iter_mut().flatten() {
                point.rod.value = Some((point.value, point.grain));
            }
            confirm(view, strand, &mut free, &pool);
        }
        let mut plot = Plot {
            flip: view.flip,
            region: frame,
            scale: None,
            second: None,
            across: None,
            slots: block.slots,
            pitch: block.pitch,
            names: Vec::new(),
            band: Band::default(),
            side: Side::After,
            strands: block.strands,
            base: Some(set.base),
            bars: block.bars,
            score: 0.9 * count as f32,
            confidence: 0.85,
            sampled: false,
            missed: 0,
            label: None,
            track: end.is_some(),
            total: None,
            tags: Vec::new(),
        };
        self.zeros(&mut plot, &mut free, &pool);
        self.tracks(&mut plot);
        self.totals(&mut plot, &mut free, &pool);
        if !self.settle(&mut plot, &mut free, &pool) {
            return Err("labels contradict the fitted bars");
        }
        if !view.flip {
            let mut curves = curves::lines(view, &plot.region);
            curves::dots(view, &plot.region, &mut curves);
            curves.retain(|c| c.dots.len() > 2);
            if !within_budget(
                plot.strands.len().saturating_add(curves.len()),
                plot.slots.len(),
            ) {
                return Err(DENSE_PLOT);
            }
            self.loose(&mut plot, &curves, &mut free, &pool);
        }
        let mut taken = self.ticks(&[], &plot.inks(), &plot.bars);
        for strand in &plot.strands {
            for hit in strand.points.iter().flatten().filter_map(|p| p.hit) {
                taken[view.numbers[hit.number].phrase] = true;
            }
        }
        self.name(&mut plot, &taken);
        self.tags(&mut plot, &taken);
        Ok(plot)
    }
}

impl Context<'_> {
    /// Stacks of one length whose parts carry shares that add up to a hundred,
    /// drawn by hand and only roughly to scale.
    fn wholes(&self, mut block: Block, base: f32, frame: Frame, pool: &[usize]) -> Option<Plot> {
        let view = self.view;
        let mut free = self.free.clone();
        let mut lengths: Vec<f32> = Vec::new();
        for slot in 0..block.slots.len() {
            let (mut sum, mut length, mut parts) = (0.0, 0.0f32, 0);
            for strand in &mut block.strands {
                let Some(point) = &mut strand.points[slot] else {
                    continue;
                };
                let area = point.rod.frame.grow(0.5);
                let mut inside = pool.iter().copied().filter(|&n| {
                    let f = &view.numbers[n].frame;
                    free[n] && area.holds(f.cx(), f.cy())
                });
                let (number, other) = (inside.next(), inside.next());
                // A part too thin for its number has it beyond the end.
                let rod = &point.rod;
                let thin = (rod.end - rod.start).abs();
                let number = number.or_else(|| {
                    pool.iter().copied().find(|&n| {
                        let (f, size) = (&view.numbers[n].frame, view.numbers[n].size);
                        let gap = if rod.end < rod.start {
                            rod.end - f.y1
                        } else {
                            f.y0 - rod.end
                        };
                        let beside = (f.cy() - rod.frame.cy()).abs() < 0.8 * size;
                        free[n]
                            && thin < 1.5 * size
                            && ((-0.5..1.2 * size).contains(&gap) || beside)
                            && (f.cx() - rod.frame.cx()).abs() < rod.half.min(size)
                    })
                })?;
                let num = view.numbers[number].nums.first()?;
                if other.is_some() || !(0.0..=100.0).contains(&num.value) {
                    return None;
                }
                free[number] = false;
                point.value = num.value;
                point.hit = Some(Hit {
                    number,
                    value: num.value,
                    decimals: num.decimals,
                    firm: true,
                });
                sum += num.value;
                length += (point.rod.end - point.rod.start).abs();
                parts += 1;
            }
            if parts < 2 || (sum - 100.0).abs() > 0.6 + 0.5 * f64::from(parts) {
                return None;
            }
            lengths.push(length);
            let grain = 100.0 / f64::from(length.max(1.0));
            for point in block
                .strands
                .iter_mut()
                .filter_map(|s| s.points[slot].as_mut())
            {
                let drawn = f64::from((point.rod.end - point.rod.start).abs()) * grain;
                if (drawn - point.value).abs() > 8.0 {
                    return None;
                }
                point.grain = grain;
                point.rod.value = Some((point.value, grain));
            }
        }
        let longest = lengths.iter().copied().fold(0.0, f32::max);
        if lengths.len() < 2 || lengths.iter().any(|l| (l - longest).abs() > 0.03 * longest) {
            return None;
        }
        Some(self.told(block, base, frame))
    }

    /// Bars that are drawn by hand, or that do not begin at zero: each has its
    /// number at the same distance from its end, and a longer bar always has a
    /// larger number.
    fn rough(&self, mut block: Block, base: f32, frame: Frame, pool: &[usize]) -> Option<Plot> {
        let view = self.view;
        let mut free = self.free.clone();
        let mut pairs: Vec<(f64, f64)> = Vec::new();
        let mut gaps: Vec<f32> = Vec::new();
        let mut sizes: Vec<f32> = Vec::new();
        for point in block
            .strands
            .iter_mut()
            .flat_map(|s| s.points.iter_mut().flatten())
        {
            let rod = &point.rod;
            // The number just beyond the end, or just inside it.
            let gap = |n: usize| {
                let f = &view.numbers[n].frame;
                if rod.end < rod.start {
                    rod.end - f.y1
                } else {
                    f.y0 - rod.end
                }
            };
            let number = pool
                .iter()
                .copied()
                .filter(|&n| {
                    let number = &view.numbers[n];
                    free[n]
                        && (number.frame.cx() - rod.frame.cx()).abs()
                            < rod.half.min(0.6 * number.size)
                        && (-2.0 * number.size..1.5 * number.size).contains(&gap(n))
                })
                .min_by(|&a, &b| gap(a).abs().total_cmp(&gap(b).abs()))?;
            let own = &view.numbers[number];
            let [num] = &own.nums[..] else { return None };
            if num.value <= 0.0 {
                return None;
            }
            free[number] = false;
            gaps.push(gap(number));
            sizes.push(own.size);
            pairs.push((f64::from((rod.end - rod.start).abs()), num.value));
            point.value = num.value;
            point.rod.value = Some((num.value, 1.0));
            point.hit = Some(Hit {
                number,
                value: num.value,
                decimals: num.decimals,
                firm: true,
            });
        }
        let spread = |all: &[f32]| {
            let high = all.iter().copied().fold(f32::MIN, f32::max);
            high - all.iter().copied().fold(f32::MAX, f32::min)
        };
        let size = sizes.first()?;
        if pairs.len() < 4 || spread(&gaps) > 0.4 * size || spread(&sizes) > 0.05 * size {
            return None;
        }
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        // Bars of nearly one length may stand in any order.
        let ordered = pairs
            .windows(2)
            .all(|w| w[1].1 >= w[0].1 || w[1].0 - w[0].0 < 1.0);
        let count = pairs.len() as f64;
        let mean = |of: fn(&(f64, f64)) -> f64| pairs.iter().map(of).sum::<f64>() / count;
        let (l, v) = (mean(|p| p.0), mean(|p| p.1));
        let sum =
            |of: &dyn Fn(f64, f64) -> f64| pairs.iter().map(|p| of(p.0 - l, p.1 - v)).sum::<f64>();
        let (both, lengths, values) = (sum(&|a, b| a * b), sum(&|a, _| a * a), sum(&|_, b| b * b));
        let agree = both / (lengths * values).sqrt().max(1e-12);
        let mut kinds: Vec<i64> = pairs.iter().map(|p| p.0.round() as i64).collect();
        kinds.dedup();
        if !ordered || agree < 0.95 || kinds.len() < 4 {
            return None;
        }
        let grain = values.sqrt() / lengths.sqrt().max(1e-6);
        for point in block
            .strands
            .iter_mut()
            .flat_map(|s| s.points.iter_mut().flatten())
        {
            point.grain = grain;
        }
        Some(self.told(block, base, frame))
    }

    /// A chart of which every value is printed.
    fn told(&self, block: Block, base: f32, frame: Frame) -> Plot {
        let view = self.view;
        let mut plot = Plot {
            flip: view.flip,
            region: frame,
            scale: None,
            second: None,
            across: None,
            slots: block.slots,
            pitch: block.pitch,
            names: Vec::new(),
            band: Band::default(),
            side: Side::After,
            strands: block.strands,
            base: Some(base),
            bars: block.bars,
            score: 0.0,
            confidence: 0.8,
            sampled: false,
            missed: 0,
            label: None,
            track: false,
            total: None,
            tags: Vec::new(),
        };
        plot.score = 0.8 * plot.points() as f32;
        let mut taken = self.ticks(&[], &plot.inks(), &plot.bars);
        for strand in &plot.strands {
            for hit in strand.points.iter().flatten().filter_map(|p| p.hit) {
                taken[view.numbers[hit.number].phrase] = true;
            }
        }
        self.name(&mut plot, &taken);
        plot
    }
}

/// A line painted twice, for example below a legend, counts once.
/// Compare only like series. A missing slot cannot cover a plotted point.
fn twins(strands: &mut Vec<Strand>) {
    let mut counts: Vec<usize> = strands
        .iter()
        .map(|s| s.points.iter().flatten().count())
        .collect();
    let mut at = 0;
    while at < strands.len() {
        let one = &strands[at];
        let double = one.kind == Kind::Line
            && counts[at] > 1
            && strands.iter().enumerate().any(|(i, o)| {
                i != at
                    && o.kind == Kind::Line
                    && o.ink == one.ink
                    && (counts[i] > counts[at] || i < at && counts[i] == counts[at])
                    && one.points.iter().enumerate().all(|(s, a)| {
                        a.as_ref().is_none_or(|a| {
                            o.points
                                .get(s)
                                .and_then(Option::as_ref)
                                .is_some_and(|b| (a.rod.end - b.rod.end).abs() < 0.3)
                        })
                    })
            });
        // The markers of a line, found on their own.
        let markers = one.kind == Kind::Scatter && {
            let lines: Vec<&Strand> = strands
                .iter()
                .filter(|o| o.kind != Kind::Scatter && o.ink == one.ink)
                .collect();
            let mut own = 0;
            let mut on = 0;
            for (slot, point) in one.points.iter().enumerate() {
                let Some(point) = point else { continue };
                own += 1;
                on += usize::from(lines.iter().any(|l| {
                    let line = l.points[slot].as_ref();
                    line.is_some_and(|p| (p.rod.end - point.rod.end).abs() < 2.0)
                }));
            }
            own > 1 && on * 10 >= own * 8
        };
        if double || markers {
            strands.remove(at);
            counts.remove(at);
        } else {
            at += 1;
        }
    }
}

fn rescale(strand: &mut Strand, scale: &Scale) {
    for point in strand.points.iter_mut().flatten() {
        let (y, low) = (point.rod.end, point.rod.start);
        point.value = point.basis.read(scale, low, y);
        point.grain = scale.grain(y);
        point.rod.value = Some((point.value, point.grain));
    }
}

fn confirm(view: &View<'_>, strand: &mut Strand, free: &mut [bool], pool: &[usize]) {
    let rods: Vec<Rod> = strand
        .points
        .iter()
        .flatten()
        .map(|p| p.rod.clone())
        .collect();
    let bar = matches!(strand.kind, Kind::Bar | Kind::StackedBar);
    let hits = printed::confirm(view, &rods, free, pool, bar);
    for (point, hit) in strand.points.iter_mut().flatten().zip(hits) {
        point.hit = hit;
    }
    for (k, number) in beside(view, strand, free, pool) {
        let Some(point) = strand.points[k].as_mut().filter(|p| p.hit.is_none()) else {
            continue;
        };
        let agrees = |num: &&Num| {
            (num.value - point.value).abs() <= num.slack() + 1.3 * point.grain && free[number]
        };
        if let Some(num) = view.numbers[number].nums.iter().find(agrees) {
            point.hit = Some(Hit {
                number,
                value: num.value,
                decimals: num.decimals,
                firm: true,
            });
            free[number] = false;
        }
    }
}

/// The numbers before the first point of a line and after its last one, by the
/// place of the point. A number in the colour of another line is not taken.
fn beside(view: &View<'_>, strand: &Strand, free: &[bool], pool: &[usize]) -> Vec<(usize, usize)> {
    if view.flip || strand.kind != Kind::Line {
        return Vec::new();
    }
    let has = |k: &usize| strand.points[*k].is_some();
    let first = (0..strand.points.len()).find(has);
    let last = (0..strand.points.len()).rev().find(has);
    let mut out = Vec::new();
    for (k, before) in [(first, true), (last, false)] {
        let Some((k, point)) = k.and_then(|k| Some((k, strand.points[k].as_ref()?))) else {
            continue;
        };
        let x = point.rod.frame.cx();
        let near = pool.iter().copied().filter(|&n| {
            let number = &view.numbers[n];
            let gap = if before {
                x - number.frame.x1
            } else {
                number.frame.x0 - x
            };
            let other = number.ink.is_some_and(|ink| {
                let grey = ink.iter().max().zip(ink.iter().min());
                grey.is_some_and(|(a, b)| a - b > 40) && apart(ink, strand.ink) > 60
            });
            free[n]
                && !other
                && (-1.0..2.2 * number.size).contains(&gap)
                && (number.frame.cy() - point.rod.end).abs() < 0.9 * number.size
        });
        let far = |n: &usize| (view.numbers[*n].frame.cy() - point.rod.end).abs();
        out.extend(
            near.min_by(|a, b| far(a).total_cmp(&far(b)))
                .map(|n| (k, n)),
        );
    }
    out
}

/// Where the bars of a series begin.
struct Place {
    base: f32,
    half: f32,
    /// All bars point upwards, or downwards.
    up: bool,
    down: bool,
}

/// The reading of a number as zero.
fn nil(number: &Number) -> Option<Num> {
    let mut nums = number.nums.iter();
    nums.find(|v| v.value.abs() <= v.slack()).cloned()
}

/// Where in the stack of a slot a part of no height lies: on the part that lies
/// under this series in the other stacks.
fn level(strands: &[Strand], series: usize, slot: usize, base: f32) -> Option<f32> {
    let mut under: Vec<(usize, usize)> = Vec::new();
    for (k, point) in strands[series].points.iter().enumerate() {
        let Some(point) = point else { continue };
        let below = strands.iter().position(|s| {
            let rod = s.points.get(k).and_then(Option::as_ref).map(|p| &p.rod);
            s.kind == Kind::StackedBar && rod.is_some_and(|r| (r.end - point.rod.start).abs() < 0.8)
        });
        let below = below.unwrap_or(usize::MAX);
        match under.iter_mut().find(|u| u.0 == below) {
            Some(u) => u.1 += 1,
            None => under.push((below, 1)),
        }
    }
    let (below, _) = under.into_iter().max_by_key(|u| u.1)?;
    if below == usize::MAX {
        return Some(base);
    }
    let point = strands[below].points.get(slot)?.as_ref()?;
    Some(point.rod.end)
}

/// Decimals that a value known to within `grain` deserves.
pub fn decimals(grain: f64) -> u8 {
    if grain <= 0.0 {
        return 0;
    }
    (-grain.log10()).ceil().clamp(0.0, 6.0) as u8
}

pub fn pale(ink: Ink) -> bool {
    white(ink) || ink.iter().all(|v| *v > 235)
}
