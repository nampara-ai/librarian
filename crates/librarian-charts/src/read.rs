//! From a page to its charts.
use crate::{
    band::Name,
    bars,
    chart::{Axis, Category, Chart, Empty, Kind, Label, Series, Source, Value},
    legend, marks, names, num, pie,
    plot::{Context, Plot, decimals},
    proof::{self, Proof},
    region,
    scale::Scale,
    scene::{Frame, Ink, Scene},
    text, title,
    view::View,
};

// Axis words are exposed as original slots. Preserve tick boundaries
// if the numeric run and its notation use separate words.
fn tick_lengths(scale: &Scale, view: &View<'_>) -> Vec<usize> {
    let lengths: Vec<_> = scale
        .ticks
        .iter()
        .map(|t| view.numbers[t.phrase].words.len())
        .collect();
    if lengths.iter().all(|&n| n == 1) {
        Vec::new()
    } else {
        lengths
    }
}

pub fn charts(scene: &Scene) -> Vec<Chart> {
    charts_with_endpoint_inks(scene, &[])
}

/// Read a chart with optional per-word colours for labels beside line ends.
/// Index colours by position in `Scene::words`, not external word number.
/// A missing or differently sized vector supplies no additional evidence.
/// Colour from individually verified glyphs can be sparse within a heading.
/// It must not change word boundaries, axis selection or a shared legend.
pub fn charts_with_endpoint_inks(scene: &Scene, inks: &[Option<Ink>]) -> Vec<Chart> {
    charts_with_paint(scene, inks, &[])
}

/// As for [charts_with_endpoint_inks], with ascending shape positions for
/// opaque backgrounds. The caller must have checked all prior page objects
/// (including text and images) for overlap. Pass an empty slice if unknown.
pub fn charts_with_paint(scene: &Scene, inks: &[Option<Ink>], backdrops: &[usize]) -> Vec<Chart> {
    let mut out: Vec<Chart> = solve(scene, inks, backdrops)
        .into_iter()
        .map(|(chart, _)| chart)
        .collect();
    for series in out.iter_mut().flat_map(|c| &mut c.series) {
        if series.values.iter().all(Option::is_some) {
            series.empty = None;
        }
    }
    out
}

/// The charts with the evidence for each, for work on this crate.
#[cfg(feature = "explain")]
pub fn proofs(scene: &Scene) -> Vec<(Chart, String)> {
    solve(scene, &[], &[])
        .into_iter()
        .map(|(chart, place)| {
            (
                chart,
                format!("{:?} sum {:.1}", place.proof, place.proof.sum()),
            )
        })
        .collect()
}

fn solve(scene: &Scene, inks: &[Option<Ink>], backdrops: &[usize]) -> Vec<(Chart, Place)> {
    let own = level(scene, inks, backdrops);
    let Some((turned, back)) = scene.upright() else {
        return own;
    };
    // Long names below an upright chart run upwards as well: what is proved
    // better holds.
    let mut other = level(&turned, inks, &[]);
    let weight = |charts: &[(Chart, Place)]| {
        let named = |c: &Chart| {
            let named = c.categories.iter().filter(|c| !c.label.text.is_empty());
            named.count().min(6) as f32
        };
        let own = charts.iter().map(|c| c.1.proof.sum() + named(&c.0));
        own.sum::<f32>()
    };
    if weight(&own) >= weight(&other) {
        return own;
    }
    let rotation = scene.reading_rotation();
    for (chart, _) in &mut other {
        chart.reading_rotation = rotation;
        chart.frame = back(&chart.frame);
        for m in &mut chart.markers {
            m.frame = back(&m.frame);
        }
        for s in &mut chart.series {
            for mark in s.values.iter_mut().flatten().filter_map(|v| v.bar.as_mut()) {
                mark.frame = back(&mark.frame);
            }
        }
    }
    other
}

