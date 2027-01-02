//! A second, conditional reading of simple painted rectangles. Nothing here
//! changes a proposed number, word, category, project or export. In particular,
//! the proposal's point values do not participate in the calibration.
use super::{Chart, JsonSchema, Serialize, Source};
use image::RgbImage;
use librarian_charts::{Frame, Kind, Run, Scene, Shape, Word};
use std::collections::BTreeSet;

// All geometric bounds are closed intervals. Round page coordinates out to
// 1/1024 point before computing slopes. At most 1e5 points and 1e9 chart
// units (1e12 thousandths). Products, including output rounding, fit i128.
const UNITS: i128 = 1024;
const RADIUS: i128 = UNITS / 2;
const MAX_VALUE: i128 = 1_000_000_000_000;

#[derive(Debug, Serialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(super) enum Check {
    Unavailable {
        reason: Reason,
    },
    Estimated {
        /// Only rectangle heights or lengths are checked. The association
        /// with each proposed label and legend remains unverified.
        scope: Scope,
        tolerance_points: f32,
        render_pixels: [[u32; 2]; 2],
        ticks: Vec<Tick>,
        marks: Vec<Mark>,
    },
}

#[derive(Debug, Copy, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum Scope {
    EndpointsOnly,
}

#[derive(Debug, Copy, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum Reason {
    TurnedAxes,
    MixedOrStacked,
    Scale,
    TickLabels,
    TickInk,
    Guides,
    NoCommonScale,
    IncompletePaint,
    Occlusion,
    Categories,
    Unassigned,
    Origin,
    OutsideTicks,
    NoVisibleEdge,
    Render,
    Limit,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(super) struct Tick {
    /// Source word slot in this page. Positions are in page points.
    pub(super) slot: u32,
    value: f64,
    guide: Frame,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(super) struct Mark {
    /// Zero-based positions in the proposed chart. Check the series and
    /// category assignments separately from the endpoint measurement.
    series: usize,
    category: usize,
    rectangle: Frame,
    /// A conditional interval in the printed axis units. Endpoints rounded
    /// outwards to one thousandth. This does not bound the publisher's data.
    interval: [f64; 2],
    /// Compare the proposal's point, without rounding, to the interval.
    /// Printed precision is a separate question covered by comparison.
    #[serde(skip_serializing_if = "Option::is_none")]
    proposed_point_in_interval: Option<bool>,
    comparison: Comparison,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Comparison {
    OverlapsPrintedRange,
    ConflictsWithPrint,
    DifferentNotation,
    NoCitedValue,
}

impl Reason {
    pub(super) fn explanation(self) -> &'static str {
        match self {
            Self::TurnedAxes => "rotated reading",
            Self::MixedOrStacked => "unsupported series or grouping",
            Self::Scale => "unsupported or inconsistent scale",
            Self::TickLabels => "tick labels are incomplete or ambiguous",
            Self::TickInk => "tick visibility could not be confirmed",
            Self::Guides => "missing or ambiguous guide lines",
            Self::NoCommonScale => "no common scale fits the guides",
            Self::IncompletePaint => "incomplete drawing evidence",
            Self::Occlusion => "possible overlapping content",
            Self::Categories => "category positions are ambiguous",
            Self::Unassigned => "bar positions are ambiguous",
            Self::Origin => "uncertain starting edge",
            Self::OutsideTicks => "outside the tick range",
            Self::NoVisibleEdge => "bar edge could not be confirmed",
            Self::Render => "page render unavailable",
            Self::Limit => "inspection limit reached",
        }
    }
}

impl Mark {
    pub(super) fn assessment(&self) -> ((usize, usize), [f64; 2], &'static str) {
        let note = match (&self.comparison, self.proposed_point_in_interval) {
            (Comparison::DifferentNotation, _) => "different notation",
            (Comparison::ConflictsWithPrint, Some(false)) => {
                "outside interval, conflicts with print"
            }
            (Comparison::ConflictsWithPrint, Some(true)) => "inside interval, conflicts with print",
            (Comparison::ConflictsWithPrint, None) => "conflicts with print",
            (Comparison::OverlapsPrintedRange, Some(false)) => {
                "outside interval, overlaps printed rounding"
            }
            (Comparison::OverlapsPrintedRange, Some(true)) => {
                "inside interval, overlaps printed rounding"
            }
            (Comparison::OverlapsPrintedRange, None) => "overlaps printed rounding",
            (Comparison::NoCitedValue, Some(false)) => "estimate outside interval",
            (Comparison::NoCitedValue, Some(true)) => "estimate inside interval",
            (Comparison::NoCitedValue, None) => "no cited value",
        };
        ((self.series, self.category), self.interval, note)
    }
}

// Strict unsigned dot decimals, optionally followed by percent. Do not
// reinterpret ambiguous separators, abbreviations, signs or inequalities.
fn decimal(text: &str, percent: bool) -> Option<(i128, i128)> {
    let text = if percent {
        text.strip_suffix('%')?
    } else {
        text
    };
    let (whole, fraction) = match text.split_once('.') {
        Some((_, "")) => return None,
        Some(pair) => pair,
        None => (text, ""),
    };
    if whole.is_empty()
        || whole.len() > 10
        || fraction.len() > 3
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|x| x.is_ascii_digit())
    {
        return None;
    }
    // With a nonzero leading digit, a lone dot before three digits
    // can instead be a thousands separator (e.g. 1.000).
    if fraction.len() == 3 && whole.len() <= 3 && !whole.starts_with('0') {
        return None;
    }
    let step = 10i128.pow(3 - fraction.len() as u32);
    let value = whole.parse::<i128>().ok()? * 1000
        + if fraction.is_empty() {
            0
        } else {
            fraction.parse::<i128>().ok()? * step
        };
    (value <= MAX_VALUE).then_some((value, step))
}

#[derive(Clone, Copy)]
struct Window {
    low: i128,
    high: i128,
}

