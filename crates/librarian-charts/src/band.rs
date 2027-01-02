//! Names of the categories: the texts that stand beside an axis in step with
//! the bars or points.
use crate::{num, scene::Frame, text::join, view::View};

#[derive(Debug, Clone, Default)]
pub struct Name {
    pub text: String,
    pub words: Vec<usize>,
}

impl Name {
    fn add(&mut self, text: &str, words: &[usize]) {
        self.text = join([std::mem::take(&mut self.text), text.to_owned()].into_iter());
        self.words.extend(words);
    }
}

/// A text of the label row with the place along the axis it stands for.
#[derive(Debug, Clone)]
pub struct Item {
    pub at: f32,
    pub text: String,
    pub words: Vec<usize>,
    pub frame: Frame,
    pub size: f32,
    pub phrase: usize,
}

#[derive(Debug, Clone)]
pub struct Row {
    pub items: Vec<Item>,
    pub frame: Frame,
    pub size: f32,
    pub angled: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Band {
    pub names: Vec<Option<Name>>,
    pub groups: Vec<Option<Name>>,
    pub frame: Option<Frame>,
}

impl Band {
    pub fn named(&self) -> usize {
        self.names.iter().flatten().count()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Below a chart with columns.
    After,
    /// Above it.
    Before,
}

/// Rows of text outside the region, nearest first.
pub fn rows(view: &View<'_>, region: &Frame, side: Side, taken: &[bool], reach: f32) -> Vec<Row> {
    let (edge, sign) = match side {
        Side::After => (region.y1, 1.0),
        Side::Before => (region.y0, -1.0),
    };
    let mut items: Vec<(f32, Item, bool)> = Vec::new();
    for (index, p) in view.phrases.iter().enumerate() {
        if taken[index] {
            continue;
        }
        let near = match side {
            Side::After => p.frame.y0,
            Side::Before => p.frame.y1,
        };
        let gap = (near - edge) * sign;
        // Text inside the region belongs to the marks.
        if gap < -1.1 * p.size || gap > reach || p.upright() && (p.frame.cy() - edge) * sign < 0.0 {
            continue;
        }
        let at = if p.upright() {
            p.frame.cx()
        } else {
            // The end of slanted text that points at the axis.
            let (s, e) = (p.start, p.end);
            if (s.1 - e.1).abs() < 0.5 * p.size {
                p.frame.cx()
            } else if (s.1 - edge).abs() < (e.1 - edge).abs() {
                s.0
            } else {
                e.0
            }
        };
        let margin = 0.06 * region.w() + 2.0 * p.size;
        if at < region.x0 - margin || at > region.x1 + margin {
            continue;
        }
        items.push((
            gap,
            Item {
                at,
                text: p.text.clone(),
                words: p.words.clone(),
                frame: p.frame,
                size: p.size,
                phrase: index,
            },
            !p.upright(),
        ));
    }
    items.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f32, Row)> = Vec::new();
    for (gap, item, angled) in items {
        let mid = view.phrases[item.phrase].mid;
        let home = out.iter_mut().find(|(m, row)| {
            row.angled == angled
                && if angled {
                    row.frame.y0 < item.frame.y1
                        && item.frame.y0 < row.frame.y1
                        && (row.size - item.size).abs() < 0.8
                } else {
                    (*m - mid).abs() < 0.45 * item.size.min(row.size)
                }
        });
        match home {
            Some((_, row)) => {
                row.frame = row.frame.union(&item.frame);
                row.items.push(item);
            }
            None => out.push((
                mid,
                Row {
                    frame: item.frame,
                    size: item.size,
                    angled,
                    items: vec![item],
                },
            )),
        }
        let _ = gap;
    }
    let marks = uprights(view, region, side);
    for (_, row) in &mut out {
        row.items.sort_by(|a, b| a.at.total_cmp(&b.at));
        snap(row, &marks);
    }
    out.into_iter().map(|(_, row)| row).collect()
}

/// Rows whose texts stand exactly under each other are lines of one row of
/// labels: a month above its year.
pub fn stacked(rows: Vec<Row>) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    for row in rows {
        let fits = out.last().is_some_and(|above| {
            !above.angled
                && !row.angled
                && above.items.len() == row.items.len()
                && row.items.len() >= 3
                && (above.size - row.size).abs() < 0.1 * row.size
                && row.frame.gap(&above.frame).1 < 0.9 * row.size
                && above
                    .items
                    .iter()
                    .zip(&row.items)
                    .all(|(a, b)| (a.at - b.at).abs() < 0.5 * row.size)
        });
        match out.last_mut().filter(|_| fits) {
            Some(above) => {
                for (a, b) in above.items.iter_mut().zip(row.items) {
                    a.text = format!("{} {}", a.text, b.text);
                    a.words.extend(b.words);
                    a.frame = a.frame.union(&b.frame);
                }
                above.frame = above.frame.union(&row.frame);
            }
            None => out.push(row),
        }
    }
    out
}

