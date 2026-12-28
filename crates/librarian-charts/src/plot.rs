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
    marks::{apart, white},
    names,
    printed::{self, Hit, Rod},
    region::Region,
    scale::Scale,
    scene::{Frame, Ink},
    view::View,
};
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct Point {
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
            .filter(|p| p.hit.is_some())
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
    if !scale.log {
        let zero = scale.at(0.0);
        let within =
            zero > scale.low() - 1.6 * scale.pitch() && zero < scale.high() + 1.6 * scale.pitch();
        if within && (zero - base).abs() <= slack {
            if !scale.exact {
                scale.pin(base - zero);
                scale.exact = true;
            }
            return Some(Ground::Zero);
        }
    }
    let least = scale.at(scale.min());
    if (least - base).abs() <= slack {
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

struct Block {
    bars: Vec<usize>,
    slots: Vec<f32>,
    pitch: f32,
    strands: Vec<Strand>,
}

enum Measure<'a> {
    Scale(&'a Scale, Ground),
    /// Value per point of length.
    Slope(f64),
}

/// Reads the bars that stand on one line.
fn blocks(
    view: &View<'_>,
    columns: &[crate::bars::Column],
    base: f32,
    measure: &Measure<'_>,
    named: &dyn Fn(Ink) -> bool,
) -> Block {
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
    let lattice = lattice::find(&posts);
    // Everything in one column, whatever its width.
    let mut cells: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (column, place) in columns.iter().zip(&lattice.place) {
        cells.entry(*place).or_default().extend(&column.bars);
    }
    struct Item {
        slot: usize,
        place: usize,
        bar: usize,
        start: f32,
        end: f32,
        level: usize,
        stacked: bool,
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
            for (level, &b) in own.iter().enumerate() {
                let f = &all[b].frame;
                let (start, end) = if up { (f.y1, f.y0) } else { (f.y0, f.y1) };
                let foot = near(b) < 0.8;
                items.push(Item {
                    slot: *slot,
                    place: *place,
                    bar: b,
                    start: if foot { base } else { start },
                    end,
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
        let value = match measure {
            Measure::Scale(scale, ground) => {
                if item.stacked && item.level > 0 || *ground == Ground::Zero {
                    scale.value(item.end) - scale.value(item.start)
                } else {
                    scale.value(item.end)
                }
            }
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
        let point = Point {
            value,
            grain,
            rod: Rod {
                frame: bar.frame,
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
    strands.sort_by(|a, b| {
        a.0.0
            .cmp(&b.0.0)
            .then(away(&a.1).total_cmp(&away(&b.1)))
            .then(a.1.order.cmp(&b.1.order))
    });
    Block {
        bars: items.iter().map(|i| i.bar).collect(),
        slots: lattice.slots,
        pitch: lattice.pitch,
        strands: strands.into_iter().map(|(_, s)| s).collect(),
    }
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
    pub sets: &'a [Set],
    pub free: Vec<bool>,
    pub used: Vec<bool>,
}

impl Context<'_> {
    fn named(&self, ink: Ink) -> bool {
        self.view.entries.iter().any(|e| e.inks.contains(&ink))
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
            Err("no marks") => whole,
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
        let mut main = self.scales[region.main].clone();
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
        let mut best: Option<(usize, bool, Ground, Set)> = None;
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
                if let Some(ground) = pin(&mut trial, set.base) {
                    if second {
                        count = count.saturating_sub(1);
                    }
                    let top = set.columns.iter().flat_map(|c| &c.bars).all(|&b| {
                        let f = &view.marks.bars[b].frame;
                        f.y0 > open.y0 - 2.0 && f.y1 < open.y1 + 2.0
                    });
                    if top && best.as_ref().is_none_or(|(n, ..)| count > *n) {
                        best = Some((count, second, ground, set.clone()));
                    }
                }
            }
        }
        let mut free = self.free.clone();
        for scale in [Some(&main), other.as_ref()].into_iter().flatten() {
            for tick in &scale.ticks {
                free[tick.phrase] = false;
            }
        }
        let mut block = None;
        let mut track = false;
        let mut base = None;
        if let Some((_, second, ground, set)) = best {
            let Some(scale) = (if second {
                other.as_mut()
            } else {
                Some(&mut main)
            }) else {
                return Err("no axis");
            };
            pin(scale, set.base);
            let (set, end) = self.untrack(&set);
            track = end.is_some();
            let mut found = blocks(
                view,
                &set.columns,
                set.base,
                &Measure::Scale(scale, ground),
                &|ink| self.named(ink),
            );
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
            curves.extend(curves::grounded(
                curves::areas(view, &wide),
                &[floor, frame.y1],
            ));
            let dots = curves::dots(view, &wide, &mut curves);
            curves.extend(dots);
        } else {
            curves = curves::dots(view, &frame.grow(1.0), &mut []);
        }
        if !curves.is_empty() || block.is_some() {
            let ticks: Vec<f32> = main.ticks.iter().map(|t| main.at(t.value)).collect();
            curves.extend(curves::levels(view, &frame, &ticks, &|i| self.named(i)));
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
            if frame.gap(&main.lane).0 > 8.0 * main.size {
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
        });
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
            &[Some(&main), other.as_ref()]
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
                None if curve.knots.is_empty() => plot.missed += curve.dots.len(),
                None => plot.missed += curve.knots.len(),
            }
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
        self.constants(&mut plot, &mut free);
        self.zeros(&mut plot, &mut free, &pool);
        self.tracks(&mut plot);
        self.shares(&mut plot, &mut free, &pool);
        self.totals(&mut plot, &mut free, &pool);
        if view.flip && plot.base.is_none() {
            // Dots on rows need rows with names.
            let words = |n: &band::Name| n.text.chars().filter(|c| c.is_alphabetic()).count() > 1;
            let named = plot.names.iter().flatten().filter(|n| words(n)).count();
            if named < 3 || named * 10 < plot.slots.len() * 8 {
                return Err("dots without rows");
            }
        }
        self.tags(&mut plot, &taken);
        plot.score = plot.points() as f32 * if region.drawn { 1.0 } else { 0.85 };
        if plot.points() == 0 {
            return Err("no values");
        }
        Ok(plot)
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
            let mut mark = 0;
            for strand in plot.strands.iter().filter(on) {
                for point in strand.points.iter().flatten() {
                    mark += 1;
                    if (point.rod.start - point.rod.end).abs() > 0.01
                        && base.is_none_or(|b| (b - point.rod.start).abs() > 0.8)
                    {
                        continue;
                    }
                    readings.extend(printed::readings(self.view, &point.rod, free, pool, mark));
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
            let nodes: Vec<(f32, f32)> = if curve.knots.is_empty() {
                curve.dots.clone()
            } else {
                curve
                    .knots
                    .iter()
                    .filter_map(|x| Some((*x, curve.value(*x)?)))
                    .collect()
            };
            let half = 0.4 * plot.pitch;
            let Some((base, slope, _)) = printed::fit(self.view, &nodes, half, free, pool) else {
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
            let nodes: Vec<(f32, f32)> = if curve.knots.is_empty() {
                curve.dots.clone()
            } else {
                curve
                    .knots
                    .iter()
                    .filter_map(|x| Some((*x, curve.value(*x)?)))
                    .collect()
            };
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
            if printed::fit(view, &nodes, 0.4 * pitch, &self.free, &pool).is_none() {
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

    /// A level line has one number for all categories.
    fn constants(&self, plot: &mut Plot, free: &mut [bool]) {
        let view = self.view;
        let region = plot.region.grow(20.0);
        for strand in plot.strands.iter_mut().filter(|s| s.kind == Kind::Line) {
            let points: Vec<&Point> = strand.points.iter().flatten().collect();
            let Some(first) = points.first() else {
                continue;
            };
            let (y, grain, value) = (first.rod.end, first.grain, first.value);
            if points.len() < 2 || points.iter().any(|p| (p.rod.end - y).abs() > 0.3) {
                continue;
            }
            let own = points.iter().find_map(|p| p.hit);
            let hit = own.or_else(|| {
                (0..view.numbers.len())
                    .filter(|&n| {
                        let f = &view.numbers[n].frame;
                        free[n]
                            && region.touches(f)
                            && (f.y0 - y).max(y - f.y1) < 1.5 * view.numbers[n].size
                    })
                    .flat_map(|n| view.numbers[n].nums.iter().map(move |num| (n, num)))
                    .filter(|(_, num)| (num.value - value).abs() <= num.slack() + 1.3 * grain)
                    .min_by(|a, b| {
                        (a.1.value - value)
                            .abs()
                            .total_cmp(&(b.1.value - value).abs())
                    })
                    .map(|(number, num)| Hit {
                        number,
                        value: num.value,
                        decimals: num.decimals,
                    })
            });
            let Some(hit) = hit else { continue };
            free[hit.number] = false;
            for point in strand.points.iter_mut().flatten() {
                point.hit = Some(hit);
            }
        }
    }

    /// Values of zero have no bar, only their number on the line where the bar
    /// would begin.
    fn zeros(&self, plot: &mut Plot, free: &mut [bool], pool: &[usize]) {
        let Some(base) = plot.base else { return };
        let view = self.view;
        let hits = plot.hits();
        if hits < 3 || hits * 10 < plot.points() * 6 {
            return;
        }
        let slots = plot.slots.clone();
        for strand in &mut plot.strands {
            if strand.kind != Kind::Bar || strand.points.iter().all(Option::is_some) {
                continue;
            }
            // Where the bars of this series stand beside the middle of a slot.
            let mut offs: Vec<f32> = strand
                .points
                .iter()
                .zip(&slots)
                .filter_map(|(p, s)| p.as_ref().map(|p| p.rod.frame.cx() - s))
                .collect();
            offs.sort_by(f32::total_cmp);
            let Some(&off) = offs.get(offs.len() / 2) else {
                continue;
            };
            let Some(half) = strand.points.iter().flatten().map(|p| p.rod.half).next() else {
                continue;
            };
            for (i, slot) in slots.iter().enumerate() {
                if strand.points[i].is_some() {
                    continue;
                }
                let at = slot + off;
                let found = pool.iter().copied().find(|&n| {
                    let number = &view.numbers[n];
                    let f = &number.frame;
                    let gap = (f.y0 - base).max(base - f.y1).max(0.0);
                    free[n]
                        && gap < 1.2 * number.size
                        && (f.cx() - at).abs() < 0.5 * half.max(0.4 * number.size)
                        && number.nums.iter().any(|v| v.value.abs() <= v.slack())
                });
                let Some(n) = found else { continue };
                let Some(num) = view.numbers[n]
                    .nums
                    .iter()
                    .find(|v| v.value.abs() <= v.slack())
                else {
                    continue;
                };
                free[n] = false;
                strand.points[i] = Some(Point {
                    value: num.value,
                    grain: 0.0,
                    rod: Rod {
                        frame: Frame::new(at, base, at, base),
                        end: base,
                        start: base,
                        half,
                        value: Some((num.value, 0.0)),
                    },
                    hit: Some(Hit {
                        number: n,
                        value: num.value,
                        decimals: num.decimals,
                    }),
                });
            }
        }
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
            .filter(|h| self.view.numbers[h.number].text.contains('%'))
            .count();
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
            ..first.clone()
        };
        let mut parts = 0;
        for i in 0..plot.slots.len() {
            let points: Vec<&Point> = plot
                .strands
                .iter()
                .filter(|s| stacked(s))
                .filter_map(|s| s.points[i].as_ref())
                .collect();
            if points.is_empty() {
                continue;
            }
            parts = parts.max(points.len());
            for far in [f32::min, f32::max] {
                let end = points.iter().map(|p| p.rod.end).fold(base, far);
                if (end - base).abs() < 0.5 || strand.points[i].is_some() {
                    continue;
                }
                let (value, grain) = match scale {
                    Some(scale) => (scale.value(end) - scale.value(base), scale.grain(end)),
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
                    if !free[n] || !near || (f.cx() - at).abs() > half.max(0.55 * number.size) {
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
                free[number] = false;
                strand.points[i] = Some(Point {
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
        let has_bars = plot.base.is_some();
        let bars_second = plot.strands.iter().any(|s| s.second);
        let mut lines = 0;
        let total = plot
            .strands
            .iter()
            .filter(|s| !matches!(s.kind, Kind::Bar | Kind::StackedBar))
            .count();
        for strand in &mut plot.strands {
            if matches!(strand.kind, Kind::Bar | Kind::StackedBar) {
                continue;
            }
            lines += 1;
            let entry = view
                .entries
                .iter()
                .filter_map(|e| {
                    e.distance(strand.ink, strand.sample, strand.dashed, strand.width)
                        .map(|d| (d, e))
                })
                .min_by_key(|(d, _)| *d)
                .map(|(_, e)| e.text.to_lowercase());
            let says = |words: &[&str]| {
                entry
                    .as_ref()
                    .is_some_and(|t| words.iter().any(|w| t.contains(w)))
            };
            let on_right = says(&[
                "(rhs",
                "right axis",
                "right scale",
                "right-hand",
                "(right",
                "rhs)",
                "(rs)",
                "right y",
            ]);
            let on_left = says(&[
                "(lhs",
                "left axis",
                "left scale",
                "left-hand",
                "(left",
                "lhs)",
                "(ls)",
                "left y",
            ]);
            let right_is_second = second.lane.cx() > main.lane.cx();
            let mut trial = strand.clone();
            rescale(&mut trial, &second);
            let hits = |s: &Strand| {
                let mut free = free.to_vec();
                let mut s = s.clone();
                confirm(view, &mut s, &mut free, pool);
                s.points
                    .iter()
                    .flatten()
                    .filter(|p| p.hit.is_some())
                    .count()
            };
            let (a, b) = (hits(strand), hits(&trial));
            let choose = if on_right || on_left {
                on_right == right_is_second
            } else if a != b && a.max(b) * 2 >= strand.points.iter().flatten().count() {
                b > a
            } else if ink_a != ink_b && (ink_b == Some(strand.ink) || ink_a == Some(strand.ink)) {
                ink_b == Some(strand.ink)
            } else if has_bars {
                !bars_second
            } else {
                total > 1 && lines == total
            };
            if choose {
                *strand = trial;
                strand.second = true;
            }
        }
    }

    /// Slots of a chart without bars.
    fn lay(&self, plot: &mut Plot, curves: &[Curve], taken: &[bool]) -> Option<()> {
        let view = self.view;
        let frame = plot.region;
        let mut xs: Vec<f32> = curves
            .iter()
            .filter(|c| c.shape != Shape::Level)
            .flat_map(|c| {
                if c.knots.len() > 1 {
                    c.knots.clone()
                } else {
                    c.dots.iter().map(|d| d.0).collect()
                }
            })
            .collect();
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
        let rows = band::rows(view, &frame, Side::After, taken, 60.0);
        let labels: Vec<(f32, &str)> = rows
            .iter()
            .find(|r| r.items.len() >= 2 || rows.len() == 1)
            .map(|r| r.items.iter().map(|i| (i.at, i.text.as_str())).collect())
            .unwrap_or_default();
        let calendar = Calendar::fit(&labels);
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
                count <= 24
                    || [1.0, 2.0, 4.0, 12.0].iter().any(|n| {
                        let t = years * n;
                        t > 0.9 && (t - t.round()).abs() < 0.03 * t
                    })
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
                for parts in [2.0, 4.0, 12.0] {
                    if rate <= parts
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
            // Printed labels keep their words.
            for row in rows.iter().take(1) {
                for item in &row.items {
                    if let Some(slot) = plot
                        .names
                        .iter_mut()
                        .flatten()
                        .find(|n| n.text == item.text.trim())
                    {
                        slot.words = item.words.clone();
                    }
                }
            }
            plot.pitch = (1.0 / (step * fine)) as f32;
            plot.sampled = true;
            plot.band.frame = rows.first().map(|r| r.frame);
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
        // Only every second or fifth category has a label.
        let known: Vec<(f32, &str)> = band
            .names
            .iter()
            .zip(&plot.slots)
            .filter_map(|(n, x)| n.as_ref().map(|n| (*x, n.text.as_str())))
            .collect();
        if known.len() < plot.slots.len()
            && known.len() >= 2
            && let Some(calendar) = Calendar::fit(&known)
        {
            let spacing = calendar.slope().abs() * f64::from(plot.pitch);
            for (slot, name) in plot.names.iter_mut().enumerate() {
                if name.is_none()
                    && let Some(text) = calendar.name(plot.slots[slot], spacing)
                {
                    *name = Some(band::Name {
                        text,
                        words: Vec::new(),
                    });
                }
            }
        }
        plot.band = band;
    }

    /// The values of a curve at the slots.
    fn trace(&self, plot: &Plot, curve: &Curve, scale: &Scale) -> Option<Strand> {
        let level = curve.shape == Shape::Level;
        let slack = 0.18 * plot.pitch.max(1.0);
        let filled = curve.shape == Shape::Area;
        // Areas on top of each other start where the lower one ends.
        let foot = curve.foot.first().map(|f| f.1);
        let flat = foot.is_some_and(|y| curve.foot.iter().all(|f| (f.1 - y).abs() < 0.8));
        let through = curve.dots.len() * 2 > plot.slots.len() * 3 || plot.sampled;
        let points: Vec<Option<Point>> = plot
            .slots
            .iter()
            .map(|&x| {
                let y = match curve.shape {
                    Shape::Level => Some(curve.dots[0].1),
                    Shape::Dots => curve.node(x, slack),
                    _ if !curve.knots.is_empty() && !plot.sampled => {
                        let k = band::nearest(&curve.knots, x)?;
                        ((curve.knots[k] - x).abs() <= slack)
                            .then(|| curve.value(curve.knots[k]))
                            .flatten()
                    }
                    _ if !through => curve.node(x, slack),
                    _ => curve.value(x).or_else(|| curve.node(x, slack)),
                }?;
                let (value, start) = if filled && !flat {
                    let low = curve.floor(x).or(foot)?;
                    (scale.value(y) - scale.value(low), low)
                } else {
                    (scale.value(y), y)
                };
                let grain = scale.grain(y);
                Some(Point {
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
        let own: Vec<f32> = if curve.knots.is_empty() {
            curve.dots.iter().map(|d| d.0).collect()
        } else {
            curve.knots.clone()
        };
        let nodes = own
            .iter()
            .filter(|x| {
                band::nearest(&plot.slots, **x)
                    .is_some_and(|s| (plot.slots[s] - **x).abs() <= slack.max(1.0))
            })
            .count();
        let fits = level || plot.sampled || nodes * 10 >= own.len() * 6;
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
        })
    }

    /// Bars without an axis whose lengths agree with the numbers beside them.
    pub fn labelled(&self, set: &Set) -> Result<Plot, &'static str> {
        let view = self.view;
        let (set, end) = &self.untrack(set);
        if !varied(view, set) || set.columns.len() < 2 && set.columns[0].bars.len() < 3 {
            return Err("bars do not vary");
        }
        let first = blocks(view, &set.columns, set.base, &Measure::Slope(1.0), &|i| {
            self.named(i)
        });
        let rods: Vec<Rod> = first
            .strands
            .iter()
            .flat_map(|s| s.points.iter().flatten().map(|p| p.rod.clone()))
            .collect();
        let frame = set.frame(&view.marks.bars).ok_or("no bars")?;
        let mut free = self.free.clone();
        let pool = printed::pool(view, &frame, &free);
        let Some((slope, count)) = printed::calibrate(view, &rods, &free, &pool) else {
            return self
                .wholes(first, set.base, frame, &pool)
                .ok_or("numbers do not fit the bars");
        };
        let mut block = blocks(view, &set.columns, set.base, &Measure::Slope(slope), &|i| {
            self.named(i)
        });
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
        if !view.flip {
            let mut curves = curves::lines(view, &plot.region);
            curves::dots(view, &plot.region, &mut curves);
            curves.retain(|c| c.dots.len() > 2);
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
        Some(plot)
    }
}

/// Reads the values of a strand on another scale.
fn rescale(strand: &mut Strand, scale: &Scale) {
    for point in strand.points.iter_mut().flatten() {
        let (y, low) = (point.rod.end, point.rod.start);
        point.value = if (y - low).abs() > 0.01 {
            scale.value(y) - scale.value(low)
        } else {
            scale.value(y)
        };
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
    let hits = printed::confirm(view, &rods, free, pool);
    for (point, hit) in strand.points.iter_mut().flatten().zip(hits) {
        point.hit = hit;
    }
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