impl Window {
    fn at(p: f32) -> Result<Self, Reason> {
        if !p.is_finite() || p.abs() > 100_000.0 {
            return Err(Reason::Limit);
        }
        let p = f64::from(p) * UNITS as f64;
        Ok(Self {
            low: p.floor() as i128 - RADIUS,
            high: p.ceil() as i128 + RADIUS,
        })
    }
    fn intersect(&mut self, other: Self) -> bool {
        self.low = self.low.max(other.low);
        self.high = self.high.min(other.high);
        self.low <= self.high
    }
}

// A point in the two-dimensional space of possible scales. At page
// position p the printed value (in thousandths) is (a*p + b)/distance.
struct Vertex {
    a: i128,
    b: i128,
    distance: i128,
}
struct Calibration {
    vertices: Vec<Vertex>,
    zero: Window,
    last: Window,
}

impl Calibration {
    fn new(ticks: &[(i128, Window)], starts: impl Iterator<Item = f32>) -> Result<Self, Reason> {
        if !(3..=48).contains(&ticks.len()) || ticks[0].0 != 0 {
            return Err(Reason::Scale);
        }
        let mut bounds = ticks.to_vec();
        for foot in starts {
            if !bounds[0].1.intersect(Window::at(foot)?) {
                return Err(Reason::Origin);
            }
        }
        if bounds
            .windows(2)
            .any(|w| w[1].0 <= w[0].0 || w[1].1.low <= w[0].1.high)
        {
            return Err(Reason::Scale);
        }
        // Each labelled tick bounds a strip in (slope, intercept) space.
        // Intersect all pairs of boundaries, keeping only vertices inside
        // every strip. Slopes are positive and bounded away from zero.
        // Between any two vertices the reading at a fixed tip is a ratio
        // of affine functions, hence monotone or constant. Extrema occur
        // at vertices. Never pair a slope with an unrelated intercept.
        let mut vertices = Vec::new();
        for (i, &(av, ap)) in bounds.iter().enumerate() {
            for &(bv, bp) in &bounds[i + 1..] {
                let a = bv - av;
                for p in [ap.low, ap.high] {
                    for q in [bp.low, bp.high] {
                        let distance = q - p;
                        let b = av * distance - p * a;
                        if bounds.iter().all(|&(v, w)| {
                            let at = v * distance - b;
                            w.low * a <= at && at <= w.high * a
                        }) {
                            vertices.push(Vertex { a, b, distance })
                        }
                    }
                }
            }
        }
        if vertices.is_empty() {
            return Err(Reason::NoCommonScale);
        }
        Ok(Self {
            vertices,
            zero: bounds[0].1,
            last: bounds[bounds.len() - 1].1,
        })
    }

    fn read(&self, tip: f32) -> Result<[i128; 2], Reason> {
        let tip = Window::at(tip)?;
        if tip.low < self.zero.high || tip.high > self.last.low {
            return Err(Reason::OutsideTicks);
        }
        let mut low = MAX_VALUE;
        let mut high = 0;
        for v in &self.vertices {
            low = low.min((tip.low * v.a + v.b) / v.distance);
            high = high.max((tip.high * v.a + v.b + v.distance - 1) / v.distance);
        }
        Ok([low, high])
    }
}

// In this view x crosses the bars and y increases with the value.
// Published frames remain in the original page coordinate system.
#[derive(Clone, Copy)]
struct Axis {
    horizontal: bool,
    percent: bool,
}
impl Axis {
    fn project(self, f: Frame) -> Frame {
        if self.horizontal {
            f.flip()
        } else {
            Frame::new(f.x0, -f.y1, f.x1, -f.y0)
        }
    }
}

struct Paint {
    position: usize,
    frame: Frame,
    ink: [u8; 3],
    bar: bool,
    stroke_width: Option<f32>,
}
fn rectangle(run: &Run, f: Frame) -> bool {
    if !(4..=5).contains(&run.dots.len())
        || !run.dots.iter().all(|p| p.node)
        || f.w() <= 0.02
        || f.h() <= 0.02
    {
        return false;
    }
    let first = run.dots[0];
    if run.dots.len() == 5 && run.dots[4] != first {
        return false;
    }
    let mut corners = 0u8;
    let mut last = run.dots[3];
    for p in &run.dots[..4] {
        if ((p.x - last.x).abs() < 0.01) == ((p.y - last.y).abs() < 0.01) {
            return false;
        }
        last = *p;
        let x = (p.x - f.x0).abs() < 0.01;
        let y = (p.y - f.y0).abs() < 0.01;
        if !x && (p.x - f.x1).abs() >= 0.01 || !y && (p.y - f.y1).abs() >= 0.01 {
            return false;
        }
        corners |= 1 << ((x as u8) + 2 * (y as u8));
    }
    corners == 15
}

fn paint(shape: &Shape, run: &Run, axis: Axis, panel: Frame, position: usize) -> Option<Paint> {
    if shape.traced || shape.sheer || run.dots.len() > 5 || !shape.dash.is_empty() {
        return None;
    }
    let frame = Frame::around(run.dots.iter().map(|p| (p.x, p.y)))?;
    if !frame.finite()
        || !panel.contains(&frame)
        || shape
            .clip
            .is_some_and(|clip| !clip.grow(0.01).contains(&frame))
    {
        return None;
    }
    let f = axis.project(frame);
    let line = matches!(&run.dots[..],[a,b] if a.node&&b.node&&f.h()<=0.02&&f.w()>=1.5);
    let (bar, ink) = if line && shape.width <= 1.5 {
        (false, shape.stroke?)
    } else if rectangle(run, frame) {
        let fill = shape.fill?;
        if shape
            .stroke
            .is_some_and(|s| s != fill || shape.width > 0.75)
        {
            return None;
        }
        if f.h() <= 1.0 && f.w() >= 1.5 {
            (false, fill)
        } else if f.h() > 2.0 && f.w() > 1.5 {
            (true, fill)
        } else {
            return None;
        }
    } else {
        return None;
    };
    if ink.iter().all(|x| *x >= 246) {
        return None;
    }
    Some(Paint {
        position,
        bar,
        frame,
        ink,
        stroke_width: line.then_some(shape.width),
    })
}

