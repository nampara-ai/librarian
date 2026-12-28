//! Weighs whether the marks and numbers of a page are a chart at all. Tables,
//! forms and maps also have numbers in columns, rules and shaded rectangles;
//! what they lack is the agreement between the size of a mark and a number.
use crate::{chart::Kind, plot::Plot, scene::Frame, view::View};

#[derive(Debug, Clone, Default)]
pub struct Proof {
    /// Labels of the axis.
    pub ticks: usize,
    /// The axis is fixed by lines, tick marks or the foot of the bars.
    pub exact: bool,
    pub drawn: bool,
    pub bars: usize,
    /// Different lengths among the bars.
    pub lengths: usize,
    /// Vertices of lines and areas.
    pub vertices: usize,
    pub dots: usize,
    pub points: usize,
    /// Printed numbers that agree with their mark.
    pub hits: usize,
    /// Different values among them.
    pub kinds: usize,
    pub slots: usize,
    pub named: usize,
    /// Texts inside the plotting area that the chart cannot explain.
    pub foreign: usize,
    /// Texts in line with the labels of the axis that are none.
    pub lane: usize,
    pub pie: bool,
    /// The bars lie on tracks of one length.
    pub track: bool,
    /// Bars of one length with different numbers.
    pub clash: usize,
}

/// What a chart must reach. A chart that is missed costs less than a table
/// that is taken for one.
pub const ENOUGH: f32 = 4.0;

impl Proof {
    /// How much speaks for a chart. Each further mark that agrees with an axis
    /// or a number counts, each text that does not belong counts against it.
    pub fn sum(&self) -> f32 {
        let over = |n: usize, free: usize, most: usize| n.saturating_sub(free).min(most) as f32;
        let mut sum = 0.0;
        if self.pie {
            // Wedges close to a full circle on their own.
            sum += 3.0 + over(self.hits, 0, 4) + over(self.named, 0, 2);
        }
        sum += over(self.ticks, 2, 4) * if self.drawn { 1.0 } else { 0.5 };
        sum += over(self.lengths, 1, 6);
        if self.bars > 0 && self.ticks == 0 {
            sum += over(self.kinds.min(self.lengths), 1, 6);
        } else {
            sum += 0.5 * over(self.kinds, 0, 6);
        }
        if self.ticks > 2 {
            sum += 0.5 * over(self.vertices, 2, 8) + 0.4 * over(self.dots, 3, 8);
        }
        if self.track {
            sum += 2.0;
        }
        if self.bars == 0 && self.ticks == 0 && !self.pie {
            // A line without an axis is known by the numbers at its points.
            sum += over(self.kinds, 1, 6) - 0.5 * self.kinds.min(6) as f32;
            sum -= 4.0 * self.points.saturating_sub(self.hits) as f32 / self.points.max(1) as f32;
            if self.named * 10 >= self.slots * 8 {
                sum += 1.5;
            }
        }
        if self.ticks == 2 {
            sum -= 2.0;
        }
        if self.bars > 0 && self.ticks == 0 {
            // Without an axis only the numbers speak for the bars.
            sum -= 4.0 * self.bars.saturating_sub(self.hits) as f32 / self.bars as f32;
            sum -= 8.0 * self.clash as f32 / self.hits.max(1) as f32;
        }
        if self.bars > 0 && self.ticks == 0 && self.slots < 2 {
            sum -= 1.5;
        }
        // Shaded cells come in the few widths of their columns.
        if self.lengths * 8 < self.bars {
            sum -= 6.0;
        }
        if self.foreign > 2 * self.points {
            sum -= 6.0;
        }
        let strange = self.foreign as f32 / (self.foreign + self.points).max(1) as f32;
        sum - 5.0 * strange - 0.7 * over(self.lane, 0, 4)
    }

    /// The panels of one chart support each other.
    pub fn join(&mut self, other: &Self) {
        self.lengths += other.lengths.saturating_sub(1);
        self.kinds += other.kinds.saturating_sub(1);
        self.points += other.points;
        self.hits += other.hits;
        self.bars += other.bars;
        self.vertices += other.vertices;
        self.dots += other.dots;
        self.foreign += other.foreign;
        self.clash += other.clash;
        self.track |= other.track;
    }
}

pub fn weigh(view: &View<'_>, plot: &Plot, own: &[usize]) -> Proof {
    let mut out = Proof {
        points: plot.points(),
        hits: plot.hits(),
        slots: plot.slots.len(),
        track: plot.track,
        named: plot
            .names
            .iter()
            .flatten()
            .filter(|n| !n.words.is_empty())
            .count(),
        drawn: plot.score > 0.0 && plot.scale.as_ref().is_some_and(|s| s.grid.is_some()),
        ..Proof::default()
    };
    if let Some(scale) = &plot.scale {
        out.ticks = scale.ticks.len();
        out.exact = scale.exact;
        let step = scale.pitch();
        out.lane = view
            .phrases
            .iter()
            .filter(|p| {
                let f = &p.frame;
                !p.words.iter().any(|w| own.contains(w))
                    && p.upright()
                    && (p.size - scale.size).abs() < 0.12 * scale.size
                    && f.x0 < scale.lane.x1
                    && f.x1 > scale.lane.x0
                    && f.cy() > scale.lane.y0 - 1.5 * step
                    && f.cy() < scale.lane.y1 + 1.5 * step
            })
            .count();
    }
    let mut lengths: Vec<i32> = Vec::new();
    let mut values: Vec<i64> = Vec::new();
    let mut pairs: Vec<(f32, f64, f64)> = Vec::new();
    for strand in &plot.strands {
        let ends: Vec<f32> = strand.points.iter().flatten().map(|p| p.rod.end).collect();
        let flat = ends.iter().all(|e| (e - ends[0]).abs() < 1.0);
        for p in strand.points.iter().flatten() {
            match strand.kind {
                Kind::Bar | Kind::StackedBar => {
                    out.bars += 1;
                    lengths.push((p.rod.end - p.rod.start).abs().round() as i32);
                }
                Kind::Line | Kind::Area => out.vertices += usize::from(!flat),
                Kind::Scatter => out.dots += 1,
                Kind::Pie => out.pie = true,
            }
            if let Some(hit) = &p.hit
                && matches!(strand.kind, Kind::Bar | Kind::StackedBar)
            {
                pairs.push((
                    (p.rod.end - p.rod.start).abs(),
                    hit.value.abs(),
                    0.55 * 10f64.powi(-i32::from(hit.decimals)),
                ));
            }
            if let Some(hit) = &p.hit {
                values.push((hit.value * 1000.0).round() as i64);
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.clash = pairs
        .windows(2)
        .filter(|w| {
            w[1].0 - w[0].0 < 0.2
                && (w[1].1 - w[0].1).abs() > 2.0 * w[0].2.max(w[1].2) + 0.004 * w[1].1
        })
        .count();
    lengths.sort_unstable();
    lengths.dedup();
    out.lengths = lengths.len();
    values.sort_unstable();
    values.dedup();
    out.kinds = values.len();
    let area: Frame = plot.region.grow(-1.0);
    out.foreign = view
        .phrases
        .iter()
        .filter(|p| {
            area.holds(p.frame.cx(), p.frame.cy()) && !p.words.iter().any(|w| own.contains(w))
        })
        .count();
    out
}