/// The charts of a page whose text is upright.
fn level(scene: &Scene, inks: &[Option<Ink>], backdrops: &[usize]) -> Vec<(Chart, Place)> {
    let marks = marks::collect(scene);
    // One line can be a chart.
    if marks.bars.len() + marks.traces.len() + marks.blobs.len() + marks.spots.len() == 0 {
        return Vec::new();
    }
    let mut phrases = text::phrases(scene);
    if inks.len() == scene.words.len() {
        for phrase in &mut phrases {
            phrase.endpoint_ink = phrase
                .words
                .first()
                .and_then(|&i| inks[i])
                .filter(|&tone| phrase.words.iter().all(|&i| inks[i] == Some(tone)));
        }
    }
    let entries = legend::find(&marks, &phrases);
    let upright = View::new(scene, &marks, &phrases, &entries, false);
    let turned = View::new(scene, &marks, &phrases, &entries, true);
    let scales = [region::scales(&upright), region::scales(&turned)];
    let mut plots: Vec<Plot> = Vec::new();
    let mut pies = pie::find(
        &upright,
        &vec![true; phrases.len()],
        &vec![true; upright.numbers.len()],
    );
    let mut taken_bars = vec![false; marks.bars.len()];
    // Axis words can be shared by aligned panels. A printed value
    // cannot also be an axis tick or a reading on another mark.
    let mut values = std::collections::HashSet::new();
    let mut taken_numbers = [
        vec![true; upright.numbers.len()],
        vec![true; turned.numbers.len()],
    ];
    let sets = [bars::sets(&upright), bars::sets(&turned)];
    // Pies, charts with axes, then bars that only numbers explain.
    for turn in 0..3 {
        let labelled = turn == 2;
        let mut found: Vec<Plot> = Vec::new();
        if turn == 0 {
            found.append(&mut pies);
        } else {
            for (side, view) in [&upright, &turned].into_iter().enumerate() {
                let context = Context {
                    view,
                    scales: &scales[side],
                    across: &scales[1 - side],
                    cross_view: if side == 0 { &turned } else { &upright },
                    sets: &sets[side],
                    free: taken_numbers[side].clone(),
                    used: taken_bars.clone(),
                };
                if labelled {
                    found.extend(
                        sets[side]
                            .iter()
                            .filter(|s| {
                                s.columns
                                    .iter()
                                    .flat_map(|c| &c.bars)
                                    .all(|&b| !taken_bars[b])
                            })
                            .filter_map(|s| context.labelled(s).ok()),
                    );
                    found.extend(context.alone());
                } else {
                    found.extend(
                        region::panels(view, &scales[side], region::find(view, &scales[side]))
                            .iter()
                            .filter_map(|r| context.region(r).ok()),
                    );
                }
            }
        }
        found.sort_by(|a, b| b.score.total_cmp(&a.score));
        for plot in found {
            let page = |p: &Plot| if p.flip { p.region.flip() } else { p.region };
            let clash = plots.iter().any(|p| {
                let shared = page(p).meet(&page(&plot));
                shared.w() > 0.0
                    && shared.h() > 0.0
                    && shared.area() > 0.3 * page(&plot).area().min(page(p).area())
            });
            let view = if plot.flip { &turned } else { &upright };
            if proof::weigh(view, &plot, &basics(view, &plot)).sum() < 0.5 * proof::ENOUGH {
                continue;
            }
            if clash || plot.bars.iter().filter(|&&b| taken_bars[b]).count() * 4 > plot.bars.len() {
                continue;
            }
            // Candidates for a pass were evaluated together. Recheck ownership
            // against earlier winners, in both orientations, before committing.
            let side = usize::from(plot.flip);
            let cross = if plot.flip { &upright } else { &turned };
            let mut words = std::collections::HashSet::<usize>::new();
            for scale in [&plot.scale, &plot.second].into_iter().flatten() {
                for tick in &scale.ticks {
                    words.extend(&view.numbers[tick.phrase].words);
                }
            }
            if let Some(scale) = &plot.across {
                for tick in &scale.ticks {
                    words.extend(&cross.numbers[tick.phrase].words);
                }
            }
            if !words.is_disjoint(&values) {
                continue;
            }
            let mut claimed = Vec::new();
            let conflict = plot
                .strands
                .iter()
                .flat_map(|s| s.points.iter().flatten())
                .filter_map(|p| p.hit)
                .any(|hit| {
                    !taken_numbers[side][hit.number]
                        || view.numbers[hit.number].words.iter().any(|&w| {
                            claimed.push(w);
                            !words.insert(w)
                        })
                });
            if conflict {
                continue;
            }
            values.extend(claimed);
            for &b in &plot.bars {
                taken_bars[b] = true;
            }
            for (side, view) in [&upright, &turned].into_iter().enumerate() {
                for (i, n) in view.numbers.iter().enumerate() {
                    if n.words.iter().any(|w| words.contains(w)) {
                        taken_numbers[side][i] = false;
                    }
                }
            }
            plots.push(plot);
        }
    }
    plots.sort_by(|a, b| {
        let page = |p: &Plot| if p.flip { p.region.flip() } else { p.region };
        let (a, b) = (page(a), page(b));
        a.y0.total_cmp(&b.y0).then(a.x0.total_cmp(&b.x0))
    });
    let mut out: Vec<(Chart, Place)> = Vec::new();
    let mut taken = vec![false; phrases.len()];
    let mut panel_order: Vec<usize> = (0..plots.len()).collect();
    let mut heads = align_panels(&turned, &phrases, &mut plots, &mut taken, &mut panel_order);
    // When shared headings cannot be proved, a value beside another
    // group's bars must not become a row label on this panel. Slot identity
    // matters here: repeated numeric categories have distinct source words.
    for plot in plots.iter_mut().filter(|p| p.flip) {
        for name in &mut plot.names {
            if name
                .as_ref()
                .is_some_and(|n| n.words.iter().any(|w| values.contains(w)))
            {
                *name = None;
            }
        }
    }
    let mut dress: Vec<Dress> = Vec::new();
    for plot in &plots {
        let view = if plot.flip { &turned } else { &upright };
        dress.push(clothe(view, plot, &mut taken));
    }
    // Names that several charts share do not tell where one of them ends.
    let common = |at: usize| {
        let words = |p: &Plot| -> Vec<usize> {
            p.names
                .iter()
                .flatten()
                .flat_map(|n| n.words.clone())
                .collect()
        };
        let own = words(&plots[at]);
        plots
            .iter()
            .enumerate()
            .any(|(i, p)| i != at && words(p).iter().any(|w| own.contains(w)))
    };
    let frames: Vec<Frame> = plots
        .iter()
        .enumerate()
        .map(|(at, plot)| {
            let view = if plot.flip { &turned } else { &upright };
            let mut frame = view.turn(&plot.region);
            let names = !common(at);
            for &w in &labels(view, plot, names) {
                frame = frame.union(&scene.words[w].frame);
            }
            frame
        })
        .collect();
    // A name in a legend is no title, even if its series was not read.
    let mut keys: Vec<usize> = Vec::new();
    for entry in &entries {
        let used = |e: &legend::Entry| e.phrases.iter().any(|p| taken[*p]);
        let mut block = entries.iter().filter(|e| e.block == entry.block);
        if !used(entry) && block.any(used) {
            keys.extend(&entry.phrases);
        }
    }
    for at in panel_order {
        let plot = &plots[at];
        let view = if plot.flip { &turned } else { &upright };
        let others: Vec<Frame> = frames
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != at)
            .map(|(_, f)| *f)
            .collect();
        if marker_plot(plot) {
            let cross = if plot.flip { &upright } else { &turned };
            if let (Some(primary), Some(cross_axis), None) =
                (&plot.scale, &plot.across, &plot.second)
            {
                out.extend(markers(
                    view,
                    cross,
                    primary,
                    cross_axis,
                    view.turn(&plot.region),
                    &others,
                    &mut taken,
                ));
            }
            continue;
        }
        let region = view.turn(&plot.region);
        let lane = |s: &Scale| view.turn(&s.lane);
        if !plot.flip {
            for (n, scale) in [&plot.scale, &plot.second].into_iter().enumerate() {
                let Some(scale) = scale else { continue };
                if let Some((name, used)) = title::axis(&phrases, &taken, &lane(scale), &region) {
                    for p in used {
                        taken[p] = true;
                    }
                    dress[at].axes[n] = Some(name);
                }
            }
        }
        let mut barred = taken.clone();
        for &p in &keys {
            barred[p] = true;
        }
        if plot.flip
            && !plot.bars.is_empty()
            && plot.second.is_none()
            && let Some(scale) = &plot.scale
            && scale.ticks.len() >= 3
            && scale.unit.is_none()
            && let Some((name, p)) =
                title::below(&phrases, &barred, lane(scale), region, &others, scale.size)
            && !entries.iter().any(|e| e.phrases.contains(&p))
            && title::clear_below(scene, &marks, lane(scale), &phrases[p], region, backdrops)
        {
            taken[p] = true;
            barred[p] = true;
            dress[at].axes[0] = Some(name);
        }
        let grouped = heads[at].is_some();
        let titles = heads[at]
            .take()
            .unwrap_or_else(|| title::above(&phrases, &barred, &frames[at], &others));
        for &p in &titles.phrases {
            taken[p] = true;
        }
        dress[at].titles = titles;
        if let Some((mut c, place)) = write(view, plot, &dress[at]) {
            if grouped && let Some(title) = c.title.take() {
                for s in &mut c.series {
                    s.group = Some(title.clone());
                }
            }
            out.push((c, place));
        }
    }
    share(&mut out);
    out.retain(|(chart, place)| {
        place.proof.sum() >= proof::ENOUGH && !sparse(chart, place.proof.drawn)
    });
    rings(&mut out);
    symbol_panels(&upright, &turned, &scales, &mut taken, &mut out);
    let frames: Vec<Frame> = out.iter().map(|(c, _)| c.frame).collect();
    for (at, (chart, _)) in out.iter_mut().enumerate() {
        pivot(chart);
        if chart.title.is_some() || !chart.markers.is_empty() {
            continue;
        }
        // The title above all the panels that became one table.
        let others: Vec<Frame> = frames
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != at)
            .map(|(_, f)| *f)
            .collect();
        let mut barred = taken.clone();
        for &p in &keys {
            barred[p] = true;
        }
        let titles = title::above(&phrases, &barred, &chart.frame, &others);
        for &p in &titles.phrases {
            taken[p] = true;
        }
        if let Some(name) = whole(&titles) {
            chart.title = Some(label(scene, &name));
            chart
                .words
                .extend(name.words.iter().map(|&w| scene.words[w].id));
            chart.words.sort_unstable();
        }
    }
    shared_keys(scene, &entries, &mut out);
    for i in 0..out.len() {
        if let Some(merged) = outlined_stacks(scene, &entries, &out, i) {
            out[i].0 = merged;
            continue;
        }
        let chart = &out[i].0;
        let Some(pair) = period_pairs(scene, &phrases, &entries, chart) else {
            continue;
        };
        // All those series names contribute to the split. If another
        // panel uses any of their words, its key could have been borrowed.
        let cited: std::collections::BTreeSet<_> = chart
            .series
            .iter()
            .filter_map(|s| s.name.as_ref())
            .flat_map(|name| name.words.iter().copied())
            .collect();
        if !out
            .iter()
            .enumerate()
            .any(|(j, (c, _))| i != j && c.words.iter().any(|w| cited.contains(w)))
        {
            out[i].0.series = Vec::from(pair);
        }
    }
    out
}