/// Places of the tick marks and grid lines that cross the edge with the labels.
fn uprights(view: &View<'_>, region: &Frame, side: Side) -> Vec<f32> {
    let edge = match side {
        Side::After => region.y1,
        Side::Before => region.y0,
    };
    let mut out: Vec<f32> = view
        .marks
        .segs
        .iter()
        .filter(|s| {
            let f = &s.frame;
            f.w() <= 0.6
                && f.h() >= 1.5
                && f.y0 < edge + 7.0
                && f.y1 > edge - 7.0
                && f.cx() > region.x0 - 3.0
                && f.cx() < region.x1 + 3.0
        })
        .map(|s| s.frame.cx())
        .collect();
    out.sort_by(f32::total_cmp);
    out.dedup_by(|a, b| (*a - *b).abs() < 0.3);
    out
}

/// Slanted text may be centred below its place instead of ending there. The
/// places decide where the one fits exactly and the other does not.
pub fn centre(row: &mut Row, places: &[f32]) {
    if !row.angled || row.items.len() < 2 || places.len() < 3 {
        return;
    }
    let mut steps: Vec<f32> = places.windows(2).map(|w| w[1] - w[0]).collect();
    steps.sort_by(f32::total_cmp);
    let pitch = steps[steps.len() / 2].max(1.0);
    let worst = |at: &dyn Fn(&Item) -> f32| {
        row.items
            .iter()
            .filter_map(|i| nearest(places, at(i)).map(|s| (at(i) - places[s]).abs()))
            .fold(0f32, f32::max)
    };
    let (end, middle) = (worst(&|i| i.at), worst(&|i| i.frame.cx()));
    if middle < (0.04 * pitch).max(0.3) && end > (0.12 * pitch).max(3.0 * middle) {
        for item in &mut row.items {
            item.at = item.frame.cx();
        }
    }
}

/// Moves the labels by one common distance to the marks they stand for.
fn snap(row: &mut Row, marks: &[f32]) {
    if row.items.len() < 2 || marks.len() < 2 {
        return;
    }
    let reach = if row.angled { 0.65 } else { 0.2 } * row.size;
    let mut best: Option<(usize, f32)> = None;
    for item in &row.items {
        for m in marks {
            let shift = m - item.at;
            if shift.abs() > reach {
                continue;
            }
            let hits = row
                .items
                .iter()
                .filter(|i| {
                    nearest(marks, i.at + shift)
                        .is_some_and(|k| (marks[k] - i.at - shift).abs() < 0.6)
                })
                .count();
            if best.is_none_or(|(n, d)| hits > n || hits == n && shift.abs() < d.abs()) {
                best = Some((hits, shift));
            }
        }
    }
    if let Some((hits, shift)) = best
        && hits * 5 >= row.items.len() * 4
    {
        for item in &mut row.items {
            let at = item.at + shift;
            item.at = match nearest(marks, at) {
                Some(k) if (marks[k] - at).abs() < 0.6 => marks[k],
                _ => at,
            };
        }
    }
}

/// Cuts phrases that name several categories into words where the slots say so.
fn explode(view: &View<'_>, row: &Row, slots: &[f32], pitch: f32) -> Vec<Item> {
    let mut out = Vec::new();
    for item in &row.items {
        let inside = slots
            .iter()
            .filter(|p| item.frame.x0 - 0.1 * pitch < **p && **p < item.frame.x1 + 0.1 * pitch)
            .count();
        if inside < 2 || item.words.len() < 2 || row.angled {
            out.push(item.clone());
            continue;
        }
        let mut parts: Vec<(usize, Item)> = Vec::new();
        // The smallest space at which the text is cut.
        let mut space = f32::MAX;
        for (w, text, frame) in item
            .words
            .iter()
            .flat_map(|&w| pieces(view, w, slots, pitch))
        {
            let Some(slot) = nearest(slots, frame.cx()) else {
                continue;
            };
            match parts.last_mut() {
                Some((s, part)) if *s == slot => {
                    part.words.push(w);
                    part.text.push(' ');
                    part.text.push_str(&text);
                    part.frame = part.frame.union(&frame);
                    part.at = part.frame.cx();
                }
                _ => {
                    if let Some((_, part)) = parts.last() {
                        space = space.min(frame.x0 - part.frame.x1);
                    }
                    parts.push((
                        slot,
                        Item {
                            at: frame.cx(),
                            text,
                            words: vec![w],
                            frame,
                            size: item.size,
                            phrase: item.phrase,
                        },
                    ))
                }
            }
        }
        // Running text has the same space at a cut as anywhere else.
        let short = parts
            .iter()
            .all(|(_, p)| p.text.chars().count() <= 4 || num::read(&p.text).is_some());
        let centred = |limit: f32| {
            parts
                .iter()
                .all(|(s, part)| (part.at - slots[*s]).abs() < limit * pitch)
        };
        let good = centred(0.3) && (short || space > 0.4 * item.size || centred(0.06));
        if good && parts.len() >= 2 {
            out.extend(parts.into_iter().map(|(_, part)| part));
        } else {
            out.push(item.clone());
        }
    }
    out
}

