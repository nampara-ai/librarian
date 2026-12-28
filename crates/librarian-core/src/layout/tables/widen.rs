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

/// Does the reading of the text hold entries beside the rows of this grid that
/// the grid leaves out? Then the lines frame only a part of the table.
pub(in crate::layout) fn partial(
    ctx: &Ctx,
    table: &TableNode,
    readings: &[TableNode],
    free: &dyn Fn(u32) -> bool,
) -> bool {
    let edges = rows_of(table);
    let own: std::collections::HashSet<u32> = table.words().collect();
    let row = |id: u32| {
        let y = ctx.word(id).bbox.cy();
        (y > edges[0] && y < edges[edges.len() - 1])
            .then(|| edges[1..].partition_point(|&e| e <= y))
    };
    let rows = |ids: &mut dyn Iterator<Item = u32>| {
        let mut rows: Vec<usize> = ids.filter_map(row).collect();
        rows.sort_unstable();
        rows.dedup();
        rows.len()
    };
    let busy = rows(&mut table.words());
    readings.iter().any(|reading| {
        let shared = reading.words().filter(|id| own.contains(id)).count();
        // Row labels on the left, or further amounts on the right.
        let figure = |id: u32| ctx.word(id).text.contains(|c: char| c.is_ascii_digit());
        let left = |id: u32| ctx.word(id).bbox.cx() < table.bbox.x;
        let mut outside = reading
            .words()
            .filter(|&id| !own.contains(&id) && free(id) && !ctx.word(id).rotated)
            .filter(|&id| left(id) || figure(id));
        if 2 * shared <= own.len() {
            return false;
        }
        // Two amounts of one row in one cell: a border between them is missing.
        let mut column = std::collections::HashMap::new();
        for cell in reading.cells.iter().filter(|c| c.colspan == 1) {
            column.extend(cell.words.iter().map(|&id| (id, cell.col)));
        }
        let mut fused: Vec<usize> = Vec::new();
        for cell in &table.cells {
            let figures: Vec<(u32, u32)> = cell
                .words
                .iter()
                .filter(|&&id| figure(id))
                .filter_map(|&id| Some((id, *column.get(&id)?)))
                .collect();
            for (id, col) in &figures {
                let beside = |other: &(u32, u32)| {
                    let (a, b) = (ctx.word(*id).bbox, ctx.word(other.0).bbox);
                    other.1 != *col && a.overlap_y(&b) > 0.5 * a.h.min(b.h)
                };
                if figures.iter().any(beside) {
                    fused.extend(row(*id));
                }
            }
        }
        fused.sort_unstable();
        fused.dedup();
        2 * rows(&mut outside) >= busy.max(3) || 2 * fused.len() >= busy.max(3)
    })
}

