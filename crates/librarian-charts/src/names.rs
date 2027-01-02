//! Names of the series: from a legend, or from texts at the marks and texts in
//! the colour of the marks.
use crate::{
    band::Name,
    chart::Kind,
    legend::{Entry, Sample},
    marks::apart,
    num,
    plot::{Plot, Strand, pale},
    scene::{Frame, Ink},
    text::Phrase,
    view::View,
};

/// An isolated bar per category can have a different key at each bar.
/// Keep the existing category and the printed number together. There is
/// no evidence of a second (missing or zero) bar in those categories.
pub fn bar_keys(view: &View<'_>, plot: &Plot, taken: &[bool]) -> Option<Vec<(Ink, Name)>> {
    let [series] = &plot.strands[..] else {
        return None;
    };
    if series.kind != Kind::Bar
        || !series.varied_bars()
        || plot.track
        || plot.total.is_some()
        || series.points.iter().flatten().count() != plot.bars.len()
    {
        return None;
    }
    let page = view.turn(&plot.region);
    let mut keys: Vec<(Ink, Name)> = Vec::new();
    let mut block = None;
    for point in series.points.iter().flatten() {
        let bar = &view.marks.bars[point.bar?];
        if bar.hollow != series.hollow {
            return None;
        }
        if keys.iter().any(|(ink, _)| *ink == bar.ink) {
            continue;
        }
        let mut candidates = view.entries.iter().filter(|e| {
            e.sample == Sample::Box
                && e.hollow == bar.hollow
                && e.inks.contains(&bar.ink)
                && !inside_marks(view, &plot.bars, e)
                && gap(&page, &e.mark) <= 5.0 * e.mark.h().max(e.mark.w())
        });
        let entry = candidates.next()?;
        if candidates.next().is_some()
            || entry.inks.len() != 1
            || entry.words.is_empty()
            || entry.text.trim().is_empty()
            || entry.phrases.iter().any(|&i| taken[i])
            || block.is_some_and(|b| b != entry.block)
            || keys.iter().any(|(_, n)| {
                n.text == entry.text || n.words.iter().any(|w| entry.words.contains(w))
            })
        {
            return None;
        }
        block = Some(entry.block);
        keys.push((
            bar.ink,
            Name {
                text: entry.text.clone(),
                words: entry.words.clone(),
            },
        ));
    }
    (keys.len() >= 2).then_some(keys)
}

/// A colour that explains one bar need not explain the others. Preserve
/// true two-colour keys when a single sample shows both paints.
fn covers(strand: &Strand, entries: &[Entry], at: usize) -> bool {
    if !strand.varied_bars() {
        return true;
    }
    let key = &entries[at];
    // A difference from rounding only counts when there is no competing
    // swatch. Require exact membership for a key with two colours.
    if key.sample != Sample::Box || key.hollow != strand.hollow {
        return false;
    }
    strand.inks.iter().all(|ink| {
        if key.inks.contains(ink) {
            return true;
        }
        let near = |e: &Entry| e.inks.iter().any(|i| apart(*ink, *i) <= 6);
        key.inks.len() == 1
            && near(key)
            && !entries.iter().enumerate().any(|(i, e)| i != at && near(e))
    })
}

/// A marker at the end of a drawn line can resemble a legend swatch.
/// Reserve adjacent lines of print for their own endpoints before a
/// legend or a wrapped label can consume both of them.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Endpoint {
    #[default]
    Away,
    One(usize),
    Ambiguous,
}

fn endpoint(view: &View<'_>, plot: &Plot, p: &Phrase) -> Endpoint {
    if view.flip
        || !p.upright()
        || p.text.len() > 240
        || !p.text.chars().any(char::is_alphabetic)
        || num::read(&p.text).is_some()
    {
        return Endpoint::Away;
    }
    let ink = p.ink.or(p.endpoint_ink);
    let mut owner = Endpoint::Away;
    let mut coloured = Endpoint::Away;
    let add = |prev, index| match prev {
        Endpoint::Away => Endpoint::One(index),
        _ => Endpoint::Ambiguous,
    };
    for (s, strand) in plot.strands.iter().enumerate() {
        if strand.kind != Kind::Line || tip(view, strand, p).is_none() {
            continue;
        }
        owner = add(owner, s);
        if ink.is_some_and(|rgb| apart(rgb, strand.ink) <= 18) {
            coloured = add(coloured, s);
        }
    }
    if ink.is_some() && owner != Endpoint::Away {
        // A known but conflicting colour is not a proximity match.
        return if coloured == Endpoint::Away {
            Endpoint::Ambiguous
        } else {
            coloured
        };
    }
    owner
}

