//! Groups rectangles into the bars of a chart: columns of equal width that
//! stand on one line, with stacks of touching parts.
use crate::{
    marks::{Bar, white},
    scene::Frame,
    view::View,
};

/// Bars with the same extent across the values, from top to bottom.
#[derive(Debug, Clone)]
pub struct Column {
    pub x0: f32,
    pub x1: f32,
    pub bars: Vec<usize>,
}

impl Column {
    pub fn at(&self) -> f32 {
        (self.x0 + self.x1) / 2.0
    }
    pub fn w(&self) -> f32 {
        self.x1 - self.x0
    }
}

#[derive(Debug, Clone)]
pub struct Set {
    pub columns: Vec<Column>,
    /// The line the bars stand on.
    pub base: f32,
}

impl Set {
    pub fn frame(&self, bars: &[Bar]) -> Option<Frame> {
        self.columns
            .iter()
            .flat_map(|c| &c.bars)
            .map(|&b| bars[b].frame)
            .reduce(|a, b| a.union(&b))
    }
}

/// Gap between two parts of a stack, left by a white outline.
const SEAM: f32 = 1.3;

fn columns(view: &View<'_>) -> Vec<Column> {
    let bars = &view.marks.bars;
    let mut order: Vec<usize> = (0..bars.len())
        .filter(|&i| {
            let b = &bars[i];
            !view.grounds[i] && (!white(b.ink) || b.hollow) && b.frame.w() >= 0.7
        })
        .collect();
    order.sort_by(|&a, &b| {
        let (a, b) = (&bars[a].frame, &bars[b].frame);
        a.x0.total_cmp(&b.x0).then(a.x1.total_cmp(&b.x1))
    });
    let mut out: Vec<Column> = Vec::new();
    for i in order {
        let f = &bars[i].frame;
        let slack = (0.02 * f.w()).clamp(0.3, 0.6);
        let home = out
            .iter_mut()
            .rev()
            .take_while(|c| f.x0 - c.x0 <= 0.7)
            .find(|c| (c.x0 - f.x0).abs() <= slack && (c.x1 - f.x1).abs() <= slack);
        match home {
            Some(column) => column.bars.push(i),
            None => out.push(Column {
                x0: f.x0,
                x1: f.x1,
                bars: vec![i],
            }),
        }
    }
    for column in &mut out {
        column
            .bars
            .sort_by(|&a, &b| bars[a].frame.y0.total_cmp(&bars[b].frame.y0));
        // The filling and the outline of one bar may be two shapes.
        let mut kept: Vec<usize> = Vec::new();
        for &b in &column.bars {
            let twin = kept.iter().position(|&k| {
                let (p, q) = (&bars[k].frame, &bars[b].frame);
                (p.y0 - q.y0).abs() < 0.5 && (p.y1 - q.y1).abs() < 0.5
            });
            match twin {
                Some(k) if bars[kept[k]].hollow && !bars[b].hollow => kept[k] = b,
                Some(k) if !bars[b].hollow && bars[b].shape > bars[kept[k]].shape => kept[k] = b,
                Some(_) => {}
                None => kept.push(b),
            }
        }
        column.bars = kept;
    }
    out
}

/// Splits what stands above each other but does not touch, such as the bars of
/// two charts.
fn stretches(view: &View<'_>, column: &Column) -> Vec<Column> {
    let bars = &view.marks.bars;
    let mut out: Vec<Column> = Vec::new();
    let mut end = f32::MIN;
    for &b in &column.bars {
        let f = &bars[b].frame;
        if out.is_empty() || f.y0 - end > SEAM {
            out.push(Column {
                bars: vec![b],
                ..column.clone()
            });
            end = f.y1;
        } else if let Some(last) = out.last_mut() {
            last.bars.push(b);
            end = end.max(f.y1);
        }
    }
    out
}

