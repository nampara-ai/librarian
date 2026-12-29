//! Table construction: cells from a drawn grid, or rows and columns from
//! aligned text when no grid was drawn.
pub(super) mod annotated;
pub(super) mod bounds;
pub(super) mod columns;
pub(super) mod continuation;
pub(super) mod framed;
pub(super) mod grouped;
mod headings;
pub(super) mod ledger;
pub mod open;
pub(super) mod packed;
pub(super) mod paint;
pub(super) mod paired_rows;
mod panels;
pub(super) mod periods;
pub(super) mod printed_groups;
pub(crate) mod refine;
pub(super) mod resumed;
pub(super) mod schedules;
pub(super) mod sections;
mod series;
pub(in crate::layout) use series::field as numeric_field;
pub(super) mod shaped;
mod siblings;
pub(super) mod spans;
pub(super) mod tail;
pub(super) mod tiers;
mod tracks;
pub(super) mod underlined;
pub(super) mod widen;
use super::geom::{cluster, median, merge_intervals, quantile, union_all};
use super::lattice::Grid;
use super::text::{Ctx, Line, lines_from, word_size};
use super::{Element, Rect, Role};

#[derive(Debug, Clone)]
pub(crate) struct TableCell {
    pub row: u32,
    pub col: u32,
    pub rowspan: u32,
    pub colspan: u32,
    pub header: bool,
    pub words: Vec<u32>,
    pub rect: Rect,
}

#[derive(Debug, Clone)]
pub(crate) struct TableNode {
    pub bbox: Rect,
    pub rows: u32,
    pub cols: u32,
    pub cells: Vec<TableCell>,
    /// Cell boundaries come from lines drawn in the file.
    pub ruled: bool,
    pub modelled: bool,
    pub confidence: f32,
}

/// Printed absence codes can occupy a measurement lane. A row of
/// such entries is still data even if none of its cells contain digits.
pub(super) fn missing_measurement(text: &str) -> bool {
    ["NA", "N/A", "N.A."]
        .iter()
        .any(|code| text.eq_ignore_ascii_case(code))
}

impl TableNode {
    pub(crate) fn numeric(&self, ctx: &Ctx) -> bool {
        let text = |cell: &TableCell| -> String {
            cell.words
                .iter()
                .map(|id| ctx.word(*id).text.as_str())
                .collect()
        };
        mostly_figures(
            self.rows,
            self.cells.iter().map(|c| (c.row, c.col, text(c))),
        )
    }

    pub(crate) fn filled(&self) -> bool {
        let busy = (0..self.rows)
            .filter(|row| {
                self.cells
                    .iter()
                    .filter(|c| c.row == *row && !c.words.is_empty())
                    .count()
                    >= 2
            })
            .count();
        self.rows >= 3 && self.cols >= 2 && busy * 2 >= self.rows as usize
    }

    pub fn words(&self) -> impl Iterator<Item = u32> + '_ {
        self.cells.iter().flat_map(|c| c.words.iter().copied())
    }
}

fn mostly_figures(rows: u32, cells: impl Iterator<Item = (u32, u32, String)>) -> bool {
    let (mut figures, mut all, mut labels) = (0usize, 0usize, 0usize);
    for (_, col, text) in cells.filter(|(row, _, text)| *row > 0 && !text.trim().is_empty()) {
        let digits = text.chars().filter(char::is_ascii_digit).count();
        let letters = text.chars().filter(|c| c.is_alphabetic()).count();
        all += 1;
        let figure = digits >= 2 * letters;
        figures += usize::from(figure);
        labels += usize::from(figure && col == 0);
    }
    rows >= 3 && figures * 2 >= all && figures > labels
}

impl Element {
    pub fn tabulates_figures(&self) -> bool {
        self.role == Role::Table
            && mostly_figures(
                self.rows,
                self.cells.iter().map(|c| (c.row, c.col, c.text.clone())),
            )
    }
}

fn inside_grid(ctx: &Ctx, grid: &Grid, available: &[bool]) -> Option<Vec<u32>> {
    let area = grid.bbox.grow(1.5);
    let inside: Vec<u32> = (0..ctx.page.words.len() as u32)
        .filter(|id| available[*id as usize] && area.contains_center(&ctx.word(*id).bbox))
        .collect();
    if inside.len() < 2 {
        return None;
    }
    Some(inside)
}

/// Index each word once, even when many cells span the same rows.
/// Keep the direct scan for small tables or unusable row geometry.
fn ruled_homes(ctx: &Ctx, grid: &Grid, inside: &[u32]) -> Option<Vec<Option<usize>>> {
    let edges = &grid.row_edges;
    if grid.cells.len() < 32 || inside.len() < 8 || edges.len() < 2 || !edges.is_sorted() {
        return None;
    }
    let mut rows = vec![Vec::new(); edges.len() - 1];
    // Interior cuts put the outer margins in the first and last rows.
    let cuts = &edges[1..rows.len()];
    for (pos, &id) in inside.iter().enumerate() {
        let bbox = ctx.word(id).bbox;
        let (x, y) = (bbox.cx(), bbox.cy());
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        let row = cuts.partition_point(|&edge| edge <= y);
        rows[row].push((x, pos));
    }
    for row in &mut rows {
        row.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    }

    let mut homes = vec![None; inside.len()];
    for (index, cell) in grid.cells.iter().enumerate() {
        let rect = cell.rect.grow(0.5);
        let area = cell.rect.area();
        // Use the exact expanded interval. Centers on a cut belong to
        // the lower row, including a bottom edge that lands on that cut.
        let first = cuts.partition_point(|&edge| edge <= rect.y);
        let last = cuts.partition_point(|&edge| edge <= rect.bottom());
        for row in rows.get(first..=last)? {
            let left = row.partition_point(|&(x, _)| x < rect.x);
            for &(x, pos) in &row[left..] {
                if x > rect.right() {
                    break;
                }
                // As in min_by, the first cell wins an equal-area tie.
                if rect.contains_center(&ctx.word(inside[pos]).bbox)
                    && homes[pos].is_none_or(|old: usize| {
                        area.total_cmp(&grid.cells[old].rect.area()).is_lt()
                    })
                {
                    homes[pos] = Some(index);
                }
            }
        }
    }
    Some(homes)
}