// A nearby legend can still be independent of the line. Reserve the
// sample only when it covers a plotted end or would join rival owners.
fn plotted_key(plot: &Plot, key: &Entry, ends: &[Endpoint]) -> bool {
    let mut owner = None;
    for &i in &key.phrases {
        match ends[i] {
            Endpoint::Away => {}
            Endpoint::Ambiguous => return true,
            Endpoint::One(s) => {
                if owner.replace(s).is_some_and(|old| old != s) {
                    return true;
                }
            }
        }
    }
    let mark = key.mark.grow(0.3);
    plot.strands.iter().any(|strand| {
        if strand.kind != Kind::Line {
            return false;
        }
        let mut points = strand.points.iter().flatten();
        [points.next(), points.next_back()]
            .into_iter()
            .flatten()
            .any(|p| mark.holds(p.rod.frame.cx(), p.rod.end))
    })
}

/// One name for each strand, and the legend entries that gave them.
pub fn find(view: &View<'_>, plot: &Plot, taken: &[bool]) -> (Vec<Option<Name>>, Vec<usize>) {
    let page = view.turn(&plot.region);
    let mut names: Vec<Option<Name>> = vec![None; plot.strands.len()];
    let mut used: Vec<usize> = Vec::new();
    let crowded = plot
        .strands
        .iter()
        .filter(|s| s.kind == Kind::Line)
        .take(2)
        .count()
        == 2;
    let endpoints = if crowded {
        view.phrases
            .iter()
            .map(|p| endpoint(view, plot, p))
            .collect::<Vec<_>>()
    } else {
        vec![Endpoint::Away; view.phrases.len()]
    };
    let free: Vec<bool> = view
        .entries
        .iter()
        .map(|e| {
            !(e.phrases.iter().any(|&i| taken[i])
                || (crowded && !view.flip && plotted_key(plot, e, &endpoints))
                || inside_marks(view, &plot.bars, e))
        })
        .collect();
    // The legend that knows most colours of the chart; the nearest of equals.
    let mut blocks: Vec<usize> = view.entries.iter().map(|e| e.block).collect();
    blocks.sort_unstable();
    blocks.dedup();
    let mut best: Option<(f32, Vec<(usize, usize)>)> = None;
    for block in blocks {
        let own: Vec<usize> = (0..view.entries.len())
            .filter(|&i| view.entries[i].block == block && free[i])
            .collect();
        if own.is_empty() {
            continue;
        }
        let pairs = matching(view.entries, &own, &plot.strands, &page);
        if pairs.is_empty() {
            continue;
        }
        let frame = own
            .iter()
            .map(|&i| view.entries[i].frame)
            .reduce(|a, b| a.union(&b))
            .unwrap_or_default();
        let (dx, dy) = page.gap(&frame);
        let far = (dx * dx + dy * dy).sqrt();
        let share = pairs.len() as f32 / own.len() as f32;
        let score = pairs.len() as f32 + 0.5 * share - far / 160.0;
        if best.as_ref().is_none_or(|(s, _)| score > *s) {
            best = Some((score, pairs));
        }
    }
    if let Some((score, pairs)) = best
        && score > 0.0
    {
        let mut pairs = pairs;
        let block = view.entries[pairs[0].1].block;
        pairs.extend(tints(view, block, plot, &pairs, &free));
        for (strand, entry) in pairs {
            let e = &view.entries[entry];
            names[strand] = Some(Name {
                text: e.text.clone(),
                words: e.words.clone(),
            });
            used.push(entry);
        }
        rest(view, block, plot, &mut names, &mut used, &free);
    }
    if plot.strands.len() == 1 && names[0].is_some() {
        return (names, used);
    }
    // Text at the end of a line, or in the colour of the series.
    let mut busy = taken.to_vec();
    for name in names.iter().flatten() {
        for (i, p) in view.phrases.iter().enumerate() {
            if p.words.iter().any(|w| name.words.contains(w)) {
                busy[i] = true;
            }
        }
    }
    let mut pairs: Vec<(f32, usize, usize)> = Vec::new();
    let inks: Vec<Ink> = plot.strands.iter().map(|s| s.ink).collect();
    let usual = plot
        .scale
        .as_ref()
        .map_or_else(|| typical(view, &plot.region), |s| s.size);
    let near = plot.region.grow(0.35 * page.h().min(page.w()) + 20.0);
    for (i, p) in view.phrases.iter().enumerate() {
        if busy[i] || !p.upright() || num::read(&p.text).is_some() || p.text.chars().count() > 70 {
            continue;
        }
        let unit = p.text.starts_with('(') && p.text.ends_with(')');
        if unit || !near.touches(&p.frame) || !p.text.chars().any(char::is_alphabetic) {
            continue;
        }
        for (s, strand) in plot.strands.iter().enumerate() {
            if names[s].is_some() || strand.varied_bars() {
                continue;
            }
            if endpoints[i] != Endpoint::Away && endpoints[i] != Endpoint::One(s) {
                continue;
            }
            let ink = match strand.kind {
                Kind::Line => p.ink.or(p.endpoint_ink),
                _ => p.ink,
            };
            let tone = ink.map_or(765, |ink| apart(ink, strand.ink));
            let vivid = strand
                .ink
                .iter()
                .max()
                .zip(strand.ink.iter().min())
                .is_some_and(|(a, b)| a - b > 40);
            let only = inks.iter().filter(|i| apart(**i, strand.ink) < 40).count() == 1;
            let coloured = tone < 45 && vivid && only && !pale(strand.ink);
            let end = tip(view, strand, p);
            let cost = match (coloured, end) {
                (true, Some(d)) => d * 0.3,
                // A heading in the colour of the series is larger than its name.
                (true, None) if strand.kind != Kind::Line => {
                    3.0 + gap(&plot.region, &p.frame) / 40.0 + 4.0 * (p.size / usual - 1.0).max(0.0)
                }
                (false, Some(d)) if d < 1.6 => 1.5 + d,
                _ => continue,
            };
            pairs.push((cost, s, i));
        }
    }
    // Texts beside a stack name its parts only if most parts have one.
    let stacked = |s: usize| plot.strands[s].kind == Kind::StackedBar;
    let mut level: Vec<usize> = pairs
        .iter()
        .filter(|(cost, s, _)| stacked(*s) && *cost < 3.0)
        .map(|(_, s, _)| *s)
        .collect();
    level.sort_unstable();
    level.dedup();
    let parts = (0..names.len()).filter(|&s| stacked(s)).count();
    if level.len() * 3 < parts * 2 || level.len() < 2 {
        pairs.retain(|(cost, s, _)| !stacked(*s) || !(1.5..3.0).contains(cost));
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, s, i) in pairs {
        if names[s].is_none() && !busy[i] {
            busy[i] = true;
            let mut name = Name {
                text: view.phrases[i].text.clone(),
                words: view.phrases[i].words.clone(),
            };
            wrap(
                view,
                i,
                &mut name,
                &mut busy,
                &endpoints,
                plot.strands[s].kind == Kind::Line,
            );
            names[s] = Some(name);
        }
    }
    (names, used)
}