pub fn sets(view: &View<'_>) -> Vec<Set> {
    let bars = &view.marks.bars;
    let mut parts: Vec<Column> = columns(view)
        .iter()
        .flat_map(|c| stretches(view, c))
        .collect();
    if parts.len() > 3000 {
        return Vec::new();
    }
    parts.sort_by(|a, b| a.w().total_cmp(&b.w()));
    let mut out = Vec::new();
    let mut start = 0;
    for i in 1..=parts.len() {
        let ends = i == parts.len() || {
            let (a, b) = (parts[i - 1].w(), parts[i].w());
            b - a > (0.03 * a).max(0.25)
        };
        if !ends {
            continue;
        }
        let mut group: Vec<Column> = parts[start..i].to_vec();
        start = i;
        // The line shared by the edges of most columns is what they stand on.
        while !group.is_empty() {
            let edges = |c: &Column| -> Vec<f32> {
                c.bars
                    .iter()
                    .flat_map(|&b| [bars[b].frame.y0, bars[b].frame.y1])
                    .collect()
            };
            let mut all: Vec<f32> = group.iter().flat_map(edges).collect();
            all.sort_by(f32::total_cmp);
            all.dedup_by(|a, b| (*a - *b).abs() < 0.05);
            let stands = |c: &Column, y: f32| {
                c.bars.iter().any(|&b| {
                    let f = &bars[b].frame;
                    (f.y0 - y).abs() < 0.6 || (f.y1 - y).abs() < 0.6
                })
            };
            let best = all
                .iter()
                .map(|&y| {
                    let on: Vec<&Column> = group.iter().filter(|c| stands(c, y)).collect();
                    // With equal counts, the lower end of the stacks is the
                    // base: columns grow upwards, rows to the right.
                    let outer = on
                        .iter()
                        .filter(|c| {
                            c.bars.iter().all(|&b| {
                                if view.flip {
                                    bars[b].frame.y0 >= y - 0.6
                                } else {
                                    bars[b].frame.y1 <= y + 0.6
                                }
                            })
                        })
                        .count();
                    (y, on.len(), outer)
                })
                .max_by(|a, b| (a.1, a.2).cmp(&(b.1, b.2)));
            let Some((base, _, _)) = best else { break };
            let (on, off): (Vec<Column>, Vec<Column>) =
                group.into_iter().partition(|c| stands(c, base));
            group = off;
            if on.is_empty() {
                break;
            }
            let mut on = on;
            on.sort_by(|a, b| a.x0.total_cmp(&b.x0));
            // The median of the shared edges.
            let mut ys: Vec<f32> = on
                .iter()
                .flat_map(edges)
                .filter(|y| (y - base).abs() < 0.6)
                .collect();
            ys.sort_by(f32::total_cmp);
            out.push(Set {
                base: ys[ys.len() / 2],
                columns: on,
            });
        }
    }
    joined(out)
}

/// Joins sets whose bars were drawn slightly thicker or thinner but stand on one
/// line between each other.
fn joined(mut sets: Vec<Set>) -> Vec<Set> {
    let width = |s: &Set| s.columns.iter().map(Column::w).sum::<f32>() / s.columns.len() as f32;
    let mut at = 0;
    while at < sets.len() {
        let (w, base) = (width(&sets[at]), sets[at].base);
        let found = (at + 1..sets.len()).find(|&o| {
            let other = &sets[o];
            let v = width(other);
            if (other.base - base).abs() > 0.6 || (v - w).abs() > 0.1 * w.max(v) || w.min(v) < 4.0 {
                return false;
            }
            let mut spans: Vec<(f32, f32)> = sets[at]
                .columns
                .iter()
                .chain(&other.columns)
                .map(|c| (c.x0, c.x1))
                .collect();
            spans.sort_by(|a, b| a.0.total_cmp(&b.0));
            let gaps: Vec<f32> = spans.windows(2).map(|p| p[1].0 - p[0].1).collect();
            gaps.iter().all(|g| (0.1 * w..2.0 * w).contains(g))
                && gaps.iter().all(|g| (g - gaps[0]).abs() < 0.2 * w)
        });
        match found {
            Some(o) => {
                let other = sets.remove(o);
                sets[at].columns.extend(other.columns);
                sets[at].columns.sort_by(|a, b| a.x0.total_cmp(&b.x0));
            }
            None => at += 1,
        }
    }
    sets
}