/// Colour can distinguish categories instead of stacked layers. If the
/// existing strands separate both, keep their values and use the outlines
/// only when every printed key and every physical stack agrees.
fn outlined_stacks(
    scene: &Scene,
    entries: &[legend::Entry],
    charts: &[(Chart, Place)],
    index: usize,
) -> Option<Chart> {
    let (chart, place) = &charts[index];
    let n = chart.categories.len();
    let [axis] = chart.axes.as_slice() else {
        return None;
    };
    if place.flip
        || axis.side != "y"
        || axis.log
        || axis.low != 0.
        || !(2..=32).contains(&n)
        || scene.shapes.len() > 4096
        || chart.series.len() != 2 * n + 1
        || chart
            .categories
            .iter()
            .any(|c| c.group.is_some() || c.label.words.is_empty())
    {
        return None;
    }
    let (pieces, remainder) = chart.series.split_at(2 * n);
    if pieces.iter().any(|s| {
        s.kind != Kind::StackedBar
            || s.axis_index != Some(0)
            || s.group.is_some()
            || s.name.is_some()
            || s.values.len() != n
            || s.values.iter().flatten().count() != 1
    }) || remainder.iter().any(|s| {
        s.kind != Kind::Bar
            || s.axis_index != Some(0)
            || s.values.len() != n
            || s.values.iter().any(|v| {
                v.as_ref().is_none_or(|v| {
                    v.source != Source::Printed || v.words.is_empty() || v.bar.is_some()
                })
            })
    }) {
        return None;
    }
    let f = chart.frame;
    let mut nearby = entries.iter().filter(|e| {
        e.mark.cx() >= f.x0
            && e.mark.cx() <= f.x1
            && e.mark.y0 >= f.y1
            && e.mark.y0 - f.y1 <= 3. * e.mark.h()
    });
    let (a, b) = (nearby.next()?, nearby.next()?);
    let keys = if a.mark.x0 < b.mark.x0 {
        [a, b]
    } else {
        [b, a]
    };
    if nearby.next().is_some()
        || !same_sample_row(a, b)
        || a.block != b.block
        || a.inks.len() != 1
        || a.inks != b.inks
        || a.text == b.text
        || keys[0].frame.x1 >= keys[1].mark.x0
        || keys[1].mark.x0 - keys[0].frame.x1 > 3. * a.mark.h()
        || keys.iter().any(|e| {
            e.sample != legend::Sample::Box
                || !e.hollow
                || e.inner
                || e.frame.x0 < f.x0
                || e.frame.x1 > f.x1
                || e.phrases.len() != 1
                || e.words.is_empty()
                || e.text.is_empty()
                || e.words.len() > 12
        })
    {
        return None;
    }
    let borders = [
        legend::border(scene, keys[0].mark, None)?,
        legend::border(scene, keys[1].mark, None)?,
    ];
    if borders[0].dash.is_empty() == borders[1].dash.is_empty()
        || borders.iter().any(|b| b.stroke != Some(a.inks[0]))
    {
        return None;
    }
    let mut merged = chart.clone();
    merged.frame = f.union(&a.frame).union(&b.frame);
    let mut layers = Vec::new();
    for key in keys {
        let words: Vec<_> = key.words.iter().map(|&w| scene.words[w].id).collect();
        if words.iter().any(|w| {
            merged.words.contains(w) || charts.iter().any(|(other, _)| other.words.contains(w))
        }) || charts
            .iter()
            .enumerate()
            .any(|(j, (other, _))| j != index && key.frame.touches(&other.frame))
        {
            return None;
        }
        merged.words.extend(&words);
        layers.push(Series {
            kind: Kind::StackedBar,
            axis_index: Some(0),
            group: None,
            name: Some(Label {
                text: key.text.clone(),
                words,
            }),
            ink: None,
            values: vec![None; n],
            empty: None,
        });
    }

    let mut colors = std::collections::BTreeSet::new();
    let mut end = f.x0;
    let mut base = None;
    // Intersect the ranges of units per point implied by the printed
    // totals. A common baseline does not prove a common scale.
    let (mut min_rate, mut max_rate) = (0.0_f64, f64::INFINITY);
    for col in 0..n {
        let mut filled = pieces
            .iter()
            .filter_map(|s| s.values[col].as_ref().map(|v| (s, v)));
        let mut pair = [filled.next()?, filled.next()?];
        if filled.next().is_some() {
            return None;
        }
        let bar = |k: usize| pair[k].1.bar.as_deref();
        if bar(0)?.frame.y1 < bar(1)?.frame.y1 {
            pair.swap(0, 1);
        }
        let (bottom, top) = (pair[0].1.bar.as_deref()?, pair[1].1.bar.as_deref()?);
        let (low, high) = (bottom.frame, top.frame);
        if bottom.ink != top.ink
            || !colors.insert(bottom.ink)
            || low.x0 < end
            || (low.x0 - high.x0).abs() > 0.2
            || (low.x1 - high.x1).abs() > 0.2
            || (low.y0 - high.y1).abs() > 0.2
            || (low.y1 - *base.get_or_insert(low.y1)).abs() > 0.2
        {
            return None;
        }
        let whole = remainder[0].values[col].as_ref()?;
        let n = num::readings(&whole.text).into_iter().find(|n| {
            !n.loose && !n.power && n.value == whole.number && axis.style.allows(&n.style)
        })?;
        let sum = pair[0].1.number + pair[1].1.number;
        if n.value <= n.slack() || (sum - n.value).abs() > n.slack() {
            return None;
        }
        let height = f64::from(low.y1 - high.y0);
        min_rate = min_rate.max((n.value - n.slack()) / height);
        max_rate = max_rate.min((n.value + n.slack()) / height);
        if min_rate > max_rate {
            return None;
        }
        end = low.x1;
        for (level, (series, value)) in pair.into_iter().enumerate() {
            let mark = value.bar.as_deref()?;
            if mark.hollow
                || mark.legend.is_some()
                || series.ink != Some(mark.ink)
                || !f.contains(&mark.frame)
                || !value.number.is_finite()
                || value.number <= 0.
            {
                return None;
            }
            let pen = legend::border(scene, mark.frame, Some(mark.ink))?;
            let layer = usize::from(!legend::same_border(pen, borders[0]));
            if !legend::same_border(pen, borders[layer]) {
                return None;
            }
            if col == 0 && level == 0 && layer == 1 {
                layers.swap(0, 1);
            }
            let dest = &mut layers[level];
            if dest.name.as_ref()?.text != keys[layer].text {
                return None;
            }
            dest.values[col] = Some(value.clone());
        }
    }
    merged.words.sort_unstable();
    layers.extend_from_slice(remainder);
    merged.series = layers;
    merged.consistent_print().then_some(merged)
}

/// A key can name two periods using one common swatch for the first
/// period and a row of category swatches for the second. The wrapped
/// phrases, keys and physical pairs must agree before moving any values.
fn period_pairs(
    scene: &Scene,
    phrases: &[text::Phrase],
    entries: &[legend::Entry],
    chart: &Chart,
) -> Option<[Series; 2]> {
    let n = chart.categories.len();
    let [axis] = chart.axes.as_slice() else {
        return None;
    };
    if !(3..=32).contains(&n)
        || chart.series.len() != n + 1
        || axis.side != "y"
        || axis.log
        || axis.low != 0.
        || chart
            .categories
            .iter()
            .any(|c| c.group.is_some() || c.label.text.is_empty() || c.label.words.is_empty())
        || chart.series.iter().any(|s| {
            s.kind != Kind::Bar
                || s.group.is_some()
                || s.axis_index != Some(0)
                || s.values.len() != n
        })
    {
        return None;
    }
    let mut full = chart
        .series
        .iter()
        .filter(|s| s.values.iter().all(Option::is_some));
    let common = full.next()?;
    if full.next().is_some() {
        return None;
    }
    let key = |s: &Series| {
        let ink = s.ink?;
        let name = s.name.as_ref()?;
        // An independent figure on the same page can reuse this color.
        // Resolve the cited words before checking the local key for a conflict.
        let matches = |e: &legend::Entry| e.sample == legend::Sample::Box && e.inks.contains(&ink);
        let mut painted = entries.iter().filter(|e| {
            matches(e)
                && name.text == e.text
                && name
                    .words
                    .iter()
                    .copied()
                    .eq(e.words.iter().map(|&w| scene.words[w].id))
        });
        let e = painted.next()?;
        (painted.next().is_none()
            && e.inks.len() == 1
            && !e.hollow
            && !e.inner
            && !name.words.is_empty()
            && !entries.iter().any(|k| {
                matches(k) && (k.block == e.block || same_sample_row(k, e)) && k.words != e.words
            }))
        .then_some(e)
    };
    let swatch = key(common)?;
    let &[top, lower] = swatch.phrases.as_slice() else {
        return None;
    };
    let (a, b) = (phrases.get(top)?, phrases.get(lower)?);
    let (left, year) = a.text.rsplit_once(' ')?;
    let (right, other) = b.text.rsplit_once(' ')?;
    if left != right
        || !left.chars().any(char::is_alphabetic)
        || year == other
        || ![year, other]
            .iter()
            .all(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()))
        || !a.upright()
        || !b.upright()
        || a.words.is_empty()
        || b.words.is_empty()
        || a.words
            .iter()
            .chain(&b.words)
            .copied()
            .ne(swatch.words.iter().copied())
        || (a.frame.x0 - b.frame.x0).abs() > a.size * 0.4
        || (a.mid - swatch.mark.cy()).abs() > a.size * 0.5
        || (a.size - b.size).abs() > 0.1 * a.size
        || swatch.mark.y1 >= b.frame.y0
        || a.words
            .iter()
            .chain(&b.words)
            .any(|&w| scene.words[w].bold != scene.words[a.words[0]].bold)
        || swatch.mark.x1 > a.frame.x0
        || b.mid <= a.mid + 0.7 * a.size
        || b.mid > a.mid + 2. * a.size
    {
        return None;
    }
    let heading = |p: &text::Phrase| Label {
        text: p.text.clone(),
        words: p.words.iter().map(|&w| scene.words[w].id).collect(),
    };
    let bar = |s: &Series, i: usize| {
        let v = s.values[i].as_ref()?;
        let mark = v.bar.as_deref()?;
        (v.source == Source::Printed
            && !v.words.is_empty()
            && !mark.hollow
            && mark.legend.is_none()
            && Some(mark.ink) == s.ink
            && mark.frame.w() > 0.
            && mark.frame.h() > 0.)
            .then_some(mark.frame)
    };
    let mut remaining = vec![None; n];
    for s in &chart.series {
        let mut filled = s.values.iter().enumerate().filter(|(_, v)| v.is_some());
        let (i, _) = filled.next()?;
        if filled.next().is_none() && remaining[i].replace(s).is_some() {
            return None;
        }
    }
    let base = bar(common, 0)?;
    if a.mid <= base.y1 || a.mid - base.y1 > 5. * a.size || swatch.mark.x0 < base.x0 - base.w() {
        return None;
    }
    let mut last = b.frame.x1;
    let mut edge = f32::NEG_INFINITY;
    let mut keys = Vec::<&legend::Entry>::new();
    let mut joined = Series {
        kind: Kind::Bar,
        group: None,
        axis_index: Some(0),
        ink: None,
        name: Some(heading(b)),
        empty: None,
        values: Vec::with_capacity(n),
    };
    for (i, s) in remaining.into_iter().enumerate() {
        let s = s?;
        let range = bar(common, i)?;
        let mark = bar(s, i)?;
        let e = key(s)?;
        let slot = &chart.categories[i].label;
        if s.ink == common.ink
            || e.text != slot.text
            || s.name
                .as_ref()?
                .words
                .iter()
                .any(|w| slot.words.contains(w))
            || keys.iter().any(|k| {
                k.inks == e.inks || k.text == e.text || !same_sample_row(k, e) || k.block != e.block
            })
            || e.phrases.len() != 1
            || (e.mark.cy() - b.mid).abs() > b.size * 0.5
            || e.mark.x0 < last
            || e.mark.x0 - last > 3. * b.size
            || range.x0 <= edge
            || (range.x1 - mark.x0).abs() > base.w() * 0.25
            || [range, mark]
                .iter()
                .any(|f| (f.y1 - base.y1).abs() > 0.75 || (f.w() - base.w()).abs() > base.w() * 0.1)
        {
            return None;
        }
        let mut value = s.values[i].clone()?;
        value.bar.as_mut()?.legend = s.name.clone();
        joined.values.push(Some(value));
        keys.push(e);
        last = e.frame.x1;
        edge = mark.x1;
    }
    if last > edge + base.w() {
        return None;
    }
    let mut first = common.clone();
    first.name = Some(heading(a));
    Some([first, joined])
}