/// Series that the best legend does not know: one of its samples may be left
/// over, or a second legend stands next to the first.
fn rest(
    view: &View<'_>,
    block: usize,
    plot: &Plot,
    names: &mut [Option<Name>],
    used: &mut Vec<usize>,
    free: &[bool],
) {
    let name = |e: usize| {
        Some(Name {
            text: view.entries[e].text.clone(),
            words: view.entries[e].words.clone(),
        })
    };
    let own: Vec<usize> = (0..view.entries.len())
        .filter(|&e| free[e] && view.entries[e].block == block)
        .collect();
    let Some(frame) = own
        .iter()
        .map(|&e| view.entries[e].frame)
        .reduce(|a, b| a.union(&b))
    else {
        return;
    };
    for (own, strand) in names.iter_mut().zip(&plot.strands) {
        if own.is_some() {
            continue;
        }
        let near = (0..view.entries.len()).find(|&e| {
            let entry = &view.entries[e];
            !used.contains(&e)
                && covers(strand, view.entries, e)
                && entry.block != block
                && gap(&frame, &entry.frame)
                    < if (frame.cy() - entry.frame.cy()).abs() < 2.0 {
                        140.0
                    } else {
                        24.0
                    }
                && free[e]
                && strand.inks.iter().any(|ink| {
                    entry
                        .distance(*ink, strand.sample, strand.dashed, strand.width)
                        // The dashes of a sample may be painted as small boxes.
                        .is_some_and(|d| d < 8 || d <= 30 && entry.inks.contains(ink))
                })
        });
        if let Some(e) = near {
            *own = name(e);
            used.push(e);
        }
    }
    let open: Vec<usize> = (0..names.len()).filter(|&s| names[s].is_none()).collect();
    let left: Vec<usize> = own.iter().copied().filter(|e| !used.contains(e)).collect();
    let line = |s: Sample| s == Sample::Line;
    if let ([s], [e]) = (&open[..], &left[..])
        && names.len() > 1
        && !plot.strands[*s].varied_bars()
        && own.len() == names.len()
        && line(view.entries[*e].sample) == line(plot.strands[*s].sample)
    {
        names[*s] = name(*e);
        used.push(*e);
    }
}

