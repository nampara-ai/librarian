//! Charts that were read from the drawing of a page. A chart takes its words
//! before tables and paragraphs are looked for, so that the numbers of an axis
//! are not mistaken for a column.
use super::blocks::figure_text;
use super::text::{Ctx, lines_from};
use super::{Element, Rect, Role};
use librarian_charts::{Chart, Label};

pub(super) struct Drawn {
    /// Index into the charts of the page.
    pub chart: usize,
    /// The drawing with its labels.
    pub rect: Rect,
    pub title: Vec<u32>,
    pub words: Vec<u32>,
}

impl Drawn {
    pub fn whole(&self, ctx: &Ctx) -> Rect {
        let words = self.title.iter().map(|&w| ctx.word(w).bbox);
        words.fold(self.rect, |area, word| area.union(&word))
    }
}

fn rect(chart: &Chart) -> Rect {
    let f = chart.frame;
    Rect::new(f.x0, f.y0, f.x1 - f.x0, f.y1 - f.y0)
}

/// Shares out the words. `free` holds the words nobody has taken.
pub(super) fn claim(ctx: &Ctx, free: &[bool]) -> Vec<Drawn> {
    let mut free = free.to_vec();
    let mut take = |ids: &[u32]| -> Vec<u32> {
        let mut out = Vec::new();
        for &id in ids {
            if let Some(open) = free.get_mut(id as usize).filter(|open| **open) {
                *open = false;
                out.push(id);
            }
        }
        out
    };
    let mut out: Vec<Drawn> = Vec::new();
    for (index, chart) in ctx.page.charts.iter().enumerate() {
        let title: &[u32] = chart.title.as_ref().map_or(&[], |t| &t.words);
        // The largest line of a page heads more than its chart.
        let heads = title.iter().any(|&w| {
            (w as usize) < ctx.page.words.len()
                && ctx.word(w).size > 1.3 * ctx.stats.body
                && ctx
                    .page
                    .words
                    .iter()
                    .all(|o| o.size <= 1.05 * ctx.word(w).size)
        });
        let words: Vec<u32> = chart
            .words
            .iter()
            .copied()
            .filter(|w| !title.contains(w))
            .collect();
        out.push(Drawn {
            chart: index,
            rect: rect(chart),
            title: if heads { Vec::new() } else { take(title) },
            words: take(&words),
        });
    }
    // Remarks printed inside a drawing belong to it, unless their line goes on
    // outside.
    for drawn in &mut out {
        let inside: Vec<u32> = (0..ctx.page.words.len() as u32)
            .filter(|&id| drawn.rect.contains_center(&ctx.word(id).bbox))
            .collect();
        let own = take(&inside);
        for line in lines_from(ctx, &own) {
            if drawn.rect.grow(1.0).intersection_area(&line.bbox) >= 0.95 * line.bbox.area() {
                drawn.words.extend(&line.words);
            }
        }
        drawn.words.sort_unstable();
    }
    out
}

/// The chart with the lines that its table and its axes leave out.
pub(super) fn noted(ctx: &Ctx, drawn: &Drawn) -> Chart {
    let mut chart = ctx.page.charts[drawn.chart].clone();
    let mut shown: Vec<u32> = drawn.title.clone();
    for row in chart.table() {
        for cell in row {
            shown.extend(cell.words);
        }
    }
    for axis in &chart.axes {
        shown.extend(&axis.words);
        shown.extend(axis.title.iter().flat_map(|t| &t.words));
    }
    let rest: Vec<u32> = drawn
        .words
        .iter()
        .copied()
        .filter(|w| !shown.contains(w))
        .collect();
    chart.notes = lines_from(ctx, &rest)
        .iter()
        .map(|line| Label {
            text: figure_text(ctx, &line.words).text,
            words: line.words.clone(),
        })
        .collect();
    chart
}

/// Whether the title of the chart stands in one of these elements.
pub(super) fn headed<'a>(chart: &Chart, before: impl Iterator<Item = &'a Element>) -> bool {
    chart.title.as_ref().is_none_or(|title| {
        let title = key(&title.text);
        before.into_iter().any(|e| key(&e.text).contains(&title))
    })
}

/// Letters and digits only, for comparing a title with a printed line.
fn key(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether an element is the printed title of the chart after it.
pub(super) fn titles(element: &Element, next: Option<&Element>) -> bool {
    element.role == Role::Caption
        && next
            .and_then(|e| e.chart.as_ref())
            .and_then(|c| c.title.as_ref())
            .is_some_and(|t| key(&t.text) == key(&element.text))
}