fn ruled(ctx: &Ctx, grid: &Grid, available: &[bool], inside: Vec<u32>) -> Option<TableNode> {
    let area = grid.bbox.grow(1.5);
    let homes = ruled_homes(ctx, grid, &inside);
    let mut cells: Vec<TableCell> = grid
        .cells
        .iter()
        .map(|c| TableCell {
            row: c.row,
            col: c.col,
            rowspan: c.rowspan,
            colspan: c.colspan,
            header: false,
            words: Vec::new(),
            rect: c.rect,
        })
        .collect();
    for (pos, id) in inside.into_iter().enumerate() {
        let bbox = ctx.word(id).bbox;
        let home = match &homes {
            Some(homes) => homes[pos],
            None => (0..cells.len())
                .filter(|&i| cells[i].rect.grow(0.5).contains_center(&bbox))
                .min_by(|&a, &b| cells[a].rect.area().total_cmp(&cells[b].rect.area())),
        };
        if let Some(index) = home {
            cells[index].words.push(id);
        } else if let Some(cell) = cells.iter_mut().min_by(|a, b| {
            let distance = |c: &TableCell| (c.rect.cx() - bbox.cx()).hypot(c.rect.cy() - bbox.cy());
            distance(a).total_cmp(&distance(b))
        }) {
            cell.words.push(id);
        }
    }
    // Row labels are often printed just outside the drawn grid. When most
    // rows have text standing directly to the left, it is the first column.
    let edges = &grid.row_edges;
    let track =
        |y: f32| (0..edges.len().saturating_sub(1)).find(|r| y >= edges[*r] && y <= edges[*r + 1]);
    let reach = grid.bbox.x - 0.45 * grid.bbox.w;
    let mut labels: std::collections::BTreeMap<usize, Vec<u32>> = std::collections::BTreeMap::new();
    for id in 0..ctx.page.words.len() as u32 {
        let word = ctx.word(id);
        if !available[id as usize] || word.rotated {
            continue;
        }
        let bbox = word.bbox;
        if !area.contains_center(&bbox)
            && bbox.right() <= grid.bbox.x + 1.0
            && bbox.x >= reach
            && let Some(row) = track(bbox.cy())
        {
            labels.entry(row).or_default().push(id);
        }
    }
    let content_rows: std::collections::BTreeSet<u32> = cells
        .iter()
        .filter(|c| !c.words.is_empty())
        .map(|c| c.row)
        .collect();
    let labelled = labels
        .keys()
        .filter(|r| content_rows.contains(&(**r as u32)))
        .count();
    // Labels are short: a word or a few per row. Prose from a neighbouring
    // column that merely stands beside the grid is not a label column.
    let short = labels.values().all(|words| {
        words.len() <= 5
            && words
                .iter()
                .map(|id| ctx.word(*id).text.chars().count())
                .sum::<usize>()
                <= 40
    });
    // Nor is the end of a line that began further to the left.
    let severed = (0..ctx.page.words.len() as u32).any(|id| {
        let word = ctx.word(id);
        let bbox = word.bbox;
        available[id as usize]
            && !word.rotated
            && bbox.x < reach
            && track(bbox.cy())
                .and_then(|row| labels.get(&row))
                .is_some_and(|words| {
                    let first = words.iter().map(|id| ctx.word(*id).bbox.x);
                    let gap = first.fold(f32::MAX, f32::min) - bbox.right();
                    gap.abs() < 0.6 * word_size(word)
                })
    });
    let mut extra_left = None;
    if short && !severed && labelled >= 2 && labelled * 5 >= content_rows.len() * 3 {
        for cell in &mut cells {
            cell.col += 1;
        }
        let left = labels
            .values()
            .flatten()
            .map(|id| ctx.word(*id).bbox.x)
            .fold(grid.bbox.x, f32::min);
        for (row, edges) in grid.row_edges.windows(2).enumerate() {
            let words = labels.remove(&row).unwrap_or_default();
            let rect = if words.is_empty() {
                Rect::from_edges(left, edges[0], grid.bbox.x, edges[1])
            } else {
                union_all(words.iter().map(|id| ctx.word(*id).bbox))
            };
            cells.push(TableCell {
                row: row as u32,
                col: 0,
                rowspan: 1,
                colspan: 1,
                header: false,
                words,
                rect,
            });
        }
        cells.sort_by_key(|c| (c.row, c.col));
        extra_left = Some(left);
    }
    let filled = cells.iter().filter(|c| !c.words.is_empty()).count();
    // One framed block of text is a callout, not a table.
    if filled < 2 || cells.len() < 2 {
        return None;
    }
    // Nor is a box with one line through it, such as the frame of a letterhead.
    if grid.cols == 1 && extra_left.is_none() && cells.len() == 2 {
        return None;
    }
    // A grid whose text sits in very few cells is chart scaffolding, unless
    // that text names the rows or the columns: then it is a sheet to fill in.
    if cells.len() >= 12 && filled * 5 < cells.len() {
        let named = |of: fn(&TableCell) -> u32, all: u32| {
            (0..all).any(|line| {
                let own: Vec<&TableCell> = cells.iter().filter(|c| of(c) == line).collect();
                let named = own.iter().filter(|c| !c.words.is_empty()).count();
                own.len() >= 3 && 5 * named >= 4 * own.len()
            })
        };
        if grid.ambiguous || !(named(|c| c.row, grid.rows) || named(|c| c.col, grid.cols)) {
            return None;
        }
    }
    Some(TableNode {
        bbox: match extra_left {
            Some(left) => {
                Rect::from_edges(left, grid.bbox.y, grid.bbox.right(), grid.bbox.bottom())
            }
            None => grid.bbox,
        },
        rows: grid.rows,
        cols: grid.cols + u32::from(extra_left.is_some()),
        cells,
        ruled: true,
        modelled: false,
        confidence: if grid.ambiguous { 0.55 } else { 0.95 },
    })
}

