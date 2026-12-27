//! From a page to its charts.
use crate::{
    band::Name,
    bars,
    chart::{Axis, Category, Chart, Kind, Label, Series, Source, Value},
    legend, marks, names, num, pie,
    plot::{Context, Plot, decimals},
    proof::{self, Proof},
    region,
    scale::Scale,
    scene::{Frame, Scene},
    text, title,
    view::View,
};

pub fn charts(scene: &Scene) -> Vec<Chart> {
    solve(scene).into_iter().map(|(chart, _)| chart).collect()
}

/// The charts with the evidence for each, for work on this crate.
#[cfg(feature = "explain")]
pub fn proofs(scene: &Scene) -> Vec<(Chart, String)> {
    solve(scene)
        .into_iter()
        .map(|(chart, place)| {
            (
                chart,
                format!("{:?} sum {:.1}", place.proof, place.proof.sum()),
            )
        })
        .collect()
}

fn solve(scene: &Scene) -> Vec<(Chart, Place)> {
    let marks = marks::collect(scene);
    if marks.bars.len() + marks.traces.len() + marks.blobs.len() + marks.spots.len() < 2 {
        return Vec::new();
    }
    let phrases = text::phrases(scene);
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
            for &b in &plot.bars {
                taken_bars[b] = true;
            }
            for (side, view) in [&upright, &turned].into_iter().enumerate() {
                let own = if plot.flip { &turned } else { &upright };
                let mut words: Vec<usize> = Vec::new();
                for scale in [&plot.scale, &plot.second].into_iter().flatten() {
                    for tick in &scale.ticks {
                        words.extend(&own.numbers[tick.phrase].words);
                    }
                }
                for hit in plot
                    .strands
                    .iter()
                    .flat_map(|s| s.points.iter().flatten())
                    .filter_map(|p| p.hit)
                {
                    words.extend(&own.numbers[hit.number].words);
                }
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
    for (at, plot) in plots.iter().enumerate() {
        let view = if plot.flip { &turned } else { &upright };
        let others: Vec<Frame> = frames
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != at)
            .map(|(_, f)| *f)
            .collect();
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
        let titles = title::above(&phrases, &taken, &frames[at], &others);
        for &p in &titles.phrases {
            taken[p] = true;
        }
        dress[at].titles = titles;
        out.extend(write(view, plot, &dress[at]));
    }
    share(&mut out);
    out.retain(|(_, place)| place.proof.sum() >= proof::ENOUGH);
    rings(&mut out);
    let frames: Vec<Frame> = out.iter().map(|(c, _)| c.frame).collect();
    for (at, (chart, _)) in out.iter_mut().enumerate() {
        pivot(chart);
        if chart.title.is_some() {
            continue;
        }
        // The title above all the panels that became one table.
        let others: Vec<Frame> = frames
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != at)
            .map(|(_, f)| *f)
            .collect();
        let titles = title::above(&phrases, &taken, &chart.frame, &others);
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
    out
}

/// Where the categories of a chart stand on the page.
struct Place {
    flip: bool,
    region: Frame,
    slots: Vec<f32>,
    pitch: f32,
    proof: Proof,
}

