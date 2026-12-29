//! A frame around a whole table, or lines under its headings only, leaves
//! many records in one drawn row.

use super::super::Rect;
use super::super::geom::union_all;
use super::super::text::{Ctx, lines_from};
use super::refine::lettered;
use super::{TableCell, TableNode, open};
use std::collections::HashMap;

/// Complete records in one drawn row that show it is no row.
const RECORDS: usize = 3;

/// Read drawn rows that hold several complete records again from their text.
/// The drawn columns stay.
pub(crate) fn unpack(ctx: &Ctx, table: &mut TableNode) {
    let mut end = table.rows;
    while end > 0 {
        // Rows that a tall cell ties together are read as one.
        let mut start = end - 1;
        while let Some(above) = table
            .cells
            .iter()
            .filter(|c| c.row < start && c.row + c.rowspan > start)
            .map(|c| c.row)
            .min()
        {
            start = above;
        }
        if let Some((rows, cells)) = records(ctx, table, start, end) {
            let extra = rows - (end - start);
            table.cells.retain(|c| c.row < start || c.row >= end);
            for cell in table.cells.iter_mut().filter(|c| c.row >= end) {
                cell.row += extra;
            }
            table.cells.extend(cells);
            table.rows += extra;
        }
        end = start;
    }
    table.cells.sort_by_key(|c| (c.row, c.col));
}

/// The number of text rows in the drawn rows `start..end`, and their cells.
fn records(ctx: &Ctx, table: &TableNode, start: u32, end: u32) -> Option<(u32, Vec<TableCell>)> {
    let drawn = across(ctx, table, start, end).unwrap_or_else(|| {
        let inside = |c: &&TableCell| c.row >= start && c.row < end;
        table.cells.iter().filter(inside).cloned().collect()
    });
    let tall =
        |cell: &TableCell| !cell.words.is_empty() && lines_from(ctx, &cell.words).len() >= RECORDS;
    let packed = |row: u32| {
        let mut filled = drawn
            .iter()
            .filter(|c| c.row <= row && c.row + c.rowspan > row && !c.words.is_empty());
        filled.clone().count() >= 3 && filled.all(tall)
    };
    if !(start..end).any(packed) || !listed(ctx, table, &drawn, start, end) {
        return None;
    }
    let mut held = table.clone();
    held.cells = drawn.clone();
    let [read] = &open::rebuilt(ctx, &held)[..] else {
        return None;
    };
    let line_of: HashMap<u32, u32> = read
        .cells
        .iter()
        .flat_map(|c| c.words.iter().map(|id| (*id, c.row)))
        .collect();
    if !held.words().all(|id| line_of.contains_key(&id)) || wrapped(ctx, &drawn, &line_of) {
        return None;
    }
    // Drawn cells that each line of the text fills, and the drawn row it is in.
    let count = read.rows as usize;
    let mut filled = vec![Vec::new(); count];
    let mut home: Vec<Option<u32>> = vec![None; count];
    for (at, cell) in drawn.iter().enumerate() {
        for line in cell.words.iter().map(|id| line_of[id] as usize) {
            if !filled[line].contains(&at) {
                filled[line].push(at);
            }
            if cell.rowspan == 1 && home[line].replace(cell.row).is_some_and(|r| r != cell.row) {
                return None;
            }
        }
    }
    let several = (start..end).filter(|row| packed(*row)).any(|row| {
        let wanted = drawn
            .iter()
            .filter(|c| c.row <= row && c.row + c.rowspan > row && !c.words.is_empty())
            .count();
        let lines: Vec<usize> = (0..count).filter(|i| home[*i] == Some(row)).collect();
        let whole = lines.iter().filter(|i| filled[**i].len() == wanted).count();
        whole >= RECORDS && whole * 2 > lines.len()
    });
    if !several || count <= (end - start) as usize {
        return None;
    }
    let extent = |line: usize| {
        union_all(
            line_of
                .iter()
                .filter(|(_, row)| **row as usize == line)
                .map(|(id, _)| ctx.word(*id).bbox),
        )
    };
    let extents: Vec<Rect> = (0..count).map(extent).collect();
    let whole = union_all(drawn.iter().map(|c| c.rect));
    let edge = |i: usize| match i {
        0 => whole.y,
        i if i == count => whole.bottom(),
        i => ((extents[i - 1].bottom() + extents[i].y) / 2.0).clamp(whole.y, whole.bottom()),
    };
    let heading = drawn.iter().any(|c| c.header && !c.words.is_empty());
    let titled = |line: usize| {
        let mut row = read.cells.iter().filter(|c| c.row as usize == line);
        heading && row.any(|c| c.header && !c.words.is_empty())
    };
    let mut cells: Vec<TableCell> = Vec::new();
    for line in 0..count {
        let mut free = vec![true; table.cols as usize];
        let from = cells.len();
        let copy = |cell: &TableCell, words: Vec<u32>| TableCell {
            row: start + line as u32,
            rowspan: 1,
            header: titled(line),
            words,
            rect: Rect::from_edges(cell.rect.x, edge(line), cell.rect.right(), edge(line + 1)),
            ..*cell
        };
        for cell in filled[line].iter().map(|at| &drawn[*at]) {
            let words = cell.words.iter().copied();
            cells.push(copy(
                cell,
                words.filter(|id| line_of[id] as usize == line).collect(),
            ));
        }
        for cell in &cells[from..] {
            free[cell.col as usize..(cell.col + cell.colspan) as usize].fill(false);
        }
        let row = home[line].unwrap_or(start);
        for cell in drawn
            .iter()
            .filter(|c| c.row <= row && c.row + c.rowspan > row)
        {
            let span = cell.col as usize..(cell.col + cell.colspan) as usize;
            if free[span.clone()].iter().all(|f| *f) {
                free[span].fill(false);
                cells.push(copy(cell, Vec::new()));
            }
        }
    }
    Some((count as u32, cells))
}