/// Fill a drawn grid with the words that lie inside its cells.
pub(crate) fn from_grid(ctx: &Ctx, grid: &Grid, available: &[bool]) -> Option<TableNode> {
    let inside = inside_grid(ctx, grid, available)?;
    if grid.rows_only {
        return from_row_bands(ctx, grid, &inside);
    }
    let mut table = ruled(ctx, grid, available, inside)?;
    let columns = refine::columns_of(&table);
    refine::unspan(ctx, &mut table, &columns);
    refine::unstack(ctx, &mut table);
    drop_empty_tracks(&mut table);
    refine::join_signs(ctx, &mut table);
    if table.cols == 1 {
        let words: Vec<u32> = table.cells.iter().flat_map(|c| c.words.clone()).collect();
        if written_across(lines_from(ctx, &words).iter(), table.bbox.w) {
            return None;
        }
    }
    if let Some(records) = tracks::read(ctx, &table) {
        return Some(records);
    }
    expand_data_bands(ctx, &mut table);
    if let Some(series) = panels::read(ctx, &table) {
        return Some(series);
    }
    drop_unheld_columns(&mut table);
    mark_header(ctx, &mut table);
    Some(table)
}

/// Prefer independent evidence for records over a field inferred from whitespace.
/// The record readers need the original spans, before generic cell splitting.
/// Never promote an ordinary grid just because it contains some numbers.
pub(super) fn measured(ctx: &Ctx, grid: &Grid, available: &[bool]) -> Option<TableNode> {
    if grid.ambiguous || grid.rows_only && grid.rows < 2 {
        return None;
    }
    if !grid.rows_only && grid.cols < 3 {
        return None;
    }
    let inside = inside_grid(ctx, grid, available)?;
    if grid.rows_only {
        let bands: Vec<_> = words_by_band(ctx, &grid.row_edges, &inside)
            .iter()
            .map(|words| lines_from(ctx, words))
            .collect();
        return series::read(ctx, grid, &bands);
    }
    let mut table = ruled(ctx, grid, available, inside)?;
    if let Some(grouped) = siblings::read(ctx, grid, &table) {
        return Some(grouped);
    }
    drop_empty_tracks(&mut table);
    if let Some(records) = tracks::read(ctx, &table) {
        return Some(records);
    }
    expand_data_bands(ctx, &mut table);
    if let Some(panels) = panels::read(ctx, &table) {
        return Some(panels);
    }
    if let Some(mut body) = paint::records(ctx, &table, available)
        && grouped::join(ctx, &mut table, &mut body, true)
    {
        return Some(table);
    }
    grouped::attach_aligned(ctx, &mut table, available).then_some(table)
}

/// Some statistical tables rule the header and the column borders, but leave
/// all records in a single tall band. Keep the drawn columns, and split that
/// band only when numeric entries and a second column share repeated baselines.
fn expand_data_bands(ctx: &Ctx, table: &mut TableNode) {
    let mut rows = vec![Vec::new(); table.rows as usize];
    let mut spanning = vec![false; rows.len()];
    for cell in std::mem::take(&mut table.cells) {
        if cell.rowspan > 1 {
            spanning[cell.row as usize..(cell.row + cell.rowspan) as usize].fill(true);
        }
        rows[cell.row as usize].push(cell);
    }
    let mut next = 0;
    for (old, cells) in rows.into_iter().enumerate() {
        let expanded =
            if !spanning[old] && cells.len() >= 2 && cells.iter().any(|c| c.words.len() >= 3) {
                split_data_band(ctx, &cells, next, &mut table.confidence)
            } else {
                None
            };
        if let Some((count, cells)) = expanded {
            next += count;
            table.cells.extend(cells);
        } else {
            table.cells.extend(cells.into_iter().map(|mut c| {
                c.row = next;
                c
            }));
            next += 1;
        }
    }
    table.rows = next;
    table.cells.sort_by_key(|cell| (cell.row, cell.col));
}

/// A drawn row whose cells all hold the same number of lines on common
/// baselines, the last one an amount on each, prints several rows.
fn priced_lines(
    ctx: &Ctx,
    cells: &[TableCell],
    columns: &[Vec<Line>],
    first_row: u32,
) -> Option<(u32, Vec<TableCell>)> {
    let last = columns.last()?;
    let whole = last.len() >= 2
        && last.iter().all(|line| refine::sum(ctx, &line.words))
        && columns[0]
            .iter()
            .all(|line| refine::lettered(ctx, &line.words))
        && columns.iter().all(|lines| {
            lines.len() == last.len()
                && lines.iter().zip(last).all(|(a, b)| {
                    (a.baseline - b.baseline).abs() <= 0.25 * a.size.max(b.size).max(1.0)
                })
        });
    if !whole {
        return None;
    }
    let mut divided = Vec::new();
    for (cell, lines) in cells.iter().zip(columns) {
        for (at, line) in lines.iter().enumerate() {
            let top = if at == 0 { cell.rect.y } else { line.bbox.y };
            let bottom = lines.get(at + 1).map_or(cell.rect.bottom(), |l| l.bbox.y);
            divided.push(TableCell {
                row: first_row + at as u32,
                words: line.words.clone(),
                rect: Rect::from_edges(cell.rect.x, top, cell.rect.right(), bottom),
                ..cell.clone()
            });
        }
    }
    Some((last.len() as u32, divided))
}