/// Charts in a row or column often name their categories once. A chart without
/// names of its own takes them from the neighbour whose categories stand at the
/// same places; charts with rows of bars beside each other become one table.
fn share(charts: &mut Vec<(Chart, Place)>) {
    let bare = |c: &Chart| c.categories.iter().all(|k| k.label.text.is_empty());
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
        let words = |c: &Chart| {
            c.categories
                .iter()
                .map(|k| k.label.words.clone())
                .collect::<Vec<_>>()
        };
        !bare(a) && words(a) == words(b)
    };
    let mut at = 0;
    while at < charts.len() {
        let mirrored = (0..at).find(|&i| twin(&charts[i].0, &charts[at].0));
        if !bare(&charts[at].0) && mirrored.is_none() {
            at += 1;
            continue;
        }
        let donor = (0..charts.len())
            .filter(|&i| i != at && !bare(&charts[i].0) && fits(&charts[i].1, &charts[at].1))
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
        if !charts[at].1.flip {
            let names: Vec<Category> = charts[donor]
                .0
                .categories
                .iter()
                .map(|c| Category {
                    label: Label {
                        text: c.label.text.clone(),
                        words: Vec::new(),
                    },
                    group: c.group.as_ref().map(|g| Label {
                        text: g.text.clone(),
                        words: Vec::new(),
                    }),
                })
                .collect();
            charts[at].0.categories = names;
            at += 1;
            continue;
        }
        let (mut extra, place) = charts.remove(at);
        let donor = if donor > at { donor - 1 } else { donor };
        let before = place.region.x1 < charts[donor].1.region.x0;
        charts[donor].1.proof.join(&place.proof);
        let main = &mut charts[donor].0;
        // A title of its own for each side heads its columns.
        if main.title.is_some() && extra.title.is_some() {
            head(main);
            head(&mut extra);
        } else {
            main.title = main.title.take().or(extra.title.take());
        }
        main.frame = main.frame.union(&extra.frame);
        if before {
            std::mem::swap(&mut main.series, &mut extra.series);
        }
        main.series.append(&mut extra.series);
        main.axes.append(&mut extra.axes);
        main.words.append(&mut extra.words);
        main.confidence = main.confidence.min(extra.confidence);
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
        let home = (0..at).find(|&i| {
            let (a, b) = (&charts[i].0, &charts[at].0);
            ring(b)
                && a.series
                    .iter()
                    .all(|s| s.kind == Kind::Pie && s.name.is_some())
                && a.series.iter().all(|s| {
                    s.name.as_ref().map(|n| &n.text) != b.series[0].name.as_ref().map(|n| &n.text)
                })
                && a.categories.len() == b.categories.len()
                && b.categories
                    .iter()
                    .all(|k| a.categories.iter().any(|o| o.label.text == k.label.text))
                && (a.title.is_none() || b.title.is_none())
        });
        let Some(home) = home else {
            at += 1;
            continue;
        };
        let (mut extra, _) = charts.remove(at);
        let main = &mut charts[home].0;
        let mut series = extra.series.remove(0);
        series.values = main
            .categories
            .iter()
            .map(|c| {
                let at = extra
                    .categories
                    .iter()
                    .position(|o| o.label.text == c.label.text)?;
                series.values[at].clone()
            })
            .collect();
        main.series.push(series);
        main.frame = main.frame.union(&extra.frame);
        main.title = main.title.take().or(extra.title);
        main.words.append(&mut extra.words);
        main.words.sort_unstable();
        main.words.dedup();
        main.confidence = main.confidence.min(extra.confidence);
    }
}

/// Writes the title of a chart into the heads of its columns.
fn head(chart: &mut Chart) {
    let Some(title) = chart.title.take() else {
        return;
    };
    if chart.series.len() == 1 && chart.series[0].name.is_none() {
        chart.series[0].name = Some(title);
    } else {
        for series in &mut chart.series {
            series.group = Some(title.clone());
        }
    }
}