/// A sampled numerical axis is useful for locating the plot. The samples
/// are not observations. Preserve only closed source shapes in this report.
fn marker_plot(plot: &Plot) -> bool {
    plot.bars.is_empty()
        && plot.across.is_some()
        && plot.strands.iter().any(|s| s.kind == Kind::Scatter)
        && (plot.sampled || plot.names.iter().flatten().all(|n| n.words.is_empty()))
}

// A publisher may join or omit the labels at either end of an axis.
// The perpendicular grid lines can still locate the drawing. Use their
// extent for paint only. Keep the original ticks for all quantities.
fn marker_window(x: &Scale, y: &Scale, ticks: Frame) -> Option<Frame> {
    let established = |s: &Scale| s.exact && s.ticks.iter().filter(|t| t.drawn).count() >= 3;
    if !established(x) || !established(y) {
        return None;
    }
    let (left, right) = y.grid?;
    let (top, bottom) = x.grid?;
    let grid = Frame::new(left, top, right, bottom);
    (grid.finite()
        && grid.w() > 0.
        && grid.h() > 0.
        && grid.grow(0.5).contains(&ticks)
        && grid.w() <= 1.5 * ticks.w()
        && grid.h() <= 1.5 * ticks.h())
    .then_some(grid)
}

// A grid with individually painted symbols can stand on its own. It
// does not need a fictitious grid of dates, cells or line measurements.
fn symbol_panels(
    view: &View<'_>,
    turned: &View<'_>,
    scales: &[Vec<Scale>; 2],
    taken: &mut Vec<bool>,
    out: &mut Vec<(Chart, Place)>,
) {
    if view.marks.spots.len() < 3 || scales[0].len().saturating_mul(scales[1].len()) > 4096 {
        return;
    }
    let mut panels: Vec<_> = out.iter().map(|p| p.0.frame).collect();
    let mut pairs = Vec::new();
    for y in &scales[0] {
        for x in &scales[1] {
            let span = Frame::new(x.low(), y.low(), x.high(), y.high());
            let Some(grid) = marker_window(x, y, span) else {
                continue;
            };
            let bottom = x.lane.flip();
            let edge = &y.lane;
            if span.w() <= 0.0
                || span.h() <= 0.0
                || bottom.cy() <= span.y1
                || (bottom.y0 - grid.y1).abs() > 3.0 * x.size
                || (span.x0..=span.x1).contains(&edge.cx())
                || (edge.x0 - grid.x1).abs().min((edge.x1 - grid.x0).abs()) > 3.0 * y.size
                || panels.iter().any(|f| f.touches(&grid))
            {
                continue;
            }
            if pairs.len() == 32 {
                return;
            }
            pairs.push((y, x, grid));
        }
    }
    for (i, &(y, x, grid)) in pairs.iter().enumerate() {
        // A crowded scale or two assignments to the same panel are not
        // independent support. Also avoid reusing labels of a better plot.
        if pairs
            .iter()
            .enumerate()
            .any(|(j, p)| i != j && p.2.touches(&grid))
            || panels.iter().any(|f| f.touches(&grid))
        {
            continue;
        }
        let mut reserved = taken.clone();
        let Some((chart, place)) = markers(view, turned, y, x, grid, &panels, &mut reserved) else {
            continue;
        };
        if place.proof.sum() < proof::ENOUGH
            || out.iter().any(|(other, _)| {
                other
                    .words
                    .iter()
                    .any(|w| chart.words.binary_search(w).is_ok())
            })
        {
            continue;
        }
        *taken = reserved;
        panels.push(chart.frame);
        let at = out
            .iter()
            .position(|(_, p)| {
                let r = p.region;
                r.y0 > grid.y0 || r.y0 == grid.y0 && r.x0 > grid.x0
            })
            .unwrap_or(out.len());
        out.insert(at, (chart, place));
    }
}

fn markers(
    view: &View<'_>,
    across: &View<'_>,
    primary: &Scale,
    cross: &Scale,
    region: Frame,
    panels: &[Frame],
    taken: &mut [bool],
) -> Option<(Chart, Place)> {
    let scene = view.scene;
    if primary.ticks.len() < 3 || cross.ticks.len() < 3 {
        return None;
    }
    let (x, y) = if view.flip {
        (primary, cross)
    } else {
        (cross, primary)
    };
    let grid = Frame::new(x.low(), y.low(), x.high(), y.high());
    if !grid.finite() || grid.w() <= 0. || grid.h() <= 0. {
        return None;
    }
    let extent = marker_window(x, y, grid);
    let mut shapes = Vec::new();
    for s in &view.marks.spots {
        let f = view.turn(&s.frame);
        let size = f.w().max(f.h());
        if !(1.2..=24.).contains(&size)
            || f.w().min(f.h()) < 0.65 * size
            || !(grid.touches(&f) && region.touches(&f)
                || extent.is_some_and(|area| area.holds(f.cx(), f.cy())))
            || marks::white(s.ink)
            || s.form < 4
            || panels.iter().any(|p| p.holds(f.cx(), f.cy()))
        {
            continue;
        }
        // Do not sample dots made by cutting a stroke, line caps, tails
        // of an arrow or inferred symbols reconstructed from a raster.
        let Some(shape) = scene.shapes.get(s.shape) else {
            continue;
        };
        let [run] = &shape.runs[..] else { continue };
        if shape.traced
            || !shape.dash.is_empty()
            || run.dots.len() < 3
            || !(run.closed
                || run
                    .dots
                    .first()
                    .zip(run.dots.last())
                    .is_some_and(|(a, b)| (a.x - b.x).abs() < 0.02 && (a.y - b.y).abs() < 0.02))
            || Frame::around(run.dots.iter().map(|d| (d.x, d.y))) != Some(f)
        {
            continue;
        }
        if shapes.len() >= 16_384 {
            return None;
        }
        // A nearby point label may be classified as a legend entry.
        // Keep the original paint in the chart, with its uncertainty.
        let possible_key = view.entries.iter().any(|e| e.mark.holds(f.cx(), f.cy()));
        if possible_key && !extent.is_some_and(|area| area.holds(f.cx(), f.cy())) {
            continue;
        }
        shapes.push(crate::chart::Marker {
            possible_key,
            outside_ticks: !grid.holds(f.cx(), f.cy()),
            frame: f,
            ink: s.ink,
            hollow: s.hollow,
            shape: s.shape,
        });
    }
    shapes.sort_by_key(|m| m.shape);
    // Multiple paint operations at the same position are still separate
    // source records. Only duplicate detection of the same path is removed.
    shapes.dedup_by_key(|m| m.shape);
    let supported = shapes
        .iter()
        .filter(|m| !m.possible_key && !m.outside_ticks)
        .count();
    // A fill and an outline at one position are a single witness.
    let mut positions: Vec<Frame> = Vec::new();
    for point in shapes
        .iter()
        .filter(|s| !s.possible_key && !s.outside_ticks)
    {
        if positions.iter().all(|f| !f.touches(&point.frame)) {
            positions.push(point.frame);
            if positions.len() == 3 {
                break;
            }
        }
    }
    if positions.len() < 3 {
        return None;
    }
    let axis = |side: &str, scale: &Scale, owner: &View<'_>| Axis {
        side: side.to_owned(),
        title: None,
        style: scale.style.clone(),
        low: scale.min(),
        high: scale.max(),
        log: scale.log,
        tick_lengths: tick_lengths(scale, owner),
        words: scale
            .ticks
            .iter()
            .flat_map(|t| &owner.numbers[t.phrase].words)
            .map(|&w| scene.words[w].id)
            .collect(),
    };
    let axes = vec![
        axis(if view.flip { "x" } else { "y" }, primary, view),
        axis(if view.flip { "y" } else { "x" }, cross, across),
    ];
    let mut frame = view
        .marks
        .bars
        .iter()
        .filter(|b| b.hollow)
        .map(|b| view.turn(&b.frame))
        .filter(|f| f.contains(&grid) && f.area() < 2.0 * grid.area())
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .unwrap_or(grid);
    // Additional paint is evidence of position only. A possible legend
    // or a point outside the tick span cannot claim labels or a title.
    for m in &shapes {
        if !m.possible_key && !m.outside_ticks {
            frame = frame.union(&m.frame);
        }
    }
    let upright = if view.flip { across } else { view };
    let mut words: Vec<u32> = axes.iter().flat_map(|a| a.words.iter().copied()).collect();
    let inside = grid.grow(primary.size.max(cross.size));
    for (at, p) in upright.phrases.iter().enumerate() {
        // Point labels often extend above the top tick and can otherwise
        // become a title. Keep their positions without guessing ownership.
        if frame.contains(&p.frame) || inside.holds(p.frame.cx(), p.frame.cy()) {
            words.extend(p.words.iter().map(|&i| scene.words[i].id));
            taken[at] = true;
        }
    }
    let first = view.turn(&primary.lane);
    frame = frame.union(&first).union(&across.turn(&cross.lane));
    let titles = title::above(&upright.phrases, taken, &frame, panels);
    let title = whole(&titles).map(|t| label(scene, &t));
    if let Some(t) = &title {
        words.extend(&t.words);
        for p in titles.phrases {
            taken[p] = true;
        }
    }
    words.sort_unstable();
    words.dedup();
    for m in &shapes {
        frame = frame.union(&m.frame);
    }
    let proof = Proof {
        ticks: primary.ticks.len() + cross.ticks.len(),
        points: supported,
        dots: supported,
        exact: primary.exact && cross.exact,
        drawn: primary.grid.is_some() && cross.grid.is_some(),
        ..Proof::default()
    };
    let chart = Chart {
        reading_rotation: 0,
        frame,
        title,
        axes,
        corner: None,
        words,
        markers: shapes,
        series: Vec::new(),
        categories: Vec::new(),
        notes: Vec::new(),
        confidence: 0.,
        proven: false,
    };
    Some((
        chart,
        Place {
            flip: view.flip,
            region: grid,
            slots: Vec::new(),
            pitch: 0.0,
            proof,
        },
    ))
}