fn split_data_band(
    ctx: &Ctx,
    cells: &[TableCell],
    first_row: u32,
    confidence: &mut f32,
) -> Option<(u32, Vec<TableCell>)> {
    let columns: Vec<_> = cells.iter().map(|c| lines_from(ctx, &c.words)).collect();
    if let Some(rows) = priced_lines(ctx, cells, &columns, first_row) {
        return Some(rows);
    }
    let numeric = |line: &Line| {
        let chars = line.words.iter().flat_map(|&id| ctx.word(id).text.chars());
        chars.clone().any(|c| c.is_numeric()) && !chars.clone().any(char::is_alphabetic)
    };
    let (labels, amounts) = columns.split_first()?;
    let track = columns
        .iter()
        .filter(|col| {
            col.len() >= 3 && col.iter().filter(|line| numeric(line)).count() * 5 >= col.len() * 4
        })
        .max_by_key(|col| col.len());
    // A section header above complete tracks with dotted leaders is
    // intentionally empty on the numeric side. Preserve that interpretation.
    let leads = |line: &Line| {
        line.words
            .iter()
            .any(|&i| ctx.word(i).text.contains("...") || ctx.word(i).text.contains("…"))
    };
    let sectional = track.is_some_and(|anchors| {
        labels.len() > anchors.len()
            && labels.iter().filter(|line| leads(line)).count() == anchors.len()
            && labels.iter().filter(|line| !leads(line)).all(|l| {
                l.words.len() <= 6
                    && l.words
                        .iter()
                        .all(|&i| !ctx.word(i).text.chars().any(char::is_numeric))
            })
            && columns
                .iter()
                .skip(1)
                .filter(|col| col.len() == anchors.len() && col.iter().all(numeric))
                .count()
                >= 2
            && labels
                .iter()
                .filter(|line| leads(line))
                .zip(anchors)
                .all(|(l, a)| (a.baseline - l.baseline).abs() <= 0.4 * l.size.max(a.size).max(1.))
    });
    // Debit and credit can alternate. Then even the longest numeric column
    // misses records. Keep the drawn columns and try compact row labels as
    // anchors. Every label must have an aligned amount, checked below.
    let sparse = !sectional
        && first_row > 0
        && labels.len() >= 4
        && cells.iter().all(|cell| cell.colspan == 1)
        && labels.iter().all(|line| {
            line.tokens <= 5
                && line.chars <= 48
                && line
                    .words
                    .iter()
                    .any(|&id| ctx.word(id).text.chars().any(char::is_alphabetic))
        })
        && labels.windows(2).all(|w| w[0].bbox.bottom() <= w[1].bbox.y)
        && amounts.iter().filter(|col| col.len() >= 2).count() >= 2
        && amounts
            .iter()
            .all(|col| col.len() < labels.len() && col.iter().all(numeric));
    let anchors = if sparse { labels } else { track? };
    // Each anchored value must be on its own visual line. A heading with
    // stacked units, or a long wrapped description next to one value, does
    // not establish rows. A competing track of repeated entries merits review.
    let major = columns
        .iter()
        .filter(|c| c.len() * 5 >= anchors.len() * 4)
        .count();
    if !sparse && major < 2 {
        return None;
    }
    // With just one numeric track, a second column needs to resemble labels,
    // not a paragraph wrapped to the same line pitch.
    let compact_tracks = columns
        .iter()
        .filter(|col| {
            col.len() * 5 >= anchors.len() * 4
                && col
                    .iter()
                    .filter(|line| numeric(line) || (line.tokens <= 5 && line.chars <= 48))
                    .count()
                    * 5
                    >= col.len() * 4
        })
        .count();
    if !sparse && compact_tracks < 2 {
        *confidence = confidence.min(0.55);
        return None;
    }
    let anchors = if sectional { labels } else { anchors };
    // Bound the materialized cells on unusually sparse or pathological input.
    let words: usize = cells.iter().map(|c| c.words.len()).sum();
    if cells.len().saturating_mul(anchors.len()) > 4 * (words + cells.len()) {
        *confidence = confidence.min(0.55);
        return None;
    }
    let mut bands = Vec::with_capacity(columns.len());
    let mut aligned = true;
    for col in &columns {
        let mut rows = vec![Vec::new(); anchors.len()];
        for line in col {
            let near = anchors.partition_point(|a| a.baseline < line.baseline);
            let home = [near.saturating_sub(1), near.min(anchors.len() - 1)]
                .into_iter()
                .min_by(|&a, &b| {
                    (anchors[a].baseline - line.baseline)
                        .abs()
                        .total_cmp(&(anchors[b].baseline - line.baseline).abs())
                })?;
            if (sparse && !rows[home].is_empty())
                || (anchors[home].baseline - line.baseline).abs()
                    > 0.4 * line.size.max(anchors[home].size).max(1.)
            {
                aligned = false;
            }
            rows[home].extend_from_slice(&line.words);
        }
        bands.push(rows);
    }
    // A numerical sequence alongside several wrapped paragraphs is ambiguous.
    // Leave its word group intact and expose the uncertainty to the reader.
    if !aligned
        || sparse && (0..anchors.len()).any(|i| bands[1..].iter().all(|col| col[i].is_empty()))
        || !sparse
            && !sectional
            && bands
                .iter()
                .filter(|col| col.iter().filter(|r| !r.is_empty()).count() * 5 >= anchors.len() * 4)
                .count()
                < 2
    {
        *confidence = confidence.min(0.55);
        return None;
    }
    let mut cuts: Vec<f32> = anchors
        .windows(2)
        .map(|pair| (pair[0].bbox.bottom() + pair[1].bbox.y) / 2.)
        .collect();
    if cuts.windows(2).any(|c| c[0] >= c[1]) {
        *confidence = confidence.min(0.55);
        return None;
    }
    cuts.push(
        cells
            .iter()
            .map(|c| c.rect.bottom())
            .fold(f32::MIN, f32::max),
    );
    let band_top = cells.iter().map(|c| c.rect.y).fold(f32::MAX, f32::min);
    let mut divided = Vec::new();
    for (cell, tracks) in cells.iter().zip(bands) {
        let mut top = band_top;
        for (i, words) in tracks.into_iter().enumerate() {
            let bottom = cuts[i];
            divided.push(TableCell {
                row: first_row + i as u32,
                col: cell.col,
                rowspan: 1,
                colspan: cell.colspan,
                header: false,
                words,
                rect: Rect::from_edges(cell.rect.x, top, cell.rect.right(), bottom),
            });
            top = bottom;
        }
    }
    Some((anchors.len() as u32, divided))
}