/// Whether a column of the drawn rows lists numbers, or they hold most of the
/// lines of the table. A heading does so only when it is the whole table.
fn listed(ctx: &Ctx, table: &TableNode, drawn: &[TableCell], start: u32, end: u32) -> bool {
    let counted = drawn.iter().any(|cell| {
        let lines = lines_from(ctx, &cell.words);
        let numbers = lines.iter().filter(|line| !lettered(ctx, &line.words));
        let numbers = numbers.count();
        numbers >= RECORDS && numbers * 2 > lines.len()
    });
    let heading = end < table.rows && drawn.iter().all(|c| c.header || c.words.is_empty());
    let height = |rows: std::ops::Range<u32>| -> usize {
        rows.map(|row| {
            let own = table.cells.iter().filter(|c| c.row == row);
            let lines = own.map(|c| lines_from(ctx, &c.words).len() / c.rowspan.max(1) as usize);
            lines.max().unwrap_or(0)
        })
        .sum()
    };
    counted || !heading && height(start..end) * 2 > height(0..table.rows)
}

/// Whether text runs on from row to row: the first word of the next line had no
/// room behind the line above it. Lines of numbers tell nothing.
fn wrapped(ctx: &Ctx, drawn: &[TableCell], line_of: &HashMap<u32, u32>) -> bool {
    let (mut breaks, mut forced) = (0, 0);
    for cell in drawn {
        let lines = lines_from(ctx, &cell.words);
        let margins = lines.iter().map(|line| {
            let left = line.bbox.x - cell.rect.x;
            left.min(cell.rect.right() - line.bbox.right())
        });
        let room = cell.rect.w - 2.0 * margins.fold(f32::MAX, f32::min).max(0.0);
        for pair in lines.windows(2) {
            let (line, next) = (&pair[0], &pair[1]);
            if line_of[&line.words[0]] == line_of[&next.words[0]]
                || !lettered(ctx, &line.words) && !lettered(ctx, &next.words)
            {
                continue;
            }
            let word = ctx.word(next.words[0]).bbox.w;
            breaks += 1;
            forced += usize::from(line.bbox.w + 0.25 * line.size + word > room);
        }
    }
    forced * 3 > breaks
}

/// A cell under every column, cut at the borders of the cells above or below.
fn across(ctx: &Ctx, table: &TableNode, start: u32, end: u32) -> Option<Vec<TableCell>> {
    let inside = |c: &&TableCell| c.row < end && c.row + c.rowspan > start;
    let mut row = table.cells.iter().filter(inside);
    let (Some(cell), None) = (row.next(), row.next()) else {
        return None;
    };
    if end != start + 1 || table.cols < 3 || cell.colspan != table.cols {
        return None;
    }
    let mut cells = Vec::new();
    for col in 0..table.cols {
        let single = |c: &&TableCell| c.col == col && c.colspan == 1;
        let column = table.cells.iter().find(single)?.rect;
        cells.push(TableCell {
            col,
            colspan: 1,
            words: Vec::new(),
            rect: Rect::from_edges(column.x, cell.rect.y, column.right(), cell.rect.bottom()),
            ..*cell
        });
    }
    for &id in &cell.words {
        let word = ctx.word(id).bbox;
        let home = cells.iter_mut().rev().find(|c| c.rect.x <= word.cx());
        let home = home.filter(|c| c.col == 0 || word.x >= c.rect.x - 1.0)?;
        if home.col + 1 < table.cols && word.right() > home.rect.right() + 1.0 {
            return None;
        }
        home.words.push(id);
    }
    Some(cells)
}