/// Two side-by-side panels can print a common part of the key only
/// once. Require agreement of the printed observations as well as the
/// swatches. The source panel keeps the inked words and its frame.
fn shared_keys(scene: &Scene, entries: &[legend::Entry], charts: &mut [(Chart, Place)]) {
    if charts.len() < 2 {
        return;
    }
    // Only names attached to actual, unambiguous box samples take part.
    // Reject a line, an inferred name, a tint or another plausible label.
    let sample = |s: &Series| {
        let ink = s.ink?;
        let name = s.name.as_ref()?;
        let mut matches = entries
            .iter()
            .filter(|e| e.sample == legend::Sample::Box && !e.hollow && e.inks.contains(&ink));
        let e = matches.next()?;
        (matches.next().is_none()
            && e.inks.len() == 1
            && !name.words.is_empty()
            && name.text == e.text
            && name
                .words
                .iter()
                .copied()
                .eq(e.words.iter().map(|&w| scene.words[w].id)))
        .then_some(e)
    };
    let row = |panel: &Chart| {
        let mut all = panel.series.iter().filter(|s| s.name.is_some()).map(sample);
        let first = all.next()??;
        let mut frame = first.frame;
        for e in all {
            let e = e?;
            if !same_sample_row(first, e) {
                return None;
            }
            frame = frame.union(&e.frame);
        }
        Some((first, frame))
    };
    let from = |to: &Chart, donor: &Chart| {
        let ([a], [b]) = (&to.axes[..], &donor.axes[..]) else {
            return None;
        };
        if a.side != b.side
            || a.style != b.style
            || a.log != b.log
            || to.categories.len() < 2
            || to.categories.len() != donor.categories.len()
            || to.categories.iter().zip(&donor.categories).any(|(a, b)| {
                a.label.words.is_empty()
                    || b.label.words.is_empty()
                    || a.label.text.is_empty()
                    || a.label.text != b.label.text
                    || a.label.words.iter().any(|w| b.label.words.contains(w))
                    || a.group.is_some()
                    || b.group.is_some()
            })
        {
            return None;
        }
        let (local, here) = row(to)?;
        let (remote, there) = row(donor)?;
        if !same_sample_row(local, remote) || here.gap(&there).0 > here.w().max(there.w()) {
            return None;
        }
        let mut keys: Vec<(usize, String)> = Vec::new();
        for (i, s) in to
            .series
            .iter()
            .enumerate()
            .filter(|(_, s)| s.name.is_none())
        {
            let ink = s.ink?;
            let mut peers = donor.series.iter().filter(|d| d.ink == Some(ink));
            let d = peers.next()?;
            if peers.next().is_some()
                || to.series.iter().filter(|t| t.ink == Some(ink)).count() != 1
                || !same_prints(s, d)
            {
                return None;
            }
            let name = &d.name.as_ref()?.text;
            if to
                .series
                .iter()
                .flat_map(|t| &t.name)
                .any(|n| n.text == *name)
                || keys.iter().any(|(_, n)| n == name)
            {
                return None;
            }
            keys.push((i, name.clone()));
        }
        (keys.len() >= 2).then_some(keys)
    };
    for at in 0..charts.len() {
        let (to, home) = &charts[at];
        if to.series.iter().filter(|s| s.name.is_none()).count() < 2 {
            continue;
        }
        let mut sources = charts.iter().filter_map(|(donor, place)| {
            let (a, b) = (home.region, place.region);
            if home.flip != place.flip
                || a.meet(&b).w() > 0.
                || a.gap(&b).0 > a.w().min(b.w())
                || a.meet(&b).h() < a.h().min(b.h()) * 0.8
            {
                return None;
            }
            from(to, donor)
        });
        if let Some(keys) = sources.next()
            && sources.next().is_none()
        {
            for (i, text) in keys {
                charts[at].0.series[i].name = Some(Label {
                    text,
                    words: Vec::new(),
                });
            }
        }
    }
}

fn same_sample_row(a: &legend::Entry, b: &legend::Entry) -> bool {
    (a.mark.cy() - b.mark.cy()).abs() < 1.0
        && (a.mark.w() - b.mark.w()).abs() < 0.5
        && (a.mark.h() - b.mark.h()).abs() < 0.5
}

fn same_prints(a: &Series, b: &Series) -> bool {
    let bars = |s: &Series| matches!(s.kind, Kind::Bar | Kind::StackedBar);
    let printed = |v: &Value| {
        v.source == Source::Printed
            && !v.words.is_empty()
            && v.bar
                .as_ref()
                .is_some_and(|r| !r.hollow && Some(r.ink) == a.ink)
    };
    bars(a)
        && bars(b)
        && a.values.len() == b.values.len()
        && a.values.len() >= 2
        && a.values.iter().zip(&b.values).all(|(x, y)| {
            matches!((x,y), (Some(x),Some(y)) if printed(x) && printed(y)
                && x.text == y.text && x.number == y.number
                && x.words.iter().all(|w| !y.words.contains(w)))
        })
}

/// A table with hardly any values was put together from several drawings.
fn sparse(chart: &Chart, drawn: bool) -> bool {
    // Bundles of lines that nobody names show a spread, not values.
    let line = |s: &&Series| matches!(s.kind, Kind::Line | Kind::Scatter);
    let lines = chart.series.iter().filter(line);
    let nameless = lines.filter(|s| s.name.is_none()).count();
    let nameless = if drawn {
        nameless
    } else {
        chart.series.iter().filter(|s| s.name.is_none()).count()
    };
    if nameless > 8 && nameless * 2 > chart.series.len() {
        return true;
    }
    let (rows, columns) = (chart.categories.len(), chart.series.len());
    let filled: usize = chart
        .series
        .iter()
        .map(|s| s.values.iter().flatten().count())
        .sum();
    columns >= 6 && filled * 7 < rows * columns
}

