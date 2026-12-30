//! Local OCR can give each word a tight ink box, with no baseline. Sorting
//! their bottom edges separates descenders from the rest of the line. Fit
//! only a line supported by both the observation and its physical geometry.
//! The source, mapped rectangles and document-wide pitch stay untouched.
use super::super::text::OpticalSource;
use super::{Ctx, DocStats, Font, Origin, PageInput, Rect, Word};
use std::borrow::Cow;

fn eligible(w: &Word) -> bool {
    w.origin == Origin::Ocr
        && w.baseline == 0.0
        && !w.rotated
        && w.quarter_turns == 0
        && !w.leftward
        && !w.hidden
        && w.excluded.is_none()
        && w.superscript_start.is_none()
        && w.scripts.is_empty()
        && w.bbox.finite()
        && w.bbox.w > 0.0
        && w.bbox.h > 0.0
}

fn middle(values: &mut [f32]) -> f32 {
    let n = values.len();
    values.sort_unstable_by(f32::total_cmp);
    0.5 * (values[n / 2] + values[(n - 1) / 2])
}

// Tight optical boxes leave wider measured spaces in typescript.
// Only relax a break supported by the other spaces on the same observation.
// The cap is independent of absolute DPI. An isolated gap cannot set it.
fn word_gap(observation: &[Word], h: f32) -> f32 {
    let base = (1.25 * h).max(3.0);
    if observation.len() < 4 {
        return base;
    }
    let mut gaps: Vec<_> = observation
        .windows(2)
        .map(|p| p[1].bbox.x - p[0].bbox.right())
        .collect();
    if gaps.iter().any(|&g| g < 0.0) {
        return base;
    }
    (1.6 * middle(&mut gaps)).min(2.25 * h).max(base)
}

// A marker at a hanging indent is often set further from its first
// word than the rest of the line. Widen that single boundary only for
// a short numbered prefix followed by actual running text.
fn hanging_gap(a: &Word, b: &Word, head: &[Word], h: f32) -> bool {
    let close = a.text.ends_with(')') || a.text.ends_with('.');
    close
        && a.text.len() <= 8
        && a.text.chars().any(|c| c.is_ascii_digit())
        && a.text
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '(' | ')' | '.'))
        && head
            .get(1)
            .is_some_and(|second| a.bbox.cx() <= second.bbox.cx())
        && head
            .iter()
            .filter(|w| w.text.chars().any(char::is_alphabetic))
            .take(3)
            .count()
            >= 3
        && b.text.starts_with(char::is_alphabetic)
        && b.bbox.x - a.bbox.right() <= 2.5 * h
}

fn common_baseline(run: &[Word], dividers: &[Rect], max_gap: f32) -> Option<f32> {
    let first = run.first()?.bbox;
    let last = run.last()?.bbox;
    if run.len() < 2
        || run
            .iter()
            .all(|w| (w.bbox.bottom() - first.bottom()).abs() < 0.01)
    {
        return None;
    }
    let mut values: Vec<_> = run.iter().map(|w| w.bbox.h).collect();
    let h = middle(&mut values);
    if h < 1.0 || values[0] < 0.46 * h || values[values.len() - 1] > 1.75 * h {
        return None;
    }
    for pair in run.windows(2) {
        let (a, b) = (pair[0].bbox, pair[1].bbox);
        if a.cx() >= b.cx() || a.overlap_x(&b) > 0.3 * a.w.min(b.w) || b.x - a.right() > max_gap {
            return None;
        }
    }

    // Use the centre line to test overlap on a tilted scan. A near-vertical
    // observation or two lines accidentally grouped together cannot qualify.
    let mut slope = 0.0;
    if run.len() >= 3 && last.cx() - first.cx() >= 5.0 * h {
        let x = run.iter().map(|w| w.bbox.cx()).sum::<f32>() / run.len() as f32;
        let (mut xy, mut xx) = (0.0, 0.0);
        for w in run {
            let dx = w.bbox.cx() - x;
            xy += dx * (w.bbox.cy() - first.cy());
            xx += dx * dx;
        }
        slope = xy / xx;
        if !slope.is_finite() || slope.abs() > 0.12 {
            return None;
        }
    }
    let (mut top, mut bottom) = (first.y, first.bottom());
    for (slot, w) in values.iter_mut().zip(run) {
        let offset = slope * (w.bbox.cx() - first.cx());
        top = top.max(w.bbox.y - offset);
        bottom = bottom.min(w.bbox.bottom() - offset);
        *slot = w.bbox.bottom();
    }
    if bottom - top < 0.28 * h {
        return None;
    }
    // Never pool words across a vertical ruling through this line.
    let start = dividers.partition_point(|rule| rule.cx() <= first.cx());
    for rule in &dividers[start..] {
        if rule.cx() >= last.cx() {
            break;
        }
        let offset = slope * (rule.cx() - first.cx());
        if rule.bottom() > top + offset && rule.y < bottom + offset {
            return None;
        }
    }
    let base = middle(&mut values);
    (base.is_finite() && base > 0.0).then_some(base)
}