/// Remove rows and columns in which no cell starts with content, renumbering
/// the rest. Drawn double borders and spacer tracks otherwise become empty cells.
/// A column that no cell fills alone comes from borders that do not meet from one
/// row to the next. Every cell over it covers a neighbour too, so it can go
/// without two cells meeting. The narrowest goes first.
fn drop_unheld_columns(table: &mut TableNode) {
    while table.cols > 2 {
        let edge = |at: u32| {
            table.cells.iter().find_map(|c| {
                (c.col == at)
                    .then_some(c.rect.x)
                    .or((c.col + c.colspan == at).then(|| c.rect.right()))
            })
        };
        let width = |col: &u32| Some(edge(col + 1)? - edge(*col)?);
        let held = |col: u32| table.cells.iter().any(|c| c.colspan == 1 && c.col == col);
        let Some(col) = (0..table.cols).filter(|col| !held(*col)).min_by(|a, b| {
            let width = |col| width(col).unwrap_or(f32::MAX);
            width(a).total_cmp(&width(b))
        }) else {
            return;
        };
        for cell in &mut table.cells {
            if cell.col > col {
                cell.col -= 1;
            } else if cell.col + cell.colspan > col {
                cell.colspan -= 1;
            }
        }
        table.cols -= 1;
    }
}

fn drop_empty_tracks(table: &mut TableNode) {
    let (rows, cols) = (table.rows as usize, table.cols as usize);
    let mut row_used = vec![false; rows];
    let mut col_used = vec![false; cols];
    for cell in table.cells.iter().filter(|c| !c.words.is_empty()) {
        for r in cell.row..cell.row + cell.rowspan {
            if let Some(slot) = row_used.get_mut(r as usize) {
                *slot = true;
            }
        }
        for c in cell.col..cell.col + cell.colspan {
            if let Some(slot) = col_used.get_mut(c as usize) {
                *slot = true;
            }
        }
    }
    if table.modelled {
        let mut held = vec![false; cols];
        let filled = || table.cells.iter().filter(|c| !c.words.is_empty());
        for cell in filled().filter(|c| c.colspan == 1) {
            held[cell.col as usize] = true;
        }
        for cell in filled().filter(|c| c.colspan > 1) {
            let span = cell.col as usize..((cell.col + cell.colspan) as usize).min(cols);
            if !held[span.clone()].contains(&true) {
                held[span.start] = true;
            }
        }
        col_used = held;
    }
    let renumber = |used: &[bool]| -> Vec<u32> {
        let mut next = 0;
        used.iter()
            .map(|u| {
                let index = next;
                if *u {
                    next += 1;
                }
                index
            })
            .collect()
    };
    let (row_map, col_map) = (renumber(&row_used), renumber(&col_used));
    let count = |used: &[bool], from: u32, span: u32| -> u32 {
        (from..from + span)
            .filter(|i| used.get(*i as usize).copied().unwrap_or(false))
            .count() as u32
    };
    table.cells.retain(|c| {
        count(&row_used, c.row, c.rowspan) > 0 && count(&col_used, c.col, c.colspan) > 0
    });
    for cell in &mut table.cells {
        let (rowspan, colspan) = (
            count(&row_used, cell.row, cell.rowspan),
            count(&col_used, cell.col, cell.colspan),
        );
        let first_row = (cell.row..cell.row + cell.rowspan)
            .find(|r| row_used[*r as usize])
            .unwrap_or(cell.row);
        let first_col = (cell.col..cell.col + cell.colspan)
            .find(|c| col_used[*c as usize])
            .unwrap_or(cell.col);
        cell.row = row_map[first_row as usize];
        cell.col = col_map[first_col as usize];
        cell.rowspan = rowspan;
        cell.colspan = colspan;
    }
    table.rows = row_used.iter().filter(|u| **u).count() as u32;
    table.cols = col_used.iter().filter(|u| **u).count() as u32;
    table.cells.sort_by_key(|c| (c.row, c.col));
}

fn mark_header(ctx: &Ctx, table: &mut TableNode) {
    // A second band with an empty label cell and parenthesized unit labels
    // qualifies the column names above it, even when it has its own ruling.
    let second: Vec<_> = table.cells.iter().filter(|c| c.row == 1).collect();
    let units = table.rows >= 3
        && second.iter().any(|c| c.col == 0 && c.words.is_empty())
        && second.iter().filter(|c| !c.words.is_empty()).count() >= 2
        && second.iter().all(|c| {
            c.words.is_empty()
                || (ctx.word(c.words[0]).text.starts_with(['(', '['])
                    && ctx
                        .word(*c.words.last().unwrap())
                        .text
                        .ends_with([')', ']']))
        })
        && second
            .iter()
            .flat_map(|c| &c.words)
            .any(|&id| ctx.word(id).text.chars().any(char::is_alphabetic));
    // A group heading can span several model or product columns. The band
    // below it supplies the names for those columns when its single-column
    // labels are emphasized together and the following values use body type.
    let bold = |id: &u32| ctx.font(*id).is_some_and(|font| font.bold);
    let grouped_labels = second
        .iter()
        .all(|c| c.colspan == 1 && c.words.iter().all(bold))
        && table
            .cells
            .iter()
            .filter(|c| c.row == 0 && c.colspan > 1 && !c.words.is_empty())
            .any(|group| {
                second
                    .iter()
                    .filter(|c| {
                        c.col >= group.col
                            && c.col < group.col + group.colspan
                            && !c.words.is_empty()
                    })
                    .take(2)
                    .count()
                    == 2
            })
        && table
            .cells
            .iter()
            .filter(|c| c.row == 2 && !c.words.is_empty() && !c.words.iter().any(bold))
            .take(2)
            .count()
            == 2;
    let heading = refine::layered(ctx, table, 1 + u32::from(units || grouped_labels));
    for cell in &mut table.cells {
        cell.header = cell.row < heading;
    }
}

/// Gaps in the horizontal projection of `lines` at least `min` wide.
pub(crate) fn column_gaps(lines: &[Line], min: f32) -> Vec<(f32, f32)> {
    let mut ink: Vec<(f32, f32)> = lines.iter().map(|l| (l.bbox.x, l.bbox.right())).collect();
    ink.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut gaps = Vec::new();
    let mut reach = f32::MIN;
    for (start, end) in ink {
        if reach > f32::MIN && start - reach >= min {
            gaps.push((reach, start));
        }
        reach = reach.max(end);
    }
    gaps
}