/// Repeated horizontal bar panels sometimes use a single column of
/// printed categories and a single legend. A value in the next panel
/// can be much nearer than the correct row label.
fn align_panels(
    view: &View<'_>,
    phrases: &[text::Phrase],
    plots: &mut [Plot],
    taken: &mut [bool],
    order_for_read: &mut [usize],
) -> Vec<Option<title::Titles>> {
    let mut heads = vec![None; plots.len()];
    let bounds = |p: &Plot| {
        if !p.flip
            || p.slots.len() < 2
            || p.slots.len() != p.names.len()
            || p.scale.is_some()
            || p.second.is_some()
            || p.label.is_some()
            || !p.tags.is_empty()
            || p.total.is_some()
            || p.strands.is_empty()
            || p.band.groups.iter().any(Option::is_some)
            || p.strands
                .iter()
                .any(|s| s.kind != Kind::Bar || s.varied_bars())
        {
            return None;
        }
        p.bars
            .iter()
            .map(|&i| view.turn(&view.marks.bars[i].frame))
            .reduce(|a, b| a.union(&b))
    };
    let mut order: Vec<_> = plots
        .iter()
        .enumerate()
        .filter_map(|(i, p)| Some((i, bounds(p)?)))
        .collect();
    order.sort_by(|(_, a), (_, b)| a.x0.total_cmp(&b.x0));
    let mut seen = vec![false; plots.len()];
    for (at, &(i, first)) in order.iter().enumerate() {
        if seen[i] {
            continue;
        }
        let base = &plots[i];
        let mut group = vec![i];
        let mut frames = vec![first];
        let mut last = first;
        for &(j, frame) in &order[at + 1..] {
            if frame.x0 - last.x1 > 1.5 * last.w().max(frame.w()) {
                break;
            }
            let p = &plots[j];
            if seen[j]
                || frame.x0 <= last.x1
                || p.slots.len() != base.slots.len()
                || p.slots
                    .iter()
                    .zip(&base.slots)
                    .any(|(a, b)| (a - b).abs() >= 0.15 * p.pitch.min(base.pitch))
                || !base
                    .strands
                    .iter()
                    .map(|s| (s.ink, s.hollow))
                    .eq(p.strands.iter().map(|s| (s.ink, s.hollow)))
            {
                continue;
            }
            group.push(j);
            frames.push(frame);
            last = frame;
        }
        if group.len() < 2 {
            continue;
        }
        for &j in &group {
            seen[j] = true;
        }
        let hits: std::collections::BTreeSet<_> = group
            .iter()
            .flat_map(|&j| &plots[j].strands)
            .flat_map(|s| s.points.iter().flatten())
            .filter_map(|p| p.hit)
            .flat_map(|h| view.numbers[h.number].words.iter().copied())
            .collect();
        let mut owners = Vec::new();
        for &j in &group {
            let column = &plots[j].names;
            let outside = |left: bool| {
                column.iter().all(|n| {
                    n.as_ref().is_some_and(|n| {
                        !n.words.is_empty()
                            && n.words.iter().all(|&w| {
                                let f = view.scene.words[w].frame;
                                !hits.contains(&w)
                                    && if left {
                                        f.x1 < first.x0
                                    } else {
                                        f.x0 > last.x1
                                    }
                            })
                    })
                })
            };
            if outside(true) || outside(false) {
                owners.push(j);
            }
        }
        let Some(&owner) = owners.first() else {
            continue;
        };
        let column = &plots[owner].names;
        let consistent = group.iter().all(|&j| {
            plots[j].names.iter().zip(column).all(|(have, want)| {
                have.as_ref().is_none_or(|n| {
                    want.as_ref().is_some_and(|target| target.words == n.words)
                        || !n.words.is_empty() && n.words.iter().all(|w| hits.contains(w))
                })
            })
        });
        if !consistent {
            continue;
        }
        let Some(headings) = title::headings(phrases, taken, &frames) else {
            continue;
        };
        let (legend, used) = names::find(view, base, taken);
        if used.len() != base.strands.len()
            || !legend.iter().zip(&base.strands).all(|(name, strand)| {
                name.as_ref().is_some_and(|n| {
                    used.iter().any(|&e| {
                        let sample = &view.entries[e];
                        sample.sample == legend::Sample::Box
                            && sample.words == n.words
                            && sample.hollow == strand.hollow
                            && sample.inks.contains(&strand.ink)
                            && sample.block == view.entries[used[0]].block
                    })
                })
            })
        {
            continue;
        }
        let column = column.clone();
        let mut positions = group.clone();
        positions.sort_unstable();
        for (index, &panel) in positions.into_iter().zip(&group) {
            order_for_read[index] = panel;
        }
        for (j, heading) in group.into_iter().zip(headings) {
            for &id in &heading.phrases {
                taken[id] = true;
            }
            heads[j] = Some(heading);
            plots[j].names = column.clone();
            plots[j].tags = legend.clone();
            if j != i {
                for n in plots[j].tags.iter_mut().flatten() {
                    n.words.clear();
                }
            }
        }
    }
    heads
}

/// Where the categories of a chart stand on the page.
struct Place {
    flip: bool,
    region: Frame,
    slots: Vec<f32>,
    pitch: f32,
    proof: Proof,
}

/// Only join panels flanking one column of printed category names.
/// A shared coordinate or an inferred scale is not a shared word.
fn share(charts: &mut Vec<(Chart, Place)>) {
    let fits = |a: &Place, b: &Place| {
        a.flip == b.flip
            && a.slots.len() == b.slots.len()
            && a.slots
                .iter()
                .zip(&b.slots)
                .all(|(x, y)| (x - y).abs() < 0.2 * a.pitch.max(b.pitch))
    };
    // Bars on both sides of one column of names.
    let twin = |a: &Chart, b: &Chart| {
        !a.categories.is_empty()
            && a.categories.len() == b.categories.len()
            && a.categories.iter().zip(&b.categories).all(|(l, r)| {
                !l.label.words.is_empty()
                    && l.label.words == r.label.words
                    && match (&l.group, &r.group) {
                        (None, None) => true,
                        (Some(x), Some(y)) => !x.words.is_empty() && x.words == y.words,
                        _ => false,
                    }
            })
    };
    let mut at = 0;
    while at < charts.len() {
        if !charts[at].1.flip || !charts[at].0.markers.is_empty() {
            at += 1;
            continue;
        }
        let donor = (0..at)
            .filter(|&i| {
                charts[i].0.markers.is_empty()
                    && fits(&charts[i].1, &charts[at].1)
                    && twin(&charts[i].0, &charts[at].0)
            })
            .min_by(|&a, &b| {
                let far = |i: usize| {
                    let (dx, dy) = charts[i].1.region.gap(&charts[at].1.region);
                    dx.max(dy)
                };
                far(a).total_cmp(&far(b))
            });
        let Some(donor) = donor else {
            at += 1;
            continue;
        };

        let (mut extra, place) = charts.remove(at);

        let before = place.region.x1 < charts[donor].1.region.x0;
        charts[donor].1.proof.join(&place.proof);
        charts[donor].1.region = charts[donor].1.region.union(&place.region);
        let main = &mut charts[donor].0;
        // Shared categories do not turn a heading on one side into
        // the title of the other side or a name from a legend.
        head(main);
        head(&mut extra);
        main.frame = main.frame.union(&extra.frame);
        // Axes append in donor order even when series are displayed in
        // the opposite order. Sides can repeat across adjoining panels.
        for s in &mut extra.series {
            if let Some(index) = &mut s.axis_index {
                *index += main.axes.len();
            }
        }
        if before {
            std::mem::swap(&mut main.series, &mut extra.series);
        }
        main.series.append(&mut extra.series);
        main.axes.append(&mut extra.axes);
        main.words.append(&mut extra.words);
        main.words.sort_unstable();
        main.words.dedup();
        main.confidence = main.confidence.min(extra.confidence);
        main.proven |= extra.proven;
    }
}

/// Rings with the same parts that are named in their middle, such as one for
/// each year, are the columns of one table.
fn rings(charts: &mut Vec<(Chart, Place)>) {
    let ring = |c: &Chart| {
        c.series.len() == 1 && c.series[0].kind == Kind::Pie && c.series[0].name.is_some()
    };
    let mut at = 1;
    while at < charts.len() {
        let b = &charts[at].0;
        let pair = (0..at).find_map(|i| {
            let a = &charts[i].0;
            if !ring(b)
                || a.series.is_empty()
                || !a
                    .series
                    .iter()
                    .all(|s| s.kind == Kind::Pie && s.name.is_some())
                || a.series.iter().any(|s| {
                    s.name.as_ref().map(|n| &n.text) == b.series[0].name.as_ref().map(|n| &n.text)
                })
                || a.categories.len() != b.categories.len()
                || b.categories.len() != b.series[0].values.len()
                || a.categories.is_empty()
                || a.title.is_some()
                || b.title.is_some()
            {
                return None;
            }
            // Each label must identify exactly one slice in each ring.
            // Reusing the first blank or repeated label can copy a value
            // and silently lose the slice next to it.
            let mut indices = std::collections::BTreeMap::new();
            for (at, category) in b.categories.iter().enumerate() {
                let key = category.label.text.trim();
                if key.is_empty() || indices.insert(key, at).is_some() {
                    return None;
                }
            }
            let order = a
                .categories
                .iter()
                .map(|c| indices.remove(c.label.text.trim()))
                .collect::<Option<Vec<_>>>()?;
            // Identical wording on two separate diagrams is insufficient.
            // Require the same physical key for every matched slice.
            if !a.categories.iter().zip(&order).all(|(cat, &j)| {
                !cat.label.words.is_empty()
                    && cat.label.words == b.categories[j].label.words
                    && cat.group.is_none()
                    && b.categories[j].group.is_none()
            }) {
                return None;
            }
            Some((i, order))
        });
        let Some((home, order)) = pair else {
            at += 1;
            continue;
        };
        let (mut extra, _) = charts.remove(at);
        let main = &mut charts[home].0;
        let mut series = extra.series.remove(0);
        series.values = order.into_iter().map(|i| series.values[i].take()).collect();
        main.series.push(series);
        main.frame = main.frame.union(&extra.frame);
        main.words.append(&mut extra.words);
        main.words.sort_unstable();
        main.words.dedup();
        main.confidence = main.confidence.min(extra.confidence);
        main.proven |= extra.proven;
    }
}