/// A word, or its two halves where labels that touch were read as one word:
/// "TransportEnergy".
fn pieces(view: &View<'_>, w: usize, slots: &[f32], pitch: f32) -> Vec<(usize, String, Frame)> {
    let word = &view.scene.words[w];
    let frame = view.turn(&word.frame);
    let whole = || vec![(w, word.text.clone(), frame)];
    let far = |x: f32| nearest(slots, x).map_or(f32::MAX, |s| (slots[s] - x).abs());
    let letters: Vec<char> = word.text.chars().collect();
    let seam = letters
        .windows(2)
        .position(|p| p[0].is_lowercase() && p[1].is_uppercase());
    let Some(seam) = seam.filter(|_| far(frame.cx()) > 0.25 * pitch) else {
        return whole();
    };
    let cut = frame.x0 + frame.w() * (seam + 1) as f32 / letters.len() as f32;
    let left = Frame::new(frame.x0, frame.y0, cut, frame.y1);
    let right = Frame::new(cut, frame.y0, frame.x1, frame.y1);
    vec![
        (w, letters[..=seam].iter().collect(), left),
        (w, letters[seam + 1..].iter().collect(), right),
    ]
}

pub fn nearest(slots: &[f32], at: f32) -> Option<usize> {
    let i = slots.partition_point(|p| *p < at);
    [i.checked_sub(1), Some(i)]
        .into_iter()
        .flatten()
        .filter(|i| *i < slots.len())
        .min_by(|a, b| (slots[*a] - at).abs().total_cmp(&(slots[*b] - at).abs()))
}

/// Items matched to slots after a constant shift. Returns the pairs.
fn pair(items: &[Item], slots: &[f32], pitch: f32, angled: bool) -> Vec<(usize, usize)> {
    let mut offs: Vec<f32> = items
        .iter()
        .filter_map(|i| nearest(slots, i.at).map(|s| i.at - slots[s]))
        .collect();
    offs.sort_by(f32::total_cmp);
    let shift = if offs.is_empty() || !angled && offs.len() < 3 {
        0.0
    } else {
        offs[offs.len() / 2]
    };
    let shift = if angled || shift.abs() < 0.2 * pitch {
        shift
    } else {
        0.0
    };
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (k, item) in items.iter().enumerate() {
        let Some(s) = nearest(slots, item.at - shift) else {
            continue;
        };
        let off = (item.at - shift - slots[s]).abs();
        if off <= 0.33 * pitch && !pairs.iter().any(|(_, t)| *t == s) {
            pairs.push((k, s));
        }
    }
    pairs
}

/// Whether each text of a row stands in the middle of a group of slots.
fn grouping(items: &[Item], slots: &[f32], pitch: f32) -> Option<Vec<usize>> {
    if items.len() < 2 || items.len() * 2 > slots.len() {
        return None;
    }
    let cuts: Vec<f32> = items
        .windows(2)
        .map(|w| (w[0].at + w[1].at) / 2.0)
        .collect();
    let of: Vec<usize> = slots
        .iter()
        .map(|p| cuts.partition_point(|c| c < p))
        .collect();
    for (g, item) in items.iter().enumerate() {
        let own: Vec<f32> = slots
            .iter()
            .zip(&of)
            .filter(|(_, o)| **o == g)
            .map(|(p, _)| *p)
            .collect();
        if own.is_empty() {
            return None;
        }
        let mean = own.iter().sum::<f32>() / own.len() as f32;
        if (mean - item.at).abs() > 0.6 * pitch {
            return None;
        }
    }
    Some(of)
}

/// A row of names that each stand over the same number of categories.
pub fn groups(
    view: &View<'_>,
    region: &Frame,
    slots: &[f32],
    pitch: f32,
    side: Side,
    taken: &[bool],
) -> Option<Vec<Option<Name>>> {
    let numbers = |r: &Row| r.items.iter().all(|i| num::read(&i.text).is_some());
    let mut rows = rows(view, region, side, taken, 45.0);
    rows.retain(|r| !numbers(r));
    let first = rows.first().filter(|r| !r.angled)?.clone();
    // Names of two lines; a short one has a single line.
    let mut heads: Vec<Vec<Item>> = first.items.iter().map(|i| vec![i.clone()]).collect();
    let mut last = first.frame;
    for row in &rows[1..] {
        let gap = row.frame.gap(&last).1;
        if row.angled || gap > 0.9 * first.size || (row.size - first.size).abs() > 0.06 * first.size
        {
            break;
        }
        for item in &row.items {
            let home = heads
                .iter_mut()
                .find(|h| (h[0].at - item.at).abs() < 0.5 * first.size);
            match home {
                Some(home) => home.push(item.clone()),
                None => heads.push(vec![item.clone()]),
            }
        }
        last = row.frame;
    }
    heads.sort_by(|a, b| a[0].at.total_cmp(&b[0].at));
    let items: Vec<Item> = heads.iter().map(|h| h[0].clone()).collect();
    let of = grouping(&items, slots, pitch)?;
    let mut sizes = vec![0usize; items.len()];
    for g in &of {
        sizes[*g] += 1;
    }
    let names: Vec<Name> = heads
        .iter_mut()
        .map(|lines| {
            lines.sort_by(|a, b| a.frame.y0.total_cmp(&b.frame.y0));
            let mut name = Name::default();
            for line in lines {
                name.add(&line.text, &line.words);
            }
            name
        })
        .collect();
    (sizes.iter().all(|s| *s == sizes[0]) && sizes[0] > 1)
        .then(|| of.iter().map(|&g| Some(names[g].clone())).collect())
}