fn word(words: &[Word], id: u32) -> Result<&Word, Reason> {
    words
        .binary_search_by_key(&id, |w| w.id)
        .ok()
        .map(|i| &words[i])
        .filter(|w| w.angle == 0.0 && w.size.is_finite() && w.size > 0.0 && w.frame.finite())
        .ok_or(Reason::TickLabels)
}

// Projection can lose rotations or rewrite raised text. Compare the
// actual native slot as well as its representation in the scene.
fn unchanged(page: &super::PageInput, scene: &Scene, id: u32) -> bool {
    let Some(s) = page.words.get(id as usize) else {
        return false;
    };
    !s.rotated
        && !s.leftward
        && !s.reread
        && s.digit_source.is_none()
        && !s.has_glyph_readings()
        && s.superscript_start.is_none()
        && s.scripts.is_empty()
        && word(&scene.words, id).is_ok_and(|w| w.text == s.text)
}

fn nearby_modifier(words: &[Word], w: &Word, owner: &BTreeSet<u32>) -> bool {
    let margin = 0.6 * w.size;
    words.iter().any(|other| {
        if owner.contains(&other.id)
            || other.frame.gap(&w.frame).0 > margin
            || other.frame.gap(&w.frame).1 > 0.2 * w.size
        {
            return false;
        }
        let t = other.text.trim();
        t.chars()
            .any(|c| c.is_numeric() || "+-−–—<>≈≤≥%$£€¥()×.,٫٬".contains(c))
            || matches!(
                t,
                "K" | "k" | "M" | "m" | "bn" | "B" | "b" | "T" | "x" | "X"
            )
    })
}

struct Guides {
    inks: Vec<[u8; 3]>,
    lane: Frame,
    margins: Vec<Frame>,
    ticks: Vec<Tick>,
    placements: Vec<(i128, Window)>,
}

fn guides(
    axis: Axis,
    scale: &librarian_charts::Axis,
    words: &[Word],
    marks: &[Paint],
) -> Result<Guides, Reason> {
    if !(3..=48).contains(&scale.words.len()) {
        return Err(Reason::TickLabels);
    }
    let mut labels = Vec::new();
    let mut common = (f32::NEG_INFINITY, f32::INFINITY);
    let mut lane = None::<Frame>;
    let mut margins = Vec::new();
    for &id in &scale.words {
        let w = word(words, id)?;
        let (v, _) = decimal(&w.text, axis.percent).ok_or(Reason::TickLabels)?;
        let f = axis.project(w.frame);
        common.0 = common.0.max(f.x0);
        common.1 = common.1.min(f.x1);
        lane = Some(lane.map_or(f, |l| l.union(&f)));
        // A small detached decimal point can change every tick by
        // the same factor without affecting any of the digit glyphs.
        // Expand in page coordinates, even for a horizontal chart.
        if !w.size.is_finite() || w.size <= 0.0 {
            return Err(Reason::TickLabels);
        }
        let b = w.frame;
        margins.push(axis.project(Frame::new(
            b.x0 - 0.6 * w.size,
            b.y0 - 0.2 * w.size,
            b.x1 + 0.6 * w.size,
            b.y1 + 0.2 * w.size,
        )));
        labels.push((v, w));
    }
    let lane = lane.ok_or(Reason::TickLabels)?;
    if common.1 <= common.0 {
        return Err(Reason::TickLabels);
    }
    // An unassigned numeric tick or a split sign in the lane defeats a
    // regular subset. Never step over it or use its inferred replacement.
    let ids = scale.words.iter().copied().collect::<BTreeSet<_>>();
    if labels.iter().any(|(_, w)| nearby_modifier(words, w, &ids))
        || ids.len() != labels.len()
        || words.iter().any(|w| {
            let f = axis.project(w.frame);
            !ids.contains(&w.id)
                && f.meet(&lane.grow(0.4)).area() > 0.0
                && w.text
                    .chars()
                    .any(|c| c.is_ascii_digit() || "+-−<>≤≥%$".contains(c))
        })
    {
        return Err(Reason::TickLabels);
    }
    labels.sort_by_key(|x| x.0);
    let step = labels[1].0;
    if step <= 0
        || labels
            .iter()
            .enumerate()
            .any(|(i, (v, _))| *v != i as i128 * step)
        || !scale.high.is_finite()
        || scale.low != 0.0
        || (scale.high - labels.last().ok_or(Reason::Scale)?.0 as f64 / 1000.0).abs() > 1e-7
    {
        return Err(Reason::Scale);
    }
    let mut ticks = Vec::new();
    let mut inks = Vec::new();
    let mut placements = Vec::new();
    let mut reach = None::<Frame>;
    for (v, w) in labels {
        let f = axis.project(w.frame);
        // A tick can be a short stroke abutting a gridline, with an
        // additional stroke on top of the zero line. These are one
        // location, not three observations. Compare the label's full
        // extent in the value direction (digits need not be centred).
        let mut candidates = marks.iter().filter(|m| {
            let g = axis.project(m.frame);
            !m.bar && g.cy() >= f.y0 - 0.5 && g.cy() <= f.y1 + 0.5 && g.gap(&f).0 <= 3.0 * w.size
        });
        let mark = candidates
            .clone()
            .max_by(|a, b| {
                axis.project(a.frame)
                    .w()
                    .total_cmp(&axis.project(b.frame).w())
            })
            .ok_or(Reason::Guides)?;
        let g = axis.project(mark.frame);
        if candidates.any(|other| {
            let a = axis.project(other.frame);
            let shift = (a.cy() - g.cy()).abs();
            if shift <= 0.02 {
                return a.gap(&g).0 > 0.5;
            }
            // A short tick can end on the side of a grid stroke. Only
            // ignore its offset for two matching pens whose ends touch
            // with both centrelines inside the ink. The full line still
            // supplies the sole position, uncertainty and render check.
            let adjoining = (a.x0 - g.x1).abs().min((a.x1 - g.x0).abs()) <= 0.02;
            let one_pen = other.ink == mark.ink
                && other.stroke_width == mark.stroke_width
                && mark.stroke_width.is_some_and(|pen| shift <= pen * 0.25);
            !(adjoining && one_pen && a.w() <= w.size && a.w() < g.w())
        }) || reach.is_some_and(|r| r.x1.min(g.x1) - r.x0.max(g.x0) < 1.0)
        {
            return Err(Reason::Guides);
        }
        reach = Some(reach.map_or(g, |r| r.meet(&g)));
        placements.push((v, Window::at(g.cy())?));
        inks.push(mark.ink);
        ticks.push(Tick {
            slot: w.id,
            value: v as f64 / 1000.0,
            guide: mark.frame,
        });
    }
    Ok(Guides {
        lane,
        margins,
        inks,
        ticks,
        placements,
    })
}