/// Writes the title of a chart into the heads of its columns.
fn head(chart: &mut Chart) {
    let Some(title) = chart.title.take() else {
        return;
    };
    for series in &mut chart.series {
        series.group = Some(title.clone());
    }
}

/// The texts of a chart apart from its rows and values.
struct Dress {
    bar_keys: Vec<(crate::scene::Ink, Name)>,
    names: Vec<Option<Name>>,
    frame: Frame,
    titles: title::Titles,
    axes: [Option<Name>; 2],
    words: Vec<usize>,
}

/// Words of the axes, the categories, the printed values and of the legend.
fn basics(view: &View<'_>, plot: &Plot) -> Vec<usize> {
    let mut own = labels(view, plot, true);
    for entry in view.entries {
        own.extend(&entry.words);
    }
    own
}

fn labels(view: &View<'_>, plot: &Plot, names: bool) -> Vec<usize> {
    let mut own: Vec<usize> = Vec::new();
    for scale in [&plot.scale, &plot.second].into_iter().flatten() {
        for tick in &scale.ticks {
            own.extend(&view.numbers[tick.phrase].words);
        }
    }
    if names {
        for name in plot.names.iter().chain(&plot.band.groups).flatten() {
            own.extend(&name.words);
        }
    }
    for hit in plot
        .strands
        .iter()
        .flat_map(|s| s.points.iter().flatten())
        .filter_map(|p| p.hit)
    {
        own.extend(&view.numbers[hit.number].words);
    }
    own
}

/// Finds the names of the series and marks all phrases the chart uses.
fn clothe(view: &View<'_>, plot: &Plot, taken: &mut [bool]) -> Dress {
    let mut own = labels(view, plot, true);
    for (i, p) in view.phrases.iter().enumerate() {
        taken[i] |= p.words.iter().any(|w| own.contains(w));
    }
    let names = if plot.label.is_some() || plot.strands.iter().any(|s| s.kind == Kind::Pie) {
        vec![plot.label.clone()]
    } else if !plot.tags.is_empty() {
        plot.tags.clone()
    } else if let Some(at) = plot.total {
        let mut parts = plot.clone();
        parts.strands.remove(at);
        let mut names = names::find(view, &parts, taken).0;
        names.insert(
            at,
            Some(Name {
                text: "Total".to_owned(),
                words: Vec::new(),
            }),
        );
        names
    } else {
        names::find(view, plot, taken).0
    };
    let bar_keys = if names.iter().all(Option::is_none) {
        names::bar_keys(view, plot, taken).unwrap_or_default()
    } else {
        Vec::new()
    };
    for name in names
        .iter()
        .flatten()
        .chain(bar_keys.iter().map(|(_, n)| n))
    {
        own.extend(&name.words);
    }
    for (i, p) in view.phrases.iter().enumerate() {
        taken[i] |= p.words.iter().any(|w| own.contains(w));
    }
    let mut frame = view.turn(&plot.region);
    for &w in &own {
        frame = frame.union(&view.scene.words[w].frame);
    }
    Dress {
        bar_keys,
        names,
        frame,
        titles: title::Titles::default(),
        axes: [None, None],
        words: own,
    }
}

fn whole(titles: &title::Titles) -> Option<Name> {
    match (&titles.title, &titles.under) {
        (Some(title), Some(under)) => {
            let mut whole = title.clone();
            whole.text = format!("{} \u{2013} {}", title.text, under.text);
            whole.words.extend(&under.words);
            Some(whole)
        }
        (title, _) => title.clone(),
    }
}

/// Groups that all have the same categories and one value for each are the
/// rows of a table with the categories as columns.
fn pivot(chart: &mut Chart) {
    let [only] = &chart.series[..] else { return };
    let mut groups: Vec<(&Label, Vec<usize>)> = Vec::new();
    for (i, c) in chart.categories.iter().enumerate() {
        let Some(group) = &c.group else { return };
        match groups.last_mut() {
            Some((g, own)) if g.text == group.text => own.push(i),
            _ => groups.push((group, vec![i])),
        }
    }
    let name = |i: usize| chart.categories[i].label.text.as_str();
    let Some((_, first)) = groups.first() else {
        return;
    };
    let same = groups.len() > 1
        && first.len() > 1
        && first
            .iter()
            .enumerate()
            .all(|(n, &i)| !name(i).is_empty() && first[..n].iter().all(|&j| name(j) != name(i)))
        && groups.iter().all(|(_, own)| {
            own.len() == first.len() && own.iter().zip(first).all(|(&a, &b)| name(a) == name(b))
        });
    if !same {
        return;
    }
    let series = (0..first.len())
        .map(|n| {
            // Every group prints the name anew.
            let mut label = chart.categories[first[n]].label.clone();
            for (_, own) in &groups[1..] {
                label.words.extend(&chart.categories[own[n]].label.words);
            }
            Series {
                name: Some(label),
                values: groups
                    .iter()
                    .map(|(_, own)| only.values[own[n]].clone())
                    .collect(),
                ..only.clone()
            }
        })
        .collect();
    let categories = groups
        .iter()
        .map(|(g, _)| Category {
            label: (*g).clone(),
            group: None,
        })
        .collect();
    chart.series = series;
    chart.categories = categories;
}

fn label(scene: &Scene, name: &Name) -> Label {
    Label {
        text: name.text.clone(),
        words: name.words.iter().map(|&w| scene.words[w].id).collect(),
    }
}

/// A measured value in the style of its axis.
fn measured(value: f64, grain: f64, scale: Option<&Scale>, like: Option<&num::Style>) -> String {
    let mut style = scale
        .map(|s| s.style.clone())
        .or_else(|| like.cloned())
        .unwrap_or_default();
    // Positions are exact to about a tenth of a point. An axis without lines is
    // known only to a part of the height of its labels.
    let slack = match scale {
        Some(s) if !s.exact => 0.15 * f64::from(s.size),
        _ => 0.12,
    };
    // A reference attached to one tick or printed label cannot cite a
    // different, measured quantity. Preserve the original style on the axis.
    let unit = style.suffix.trim_end_matches(['*', '†', '.']);
    if style.suffix[unit.len()..].contains(['*', '†']) {
        style.suffix.truncate(unit.len());
    }
    num::write(value, decimals(slack * grain), &style)
}