/// The size of most texts at a chart.
fn typical(view: &View<'_>, region: &Frame) -> f32 {
    let around = region.grow(20.0);
    let own = view.phrases.iter().filter(|p| around.touches(&p.frame));
    let mut sizes: Vec<f32> = own.map(|p| p.size).collect();
    sizes.sort_by(f32::total_cmp);
    sizes.get(sizes.len() / 2).copied().unwrap_or(10.0)
}

fn gap(a: &Frame, b: &Frame) -> f32 {
    let (x, y) = a.gap(b);
    x.max(y)
}

/// Lines above and below that carry on the text of a phrase.
fn wrap(
    view: &View<'_>,
    at: usize,
    name: &mut Name,
    busy: &mut [bool],
    endpoints: &[Endpoint],
    line: bool,
) {
    let first = view.phrases[at].clone();
    let page = |p: &Phrase| view.turn(&p.frame);
    let mut lines = vec![at];
    for step in [1.0f32, -1.0] {
        let mut last = page(&first);
        loop {
            let next = view.phrases.iter().enumerate().find(|(i, p)| {
                let f = page(p);
                !busy[*i]
                    && (endpoints[*i] == Endpoint::Away || endpoints[*i] == endpoints[at])
                    && p.ink == first.ink
                    && (!line || p.endpoint_ink == first.endpoint_ink)
                    && p.bold == first.bold
                    && (p.size - first.size).abs() < 0.3
                    && num::read(&p.text).is_none()
                    && (0.8..1.35).contains(&((f.cy() - last.cy()) * step / p.size))
                    && ((f.x0 - last.x0).abs() < 1.5 || (f.cx() - last.cx()).abs() < 1.5)
            });
            let Some((i, p)) = next else { break };
            last = page(p);
            busy[i] = true;
            if step > 0.0 {
                lines.push(i);
            } else {
                lines.insert(0, i);
            }
        }
    }
    if lines.len() > 1 {
        name.text = crate::text::join(lines.iter().map(|&i| view.phrases[i].text.clone()));
        name.words = lines
            .iter()
            .flat_map(|&i| view.phrases[i].words.clone())
            .collect();
    }
}

/// Distance in text heights from a text to the end of a line, or to the part of
/// the last stack that it stands beside.
fn tip(view: &View<'_>, strand: &Strand, p: &Phrase) -> Option<f32> {
    if view.flip {
        return None;
    }
    let mut points = strand.points.iter().flatten();
    let first = points.next()?;
    let last = points.next_back().unwrap_or(first);
    match strand.kind {
        Kind::Line | Kind::Scatter => {
            for (point, right) in [(last, true), (first, false)] {
                let dx = if right {
                    p.frame.x0 - point.rod.frame.x1
                } else {
                    point.rod.frame.x0 - p.frame.x1
                };
                let dy = (p.mid - point.rod.end).abs();
                if (-1.0..3.0 * p.size).contains(&dx) && dy < 1.3 * p.size {
                    return Some(
                        dy / p.size + 0.1 * dx.max(0.0) / p.size + if right { 0.0 } else { 0.5 },
                    );
                }
            }
            None
        }
        Kind::StackedBar | Kind::Area => {
            // Level with its part of the last stack, or of the first.
            for (point, dx, malus) in [
                (last, p.frame.x0 - last.rod.frame.x1, 0.0),
                (first, first.rod.frame.x0 - p.frame.x1, 0.3),
            ] {
                let (a, b) = (
                    point.rod.start.min(point.rod.end),
                    point.rod.start.max(point.rod.end),
                );
                let level = p.mid > a - 0.4 * p.size && p.mid < b + 0.4 * p.size;
                if (0.0..5.0 * p.size).contains(&dx) && level {
                    return Some((p.mid - (a + b) / 2.0).abs() / (b - a).max(p.size) + malus);
                }
            }
            None
        }
        _ => None,
    }
}