struct Fitted {
    page: PageInput,
    joined: Vec<bool>,
    stops: std::collections::BTreeMap<u32, u32>,
}

// Keep at most one fitted page alive at each call site. Preserve the
// original word metrics for transcription decisions.
pub(super) struct Flow<'a> {
    source: &'a PageInput,
    fitted: Option<Fitted>,
    whole: Vec<super::super::text::Boundary>,
}

impl<'a> From<&'a Cow<'_, PageInput>> for Flow<'a> {
    fn from(view: &'a Cow<'_, PageInput>) -> Self {
        // Turning a page clears its measured baselines. The absence of
        // those numbers in a transformed view is not OCR evidence.
        let fitted = match view {
            Cow::Borrowed(original) => fit(original),
            Cow::Owned(_) => None,
        };
        Self {
            source: view.as_ref(),
            whole: match view {
                Cow::Borrowed(page) => super::super::text::corroborated_boundaries(page),
                Cow::Owned(_) => Vec::new(),
            },
            fitted,
        }
    }
}

impl Flow<'_> {
    pub(super) fn context<'b>(&'b self, fonts: &'b [Font], stats: &'b DocStats) -> Ctx<'b> {
        Ctx {
            page: self.fitted.as_ref().map_or(self.source, |view| &view.page),
            whole: &self.whole,
            observed: self.fitted.as_ref().map(|view| OpticalSource {
                words: &self.source.words,
                joined: &view.joined,
                stops: &view.stops,
            }),
            fonts,
            stats,
        }
    }
}

fn between(dividers: &[Rect], a: Rect, b: Rect) -> bool {
    let start = dividers.partition_point(|d| d.cx() <= a.cx());
    dividers[start..]
        .iter()
        .take_while(|d| d.cx() < b.cx())
        .any(|d| d.bottom() > a.y.max(b.y) && d.y < a.bottom().min(b.bottom()))
}

fn fit(view: &PageInput) -> Option<Fitted> {
    if !view.words.iter().any(eligible) {
        return None;
    }
    let mut fitted = None;
    let mut dividers: Vec<_> = view
        .rules
        .iter()
        .copied()
        .filter(|r| r.h > r.w && r.finite())
        .collect();
    dividers.sort_unstable_by(|a, b| a.cx().total_cmp(&b.cx()));
    let mut start = 0;
    let adjacent = |a: &Word, b: &Word| {
        a.line == b.line
            && eligible(a)
            && eligible(b)
            && a.bbox.cx() < b.bbox.cx()
            && !between(&dividers, a.bbox, b.bbox)
    };
    let mut heights = Vec::new();
    for observation in view.words.chunk_by(adjacent) {
        if observation.len() < 2 {
            start += observation.len();
            continue;
        }
        heights.clear();
        heights.extend(observation.iter().map(|w| w.bbox.h));
        let h = middle(&mut heights);
        let base_gap = (1.25 * h).max(3.0);
        let max_gap = word_gap(observation, h);
        // One oversized initial or small mark cannot invalidate the rest.
        let normal = |b: Rect| (0.46 * h..=1.75 * h).contains(&b.h);
        let mut apply = |run: &[Word], baseline: f32, index: usize| {
            let out = fitted.get_or_insert_with(|| Fitted {
                page: view.clone(),
                joined: vec![false; view.words.len()],
                stops: Default::default(),
            });
            let end = index + run.len();
            // The trailing gap always stays open, even if the next run
            // has the same OCR line number and baseline.
            out.joined[index..end - 1].fill(true);
            for w in &mut out.page.words[index..end] {
                w.baseline = baseline;
            }
        };
        for run in observation.chunk_by(|a, b| {
            normal(a.bbox)
                && normal(b.bbox)
                && a.bbox.overlap_x(&b.bbox) <= 0.3 * a.bbox.w.min(b.bbox.w)
                && (b.bbox.x - a.bbox.right() <= max_gap || hanging_gap(a, b, observation, h))
        }) {
            if let Some(base) = common_baseline(run, &dividers, max_gap.max(2.5 * h)) {
                apply(run, base, start);
            } else if max_gap > base_gap
                && run
                    .windows(2)
                    .any(|p| p[1].bbox.x - p[0].bbox.right() > base_gap)
            {
                // A wider candidate can fail the slope or overlap check.
                // Let independently supported pieces retain their own fit.
                let mut part = start;
                for small in run.chunk_by(|a, b| b.bbox.x - a.bbox.right() <= base_gap) {
                    if let Some(base) = common_baseline(small, &dividers, base_gap) {
                        apply(small, base, part);
                    }
                    part += small.len();
                }
            }
            start += run.len();
        }
    }
    place_marks(view, &dividers, &mut fitted);
    fitted
}