fn write(view: &View<'_>, plot: &Plot, dress: &Dress) -> Option<(Chart, Place)> {
    let scene = view.scene;
    let mut own = dress.words.clone();
    // A scale label describes its axis. It is not a legend key.
    let names = dress.names.clone();
    let title = whole(&dress.titles);
    for name in dress.axes.iter().flatten() {
        own.extend(&name.words);
    }
    // Rows without a name and without a value are gaps in the drawing.
    let rows: Vec<usize> = (0..plot.slots.len())
        .filter(|&i| {
            plot.names
                .get(i)
                .and_then(Option::as_ref)
                .is_some_and(|n| !n.words.is_empty())
                || plot.strands.iter().any(|s| s.points[i].is_some())
        })
        .collect();
    let categories: Vec<Category> = rows
        .iter()
        .map(|&i| Category {
            label: plot
                .names
                .get(i)
                .and_then(Option::as_ref)
                .map(|n| label(scene, n))
                .unwrap_or_default(),
            group: plot
                .band
                .groups
                .get(i)
                .and_then(Option::as_ref)
                .map(|n| label(scene, n)),
        })
        .collect();
    // Whether the drawing shows its zeros: as a flat bar, or as a stroke.
    let zeros = plot
        .bars
        .iter()
        .any(|&b| view.marks.bars[b].frame.h() < 0.8)
        || plot
            .strands
            .iter()
            .flat_map(|s| s.points.iter().flatten())
            .any(|p| p.hit.is_none() && p.value == 0.0);
    // Bars to the left of the names carry their numbers without a sign, if the
    // page has no negative number at all.
    let signs = |scale: &Option<Scale>| scale.as_ref().is_some_and(|s| s.min() < 0.0);
    let signed = signs(&plot.scale) || signs(&plot.second);
    let turned = |strand: &crate::plot::Strand| {
        let mut hits = strand
            .points
            .iter()
            .flatten()
            .filter_map(|p| p.hit)
            .peekable();
        matches!(strand.kind, Kind::Bar | Kind::StackedBar)
            && !signed
            && hits.peek().is_some()
            && hits.all(|h| {
                h.value <= 0.0 && view.numbers[h.number].nums.iter().all(|n| n.value >= 0.0)
            })
    };
    // A derived statistic can be proportional to the height of every
    // bar. Even uniquely fitting print cannot prove which quantity is
    // plotted when the two scales can share that baseline.
    let shared_base = plot.shared_bar_base();
    let series: Vec<Series> =
        plot.strands
            .iter()
            .zip(names)
            .map(|(strand, name)| {
                // Keep the assignment that supplies the values. The rendering
                // order of the series does not identify the axis.
                let (scale, axis_index) = if strand.share {
                    (None, None)
                } else if strand.own.is_some() {
                    (strand.own.as_ref(), None)
                } else if strand.second {
                    let scale = plot.second.as_ref();
                    (scale, scale.map(|_| usize::from(plot.scale.is_some())))
                } else {
                    (plot.scale.as_ref(), plot.scale.as_ref().map(|_| 0))
                };
                // A second series can use a different unit. Without an axis,
                // only copy a style shared by this series' own labels. Measured
                // pie slices and normalized stacks are always percentage shares.
                let like = if scale.is_some() {
                    None
                } else if strand.share || strand.kind == Kind::Pie {
                    Some(num::Style {
                        suffix: "%".to_owned(),
                        ..Default::default()
                    })
                } else {
                    let mut styles = strand
                        .points
                        .iter()
                        .flatten()
                        .filter_map(|p| p.hit)
                        .flat_map(|h| view.numbers[h.number].nums.iter().map(|n| &n.style));
                    styles
                        .next()
                        .filter(|first| styles.all(|s| s == *first))
                        .cloned()
                };
                // One printed key may apply to several bars. Attach its
                // source slots once. Following bars retain the same text.
                let mut legend_inks = std::collections::BTreeSet::new();
                let mut bar = |p: &crate::plot::Point| {
                    let b = view.marks.bars.get(p.bar?)?;
                    Some(Box::new(crate::chart::BarMark {
                        frame: view.turn(&b.frame),
                        ink: b.ink,
                        hollow: b.hollow,
                        legend: dress.bar_keys.iter().find(|(ink, _)| *ink == b.ink).map(
                            |(_, n)| {
                                let mut key = label(scene, n);
                                if !legend_inks.insert(b.ink) {
                                    key.words.clear();
                                }
                                key
                            },
                        ),
                    }))
                };
                let turned = turned(strand);
                let sign = |value: f64| if turned { value.abs() } else { value };
                Series {
                    name: name.map(|n| label(scene, &n)),
                    group: None,
                    kind: strand.kind,
                    axis_index: if strand.kind == Kind::Pie
                        || shared_base && matches!(strand.kind, Kind::Bar | Kind::StackedBar)
                    {
                        None
                    } else {
                        axis_index
                    },
                    ink: (!strand.varied_bars()).then_some(strand.ink),
                    empty: Some(match strand.kind {
                        Kind::Line | Kind::Scatter => Empty::Missing,
                        _ if zeros => Empty::Missing,
                        _ => Empty::ZeroOrMissing,
                    }),
                    values: rows
                        .iter()
                        .map(|&i| {
                            strand.points[i].as_ref().map(|p| match &p.hit {
                                Some(hit) => {
                                    // Cite only the printed token(s) that supplied this
                                    // number. A neighboring parenthesis can be a separate value.
                                    let n = &view.numbers[hit.number];
                                    Value {
                                        bar: bar(p),
                                        text: n.text.clone(),
                                        number: sign(hit.value),
                                        source: Source::Printed,
                                        words: n.words.iter().map(|&w| scene.words[w].id).collect(),
                                    }
                                }
                                None => Value {
                                    bar: bar(p),
                                    text: measured(sign(p.value), p.grain, scale, like.as_ref()),
                                    number: sign(p.value),
                                    source: Source::Measured,
                                    words: Vec::new(),
                                },
                            })
                        })
                        .collect(),
                }
            })
            .collect();
    let mut frame = dress.frame;
    for &w in &own {
        frame = frame.union(&scene.words[w].frame);
    }
    own.extend(title.iter().flat_map(|t| &t.words));
    let axis = |side: &str, scale: &Scale, name: &Option<Name>| Axis {
        side: side.to_owned(),
        title: name.as_ref().map(|n| label(scene, n)).or_else(|| {
            scale.unit.clone().map(|text| Label {
                text,
                words: Vec::new(),
            })
        }),
        style: scale.style.clone(),
        low: scale.min(),
        high: scale.max(),
        log: scale.log,
        tick_lengths: tick_lengths(scale, view),
        words: scale
            .ticks
            .iter()
            .flat_map(|t| &view.numbers[t.phrase].words)
            .map(|&w| scene.words[w].id)
            .collect(),
    };
    let mut axes = Vec::new();
    if let Some(scale) = &plot.scale {
        axes.push(axis(
            if plot.flip { "x" } else { "y" },
            scale,
            &dress.axes[0],
        ));
    }
    if let Some(scale) = &plot.second {
        axes.push(axis(
            if plot.flip { "x2" } else { "y2" },
            scale,
            &dress.axes[1],
        ));
    }
    own.sort_unstable();
    own.dedup();
    let proof = proof::weigh(view, plot, &own);
    let proven = proof.sure();
    let place = Place {
        flip: plot.flip,
        region: view.turn(&plot.region),
        slots: rows.iter().map(|&i| plot.slots[i]).collect(),
        pitch: plot.pitch,
        proof,
    };
    let chart = Chart {
        reading_rotation: 0,
        markers: Vec::new(),
        frame,
        title: title.map(|t| label(scene, &t)),
        axes,
        corner: None,
        categories,
        series,
        confidence: plot.confidence,
        proven,
        words: own.iter().map(|&w| scene.words[w].id).collect(),
        notes: Vec::new(),
    };
    Some((chart, place))
}

/// What was found on the way to the charts, for work on this crate.
#[cfg(feature = "explain")]
pub fn explain(scene: &Scene) -> String {
    use std::fmt::Write as _;
    let turned = scene.upright();
    let scene = turned.as_ref().map_or(scene, |t| &t.0);
    let marks = marks::collect(scene);
    let phrases = text::phrases(scene);
    let entries = legend::find(&marks, &phrases);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "bars {} segs {} traces {} spots {} blobs {} phrases {}",
        marks.bars.len(),
        marks.segs.len(),
        marks.traces.len(),
        marks.spots.len(),
        marks.blobs.len(),
        phrases.len()
    );
    for e in &entries {
        let _ = writeln!(
            out,
            "legend {} {:?} {:?} {:?} {:.0?}",
            e.block, e.text, e.inks, e.sample, e.mark
        );
    }
    let views = [false, true].map(|flip| View::new(scene, &marks, &phrases, &entries, flip));
    out.push_str(&pie::explain(scene));
    let scales = [region::scales(&views[0]), region::scales(&views[1])];
    for (side, view) in views.iter().enumerate() {
        let sets = bars::sets(view);
        let context = Context {
            view,
            scales: &scales[side],
            across: &scales[1 - side],
            cross_view: &views[1 - side],
            sets: &sets,
            free: vec![true; view.numbers.len()],
            used: vec![false; marks.bars.len()],
        };
        let _ = writeln!(out, "--- {}", if view.flip { "rows" } else { "columns" });
        for (i, s) in scales[side].iter().enumerate() {
            let labels: Vec<&str> = s
                .ticks
                .iter()
                .map(|t| view.numbers[t.phrase].text.as_str())
                .collect();
            let _ = writeln!(
                out,
                "scale {i} log {} exact {} shift {:.1} grid {:?} lane {:.0?} {labels:?}",
                s.log, s.exact, s.shift, s.grid, s.lane
            );
        }
        for s in sets.iter().filter(|s| s.columns.len() > 1) {
            let _ = writeln!(
                out,
                "set base {:.1} columns {} width {:.1} from {:.0} to {:.0} bars {} {}",
                s.base,
                s.columns.len(),
                s.columns[0].w(),
                s.columns[0].x0,
                s.columns[s.columns.len() - 1].x1,
                s.columns.iter().map(|c| c.bars.len()).sum::<usize>(),
                context
                    .labelled(s)
                    .map_or_else(str::to_owned, |p| format!("score {}", p.score))
            );
        }
        for r in region::panels(view, &scales[side], region::find(view, &scales[side])) {
            let _ = writeln!(
                out,
                "region {:.0?} scale {} {:?} drawn {}: {}",
                r.frame,
                r.main,
                r.other,
                r.drawn,
                context.region(&r).map_or_else(str::to_owned, |p| format!(
                    "proof {:.1} {:?} score {} strands {} slots {} named {} missed {} {:?}",
                    proof::weigh(view, &p, &basics(view, &p)).sum(),
                    proof::weigh(view, &p, &basics(view, &p)),
                    p.score,
                    p.strands.len(),
                    p.slots.len(),
                    p.names.iter().flatten().count(),
                    p.missed,
                    p.strands
                        .iter()
                        .map(|s| (s.kind, s.ink, s.points.iter().flatten().count()))
                        .collect::<Vec<_>>()
                ))
            );
        }
    }
    out
}