/// Column names printed directly above the top line, one over every column.
/// They are read from the page itself: the reading of the text may have left
/// them out.
pub(in crate::layout) fn crowned(
    ctx: &Ctx,
    table: &mut TableNode,
    free: &dyn Fn(u32) -> bool,
) -> bool {
    if table.cols < 2 || table.rows < 2 || table.cells.iter().any(|c| c.header && c.row > 0) {
        return false;
    }
    let mut sizes: Vec<f32> = table.words().map(|id| ctx.word(id).size).collect();
    let size = median(&mut sizes);
    let (left, right) = (table.bbox.x - size, table.bbox.right() + size);
    let band = Rect::from_edges(left, table.bbox.y - 6.0 * size, right, table.bbox.y + 1.0);
    let own: std::collections::HashSet<u32> = table.words().collect();
    let mut words: Vec<u32> = (0..ctx.page.words.len() as u32)
        .filter(|id| !own.contains(id))
        .filter(|&id| band.contains_center(&ctx.word(id).bbox) && !ctx.word(id).rotated)
        .collect();
    words.sort_by(|&a, &b| {
        ctx.word(b)
            .bbox
            .bottom()
            .total_cmp(&ctx.word(a).bbox.bottom())
    });
    // Upwards from the line, until a gap or a line of other text.
    let mut names: Vec<u32> = Vec::new();
    let mut top = table.bbox.y;
    for id in words {
        let bbox = ctx.word(id).bbox;
        let gap = top - bbox.bottom();
        if gap > if names.is_empty() { 1.5 } else { 0.6 } * size {
            break;
        }
        names.push(id);
        top = top.min(bbox.y);
    }
    let columns = refine::columns_of(table);
    let mut slots: Vec<Vec<u32>> = vec![Vec::new(); table.cols as usize];
    for &id in &names {
        let bbox = ctx.word(id).bbox;
        let col = columns[1..columns.len() - 1].partition_point(|&edge| edge <= bbox.cx());
        let inside =
            bbox.x >= columns[col] - 0.3 * size && bbox.right() <= columns[col + 1] + 0.3 * size;
        if !free(id)
            || !(inside
                || col == 0 && bbox.right() <= columns[1]
                || col + 1 == slots.len() && bbox.x >= columns[col])
        {
            return false;
        }
        slots[col].push(id);
    }
    // The first column may have no name; every other column that holds
    // something has one.
    let used = |col: u32| {
        let mut cells = table.cells.iter();
        cells.any(|c| c.col == col && !c.words.is_empty())
    };
    let named = slots.iter().filter(|s| !s.is_empty()).count();
    if named < 2 || (1..table.cols).any(|col| used(col) && slots[col as usize].is_empty()) {
        return false;
    }
    let ink: Vec<Rect> = slots
        .iter()
        .filter(|s| !s.is_empty())
        .map(|s| union_all(s.iter().map(|&id| ctx.word(id).bbox)))
        .collect();
    if ink
        .windows(2)
        .any(|pair| pair[1].x - pair[0].right() < 0.8 * size)
    {
        return false;
    }
    let (from, to) = (table.bbox.x, table.bbox.right());
    for cell in &mut table.cells {
        cell.row += 1;
    }
    for (col, mut words) in slots.into_iter().enumerate() {
        words.sort_unstable();
        table.cells.push(TableCell {
            row: 0,
            col: col as u32,
            rowspan: 1,
            colspan: 1,
            header: true,
            words,
            rect: Rect::from_edges(columns[col], top, columns[col + 1], table.bbox.y),
        });
    }
    table.rows += 1;
    table.bbox = Rect::from_edges(from, top, to, table.bbox.bottom());
    table.cells.sort_by_key(|c| (c.row, c.col));
    mark_header(ctx, table);
    true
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
        let pictured = ctx
            .page
            .images
            .iter()
            .any(|r| r.intersection_area(&between) > 0.0);
        if pictured || right && between.w > 0.5 * table.bbox.w {
            continue;
        }
        // More text in the same place than the reading holds: running text.
        let strip = Rect::from_edges(ink.x, edges[0], ink.right(), edges[edges.len() - 1]);
        let strays = (0..ctx.page.words.len() as u32)
            .filter(|&id| strip.contains_center(&ctx.word(id).bbox))
            .filter(|id| !own[*id as usize] && !words.contains(id) && !ctx.word(*id).rotated)
            .count();
        if 10 * strays > words.len() {
            continue;
        }
        let mut rows: Vec<usize> = words
            .iter()
            .map(|&id| row(ctx.word(id).bbox.cy()))
            .collect();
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
        // "(in millions)" stands between the column names and the first line.
        let units = |row: &Outer| {
            let words = row.cells.iter().flat_map(|c| &c.words);
            let mut text = words.map(|&id| ctx.word(id).text.as_str()).peekable();
            row.cells.len() == 1
                && text.peek().is_some_and(|t| t.starts_with('('))
                && text.last().is_some_and(|t| t.ends_with(')'))
        };
        let mut waiting: Option<(&Outer, Vec<(u32, u32)>)> = None;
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
            if above && waiting.is_none() && fitting.is_empty() && units(row) {
                edge = row.ink.y;
                waiting = Some((row, places));
                continue;
            }
            // A title, a note or the start of the next section fills some of
            // the columns or runs across several. A row of the table has an
            // entry in nearly every column, except above the row labels.
            // Group headings stand above a row of names already found.
            let spans = above && fitting.iter().any(|(_, places)| places.len() > 1);
            let filled = places
                .iter()
                .filter(|(from, to)| to - from == 1 || spans)
                .map(|(from, to)| if *from == 0 { to - from - 1 } else { to - from })
                .sum::<u32>();
            if places.len() < 2 || 4 * filled < 3 * (used - 1) {
                break;
            }
            edge = if above { row.ink.y } else { row.ink.bottom() };
            fitting.extend(waiting.take());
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
        let mut placed: std::collections::HashSet<u32> = fitting
            .iter()
            .flat_map(|(row, _)| row.cells.iter().flat_map(|c| c.words.iter().copied()))
            .collect();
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
            let blank =
                |from: u32, to: u32| (from..to).map(move |col| (col, col + 1, Vec::new(), false));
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
                        !own[id as usize]
                            && free(id)
                            && place.contains_center(&ctx.word(id).bbox)
                            && placed.insert(id)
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
                    rect: Rect::from_edges(
                        columns[from as usize],
                        top,
                        columns[to as usize],
                        bottom,
                    ),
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
