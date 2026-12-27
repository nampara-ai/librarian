//! From a page to its charts.
use crate::{
    band::Name,
    bars,
    chart::{Axis, Category, Chart, Label, Series, Source, Value},
    legend, marks, names, num,
    plot::{Context, Plot, decimals},
    region,
    scale::Scale,
    scene::Scene,
    text,
    view::View,
};

pub fn charts(scene: &Scene) -> Vec<Chart> {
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
    let mut taken_bars = vec![false; marks.bars.len()];
    let mut taken_numbers = [
        vec![true; upright.numbers.len()],
        vec![true; turned.numbers.len()],
    ];
    let sets = [bars::sets(&upright), bars::sets(&turned)];
    // First the charts with axes, then bars that only numbers explain.
    for labelled in [false, true] {
        let mut found: Vec<Plot> = Vec::new();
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
                        .filter_map(|s| context.labelled(s)),
                );
            } else {
                found.extend(
                    region::find(view, &scales[side])
                        .iter()
                        .filter_map(|r| context.region(r)),
                );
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
    plots
        .iter()
        .filter_map(|plot| {
            let view = if plot.flip { &turned } else { &upright };
            write(view, plot)
        })
        .collect()
}

fn label(scene: &Scene, name: &Name) -> Label {
    Label {
        text: name.text.clone(),
        words: name.words.iter().map(|&w| scene.words[w].id).collect(),
    }
}

/// A measured value in the style of its axis.
fn measured(value: f64, grain: f64, scale: Option<&Scale>, like: Option<&num::Style>) -> String {
    let style = scale
        .map(|s| s.style.clone())
        .or_else(|| like.cloned())
        .unwrap_or_default();
    // Positions are exact to about a tenth of a point.
    num::write(value, decimals(0.12 * grain), &style)
}

fn write(view: &View<'_>, plot: &Plot) -> Option<Chart> {
    let scene = view.scene;
    let mut taken = vec![false; view.phrases.len()];
    let mut own: Vec<usize> = Vec::new();
    for scale in [&plot.scale, &plot.second].into_iter().flatten() {
        for tick in &scale.ticks {
            own.extend(&view.numbers[tick.phrase].words);
        }
    }
    for name in plot.names.iter().chain(&plot.band.groups).flatten() {
        own.extend(&name.words);
    }
    for hit in plot
        .strands
        .iter()
        .flat_map(|s| s.points.iter().flatten())
        .filter_map(|p| p.hit)
    {
        own.extend(&view.numbers[hit.number].words);
    }
    for (i, p) in view.phrases.iter().enumerate() {
        taken[i] = p.words.iter().any(|w| own.contains(w));
    }
    let (names, _) = names::find(view, plot, &taken);
    for name in names.iter().flatten() {
        own.extend(&name.words);
    }
    let like = plot
        .strands
        .iter()
        .flat_map(|s| s.points.iter().flatten())
        .filter_map(|p| p.hit)
        .find_map(|h| {
            view.numbers[h.number]
                .nums
                .first()
                .map(|n| n.style.clone())
        });
    // Rows without a name and without a value are gaps in the drawing.
    let rows: Vec<usize> = (0..plot.slots.len())
        .filter(|&i| {
            plot.names.get(i).is_some_and(Option::is_some)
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
            let scale = if strand.second {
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
                                let n = &view.numbers[hit.number];
                                Value {
                                    text: n.text.clone(),
                                    number: hit.value,
                                    source: Source::Printed,
                                    words: n.words.iter().map(|&w| scene.words[w].id).collect(),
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
    let mut frame = view.turn(&plot.region);
    for &w in &own {
        frame = frame.union(&scene.words[w].frame);
    }
    let axis = |side: &str, scale: &Scale| Axis {
        side: side.to_owned(),
        title: None,
        style: scale.style.clone(),
        low: scale.min(),
        high: scale.max(),
        log: scale.log,
    };
    let mut axes = Vec::new();
    if let Some(scale) = &plot.scale {
        axes.push(axis(if plot.flip { "x" } else { "y" }, scale));
    }
    if let Some(scale) = &plot.second {
        axes.push(axis(if plot.flip { "x2" } else { "y2" }, scale));
    }
    own.sort_unstable();
    own.dedup();
    Some(Chart {
        frame,
        title: None,
        axes,
        corner: None,
        categories,
        series,
        confidence: plot.confidence,
        words: own.iter().map(|&w| scene.words[w].id).collect(),
        notes: Vec::new(),
    })
}