/// Names below or above a chart with columns.
pub fn below(
    view: &View<'_>,
    region: &Frame,
    slots: &[f32],
    pitch: f32,
    side: Side,
    taken: &[bool],
) -> Band {
    let mut band = Band {
        names: vec![None; slots.len()],
        groups: vec![None; slots.len()],
        frame: None,
    };
    let mut rows = rows(view, region, side, taken, 90.0);
    rows.iter_mut().for_each(|r| centre(r, slots));
    let mut last: Option<Row> = None;
    let mut cut = false;
    for (n, row) in rows.iter().take(9).enumerate() {
        let items = explode(view, row, slots, pitch);
        // Further lines of the names are cut where the first one was.
        let each = items.len() >= 3 && items.len() == band.named();
        if last.is_some() && items.len() > row.items.len() && !cut && !each {
            break;
        }
        cut |= items.len() > row.items.len();
        // The name of the axis stands below the names of the categories.
        if last.is_some()
            && row.items.len() == 1
            && items.len() > 1
            && items.len() * 2 < slots.len()
        {
            break;
        }
        let pairs = pair(&items, slots, pitch, row.angled);
        // A line of running text is no name of one category.
        let broad = slots.len() > 1
            && !row.angled
            && items
                .iter()
                .any(|i| i.words.len() > 3 && i.frame.w() > 2.0 * pitch);
        let fits = pairs.len() * 10 >= items.len() * 6 && !pairs.is_empty() && !broad;
        match &last {
            None => {
                let wide = slots.len() > 2 && items.len() == 1 && slots.len() > 3;
                if !fits || wide {
                    if n >= 3 {
                        break;
                    }
                    continue;
                }
            }
            Some(prev) => {
                let gap = match side {
                    Side::After => row.frame.y0 - prev.frame.y1,
                    Side::Before => prev.frame.y0 - row.frame.y1,
                };
                if gap > 0.9 * row.size || row.angled != prev.angled {
                    // A second row of labels may stand further away.
                    if band.groups.iter().all(Option::is_none)
                        && gap < 3.0 * row.size
                        && let Some(of) = grouping(&items, slots, pitch)
                    {
                        for (slot, g) in of.iter().enumerate() {
                            band.groups[slot] = Some(Name {
                                text: items[*g].text.clone(),
                                words: items[*g].words.clone(),
                            });
                        }
                        band.frame = band.frame.map(|f| f.union(&row.frame));
                    }
                    break;
                }
                if let Some(of) = grouping(&items, slots, pitch).filter(|_| {
                    band.named() > items.len()
                        && (pairs.len() < items.len()
                            || items.iter().all(|i| num::read(&i.text).is_some()))
                }) {
                    for (slot, g) in of.iter().enumerate() {
                        band.groups[slot] = Some(Name {
                            text: items[*g].text.clone(),
                            words: items[*g].words.clone(),
                        });
                    }
                    band.frame = band.frame.map(|f| f.union(&row.frame));
                    break;
                }
                if !fits || (row.size - prev.size).abs() > 0.25 * prev.size {
                    break;
                }
            }
        }
        for (k, s) in pairs {
            band.names[s]
                .get_or_insert_with(Name::default)
                .add(&items[k].text, &items[k].words);
        }
        band.frame = Some(band.frame.map_or(row.frame, |f| f.union(&row.frame)));
        last = Some(row.clone());
    }
    if side == Side::Before {
        // Rows were read from the chart outwards: the lines are in reverse.
        for name in band.names.iter_mut().flatten() {
            name.words.sort_by(|a, b| {
                let (a, b) = (&view.scene.words[*a].frame, &view.scene.words[*b].frame);
                (a.y0 + 0.5 * a.h())
                    .total_cmp(&(b.y0 + 0.5 * b.h()))
                    .then(a.x0.total_cmp(&b.x0))
            });
            name.text = lines(view, &name.words);
        }
    }
    band
}

/// The text of words in reading order: by line, then from left to right.
pub fn lines(view: &View<'_>, words: &[usize]) -> String {
    join(words.iter().map(|&w| view.scene.words[w].text.clone()))
}