struct Assigned<'a> {
    item: &'a Paint,
    series: usize,
    category: usize,
}

fn assign<'a>(
    axis: Axis,
    chart: &Chart,
    scene: &Scene,
    marks: &'a [Paint],
    guides: &Guides,
) -> Result<Vec<Assigned<'a>>, Reason> {
    let count = chart.series.len();
    let mut names = Vec::new();
    let zero = axis.project(guides.ticks[0].guide).cy();
    let mut used = guides.ticks.iter().map(|t| t.slot).collect::<BTreeSet<_>>();
    for (i, category) in chart.categories.iter().enumerate() {
        if category.group.is_some() {
            return Err(Reason::Categories);
        }
        let mut label = None::<Frame>;
        for &id in &category.label.words {
            if !used.insert(id) {
                return Err(Reason::Categories);
            }
            let f = axis.project(word(&scene.words, id)?.frame);
            label = Some(label.map_or(f, |l| l.union(&f)));
        }
        names.push((i, label.ok_or(Reason::Categories)?));
    }
    names.sort_by(|a, b| a.1.cx().total_cmp(&b.1.cx()));
    if names.windows(2).any(|a| a[0].1.x1 >= a[1].1.x0) {
        return Err(Reason::Categories);
    }
    let foot = |b: &Paint| (axis.project(b.frame).y0 - zero).abs() <= 1.0;
    let mut bars = marks
        .iter()
        .filter(|b| b.bar && foot(b))
        .collect::<Vec<_>>();
    // One mark per slot is deliberately strict. Empty slots, tracks and
    // hidden stack components cannot be treated as measured zeroes.
    if bars.len() != count * names.len() {
        return Err(Reason::Unassigned);
    }
    bars.sort_by(|a, b| {
        axis.project(a.frame)
            .cx()
            .total_cmp(&axis.project(b.frame).cx())
    });
    if bars
        .windows(2)
        .any(|a| axis.project(a[0].frame).x1 > axis.project(a[1].frame).x0 + 0.02)
    {
        return Err(Reason::Occlusion);
    }
    // The ticks must actually cross the marks, not just one another
    // or an adjacent panel's baseline. Keep short ticks unavailable.
    let span = axis.project(bars[0].frame.union(&bars[bars.len() - 1].frame));
    if (guides.lane.x0 < span.x1 - 0.5 && guides.lane.x1 > span.x0 + 0.5)
        || guides.ticks.iter().any(|t| {
            let f = axis.project(t.guide);
            f.x0 > span.x0 + 0.5 || f.x1 < span.x1 - 0.5
        })
    {
        return Err(Reason::Guides);
    }
    // The first pass may have proposed just one axis of a dual-axis
    // drawing. Search both ends in the untrimmed scene for another
    // numeric scale before attributing a series to this one.
    let mut ends = [None, None];
    let mut side_labels = Vec::new();
    let guide_box = axis.project(
        guides.ticks[0]
            .guide
            .union(&guides.ticks.last().ok_or(Reason::Guides)?.guide),
    );
    for (position, t) in guides.ticks.iter().enumerate() {
        let g = axis.project(t.guide);
        for w in &scene.words {
            if used.contains(&w.id) || !w.text.chars().any(char::is_numeric) {
                continue;
            }
            let f = axis.project(w.frame);
            let side = if f.x1 <= span.x0 + 0.5 {
                0
            } else if f.x0 >= span.x1 - 0.5 {
                1
            } else {
                continue;
            };
            if position == 0
                && guide_box.gap(&f).0 <= 3.0 * w.size
                && f.y1 >= guide_box.y0 - 0.5
                && f.y0 <= guide_box.y1 + 0.5
            {
                if side_labels.len() == 128 {
                    return Err(Reason::Limit);
                }
                side_labels.push(f);
            }
            if g.cy() < f.y0 - 0.5 || g.cy() > f.y1 + 0.5 || g.gap(&f).0 > 3.0 * w.size {
                continue;
            }
            // Two labels at different marks are enough reason to abstain.
            // A label at a bar tip can coincide with one grid line.
            if ends[side].is_some_and(|n| n != position) {
                return Err(Reason::Scale);
            }
            ends[side] = Some(position);
        }
    }
    // Two axes can have different steps and only share the origin.
    // Look for three disjoint numbers in the same lane anywhere along
    // the guides. For a common lane its left edge is one of the starts.
    side_labels.sort_by(|a, b| a.y1.total_cmp(&b.y1));
    for x in side_labels.iter().map(|f| f.x0) {
        let mut previous = f32::NEG_INFINITY;
        let mut n = 0;
        for f in &side_labels {
            if f.x0 <= x && x < f.x1 && f.y0 >= previous {
                previous = f.y1;
                n += 1;
                if n >= 3 {
                    return Err(Reason::Scale);
                }
            }
        }
    }
    let mut out = Vec::new();
    let mut order = Vec::new();
    for (row, (category, label)) in bars.chunks_exact(count).zip(names) {
        let group = axis.project(row[0].frame.union(&row[count - 1].frame));
        if (label.cx() - group.cx()).abs() > 0.35 * group.w() + 0.5
            || label.x1 < group.x0
            || label.x0 > group.x1
            || label.y1 > zero + 0.5
        {
            return Err(Reason::Categories);
        }
        let mut ranks = Vec::new();
        for b in row {
            let f = axis.project(b.frame);
            let series = if count == 1 {
                if chart.series[0].ink.is_some_and(|ink| ink != b.ink) {
                    return Err(Reason::Unassigned);
                }
                0
            } else {
                let mut series = chart.series.iter().enumerate().filter(|(_, s)| {
                    // A series can change paint with the category.
                    // Use its actual mark in just this slot. Ambiguous
                    // candidates and displaced marks still fail below.
                    s.ink.or_else(|| {
                        s.values
                            .get(category)?
                            .as_ref()?
                            .bar
                            .as_ref()
                            .map(|m| m.ink)
                    }) == Some(b.ink)
                });
                let (index, _) = series.next().ok_or(Reason::Unassigned)?;
                if series.next().is_some() || ranks.contains(&index) {
                    return Err(Reason::Unassigned);
                }
                index
            };
            ranks.push(series);
            let v = chart.series[series].values[category]
                .as_ref()
                .ok_or(Reason::Unassigned)?;
            // A mixed-colour series has no representative ink. Check
            // the rectangle assigned to this value against the independent
            // paint pass before linking either its height or its label.
            let mark = v.bar.as_ref().ok_or(Reason::Unassigned)?;
            let g = axis.project(mark.frame);
            if mark.hollow
                || mark.ink != b.ink
                || (g.x0 - f.x0).abs() > 0.5
                || (g.y0 - f.y0).abs() > 0.5
                || (g.x1 - f.x1).abs() > 0.5
                || (g.y1 - f.y1).abs() > 0.5
            {
                return Err(Reason::Unassigned);
            }
            // A cited figure must actually stand in this row of the
            // drawing, even when a different series has the same value.
            if v.source == Source::Printed {
                let owners = v.words.iter().copied().collect::<BTreeSet<_>>();
                for &id in &v.words {
                    let w = word(&scene.words, id)?;
                    let g = axis.project(w.frame);
                    let distance = (f.y1 - g.y1).max(g.y0 - f.y1);
                    if !used.insert(id)
                        || g.cx() < f.x0 - 0.5
                        || g.cx() > f.x1 + 0.5
                        || distance > w.size * 1.5
                        || nearby_modifier(&scene.words, w, &owners)
                    {
                        return Err(Reason::Unassigned);
                    }
                }
            }
            if marks.iter().filter(|p| p.bar && !foot(p)).any(|p| {
                let other = axis.project(p.frame);
                f.x1.min(other.x1) - f.x0.max(other.x0) > 0.2 * f.w()
                    && other.y0 <= f.y1 + 0.5
                    && other.y1 >= f.y0 - 0.5
            }) {
                return Err(Reason::Occlusion);
            }
            out.push(Assigned {
                item: b,
                series,
                category,
            });
        }
        if order.is_empty() {
            order = ranks
        } else if ranks != order {
            return Err(Reason::Unassigned);
        }
    }
    Ok(out)
}

