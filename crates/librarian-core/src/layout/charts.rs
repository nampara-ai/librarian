//! Charts that were read from the drawing of a page. A chart takes its words
//! before tables and paragraphs are looked for, so that the numbers of an axis
//! are not mistaken for a column.
//! Tables that are certain without them come first: no chart takes their words.
use super::blocks::figure_text;
use super::text::{Ctx, lines_from};
use super::{Element, PageInput, Rect, Role};
use librarian_charts::{Chart, Label};

/// A table that is known before a drawing is read.
struct Known {
    bbox: Rect,
    cells: Vec<Vec<u32>>,
    /// The author declared it.
    declared: bool,
}

/// The tables that the author declared, and the drawn grids with text in most
/// of their cells.
fn known(page: &PageInput) -> Vec<Known> {
    let declared = super::tags::tables(page).into_iter().map(|region| Known {
        bbox: region.bbox,
        cells: region
            .table
            .iter()
            .flat_map(|shape| shape.cells.iter().map(|cell| cell.words.clone()))
            .collect(),
        declared: true,
    });
    let drawn = super::lattice::grids(page, &[])
        .into_iter()
        .filter(|grid| !grid.rows_only && grid.rows > 1 && grid.cols > 1)
        .map(|grid| Known {
            bbox: grid.bbox,
            cells: grid
                .cells
                .iter()
                .map(|cell| {
                    (0..page.words.len() as u32)
                        .filter(|&id| {
                            let word = &page.words[id as usize];
                            page.readable(word, false) && cell.rect.contains_center(&word.bbox)
                        })
                        .collect()
                })
                .collect(),
            declared: false,
        })
        .filter(|table| {
            let filled = table.cells.iter().filter(|cell| !cell.is_empty()).count();
            filled > 3 && 2 * filled > table.cells.len()
        });
    declared.chain(drawn).collect()
}

impl Known {
    /// Whether the chart is made of parts of this table. A drawn grid may also
    /// arrange the page and hold the whole chart in one of its cells, or be the
    /// bars and lines of the chart: marks of many sizes that agree with an axis
    /// or a number are no cells.
    fn robbed(&self, chart: &Chart) -> bool {
        let shared = |cell: &Vec<u32>| cell.iter().filter(|w| chart.words.contains(w)).count();
        let counts: Vec<usize> = self.cells.iter().map(shared).collect();
        let most = counts.iter().copied().max().unwrap_or(0);
        most > 0 && (self.declared || !chart.proven && 2 * most <= chart.words.len())
    }
}

/// The words and the areas of the known tables from which a chart of the page
/// took something. The charts are then read again without them.
pub fn barred(page: &PageInput) -> Option<(Vec<bool>, Vec<Rect>)> {
    if page.charts.is_empty() {
        return None;
    }
    let mut words = vec![false; page.words.len()];
    let mut areas = Vec::new();
    for table in known(page) {
        if page.charts.iter().any(|chart| table.robbed(chart)) {
            for &id in table.cells.iter().flatten() {
                words[id as usize] = true;
            }
            areas.push(table.bbox);
        }
    }
    (!areas.is_empty()).then_some((words, areas))
}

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
    let tables = if out.is_empty() {
        Vec::new()
    } else {
        known(ctx.page)
    };
    // Remarks printed inside a drawing belong to it, unless their line goes on
    // outside or a table holds them.
    for drawn in &mut out {
        let chart = &ctx.page.charts[drawn.chart];
        let foreign: Vec<u32> = tables
            .iter()
            .filter(|t| t.declared || !t.cells.iter().flatten().any(|w| chart.words.contains(w)))
            .flat_map(|t| t.cells.iter().flatten().copied())
            .collect();
        let inside: Vec<u32> = (0..ctx.page.words.len() as u32)
            .filter(|&id| drawn.rect.contains_center(&ctx.word(id).bbox) && !foreign.contains(&id))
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