/// Names beside a chart with rows. `limit` is the line the bars stand on, in
/// view coordinates; the names end before it.
pub fn beside(
    view: &View<'_>,
    slots: &[f32],
    pitch: f32,
    limit: f32,
    side: Side,
    taken: &[bool],
) -> Band {
    // How far a text lies from the bars.
    let gap = |f: &Frame| match side {
        Side::Before => limit - f.y1,
        Side::After => f.y0 - limit,
    };
    let mut band = Band {
        names: vec![None; slots.len()],
        groups: vec![None; slots.len()],
        frame: None,
    };
    let (Some(first), Some(last)) = (slots.first(), slots.last()) else {
        return band;
    };
    // Slanted text ends at the axis, in the middle of its row.
    let even = |p: &crate::text::Phrase| p.upright() && gap(&p.frame) >= -1.5;
    let level = (0..view.phrases.len())
        .filter(|&i| !taken[i] && even(&view.phrases[i]))
        .any(|i| gap(&view.phrases[i].frame) < 4.0 * view.phrases[i].size);
    let mids: Vec<f32> = view
        .phrases
        .iter()
        .map(|p| match side {
            _ if p.upright() => p.mid,
            Side::Before if p.start.1 < p.end.1 => p.end.0,
            Side::Before => p.start.0,
            Side::After if p.start.1 < p.end.1 => p.start.0,
            Side::After => p.end.0,
        })
        .collect();
    let pool: Vec<usize> = (0..view.phrases.len())
        .filter(|&i| {
            let p = &view.phrases[i];
            !taken[i]
                && (p.upright() || !level && slanted(p.angle))
                && mids[i] > first - 0.75 * pitch.min(60.0)
                && mids[i] < last + 0.75 * pitch.min(60.0)
                && gap(&p.frame) >= -1.5
                && gap(&p.frame) < 0.6 * view.page().h()
        })
        .collect();
    let plain = |i: &usize| {
        let t = &view.phrases[*i].text;
        num::read(t).is_none() || crate::calendar::read(t).is_some()
    };
    let named: Vec<usize> = pool.iter().copied().filter(|i| plain(i)).collect();
    let labels = if named.is_empty() { &pool } else { &named };
    let mut best: Option<(f32, Vec<usize>)> = None;
    for edge in [|f: &Frame| f.y1, |f: &Frame| f.y0, |f: &Frame| f.cy()] {
        let mut order = labels.clone();
        order.sort_by(|&a, &b| {
            edge(&view.phrases[a].frame).total_cmp(&edge(&view.phrases[b].frame))
        });
        let mut start = 0;
        for i in 1..=order.len() {
            if i < order.len()
                && edge(&view.phrases[order[i]].frame) - edge(&view.phrases[order[i - 1]].frame)
                    < 1.6
            {
                continue;
            }
            let group = &order[start..i];
            start = i;
            let mut hit = vec![false; slots.len()];
            let mut far = f32::MAX;
            for &p in group {
                let phrase = &view.phrases[p];
                if let Some(s) = nearest(slots, mids[p])
                    && (slots[s] - mids[p]).abs() < 0.5 * pitch
                {
                    hit[s] = true;
                }
                far = far.min(gap(&phrase.frame));
            }
            let cover = hit.iter().filter(|h| **h).count() as f32;
            // A nearer column wins over one that covers little more.
            let score = cover - far.max(0.0) / 60.0 - 0.02 * group.len() as f32;
            if cover > 0.0 && best.as_ref().is_none_or(|(s, _)| score > *s) {
                best = Some((score, group.to_vec()));
            }
        }
    }
    let Some((_, mut chosen)) = best else {
        return band;
    };
    let strip = chosen
        .iter()
        .map(|&p| view.phrases[p].frame)
        .reduce(|a, b| a.union(&b))
        .unwrap_or_default();
    for &p in labels {
        let f = &view.phrases[p].frame;
        let shared = f.y1.min(strip.y1) - f.y0.max(strip.y0);
        if !chosen.contains(&p) && shared > 0.5 * f.h() {
            chosen.push(p);
        }
    }
    chosen.sort_by(|&a, &b| mids[a].total_cmp(&mids[b]));
    // Phrases of one line stand together.
    let mut texts: Vec<(f32, f32, Vec<usize>)> = Vec::new();
    for &p in &chosen {
        let phrase = &view.phrases[p];
        match texts.last_mut() {
            Some((at, size, line)) if (mids[p] - *at).abs() < 0.35 * *size => {
                line.push(p);
                line.sort_by(|&a, &b| {
                    view.phrases[a]
                        .frame
                        .y0
                        .total_cmp(&view.phrases[b].frame.y0)
                });
            }
            _ => texts.push((mids[p], phrase.size, vec![p])),
        }
    }
    let mut idle = vec![true; texts.len()];
    for (slot, group) in assign(&texts, slots, pitch) {
        for (at, (_, _, line)) in texts[group.clone()].iter().enumerate() {
            idle[group.start + at] = false;
            for &p in line {
                let phrase = &view.phrases[p];
                band.names[slot]
                    .get_or_insert_with(Name::default)
                    .add(&phrase.text, &phrase.words);
                band.frame = Some(band.frame.map_or(phrase.frame, |f| f.union(&phrase.frame)));
            }
        }
    }
    let heads: Vec<(f32, Vec<usize>)> = texts
        .iter()
        .zip(&idle)
        .filter(|(_, idle)| **idle)
        .map(|((mid, _, line), _)| (*mid, line.clone()))
        .collect();
    if let Some(groups) = headed(view, &band, &heads, slots, pitch) {
        band.groups = groups;
    } else if let Some(groups) = outer(view, &band, slots, pitch, taken) {
        band.groups = groups;
    }
    if side == Side::Before
        && !named.is_empty()
        && pool.len() > named.len()
        && let Some((slot, p)) = missing_range(view, &band, slots, pitch, limit, &pool, &chosen)
    {
        let phrase = &view.phrases[p];
        band.names[slot] = Some(Name {
            text: phrase.text.clone(),
            words: phrase.words.clone(),
        });
        band.frame = Some(band.frame.map_or(phrase.frame, |f| f.union(&phrase.frame)));
    }
    band
}