// A panel border can graze the expanded search for a stray dot. Exempt
// only a complete outer frame. The painted stroke must clear the actual
// data and all scale ink. At a margin a single straight side must extend
// through it. No corner, end cap, dash or partial clip can qualify.
fn outside_frame(
    shape: &Shape,
    run: &Run,
    bounds: Frame,
    axis: Axis,
    guides: &Guides,
    field: Frame,
) -> bool {
    if shape.fill.is_some()
        || shape.stroke.is_none()
        || shape.traced
        || shape.sheer
        || !shape.dash.is_empty()
        || shape.clip.is_some()
        || !run.closed
        || !shape.width.is_finite()
        || shape.width <= 0.0
        || shape.width > 1.5
        || shape.runs.len() != 1
        || !rectangle(run, bounds)
    {
        return false;
    }
    let rim = axis.project(bounds);
    // Allow for rectangle and pen transform tolerances in addition to
    // half the pen. Keep actual field and label checks independent.
    let reach = (shape.width * 0.5).max(0.05) + 0.03;
    if !rim.contains(&field.grow(reach)) || !rim.contains(&guides.lane.grow(reach)) {
        return false;
    }
    guides.margins.iter().all(|m| {
        let distances = [m.x0 - rim.x0, m.y0 - rim.y0, rim.x1 - m.x1, rim.y1 - m.y1];
        distances.iter().all(|&d| d > 0.02)
            && distances.iter().filter(|&&d| d <= reach).count() <= 1
    })
}

