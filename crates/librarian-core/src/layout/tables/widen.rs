//! Rows and columns of a drawn table that stand outside its lines. Authors
//! often leave the outermost border open: the column names stand above the top
//! line, or the last row below the bottom line. The lines decide everything
//! inside the grid. The reading of the same place from the text contributes
//! whole outer rows and columns, and only those that fit the drawn columns.
use super::super::geom::{median, union_all};
use super::super::text::Ctx;
use super::{Rect, TableCell, TableNode, mark_header, refine};

struct Outer<'a> {
    cells: Vec<&'a TableCell>,
    ink: Rect,
}

pub(in crate::layout) fn widen(
    ctx: &Ctx,
    table: &mut TableNode,
    readings: &[TableNode],
    free: &dyn Fn(u32) -> bool,
) -> bool {
    let mut own = vec![false; ctx.page.words.len()];
    for id in table.words() {
        own[id as usize] = true;
    }
    let held = table.words().count();
    let mut grown = false;
    for reading in readings {
        let shared = reading.words().filter(|&id| own[id as usize]).count();
        if 2 * shared < held.min(reading.words().count()) || reading.modelled {
            continue;
        }
        grown |= beside(ctx, table, reading, &own, free);
        grown |= stacked(ctx, table, reading, &own, free);
    }
    grown
}

fn rows_of(table: &TableNode) -> Vec<f32> {
    let mut edges = vec![f32::MAX; table.rows as usize + 1];
    edges[0] = table.bbox.y;
    edges[table.rows as usize] = table.bbox.bottom();
    for cell in table.cells.iter().filter(|c| c.row > 0) {
        let edge = &mut edges[cell.row as usize];
        *edge = edge.min(cell.rect.y);
    }
    for index in (1..edges.len()).rev() {
        edges[index - 1] = edges[index - 1].min(edges[index]);
    }
    edges
}

/// Columns to the left and right, one entry for most rows of the grid.
fn beside(
    ctx: &Ctx,
    table: &mut TableNode,
    reading: &TableNode,
    own: &[bool],
    free: &dyn Fn(u32) -> bool,
) -> bool {
    let edges = rows_of(table);
    let within = |y: f32| y > edges[0] && y < edges[edges.len() - 1];
    let row = |y: f32| (edges[1..].partition_point(|&e| e <= y)).min(table.rows as usize - 1);
    let busy = {
        let mut rows: Vec<u32> = table
            .cells
            .iter()
            .filter(|c| !c.words.is_empty())
            .map(|c| c.row)
            .collect();
        rows.sort_unstable();
        rows.dedup();
        rows.len()
    };
    let mut fresh: Vec<(bool, Rect, Vec<u32>)> = Vec::new();
    for col in 0..reading.cols {
        let words: Vec<u32> = reading
            .cells
            .iter()
            .filter(|c| c.col == col && c.colspan == 1)
            .flat_map(|c| c.words.iter().copied())
            .filter(|&id| within(ctx.word(id).bbox.cy()))
            .collect();
        if words
            .iter()
            .any(|&id| own[id as usize] || !free(id) || ctx.word(id).rotated)
            || words.is_empty()
        {
            continue;
        }
        let ink = union_all(words.iter().map(|&id| ctx.word(id).bbox));
        let right = ink.x >= table.bbox.right() - 1.0;
        if !right && ink.right() > table.bbox.x + 1.0 {
            continue;
        }
        // A picture or a wide gap between them: the text belongs elsewhere.
        let gap = if right {
            (table.bbox.right(), ink.x)
        } else {
            (ink.right(), table.bbox.x)
        };
        let between = Rect::from_edges(gap.0, ink.y, gap.1.max(gap.0), ink.bottom());
        let pictured = ctx.page.images.iter().any(|r| r.intersection_area(&between) > 0.0);
        if pictured || between.w > 0.5 * table.bbox.w {
            continue;
        }
        let mut rows: Vec<usize> = words.iter().map(|&id| row(ctx.word(id).bbox.cy())).collect();
        rows.sort_unstable();
        rows.dedup();
        if rows.len() >= 2 && 2 * rows.len() >= busy {
            fresh.push((right, ink, words));
        }
    }
    let grown = !fresh.is_empty();
    // From the grid outwards on each side.
    fresh.sort_by(|a, b| {
        let away = |f: &(bool, Rect, Vec<u32>)| if f.0 { f.1.x } else { -f.1.right() };
        away(a).total_cmp(&away(b))
    });
    for (right, ink, words) in fresh {
        let (from, to) = if right {
            (table.bbox.right(), ink.right())
        } else {
            (ink.x, table.bbox.x)
        };
        let col = if right {
            table.cols
        } else {
            for cell in &mut table.cells {
                cell.col += 1;
            }
            0
        };
        let mut cells: Vec<TableCell> = (0..table.rows)
            .map(|at| TableCell {
                row: at,
                col,
                rowspan: 1,
                colspan: 1,
                header: table.cells.iter().any(|c| c.row == at && c.header),
                words: Vec::new(),
                rect: Rect::from_edges(from, edges[at as usize], to, edges[at as usize + 1]),
            })
            .collect();
        for id in words {
            cells[row(ctx.word(id).bbox.cy())].words.push(id);
        }
        table.cells.extend(cells);
        table.cols += 1;
        table.bbox = table.bbox.union(&Rect::from_edges(
            from,
            table.bbox.y,
            to,
            table.bbox.bottom(),
        ));
    }
    table.cells.sort_by_key(|c| (c.row, c.col));
    grown
}