/// The samples of a legend are small and stand apart; a mark of the chart with
/// a text beside it is not one.
pub fn inside_marks(view: &View<'_>, bars: &[usize], entry: &Entry) -> bool {
    let mark = view.turn(&entry.mark);
    bars.iter().any(|&b| {
        let f = &view.marks.bars[b].frame;
        (f.x0 - mark.x0).abs() < 0.6
            && (f.y0 - mark.y0).abs() < 0.6
            && (f.x1 - mark.x1).abs() < 0.6
            && (f.y1 - mark.y1).abs() < 0.6
    })
}

/// Fillings are often paler than the sample in the legend: the same colour made
/// transparent. Pairs what is left over if no other entry comes close.
fn tints(
    view: &View<'_>,
    block: usize,
    plot: &Plot,
    pairs: &[(usize, usize)],
    free: &[bool],
) -> Vec<(usize, usize)> {
    let deep = |ink: Ink| ink.map(|v| 255.0 - f32::from(v));
    let angle = |a: Ink, b: Ink| {
        let (a, b) = (deep(a), deep(b));
        let dot: f32 = a.iter().zip(&b).map(|(x, y)| x * y).sum();
        let len = |v: &[f32; 3]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
        (len(&a) > 15.0 && len(&b) > 15.0)
            .then(|| (dot / (len(&a) * len(&b))).clamp(-1.0, 1.0).acos())
    };
    let left: Vec<usize> = (0..view.entries.len())
        .filter(|&e| {
            free[e] && view.entries[e].block == block && !pairs.iter().any(|(_, o)| *o == e)
        })
        .collect();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (s, strand) in plot.strands.iter().enumerate() {
        if strand.varied_bars() || pairs.iter().any(|(o, _)| *o == s) {
            continue;
        }
        let mut near: Vec<(f32, usize)> = left
            .iter()
            .filter_map(|&e| Some((angle(*view.entries[e].inks.first()?, strand.ink)?, e)))
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let clear = near.get(1).is_none_or(|n| n.0 > 0.15);
        if let Some(&(far, e)) = near.first()
            && far < 0.06
            && clear
            && !out.iter().any(|(_, o)| *o == e)
        {
            out.push((s, e));
        }
    }
    out
}

/// Pairs strands with entries by their look, the most alike first.
fn matching(
    entries: &[Entry],
    own: &[usize],
    strands: &[Strand],
    region: &Frame,
) -> Vec<(usize, usize)> {
    let mut costs: Vec<(u32, usize, usize)> = Vec::new();
    for (s, strand) in strands.iter().enumerate() {
        for (at, &e) in own.iter().enumerate() {
            if !covers(strand, entries, e) {
                continue;
            }
            // One bar in another colour stands out; it does not name the row.
            let bar = matches!(strand.kind, Kind::Bar | Kind::StackedBar);
            let main = std::slice::from_ref(&strand.ink);
            let far = if bar && strands.len() == 1 {
                main
            } else {
                &strand.inks[..]
            }
            .iter()
            .filter_map(|ink| entries[e].distance(*ink, strand.sample, strand.dashed, strand.width))
            .min();
            if let Some(far) = far {
                let far = far
                    + u32::from(
                        entries[e].sample == Sample::Box && entries[e].hollow != strand.hollow,
                    );
                // Of two legends side by side the nearer one counts. Among
                // equals the order of the legend is that of the chart.
                let twin = own.iter().any(|&o| {
                    let (a, b) = (&entries[o], &entries[e]);
                    o != e && a.sample == b.sample && a.inks == b.inks && a.dashed == b.dashed
                });
                let away = if twin {
                    gap(region, &entries[e].frame).max(0.0) as u32
                } else {
                    0
                };
                costs.push((
                    far * 4096 + away.min(255) * 16 + (s.abs_diff(at) as u32).min(15),
                    s,
                    e,
                ));
            }
        }
    }
    costs.sort_unstable();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (_, s, e) in costs {
        if !out.iter().any(|(a, b)| *a == s || *b == e) {
            out.push((s, e));
        }
    }
    out
}