// An unrecognised filled path is not empty space. Reject other paint
// in each bar's lane up to the final tick, not just the printed tip.
// This includes translucent, clipped and disjoint stack components.
fn competing(
    first_opaque_fill: bool,
    opaque_strokes: &[usize],
    axis: Axis,
    scene: &Scene,
    guides: &Guides,
    rows: &[Assigned<'_>],
    marks: &[Paint],
) -> Result<(), Reason> {
    let y0 = axis.project(guides.ticks[0].guide).cy();
    let y1 = axis
        .project(guides.ticks.last().ok_or(Reason::Guides)?.guide)
        .cy();
    let accepted = rows
        .iter()
        .map(|r| r.item.position)
        .collect::<BTreeSet<_>>();
    let first = *accepted.first().ok_or(Reason::Unassigned)?;
    // Missing series may fall beyond either outermost accepted bar.
    // Inspect the common extent of the tick guides and the whole span
    // of the accepted marks. Include the printed scale itself.
    let mut span = axis.project(guides.ticks[0].guide);
    for t in &guides.ticks {
        let g = axis.project(t.guide);
        span.x0 = span.x0.max(g.x0);
        span.x1 = span.x1.min(g.x1);
    }
    for r in rows {
        let g = axis.project(r.item.frame);
        span.x0 = span.x0.min(g.x0);
        span.x1 = span.x1.max(g.x1);
    }
    let field = Frame::new(span.x0, y0, span.x1, y1);
    for (index, (ordinal, shape, run)) in scene
        .shapes
        .iter()
        .enumerate()
        .flat_map(|(ordinal, s)| s.runs.iter().map(move |r| (ordinal, s, r)))
        .enumerate()
    {
        if (shape.fill.is_none() && shape.stroke.is_none()) || accepted.contains(&index) {
            continue;
        }
        let bounds = Frame::around(run.dots.iter().map(|p| (p.x, p.y)))
            .filter(Frame::finite)
            .ok_or(Reason::IncompletePaint)?;
        let touches = |f: Frame, area: Frame| {
            let seen = shape.clip.map_or(f, |clip| clip.meet(&f));
            area.meet(&axis.project(seen)).area() > 0.
        };
        // Reject a patch anywhere on the scale. A known opaque
        // backplate beneath all content and spanning the entire panel
        // cannot have hidden part of a label or stacked bar.
        if index == 0
            && first_opaque_fill
            && !shape.sheer
            && shape.fill.is_some()
            && shape.stroke.is_none()
            && shape.runs.len() == 1
            && rectangle(run, bounds)
        {
            let seen = axis.project(shape.clip.map_or(bounds, |c| c.meet(&bounds)));
            if seen.contains(&field)
                && seen.contains(&guides.lane)
                && guides.margins.iter().all(|frame| seen.contains(frame))
            {
                continue;
            }
        }
        // Do not rely on the parser's whole-word coverage check. A
        // narrow patch over one zero can change the scale by ten.
        if shape.fill.is_some() && touches(bounds, guides.lane) {
            return Err(Reason::Occlusion);
        }
        if let Ok(i) = marks.binary_search_by_key(&index, |m| m.position)
            && !marks[i].bar
            && guides.ticks.iter().any(|t| t.guide == marks[i].frame)
            && (shape.stroke.is_none()
                || !touches(bounds.grow((shape.width / 2.).max(0.05)), guides.lane))
        {
            continue;
        }
        let beside_tick = |f| guides.margins.iter().any(|&area| touches(f, area));
        if shape.fill.is_some() && beside_tick(bounds) {
            return Err(Reason::Occlusion);
        }
        if shape.stroke.is_some() {
            // Recognize the perimeter by its centreline, not by a
            // thickness threshold. Reject thin internal outlines too.
            let radius = (shape.width / 2.0).max(0.05);
            let outer = opaque_strokes.binary_search(&ordinal).is_ok()
                && outside_frame(shape, run, bounds, axis, guides, field);
            let overlaps = |f: Frame| {
                if touches(f.grow(radius), guides.lane) || (!outer && beside_tick(f.grow(radius))) {
                    return true;
                }
                let core = axis.project(f);
                let outside = core.x1 <= field.x0 + 0.02
                    || core.x0 >= field.x1 - 0.02
                    || core.y1 <= field.y0 + 0.02
                    || core.y0 >= field.y1 - 0.02;
                let border =
                    shape.width <= 1.5 && outside && (core.w() <= 0.02 || core.h() <= 0.02);
                !border && touches(f.grow(radius), field)
            };
            if run.dots.iter().all(|p| p.node) {
                let segments = run.dots.iter().zip(run.dots.iter().cycle().skip(1));
                let count = if run.closed {
                    run.dots.len()
                } else {
                    run.dots.len().saturating_sub(1)
                };
                if segments.take(count).any(|(a, b)| {
                    overlaps(Frame::new(
                        a.x.min(b.x),
                        a.y.min(b.y),
                        a.x.max(b.x),
                        a.y.max(b.y),
                    ))
                }) {
                    return Err(Reason::Occlusion);
                }
            } else if overlaps(bounds) {
                return Err(Reason::Occlusion);
            }
        }
        if shape.fill.is_none() {
            continue;
        }
        let visible = shape.clip.map_or(bounds, |clip| clip.meet(&bounds));
        let g = axis.project(visible);
        // A solid backplate painted first and spanning the entire
        // drawing cannot be a stack segment.
        if index < first && !shape.sheer && rectangle(run, bounds) && g.contains(&field) {
            continue;
        }
        if field.meet(&g).area() > 0.0 {
            return Err(Reason::Occlusion);
        }
    }
    Ok(())
}

struct Render<'a> {
    image: &'a RgbImage,
    axis: Axis,
    across: f32,
    along: f32,
}

impl Render<'_> {
    // Pixel j represents the interval [j/s, (j+1)/s]. In an upright
    // vertical plot, increasing value goes up the page, so index -1
    // spans precisely the first row and index -2 the second.
    fn pixel(&self, c: u32, j: i32) -> Option<[u8; 3]> {
        let (x, y) = if self.axis.horizontal {
            (u32::try_from(j).ok()?, c)
        } else {
            (c, u32::try_from(j.checked_neg()?.checked_sub(1)?).ok()?)
        };
        Some(self.image.get_pixel_checked(x, y)?.0)
    }
    // Several fractional samples may land on a single pixel. Count
    // distinct strips only, each wholly between the sides.
    fn witnessed(&self, f: Frame, n: u32, predicate: impl Fn(u32) -> bool) -> bool {
        let mut last = None;
        (1..=n)
            .filter(|i| {
                let c =
                    ((f.x0 + f.w() * (*i as f32 / (n + 1) as f32)) * self.across).floor() as u32;
                if Some(c) == last
                    || (c as f32) < f.x0 * self.across
                    || (c as f32 + 1.0) > f.x1 * self.across
                {
                    return false;
                }
                last = Some(c);
                predicate(c)
            })
            .take(3)
            .count()
            == 3
    }
    fn guide(&self, page: Frame, ink: [u8; 3]) -> bool {
        let f = self.axis.project(page);
        let lo = ((f.cy() - 0.5) * self.along).floor() as i32;
        let hi = ((f.cy() + 0.5) * self.along).ceil() as i32;
        self.witnessed(f, 15, |x| {
            let (Some(a), Some(b)) = (self.pixel(x, lo - 2), self.pixel(x, hi + 1)) else {
                return false;
            };
            if gap(a, b) > 16 {
                return false;
            }
            (lo..hi).any(|y| {
                self.pixel(x, y)
                    .is_some_and(|v| mixed_ink(v, a, ink) && mixed_ink(v, b, ink))
            })
        })
    }

    // Starting in the filled core, find a transition to visibly
    // different ink. Allow an antialiased pixel, never a return to the
    // fill. Bracket the change by whole pixel cells. The bracket must
    // meet the declared position window. Raster support may disqualify
    // a vector reading, but cannot narrow or move its interval.
    fn edge(&self, x: u32, ink: [u8; 3], at: f32, inner: i32, outer: i32) -> bool {
        let step = (outer - inner).signum();
        let mut last = inner;
        let mut first = None;
        let mut j = inner;
        while j != outer {
            j += step;
            let Some(c) = self.pixel(x, j) else {
                return false;
            };
            if gap(c, ink) <= 24 {
                if first.is_some() {
                    return false;
                }
                last = j;
            } else if gap(c, ink) >= 48 && first.is_none() {
                if j.abs_diff(last) > 2 || self.pixel(x, last).is_none_or(|a| gap(c, a) < 36) {
                    return false;
                }
                first = Some(j);
            }
        }
        let Some(bg) = first else { return false };
        last.min(bg) as f32 <= (at + 0.5) * self.along
            && (last.max(bg) + 1) as f32 >= (at - 0.5) * self.along
            && self
                .pixel(x, outer + step)
                .is_some_and(|c| gap(c, ink) >= 48)
    }

    fn supports(&self, item: &Paint) -> bool {
        let f = self.axis.project(item.frame);
        let lo = ((f.y0 + 0.5) * self.along).ceil() as i32;
        let hi = ((f.y1 - 0.5) * self.along).floor() as i32;
        if !(2..=8192).contains(&(hi - lo)) {
            return false;
        }
        let before = ((f.y0 - 0.5) * self.along).floor() as i32 - 1;
        let after = ((f.y1 + 0.5) * self.along).ceil() as i32;
        self.witnessed(f, 5, |x| {
            (lo..hi).all(|y| self.pixel(x, y).is_some_and(|c| gap(c, item.ink) <= 24))
                && self.edge(x, item.ink, f.y0, lo, before)
                && self.edge(x, item.ink, f.y1, hi - 1, after)
        })
    }
}