/// Rows above and below, from the grid outwards until one does not fit.
fn stacked(
    ctx: &Ctx,
    table: &mut TableNode,
    reading: &TableNode,
    own: &[bool],
    free: &dyn Fn(u32) -> bool,
) -> bool {
    let mut sizes: Vec<f32> = table.words().map(|id| ctx.word(id).size).collect();
    let size = median(&mut sizes);
    let mut rows: Vec<Outer> = (0..reading.rows)
        .map(|row| Outer {
            cells: reading
                .cells
                .iter()
                .filter(|c| c.row == row && !c.words.is_empty())
                .collect(),
            ink: Rect::default(),
        })
        .filter(|row| {
            !row.cells.is_empty()
                && row
                    .cells
                    .iter()
                    .flat_map(|c| &c.words)
                    .all(|&id| !own[id as usize] && free(id))
        })
        .collect();
    for row in &mut rows {
        row.ink = union_all(
            row.cells
                .iter()
                .flat_map(|c| &c.words)
                .map(|&id| ctx.word(id).bbox),
        );
    }
    let mut grown = false;
    for above in [true, false] {
        let mut side: Vec<&Outer> = rows
            .iter()
            .filter(|r| {
                if above {
                    r.ink.cy() < table.bbox.y
                } else {
                    r.ink.cy() > table.bbox.bottom()
                }
            })
            .collect();
        side.sort_by(|a, b| {
            let away = |r: &Outer| if above { -r.ink.y } else { r.ink.y };
            away(a).total_cmp(&away(b))
        });
        let mut edge = if above {
            table.bbox.y
        } else {
            table.bbox.bottom()
        };
        let columns = refine::columns_of(table);
        // Columns that hold nothing are gaps between the others.
        let used = (0..table.cols)
            .filter(|&col| {
                let mut cells = table.cells.iter();
                cells.any(|c| c.col == col && !c.words.is_empty())
            })
            .count()
            .max(2) as u32;
        let mut fitting: Vec<(&Outer, Vec<(u32, u32)>)> = Vec::new();
        for row in side {
            let gap = if above {
                edge - row.ink.bottom()
            } else {
                row.ink.y - edge
            };
            let Some(places) = (gap <= 2.0 * size)
                .then(|| places(row, &columns, size))
                .flatten()
            else {
                break;
            };
            // A title, a note or the start of the next section fills some of
            // the columns or runs across several. A row of the table has an
            // entry in nearly every column, except above the row labels.
            // Group headings stand above a row of names already found.
            let spans = above && !fitting.is_empty();
            let filled = places
                .iter()
                .filter(|(from, to)| to - from == 1 || spans)
                .map(|(from, to)| if *from == 0 { to - from - 1 } else { to - from })
                .sum::<u32>();
            if places.len() < 2 || 4 * filled < 3 * (used - 1) {
                break;
            }
            edge = if above { row.ink.y } else { row.ink.bottom() };
            fitting.push((row, places));
        }
        let kept = fitting.len();
        if fitting.is_empty() {
            continue;
        }
        grown = true;
        if above {
            for cell in &mut table.cells {
                cell.row += kept as u32;
            }
        }
        let width = (table.bbox.x, table.bbox.right());
        let mut reach = if above {
            table.bbox.y
        } else {
            table.bbox.bottom()
        };
        for (index, (row, places)) in fitting.into_iter().enumerate() {
            let at = if above {
                (kept - 1 - index) as u32
            } else {
                table.rows + index as u32
            };
            let (top, bottom) = if above {
                (row.ink.y, reach)
            } else {
                (reach, row.ink.bottom())
            };
            reach = if above { top } else { bottom };
            let mut next = 0;
            let blank = |from: u32, to: u32| {
                (from..to).map(move |col| (col, col + 1, Vec::new(), false))
            };
            let mut entries = Vec::new();
            for (cell, (from, to)) in row.cells.iter().zip(places) {
                entries.extend(blank(next, from));
                entries.push((from, to, cell.words.clone(), cell.header));
                next = to;
            }
            entries.extend(blank(next, table.cols));
            // A name in the middle of a row whose other entries have two lines
            // stands on neither line of the reading.
            for (from, to, words, _) in &mut entries {
                if words.is_empty() {
                    let place = Rect::from_edges(
                        columns[*from as usize],
                        top,
                        columns[*to as usize],
                        bottom,
                    );
                    words.extend((0..ctx.page.words.len() as u32).filter(|&id| {
                        !own[id as usize] && free(id) && place.contains_center(&ctx.word(id).bbox)
                    }));
                }
            }
            for (from, to, words, header) in entries {
                table.cells.push(TableCell {
                    row: at,
                    col: from,
                    rowspan: 1,
                    colspan: to - from,
                    header: above && header,
                    words,
                    rect: Rect::from_edges(columns[from as usize], top, columns[to as usize], bottom),
                });
            }
        }
        table.rows += kept as u32;
        table.bbox = table
            .bbox
            .union(&Rect::from_edges(width.0, reach, width.1, table.bbox.cy()));
        table.cells.sort_by_key(|c| (c.row, c.col));
        if above {
            let named: Vec<bool> = table.cells.iter().map(|c| c.header).collect();
            mark_header(ctx, table);
            for (cell, named) in table.cells.iter_mut().zip(named) {
                cell.header |= named && cell.row < kept as u32;
            }
        }
    }
    grown
}

/// The columns that each entry of a row stands over, when it fits the grid.
fn places(row: &Outer, columns: &[f32], size: f32) -> Option<Vec<(u32, u32)>> {
    let last = columns.len() - 1;
    if row.ink.x < columns[0] - size || row.ink.right() > columns[last] + size {
        return None;
    }
    let mut out: Vec<(u32, u32)> = Vec::new();
    for cell in &row.cells {
        let ink = (cell.rect.x, cell.rect.right());
        let over = |col: usize| {
            let common = ink.1.min(columns[col + 1]) - ink.0.max(columns[col]);
            common > 0.3 * (ink.1 - ink.0).min(columns[col + 1] - columns[col])
        };
        let from = (0..last).find(|&col| over(col))?;
        let to = from + (from..last).take_while(|&col| over(col)).count();
        if out.last().is_some_and(|&(_, end)| end > from as u32) {
            return None;
        }
        out.push((from as u32, to as u32));
    }
    Some(out)
}