// A detached stop can be as tall as its entire OCR strip. A short dash
// has the opposite problem. Neither box measures a type baseline. Only
// borrow one from a settled, single observation with a close neighbour.
// Reconciled words can precede or follow the new reading in storage order.
fn place_marks(view: &PageInput, dividers: &[Rect], fitted: &mut Option<Fitted>) {
    let mark = |w: &Word| eligible(w) && matches!(w.text.as_str(), "." | "-" | "–");
    let mut observations: std::collections::BTreeMap<u32, Vec<usize>> = view
        .words
        .iter()
        .filter(|w| mark(w))
        .map(|w| (w.line, Vec::new()))
        .collect();
    if observations.is_empty() {
        return;
    }
    for (index, w) in view.words.iter().enumerate() {
        if let Some(line) = observations.get_mut(&w.line)
            && w.excluded.is_none()
        {
            line.push(index);
        }
    }
    for line in observations.values_mut() {
        if !(3..=128).contains(&line.len()) {
            continue;
        }
        let word = |i: usize| &view.words[i];
        if line.iter().any(|&i| {
            let w = word(i);
            w.rotated
                || w.leftward
                || w.quarter_turns != 0
                || !w.bbox.finite()
                || !matches!(w.origin, Origin::Ocr | Origin::OcrLayer)
                || (w.hidden && w.origin != Origin::OcrLayer)
        }) {
            continue;
        }
        line.sort_unstable_by(|&i, &j| word(i).bbox.cx().total_cmp(&word(j).bbox.cx()));
        let mut anchors = line
            .iter()
            .map(|&i| word(i))
            .filter(|w| w.baseline > 0.0 && w.text.chars().any(char::is_alphanumeric));
        let Some(base) = anchors.next() else {
            continue;
        };
        if !(base.size >= 1.0 && base.size.is_finite() && base.baseline.is_finite())
            || anchors.next().is_none()
            || line
                .iter()
                .map(|&i| word(i))
                .filter(|w| w.baseline > 0.0)
                .any(|w| {
                    (w.baseline - base.baseline).abs() > 0.12 * base.size
                        || (w.size - base.size).abs() > 0.15 * base.size
                })
        {
            continue;
        }
        for (k, &i) in line.iter().enumerate() {
            let w = word(i);
            if !mark(w) {
                continue;
            }
            let b = w.bbox;
            let h = base.size;
            let stop = w.text == ".";
            let rise = (base.baseline - b.cy()) / h;
            if b.w > 0.8 * h
                || b.h > 1.8 * h
                || if stop {
                    !(-0.10..=0.55).contains(&rise)
                } else {
                    b.h > 0.27 * h || !(0.1..=0.52).contains(&rise)
                }
            {
                continue;
            }
            let neighbour = |j: usize, left: bool, max: f32| {
                let Some(&at) = line.get(j) else {
                    return false;
                };
                let v = word(at);
                let (a, b) = if left { (v.bbox, b) } else { (b, v.bbox) };
                v.baseline > 0.0
                    && v.text.chars().any(char::is_alphanumeric)
                    && (-0.08 * h..=max * h).contains(&(b.x - a.right()))
                    && !between(dividers, a, b)
            };
            let supported = if k == 0 {
                !stop && neighbour(1, false, 1.45)
            } else {
                // An ordinary word space or an existing stop is evidence
                // against joining a stray speck to the preceding word.
                if stop {
                    !word(line[k - 1]).text.ends_with('.') && neighbour(k - 1, true, 0.25)
                } else {
                    neighbour(k - 1, true, 0.45)
                }
            };
            if supported {
                let out = fitted.get_or_insert_with(|| Fitted {
                    page: view.clone(),
                    joined: vec![false; view.words.len()],
                    stops: Default::default(),
                });
                out.page.words[i].baseline = base.baseline;
                out.page.words[i].size = h;
                // A full stop can be far from the word in storage order.
                // Carry the exact supported neighbour to the prose writer.
                if stop
                    && k > 0
                    && line
                        .get(k + 1)
                        .is_none_or(|&j| word(j).text.starts_with(char::is_alphabetic))
                {
                    out.stops.insert(i as u32, line[k - 1] as u32);
                }
            }
        }
    }
}