/// A column of ranges can include one standalone amount. Fit that label
/// only after the names have fixed the column. Do not let numbers from a
/// neighbouring panel compete for the column, or move any existing name.
fn missing_range(
    view: &View<'_>,
    band: &Band,
    slots: &[f32],
    pitch: f32,
    limit: f32,
    pool: &[usize],
    chosen: &[usize],
) -> Option<(usize, usize)> {
    if slots.len() < 4
        || chosen.len() + 1 != slots.len()
        || band.named() != chosen.len()
        || band.groups.iter().any(Option::is_some)
    {
        return None;
    }
    let slot = band.names.iter().position(Option::is_none)?;
    let edge = band.frame?.y1;
    if edge >= limit {
        return None;
    }
    let mut line = pool.iter().copied().filter(|&i| {
        let p = &view.phrases[i];
        (slots[slot] - p.mid).abs() < 0.35 * pitch && (p.frame.y1 - edge).abs() < p.size
    });
    let i = line.next()?;
    let p = &view.phrases[i];
    if line.next().is_some()
        || !p.upright()
        || p.frame.y1 >= limit
        || limit - p.frame.y1 > 4.0 * p.size
        || (slots[slot] - p.mid).abs() > 0.2 * pitch
    {
        return None;
    }
    let style = num::read(&p.text)?.style;
    if style.prefix.is_empty() && style.suffix.is_empty() {
        return None;
    }
    for &j in chosen {
        let q = &view.phrases[j];
        let row = nearest(slots, q.mid)?;
        let name = band.names[row].as_ref()?;
        if !q.upright()
            || q.bold != p.bold
            || q.ink != p.ink
            || q.words != name.words
            || (q.mid - slots[row]).abs() > 0.2 * pitch
            || (q.size - p.size).abs() > 0.1 * p.size
            || (q.frame.y1 - p.frame.y1).abs() > 0.5 * p.size
        {
            return None;
        }
        // A response scale can end in a single nonnumeric category.
        // Keep that category, but never count it as matching a unit.
        if let Some(start) = num::read(q.text.split_whitespace().next()?) {
            if start.style.prefix != style.prefix || start.style.suffix != style.suffix {
                return None;
            }
        } else if chosen.len() < 4
            || slot.abs_diff(row) != slots.len() - 1
            || q.text.chars().any(char::is_numeric)
        {
            return None;
        }
    }
    Some((slot, i))
}

/// Names written above their bars, near where the bars begin. `half` is half the
/// thickness of a bar.
pub fn over(
    view: &View<'_>,
    slots: &[f32],
    pitch: f32,
    base: f32,
    half: f32,
    taken: &[bool],
) -> Option<Band> {
    let mut band = Band {
        names: vec![None; slots.len()],
        groups: vec![None; slots.len()],
        frame: None,
    };
    if slots.len() < 2 {
        return None;
    }
    let mut offs: Vec<f32> = Vec::new();
    for (slot, &at) in slots.iter().enumerate() {
        // Texts between this bar and the one before, nearest first.
        let mut near: Vec<usize> = (0..view.phrases.len())
            .filter(|&i| {
                let p = &view.phrases[i];
                !taken[i]
                    && p.upright()
                    && p.mid < at - half
                    && p.mid > at - pitch + half
                    && p.frame.y0 > base - 1.5 * p.size
                    && p.frame.y0 < base + 90.0
            })
            .collect();
        near.sort_by(|&a, &b| {
            let (a, b) = (&view.phrases[a], &view.phrases[b]);
            b.mid
                .total_cmp(&a.mid)
                .then(a.frame.y0.total_cmp(&b.frame.y0))
        });
        let Some(&first) = near.first() else { continue };
        let start = &view.phrases[first];
        let mut lines: Vec<Vec<usize>> = vec![Vec::new()];
        let (mut mid, mut end) = (start.mid, f32::MIN);
        for &i in &near {
            let p = &view.phrases[i];
            if (p.mid - mid).abs() < 0.35 * start.size {
                // A number at the far end of the line is no part of the name.
                if end > f32::MIN && p.frame.y0 - end > 1.6 * start.size {
                    continue;
                }
            } else {
                let left = &view.phrases[lines[lines.len() - 1][0]].frame;
                if mid - p.mid > 1.5 * start.size || (left.y0 - p.frame.y0).abs() > 0.6 * start.size
                {
                    break;
                }
                lines.push(Vec::new());
                mid = p.mid;
            }
            end = p.frame.y1;
            if let Some(line) = lines.last_mut() {
                line.push(i);
            }
        }
        lines.reverse();
        let words: Vec<usize> = lines.concat();
        let name = title(view, &words);
        if !name.text.chars().any(char::is_alphabetic) && num::read(&name.text).is_some() {
            continue;
        }
        for &i in &words {
            let f = view.phrases[i].frame;
            band.frame = Some(band.frame.map_or(f, |b| b.union(&f)));
        }
        offs.push(at - start.mid);
        band.names[slot] = Some(name);
    }
    offs.sort_by(f32::total_cmp);
    let spread = offs.last()? - offs.first()?;
    (band.named() * 10 >= slots.len() * 8 && spread < 0.25 * pitch).then_some(band)
}