/// The texts of a chart apart from its rows and values.
struct Dress {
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
    for name in names.iter().flatten() {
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

/// The words of a printed value. "25 (13.0%)" is one value in two units.
fn printed(view: &View<'_>, number: usize) -> (String, Vec<usize>) {
    let n = &view.numbers[number];
    let phrase = &view.phrases[n.phrase];
    if let ([a, b], [_]) = (&phrase.words[..], &n.words[..]) {
        let (a, b) = (&view.scene.words[*a].text, &view.scene.words[*b].text);
        let inner = b.strip_prefix('(').and_then(|t| t.strip_suffix(')'));
        if num::read(a).is_some() && inner.is_some_and(|t| num::read(t).is_some()) {
            return (phrase.text.clone(), phrase.words.clone());
        }
    }
    (n.text.clone(), n.words.clone())
}

/// Brackets around a number mark a negative one, unless the drawing shows that
/// it is not.
fn bare(text: &str, value: f64) -> String {
    let text = text.trim();
    match text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        Some(inner) if value > 0.0 => inner.to_owned(),
        _ => text.to_owned(),
    }
}

/// A measured value in the style of its axis.
fn measured(value: f64, grain: f64, scale: Option<&Scale>, like: Option<&num::Style>) -> String {
    let style = scale
        .map(|s| s.style.clone())
        .or_else(|| like.cloned())
        .unwrap_or_else(|| num::Style {
            // Only the shares of a whole are known without an axis.
            suffix: "%".to_owned(),
            ..num::Style::default()
        });
    // Positions are exact to about a tenth of a point.
    num::write(value, decimals(0.12 * grain), &style)
}

fn write(view: &View<'_>, plot: &Plot, dress: &Dress) -> Option<(Chart, Place)> {
    let scene = view.scene;
    let mut own = dress.words.clone();
    let mut names = dress.names.clone();
    if let [None] = names[..] {
        names[0] = dress.axes[0].clone();
    }
    let title = whole(&dress.titles);
    for name in dress.axes.iter().flatten() {
        own.extend(&name.words);
    }
    let like = plot
        .strands
        .iter()
        .flat_map(|s| s.points.iter().flatten())
        .filter_map(|p| p.hit)
        .find_map(|h| view.numbers[h.number].nums.first().map(|n| n.style.clone()));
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
    let series: Vec<Series> = plot
        .strands
        .iter()
        .zip(names)
        .map(|(strand, name)| {
            let scale = if strand.share {
                None
            } else if strand.own.is_some() {
                strand.own.as_ref()
            } else if strand.second {
                plot.second.as_ref()
            } else {
                plot.scale.as_ref()
            };
            Series {
                name: name.map(|n| label(scene, &n)),
                group: None,
                kind: strand.kind,
                ink: Some(strand.ink),
                values: rows
                    .iter()
                    .map(|&i| {
                        strand.points[i].as_ref().map(|p| match &p.hit {
                            Some(hit) => {
                                let (text, words) = printed(view, hit.number);
                                Value {
                                    text: bare(&text, hit.value),
                                    number: hit.value,
                                    source: Source::Printed,
                                    words: words.iter().map(|&w| scene.words[w].id).collect(),
                                }
                            }
                            None => Value {
                                text: measured(p.value, p.grain, scale, like.as_ref()),
                                number: p.value,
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
    let place = Place {
        flip: plot.flip,
        region: view.turn(&plot.region),
        slots: rows.iter().map(|&i| plot.slots[i]).collect(),
        pitch: plot.pitch,
        proof: proof::weigh(view, plot, &own),
    };
    let chart = Chart {
        frame,
        title: title.map(|t| label(scene, &t)),
        axes,
        corner: None,
        categories,
        series,
        confidence: plot.confidence,
        words: own.iter().map(|&w| scene.words[w].id).collect(),
        notes: Vec::new(),
    };
    Some((chart, place))
}

/// What was found on the way to the charts, for work on this crate.
#[cfg(feature = "explain")]
pub fn explain(scene: &Scene) -> String {
    use std::fmt::Write as _;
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
    let scales = [region::scales(&views[0]), region::scales(&views[1])];
    for (side, view) in views.iter().enumerate() {
        let sets = bars::sets(view);
        let context = Context {
            view,
            scales: &scales[side],
            across: &scales[1 - side],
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
                    "score {} strands {} slots {} named {}",
                    p.score,
                    p.strands.len(),
                    p.slots.len(),
                    p.names.iter().flatten().count()
                ))
            );
        }
    }
    out
}