/// A grid with horizontal lines only. When the lines separate individual rows
/// the bands are the rows and columns come from the text.
fn written_across<'a>(lines: impl Iterator<Item = &'a Line>, width: f32) -> bool {
    let (mut all, mut full) = (0, 0);
    for line in lines {
        all += 1;
        full += usize::from(line.bbox.w >= 0.7 * width);
    }
    all >= 5 && full * 5 >= all * 2
}

fn words_by_band(ctx: &Ctx, edges: &[f32], inside: &[u32]) -> Vec<Vec<u32>> {
    let bands = edges.len().saturating_sub(1);
    let band_of = |y: f32| -> Option<usize> {
        (0..bands).find(|b| y >= edges[*b] - 0.5 && y <= edges[*b + 1] + 0.5)
    };
    let mut band_words: Vec<Vec<u32>> = vec![Vec::new(); bands];
    for &id in inside {
        if let Some(band) = band_of(ctx.word(id).bbox.cy()) {
            band_words[band].push(id);
        }
    }
    band_words
}

fn from_row_bands(ctx: &Ctx, grid: &Grid, inside: &[u32]) -> Option<TableNode> {
    let edges = &grid.row_edges;
    let bands = edges.len().saturating_sub(1);
    if bands < 2 {
        return framed::framed(ctx, grid, inside);
    }
    let band_words = words_by_band(ctx, edges, inside);
    let used: Vec<usize> = (0..bands).filter(|b| !band_words[*b].is_empty()).collect();
    if used.len() < 2 {
        return None;
    }
    // Rules that frame sections rather than rows leave tall bands full of lines.
    let band_lines: Vec<Vec<Line>> = band_words.iter().map(|w| lines_from(ctx, w)).collect();
    let total_lines: usize = band_lines.iter().map(Vec::len).sum();
    let row_ruled = used.len() >= 3 && used.len() * 5 >= total_lines * 2;
    if !row_ruled {
        return sectioned(ctx, grid, inside, &band_lines);
    }
    let all_lines: Vec<Line> = {
        // Split every band line at wide gaps so cells are separate fragments.
        let mut fragments = Vec::new();
        for line in band_lines.iter().flatten() {
            fragments.extend(split_line(ctx, line, 1.0));
        }
        fragments
    };
    let size = {
        let mut sizes: Vec<f32> = all_lines.iter().map(|l| l.size).collect();
        quantile(&mut sizes, 0.5).max(1.0)
    };
    let gaps = column_gaps(&all_lines, 0.75 * size);
    let cuts: Vec<f32> = gaps.iter().map(|(a, b)| (a + b) / 2.0).collect();
    let cols = cuts.len() + 1;
    if cols == 1 {
        // Rules between paragraphs divide sections; a one-column table has
        // short entries, one or two lines to a row.
        let mut chars: Vec<f32> = all_lines.iter().map(|l| l.chars as f32).collect();
        if band_lines.iter().any(|b| b.len() > 2)
            || median(&mut chars) > 50.0
            || written_across(band_lines.iter().flatten(), grid.bbox.w)
        {
            return None;
        }
    }
    let col_of = |x: f32| cuts.iter().filter(|c| **c < x).count();
    let mut cells: Vec<TableCell> = Vec::new();
    for (row, band) in used.iter().enumerate() {
        let mut per_col: Vec<Vec<u32>> = vec![Vec::new(); cols];
        for &id in &band_words[*band] {
            per_col[col_of(ctx.word(id).bbox.cx())].push(id);
        }
        for (col, words) in per_col.into_iter().enumerate() {
            let rect = if words.is_empty() {
                Rect::default()
            } else {
                union_all(words.iter().map(|id| ctx.word(*id).bbox))
            };
            cells.push(TableCell {
                row: row as u32,
                col: col as u32,
                rowspan: 1,
                colspan: 1,
                header: row == 0,
                words,
                rect,
            });
        }
    }
    if cells.iter().filter(|c| !c.words.is_empty()).count() < 2 {
        return None;
    }
    Some(TableNode {
        bbox: grid.bbox,
        rows: used.len() as u32,
        cols: cols as u32,
        cells,
        ruled: true,
        modelled: false,
        confidence: 0.85,
    })
}

/// Break a line at gaps wider than `em` times its font size.
pub(crate) fn split_line(ctx: &Ctx, line: &Line, em: f32) -> Vec<Line> {
    let mut parts: Vec<Vec<u32>> = Vec::new();
    let mut reach = f32::MIN;
    for &id in &line.words {
        let bbox = ctx.word(id).bbox;
        if parts.is_empty() || bbox.x - reach > em * line.size {
            parts.push(Vec::new());
        }
        if let Some(part) = parts.last_mut() {
            part.push(id);
        }
        reach = reach.max(bbox.right());
    }
    parts
        .into_iter()
        .map(|words| Line::build(ctx, words))
        .collect()
}