/// Whether text runs neither along a side of the page nor across it.
fn slanted(angle: f32) -> bool {
    let turn = angle.rem_euclid(90.0);
    (15.0..=75.0).contains(&turn)
}

fn title(view: &View<'_>, phrases: &[usize]) -> Name {
    Name {
        text: join(phrases.iter().map(|&p| view.phrases[p].text.clone())),
        words: phrases
            .iter()
            .flat_map(|&p| view.phrases[p].words.clone())
            .collect(),
    }
}

/// Headings among the names, each above the categories it stands for.
fn headed(
    view: &View<'_>,
    band: &Band,
    heads: &[(f32, Vec<usize>)],
    slots: &[f32],
    pitch: f32,
) -> Option<Vec<Option<Name>>> {
    let mut lines: Vec<(f32, Vec<usize>)> = heads.to_vec();
    // The heading of the first group stands above the first category.
    let frame = band.frame?;
    let first = *slots.first()?;
    if let Some((i, p)) = view.phrases.iter().enumerate().find(|(_, p)| {
        p.upright()
            && first - p.mid > 0.6 * pitch
            && first - p.mid < 1.7 * pitch
            && p.frame.y0 < frame.y1
            && p.frame.y1 > frame.y0
    }) && !lines.iter().any(|(_, l)| l.contains(&i))
    {
        lines.insert(0, (p.mid, vec![i]));
    }
    // A heading needs a place of its own between two categories.
    lines.retain(|(mid, _)| {
        let next = slots.partition_point(|s| s < mid);
        next < slots.len()
            && (next == 0 || slots[next] - slots[next - 1] > 1.5 * pitch)
            && slots[next] - mid < 1.7 * pitch
    });
    if lines.len() < 2 || lines[0].0 > first || lines.len() * 2 > slots.len() {
        return None;
    }
    Some(
        slots
            .iter()
            .map(|s| {
                lines
                    .iter()
                    .rev()
                    .find(|(mid, _)| mid < s)
                    .map(|(_, line)| title(view, line))
            })
            .collect(),
    )
}

