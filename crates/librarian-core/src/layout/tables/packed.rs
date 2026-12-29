//! A frame around a whole table, or lines under its headings only, leaves
//! many records in one drawn row.

use super::super::Rect;
use super::super::geom::union_all;
use super::super::text::{Ctx, lines_from};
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
    if !(start..end).any(packed) {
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
    if !held.words().all(|id| line_of.contains_key(&id)) {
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