/// Build a table from text columns (`strips`, left to right). `rules` are the
/// y positions of horizontal lines drawn inside the table's extent.
pub(crate) fn from_strips(ctx: &Ctx, strips: &[Vec<Line>], rules: &[f32]) -> Option<TableNode> {
    let cols = strips.len();
    let mut sizes: Vec<f32> = strips.iter().flatten().map(|l| l.size).collect();
    if cols < 2 || sizes.is_empty() {
        return None;
    }
    let size = quantile(&mut sizes, 0.5).max(1.0);
    // Row lines: baselines shared across strips.
    let baselines = cluster(
        strips.iter().flatten().map(|l| l.baseline).collect(),
        0.35 * size,
    );
    let row_of = |baseline: f32| -> usize {
        baselines
            .iter()
            .enumerate()
            .min_by(|a, b| {
                (a.1.0 - baseline)
                    .abs()
                    .total_cmp(&(b.1.0 - baseline).abs())
            })
            .map_or(0, |(index, _)| index)
    };
    let count = baselines.len();
    let mut grid: Vec<Vec<Vec<u32>>> = vec![vec![Vec::new(); cols]; count];
    for (col, lines) in strips.iter().enumerate() {
        for line in lines {
            grid[row_of(line.baseline)][col].extend(line.words.iter().copied());
        }
    }
    let filled = |row: &Vec<Vec<u32>>| row.iter().filter(|c| !c.is_empty()).count();
    let pitches: Vec<f32> = baselines.windows(2).map(|w| w[1].0 - w[0].0).collect();
    let tight = {
        let mut sorted = pitches.clone();
        quantile(&mut sorted, 0.15)
    };
    let loose = pitches.iter().copied().fold(0.0, f32::max);
    let bimodal = tight > 0.0 && loose >= 1.3 * tight;
    let first_ratio = grid.iter().filter(|row| !row[0].is_empty()).count() as f32 / count as f32;
    let rule_between = |above: f32, below: f32| {
        rules
            .iter()
            .any(|y| *y > above + 0.5 && *y < below - 0.45 * size)
    };
    let ruled_breaks = (1..count)
        .filter(|r| rule_between(baselines[r - 1].0, baselines[*r].0))
        .count();
    let per_row_rules = ruled_breaks >= 2 && ruled_breaks * 2 >= count - 1;
    // Between two rules, a line with a label and an amount of its own is a row.
    let priced: Vec<bool> = grid
        .iter()
        .map(|row| {
            row.iter().all(|cell| !cell.is_empty())
                && refine::lettered(ctx, &row[0])
                && row.last().is_some_and(|cell| refine::sum(ctx, cell))
        })
        .collect();
    // Merge wrapped lines into the row they continue.
    let mut rows: Vec<Vec<Vec<u32>>> = Vec::new();
    let mut head_filled = 0;
    for (index, row) in grid.into_iter().enumerate() {
        let continues = index > 0 && !rows.is_empty() && {
            let pitch = pitches[index - 1];
            let ruled = rule_between(baselines[index - 1].0, baselines[index].0);
            if per_row_rules {
                !(ruled || priced[index] && priced[index - 1])
            } else {
                let sparse = filled(&row) <= (cols / 2).max(1) && filled(&row) < cols;
                !ruled
                    && pitch <= 1.6 * tight.max(0.1)
                    && ((row[0].is_empty() && first_ratio >= 0.6 && sparse)
                        || (bimodal && pitch <= 1.15 * tight && filled(&row) < head_filled))
            }
        };
        if continues {
            if let Some(last) = rows.last_mut() {
                for (col, words) in row.into_iter().enumerate() {
                    last[col].extend(words);
                }
            }
        } else {
            head_filled = filled(&row);
            rows.push(row);
        }
    }
    if rows.len() < 2 {
        return None;
    }
    let total = rows.len() * cols;
    let mut cells = Vec::with_capacity(total);
    let mut nonempty = 0;
    for (r, row) in rows.into_iter().enumerate() {
        for (c, words) in row.into_iter().enumerate() {
            let rect = if words.is_empty() {
                Rect::default()
            } else {
                nonempty += 1;
                union_all(words.iter().map(|id| ctx.word(*id).bbox))
            };
            cells.push(TableCell {
                row: r as u32,
                col: c as u32,
                rowspan: 1,
                colspan: 1,
                header: r == 0,
                words,
                rect,
            });
        }
    }
    let bbox = union_all(strips.iter().flatten().map(|l| l.bbox));
    let rows_count = cells.last().map_or(0, |c| c.row + 1);
    Some(TableNode {
        bbox,
        rows: rows_count,
        cols: cols as u32,
        cells,
        ruled: false,
        modelled: false,
        confidence: (nonempty as f32 / total.max(1) as f32).clamp(0.3, 0.9),
    })
}

/// Running text: several lines, most of them filling the column.
pub(crate) fn prose_like(lines: &[Line], size: f32) -> bool {
    if lines.len() < 3 {
        return false;
    }
    let mut lefts: Vec<f32> = lines.iter().map(|l| l.bbox.x).collect();
    let mut rights: Vec<f32> = lines.iter().map(|l| l.bbox.right()).collect();
    let width = quantile(&mut rights, 0.9) - quantile(&mut lefts, 0.1);
    if width < 8.0 * size {
        return false;
    }
    let full = lines.iter().filter(|l| l.bbox.w >= 0.8 * width).count();
    let mut chars: Vec<f32> = lines.iter().map(|l| l.chars as f32).collect();
    full * 2 >= lines.len() && median(&mut chars) >= 15.0
}