/// A second column of names further out, each for several categories.
fn outer(
    view: &View<'_>,
    band: &Band,
    slots: &[f32],
    pitch: f32,
    taken: &[bool],
) -> Option<Vec<Option<Name>>> {
    let frame = band.frame?;
    let (first, last) = (*slots.first()?, *slots.last()?);
    let used: Vec<usize> = band
        .names
        .iter()
        .flatten()
        .flat_map(|n| n.words.clone())
        .collect();
    let mut pool: Vec<usize> = (0..view.phrases.len())
        .filter(|&i| {
            let p = &view.phrases[i];
            // Numbers further out belong to the chart beside this one.
            let number = num::read(&p.text).is_some() && crate::calendar::read(&p.text).is_none();
            !taken[i]
                && !number
                && p.frame.cx() > first - pitch
                && p.frame.cx() < last + pitch
                && p.frame.y1 <= frame.y0 + 1.0
                && frame.y0 - p.frame.y1 < 90.0
                && !p.words.iter().any(|w| used.contains(w))
        })
        .collect();
    pool.sort_by(|&a, &b| {
        let (a, b) = (&view.phrases[a].frame, &view.phrases[b].frame);
        b.y1.total_cmp(&a.y1)
    });
    // The column next to the names.
    let next = view.phrases[*pool.first()?].frame;
    pool.retain(|&i| {
        let f = &view.phrases[i].frame;
        f.y1 > next.y0 - 2.0
    });
    pool.sort_by(|&a, &b| {
        view.phrases[a]
            .frame
            .cx()
            .total_cmp(&view.phrases[b].frame.cx())
    });
    let mut notes: Vec<(Frame, Vec<usize>)> = Vec::new();
    for i in pool {
        let p = &view.phrases[i];
        match notes.last_mut() {
            Some((f, own))
                if p.upright()
                    && p.frame.x0 - f.x1 < 0.7 * p.size
                    && ((p.frame.y0 - f.y0).abs() < 2.0
                        || (p.frame.y1 - f.y1).abs() < 2.0
                        || (p.frame.cy() - f.cy()).abs() < 2.0) =>
            {
                *f = f.union(&p.frame);
                own.push(i);
            }
            // Lines of turned text stand beside each other.
            Some((f, own))
                if !p.upright()
                    && p.frame.x0 < f.x1
                    && f.x0 < p.frame.x1
                    && f.gap(&p.frame).1 < 0.8 * p.size =>
            {
                *f = f.union(&p.frame);
                own.push(i);
                own.sort_by(|&a, &b| {
                    view.phrases[a]
                        .frame
                        .y0
                        .total_cmp(&view.phrases[b].frame.y0)
                });
            }
            _ => notes.push((p.frame, vec![i])),
        }
    }
    if notes.len() < 2 || notes.len() * 2 > slots.len() {
        return None;
    }
    // Groups set apart by gaps.
    let mut starts = vec![0usize];
    starts.extend((1..slots.len()).filter(|&i| slots[i] - slots[i - 1] > 1.3 * pitch));
    let of: Vec<usize> = if starts.len() == notes.len() {
        (0..slots.len())
            .map(|s| starts.partition_point(|b| *b <= s) - 1)
            .collect()
    } else {
        let items: Vec<Item> = notes
            .iter()
            .map(|(f, own)| Item {
                at: f.cx(),
                text: String::new(),
                words: Vec::new(),
                frame: *f,
                size: view.phrases[own[0]].size,
                phrase: own[0],
            })
            .collect();
        match grouping(&items, slots, pitch) {
            Some(of) => of,
            None => {
                // Names that stand beside the first category of their group.
                let heads: Vec<usize> = notes
                    .iter()
                    .map(|(_, own)| nearest(slots, view.phrases[own[0]].mid))
                    .collect::<Option<_>>()?;
                let lined = notes.iter().zip(&heads).all(|((_, own), &s)| {
                    (view.phrases[own[0]].mid - slots[s]).abs() < 0.35 * pitch
                });
                if !lined || heads[0] != 0 || heads.windows(2).any(|w| w[0] >= w[1]) {
                    return None;
                }
                (0..slots.len())
                    .map(|s| heads.partition_point(|b| *b <= s) - 1)
                    .collect()
            }
        }
    };
    // Each name lies beside the group it is given to.
    let beside = notes.iter().enumerate().all(|(g, (f, _))| {
        let own: Vec<f32> = slots
            .iter()
            .zip(&of)
            .filter(|(_, o)| **o == g)
            .map(|(s, _)| *s)
            .collect();
        match (own.first(), own.last()) {
            (Some(a), Some(b)) => f.x1 > a - pitch && f.x0 < b + pitch,
            _ => false,
        }
    });
    beside.then(|| of.iter().map(|&g| Some(title(view, &notes[g].1))).collect())
}

/// Divides lines of text among slots so that the middle of the lines of each
/// name lies as near as possible to its slot.
fn assign(
    lines: &[(f32, f32, Vec<usize>)],
    slots: &[f32],
    pitch: f32,
) -> Vec<(usize, std::ops::Range<usize>)> {
    let (n, m) = (slots.len(), lines.len());
    if n == 0 || m == 0 || n * m > 60_000 {
        return Vec::new();
    }
    const SKIP: f32 = 0.45;
    const DROP: f32 = 0.6;
    // cost[i][j]: the best division of the first j lines among the first i slots.
    let mut cost = vec![vec![f32::MAX; m + 1]; n + 1];
    let mut from = vec![vec![0usize; m + 1]; n + 1];
    for (j, c) in cost[0].iter_mut().enumerate() {
        *c = DROP * j as f32;
    }
    for i in 1..=n {
        for j in 0..=m {
            // The slot has no name.
            let mut best = (cost[i - 1][j] + SKIP, j);
            for k in (j.saturating_sub(6)..j).rev() {
                if j - k > 1 {
                    let (a, b) = (&lines[k], &lines[k + 1]);
                    if b.0 - a.0 > 1.75 * a.1.max(b.1) {
                        break;
                    }
                }
                let mean = lines[k..j].iter().map(|l| l.0).sum::<f32>() / (j - k) as f32;
                let off = (mean - slots[i - 1]).abs() / pitch;
                if off < 0.62 {
                    let total = cost[i - 1][k] + off;
                    if total < best.0 {
                        best = (total, k);
                    }
                }
            }
            // The line above belongs to no slot.
            if j > 0 && cost[i][j - 1] + DROP < best.0 {
                best = (cost[i][j - 1] + DROP, usize::MAX);
            }
            cost[i][j] = best.0;
            from[i][j] = best.1;
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (n, m);
    while i > 0 {
        let k = from[i][j];
        if k == usize::MAX {
            j -= 1;
            continue;
        }
        if k < j {
            out.push((i - 1, k..j));
        }
        j = k;
        i -= 1;
    }
    out.reverse();
    out
}