// A thin stroke covers only a fraction of the pixel. An arbitrary
// contrast edge in an unrelated colour is not evidence of this stroke.
fn mixed_ink(pixel: [u8; 3], bg: [u8; 3], ink: [u8; 3]) -> bool {
    if gap(pixel, bg) < 18 || gap(ink, bg) < 18 {
        return false;
    }
    let (p, q) = (pixel.map(f32::from), ink.map(f32::from));
    let b = bg.map(f32::from);
    let i = (0..3).max_by_key(|&j| ink[j].abs_diff(bg[j])).unwrap_or(0);
    let a = (p[i] - b[i]) / (q[i] - b[i]);
    (0.07..=1.15).contains(&a) && (0..3).all(|j| (p[j] - b[j] - a * (q[j] - b[j])).abs() < 14.0)
}

fn gap(a: [u8; 3], b: [u8; 3]) -> u8 {
    a[0].abs_diff(b[0])
        .max(a[1].abs_diff(b[1]))
        .max(a[2].abs_diff(b[2]))
}

pub(super) struct Survey<'a> {
    pub scene: &'a Scene,
    pub page: &'a super::PageInput,
    pub coverage: Option<&'a [Frame]>,
    pub first_opaque_fill: bool,
    pub opaque_strokes: &'a [usize],
    pub budget: usize,
}
impl Survey<'_> {
    pub(super) fn check<'p>(
        &mut self,
        chart: &Chart,
        render: &impl Fn() -> Option<&'p [RgbImage; 2]>,
    ) -> Option<Check> {
        chart
            .series
            .iter()
            .any(|s| matches!(s.kind, Kind::Bar | Kind::StackedBar))
            .then(|| {
                self.measure(chart, render)
                    .unwrap_or_else(|reason| Check::Unavailable { reason })
            })
    }

    fn measure<'p>(
        &mut self,
        chart: &Chart,
        render: &impl Fn() -> Option<&'p [RgbImage; 2]>,
    ) -> Result<Check, Reason> {
        // Axis directions are relative to the reading. Paint and tick
        // rectangles are expressed in the original page orientation.
        if chart.reading_rotation != 0 {
            return Err(Reason::TurnedAxes);
        }
        if chart
            .series
            .iter()
            .any(|s| s.kind != Kind::Bar || s.group.is_some())
        {
            return Err(Reason::MixedOrStacked);
        }
        let [scale] = chart.axes.as_slice() else {
            return Err(Reason::Scale);
        };
        if chart.series.iter().any(|s| s.axis_index != Some(0))
            || scale.log
            || scale.style.comma
            || scale.style.group.is_some()
            || !scale.style.prefix.is_empty()
            || !matches!(scale.style.suffix.as_str(), "" | "%")
            || !matches!(scale.side.as_str(), "x" | "y")
        {
            return Err(Reason::Scale);
        }
        let axis = Axis {
            horizontal: scale.side == "x",
            percent: scale.style.suffix == "%",
        };
        let scene = self.scene;
        // A complete overlay survey can still contain visible markup.
        // It need not be a redaction to alter a scale or cover a label.
        let overlays = self
            .page
            .overlays
            .as_ref()
            .filter(|s| s.complete)
            .ok_or(Reason::IncompletePaint)?;
        self.budget = self
            .budget
            .checked_sub(overlays.items.len())
            .ok_or(Reason::Limit)?;
        if overlays.items.iter().any(|item| {
            !item.hidden
                && item.bbox.is_none_or(|r| {
                    !r.finite()
                        || r.w <= 0.
                        || r.h <= 0.
                        || Frame::new(r.x, r.y, r.right(), r.bottom())
                            .meet(&chart.frame)
                            .area()
                            > 0.
                })
        }) {
            return Err(Reason::Occlusion);
        }
        let gaps = self.coverage.ok_or(Reason::IncompletePaint)?;
        self.budget = self.budget.checked_sub(gaps.len()).ok_or(Reason::Limit)?;
        if gaps
            .iter()
            .any(|f| f.grow(0.5).meet(&chart.frame).area() > 0.0)
        {
            return Err(Reason::IncompletePaint);
        }
        if chart
            .series
            .iter()
            .any(|s| s.values.len() != chart.categories.len())
        {
            return Err(Reason::Unassigned);
        }
        let n = chart.series.len().saturating_mul(chart.categories.len());
        if !(2..=160).contains(&n)
            || chart.categories.len() < 2
            || chart.series.len() > 8
            || scene.images.len() > 2000
            || scene.shapes.len() > 20_000
        {
            return Err(Reason::Limit);
        }
        self.budget = self
            .budget
            .checked_sub(scene.words.len() + scene.shapes.len() + scene.images.len())
            .ok_or(Reason::Limit)?;
        if scene
            .images
            .iter()
            .any(|f| f.meet(&chart.frame).area() > 0.0)
        {
            return Err(Reason::Occlusion);
        }
        let numbers = chart
            .series
            .iter()
            .flat_map(|s| s.values.iter().flatten())
            .flat_map(|v| &v.words);
        let labels = chart.categories.iter().flat_map(|c| &c.label.words);
        let searches = scale.words.len().saturating_add(numbers.clone().count());
        self.budget = self
            .budget
            .checked_sub(searches.saturating_mul(scene.words.len()))
            .ok_or(Reason::Limit)?;
        // Bound cross-checks against any alternate labels, including
        // an independent scale whose vertically spaced ticks never align.
        self.budget = self.budget.checked_sub(128 * 128).ok_or(Reason::Limit)?;
        if scale
            .words
            .iter()
            .chain(labels)
            .chain(numbers)
            .any(|&id| !unchanged(self.page, scene, id))
        {
            return Err(Reason::TickLabels);
        }
        let panel = chart.frame.grow(1.0);
        let mut position = 0;
        let mut marks = Vec::new();
        for s in &scene.shapes {
            self.budget = self
                .budget
                .checked_sub(
                    s.runs
                        .len()
                        .saturating_mul(n.saturating_add(scale.words.len())),
                )
                .ok_or(Reason::Limit)?;
            for run in &s.runs {
                // Charge actual geometry work, not just path records.
                let visits = if s.stroke.is_some() {
                    n.saturating_add(scale.words.len())
                } else {
                    1
                };
                self.budget = self
                    .budget
                    .checked_sub(run.dots.len().saturating_mul(visits))
                    .ok_or(Reason::Limit)?;
                let mark = paint(s, run, axis, panel, position);
                position += 1;
                if let Some(p) = mark {
                    if marks.len() >= 1024 {
                        return Err(Reason::Limit);
                    }
                    marks.push(p);
                }
            }
        }
        let guides = guides(axis, scale, &scene.words, &marks)?;
        // A tick's punctuation may fall outside the computed chart frame.
        // Apply the same obstacle checks there as inside the panel.
        let frame = axis.project(chart.frame);
        for margin in &guides.margins {
            if frame.contains(margin) {
                continue;
            }
            let effort = overlays
                .items
                .len()
                .saturating_add(gaps.len())
                .saturating_add(scene.images.len());
            self.budget = self.budget.checked_sub(effort).ok_or(Reason::Limit)?;
            let intersects = |f: Frame| margin.meet(&axis.project(f)).area() > 0.;
            if gaps.iter().any(|f| intersects(f.grow(0.5))) {
                return Err(Reason::IncompletePaint);
            }
            if scene.images.iter().any(|&f| intersects(f))
                || overlays.items.iter().any(|item| {
                    !item.hidden
                        && item
                            .bbox
                            .is_none_or(|r| intersects(Frame::new(r.x, r.y, r.right(), r.bottom())))
                })
            {
                return Err(Reason::Occlusion);
            }
        }
        let rows = assign(axis, chart, scene, &marks, &guides)?;
        competing(
            self.first_opaque_fill,
            self.opaque_strokes,
            axis,
            scene,
            &guides,
            &rows,
            &marks,
        )?;
        let Guides {
            ticks,
            placements,
            inks,
            ..
        } = guides;
        let calibration = Calibration::new(
            &placements,
            rows.iter().map(|r| axis.project(r.item.frame).y0),
        )?;
        let pics = render().ok_or(Reason::Render)?;
        if pics[0].dimensions() == pics[1].dimensions() {
            return Err(Reason::Render);
        }
        for image in pics {
            let scale = (
                image.width() as f32 / scene.width,
                image.height() as f32 / scene.height,
            );
            if !scale.0.is_finite()
                || !scale.1.is_finite()
                || scale.0.min(scale.1) < 1.5
                || scale.0.max(scale.1) > 24.0
            {
                return Err(Reason::Render);
            }
            let (across, along) = if axis.horizontal {
                (scale.1, scale.0)
            } else {
                scale
            };
            let frame = Render {
                image,
                axis,
                across,
                along,
            };
            if ticks
                .iter()
                .zip(&inks)
                .any(|(t, &ink)| !frame.guide(t.guide, ink))
            {
                return Err(Reason::Guides);
            }
            if rows.iter().any(|r| !frame.supports(r.item)) {
                return Err(Reason::NoVisibleEdge);
            }
        }
        let mut verified = Vec::new();
        for Assigned {
            item,
            series,
            category,
        } in rows
        {
            let [low, high] = calibration.read(axis.project(item.frame).y1)?;
            let value = chart.series[series].values[category]
                .as_ref()
                .ok_or(Reason::Unassigned)?;
            let comparison = match value.source {
                Source::Measured => Comparison::NoCitedValue,
                Source::Printed => match decimal(&value.text, axis.percent) {
                    None => Comparison::DifferentNotation,
                    Some((v, _)) if (v as f64 / 1000.0 - value.number).abs() > 1e-7 => {
                        Comparison::DifferentNotation
                    }
                    Some((v, unit)) if 2 * low > 2 * v + unit || 2 * high < 2 * v - unit => {
                        Comparison::ConflictsWithPrint
                    }
                    _ => Comparison::OverlapsPrintedRange,
                },
            };
            let interval = [low as f64 / 1000.0, high as f64 / 1000.0];
            let proposed_point_in_interval = (!matches!(comparison, Comparison::DifferentNotation))
                .then(|| (interval[0]..=interval[1]).contains(&value.number));
            verified.push(Mark {
                series,
                category,
                rectangle: item.frame,
                interval,
                proposed_point_in_interval,
                comparison,
            });
        }
        Ok(Check::Estimated {
            scope: Scope::EndpointsOnly,
            tolerance_points: RADIUS as f32 / UNITS as f32,
            render_pixels: pics.each_ref().map(|p| [p.width(), p.height()]),
            ticks,
            marks: verified,
        })
    }
}