/// Rules above, below and under the header only (the usual style in papers):
/// columns come from whitespace shared by every line, rows from the text.
fn sectioned(
    ctx: &Ctx,
    grid: &Grid,
    inside: &[u32],
    band_lines: &[Vec<Line>],
) -> Option<TableNode> {
    if let Some(table) = series::read(ctx, grid, band_lines) {
        return Some(table);
    }
    let lines: Vec<&Line> = band_lines.iter().flatten().collect();
    if lines.len() < 2 || lines.len() > 90 {
        return None;
    }
    let mut sizes: Vec<f32> = lines.iter().map(|l| l.size).collect();
    let size = median(&mut sizes).max(1.0);
    let min = 0.75 * size;
    // Gaps free in nearly every line. A few lines may cross a gap: header
    // cells that span several columns.
    let gutters_of = |selected: &[&Line]| -> Vec<(f32, f32)> {
        let mut edges: Vec<(f32, i32)> = Vec::new();
        for line in selected {
            let ink = merge_intervals(
                line.words
                    .iter()
                    .map(|id| {
                        let b = ctx.word(*id).bbox;
                        (b.x, b.right())
                    })
                    .collect(),
                0.25 * size,
            );
            for (start, end) in ink {
                edges.push((start, 1));
                edges.push((end, -1));
            }
        }
        edges.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        let allowed = if selected.len() >= 6 {
            (selected.len() / 8).max(1) as i32
        } else {
            0
        };
        let ink_left = selected.iter().map(|l| l.bbox.x).fold(f32::MAX, f32::min);
        let ink_right = selected
            .iter()
            .map(|l| l.bbox.right())
            .fold(f32::MIN, f32::max);
        let mut gaps = Vec::new();
        let (mut depth, mut open) = (0i32, None::<f32>);
        for (x, delta) in edges {
            let before = depth;
            depth += delta;
            if before > allowed && depth <= allowed {
                open = Some(x);
            } else if before <= allowed
                && depth > allowed
                && let Some(start) = open.take()
                && x - start >= min
                && start > ink_left
                && x < ink_right
            {
                gaps.push((start, x));
            }
        }
        gaps
    };
    let mut gutters = gutters_of(&lines);
    if gutters.is_empty() && band_lines.len() >= 2 {
        // Header cells that span several columns close the gutters; the body
        // alone still shows them.
        let body: Vec<&Line> = band_lines
            .iter()
            .skip_while(|b| b.is_empty())
            .skip(1)
            .flatten()
            .collect();
        if body.len() >= 2 {
            gutters = gutters_of(&body);
        }
    }
    let rule_ys: Vec<f32> = grid.row_edges.clone();
    if gutters.is_empty() {
        // A one-column table: a short header band, then short rows.
        let header = band_lines.iter().find(|b| !b.is_empty())?;
        let mut chars: Vec<f32> = lines.iter().map(|l| l.chars as f32).collect();
        let owned: Vec<Line> = lines.iter().map(|l| (*l).clone()).collect();
        if grid.row_edges.len() < 3
            || header.len() > 2
            || median(&mut chars) > 50.0
            || prose_like(&owned, size)
        {
            return None;
        }
        let cells: Vec<TableCell> = lines
            .iter()
            .enumerate()
            .map(|(row, line)| TableCell {
                row: row as u32,
                col: 0,
                rowspan: 1,
                colspan: 1,
                header: row < header.len(),
                words: line.words.clone(),
                rect: line.bbox,
            })
            .collect();
        return Some(TableNode {
            bbox: grid.bbox,
            rows: cells.len() as u32,
            cols: 1,
            cells,
            ruled: true,
            modelled: false,
            confidence: 0.8,
        });
    }
    let cuts: Vec<f32> = gutters.iter().map(|g| (g.0 + g.1) / 2.0).collect();
    let mut strip_words: Vec<Vec<u32>> = vec![Vec::new(); cuts.len() + 1];
    for &id in inside {
        let x = ctx.word(id).bbox.cx();
        strip_words[cuts.iter().filter(|c| **c < x).count()].push(id);
    }
    let strips: Vec<Vec<Line>> = strip_words.iter().map(|w| lines_from(ctx, w)).collect();
    // Rules that merely frame a page of running text are not a table.
    if strips.iter().any(|s| s.len() >= 8 && prose_like(s, size)) {
        return None;
    }
    let mut table = from_strips(ctx, &strips, &rule_ys)?;
    table.bbox = grid.bbox;
    table.ruled = true;
    table.confidence = table.confidence.max(0.8);
    Some(table)
}

#[cfg(test)]
mod sparse_band_tests {
    use super::*;
    use crate::layout::{PageInput, Word, text::DocStats};

    fn ledger(amounts: &[(u32, f32)]) -> Option<Vec<TableCell>> {
        band(["Elm", "Fir", "Pine", "Beech"], amounts)
    }

    fn band(labels: [&str; 4], amounts: &[(u32, f32)]) -> Option<Vec<TableCell>> {
        let mut page = PageInput::default();
        let mut cells: Vec<TableCell> = (0..3)
            .map(|col| TableCell {
                row: 1,
                col,
                rowspan: 1,
                colspan: 1,
                header: false,
                words: Vec::new(),
                rect: Rect::new(col as f32 * 100., 10., 100., 80.),
            })
            .collect();
        let mut add = |col: u32, y: f32, text: &str| {
            cells[col as usize].words.push(page.words.len() as u32);
            page.words.push(Word {
                text: text.into(),
                bbox: Rect::new(12. + col as f32 * 100., y - 7., 40., 7.),
                size: 10.,
                baseline: y,
                confidence: 1.,
                ..Default::default()
            });
        };
        for (i, text) in labels.iter().enumerate() {
            add(0, 20. + i as f32 * 20., text);
        }
        for &(col, y) in amounts {
            add(col, y, &format!("${y:.2}"));
        }
        let stats = DocStats::measure(std::iter::once(&page));
        let ctx = Ctx {
            observed: None,
            whole: &[],
            page: &page,
            fonts: &[],
            stats: &stats,
        };
        let mut confidence = 0.95;
        split_data_band(&ctx, &cells, 1, &mut confidence).map(|(_, cells)| cells)
    }

    #[test]
    fn section_heading_can_leave_both_numeric_columns_blank() {
        let cells = band(
            ["Expenses", "Fuel...", "Rent...", "Power..."],
            &[(1, 40.), (2, 40.), (1, 60.), (2, 60.), (1, 80.), (2, 80.)],
        )
        .unwrap();
        assert_eq!(cells.len(), 12);
        for c in cells {
            if c.col == 0 {
                assert_eq!(c.words, [c.row - 1]);
            } else if c.row == 1 {
                assert!(c.words.is_empty());
            } else {
                assert_eq!(c.words, [4 + (c.row - 2) * 2 + c.col - 1]);
            }
        }
    }

    #[test]
    fn alternating_amounts_keep_their_drawn_columns_and_blank_cells() {
        let cells = ledger(&[(1, 20.), (2, 40.), (1, 61.), (2, 80.)]).unwrap();
        assert_eq!(cells.len(), 12);
        for i in 0u32..4 {
            let cell = |col| {
                cells
                    .iter()
                    .find(|c| c.row == i + 1 && c.col == col)
                    .unwrap()
            };
            assert_eq!(cell(0).words, [i]);
            assert_eq!(cell(1 + i % 2).words, [4 + i]);
            assert!(cell(2 - i % 2).words.is_empty());
        }
    }

    #[test]
    fn unpaired_or_displaced_amounts_cannot_justify_sparse_rows() {
        // One label has no amount. The preceding row has both.
        assert!(ledger(&[(1, 20.), (2, 20.), (1, 60.), (2, 80.)]).is_none());
        assert!(ledger(&[(1, 20.), (2, 47.), (1, 60.), (2, 80.)]).is_none());
        // Two distinct visual lines in the same slot are ambiguous.
        assert!(ledger(&[(1, 17.), (1, 23.), (2, 40.), (1, 60.), (2, 80.)]).is_none());
    }
}
