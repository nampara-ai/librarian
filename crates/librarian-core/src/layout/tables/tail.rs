//! The last entry of a table goes on in lines that stand alone below it. The
//! decision trees see no table in such a line.
use super::super::finder::{Piece, Sheet};
use super::super::geom::{median, union_all};
use super::super::text::{Ctx, word_baseline, word_size};
use super::{TableCell, TableNode};

/// How far below the line above it such a line stands at most, in type sizes.
const STEP: f32 = 1.35;

/// Adds the lines below a table that lie inside its columns to the last row and
/// returns their words.
pub(in crate::layout) fn extend(
    ctx: &Ctx,
    sheet: &Sheet,
    table: &mut TableNode,
    free: &[bool],
) -> Vec<u32> {
    let mut added = Vec::new();
    let ink = |words: &[u32]| union_all(words.iter().map(|&id| ctx.word(id).bbox));
    let mut columns = vec![(f32::MAX, f32::MIN); table.cols as usize];
    for cell in table.cells.iter().filter(|c| c.colspan == 1) {
        if !cell.words.is_empty() {
            let (ink, column) = (ink(&cell.words), &mut columns[cell.col as usize]);
            *column = (column.0.min(ink.x), column.1.max(ink.right()));
        }
    }
    let size = median(
        &mut table
            .words()
            .map(|id| word_size(ctx.word(id)))
            .collect::<Vec<_>>(),
    );
    let baseline = |id: u32| word_baseline(ctx.word(id));
    let mut bottom = table.words().map(baseline).fold(f32::MIN, f32::max);
    let mut held = vec![false; free.len()];
    table.words().for_each(|id| held[id as usize] = true);
    let holds = |piece: &&Piece| piece.words.iter().any(|&id| held[id as usize]);
    let Some(last) = sheet.pieces.iter().filter(holds).map(|p| p.line).max() else {
        return added;
    };
    for line in last + 1.. {
        let from = sheet.pieces.partition_point(|p| p.line < line);
        let to = sheet.pieces.partition_point(|p| p.line <= line);
        let next = &sheet.pieces[from..to];
        let Some(homes) = homes(next, &columns, 0.3 * size) else {
            return added;
        };
        let words = || next.iter().flat_map(|p| p.words.iter().copied());
        let below = words().map(baseline).sum::<f32>() / words().count() as f32;
        let mut drawn = ctx.page.rules.iter().chain(&ctx.page.fills);
        let parted = drawn.any(|r| {
            let between = r.h <= 2.5 && r.cy() > bottom && r.cy() < below;
            between && next.iter().any(|p| r.overlap_x(&p.bbox) > 0.0)
        });
        let own_row = next.iter().zip(&homes).any(|(piece, &home)| {
            let cell = place(table, home).map(|at| &table.cells[at]);
            cell.is_some_and(|c| c.header || amount(ctx, &c.words) && amount(ctx, &piece.words))
        });
        if below - bottom >= STEP * size
            || parted
            || own_row
            || words().any(|id| !free[id as usize])
        {
            return added;
        }
        added.extend(words());
        for (piece, &home) in next.iter().zip(&homes) {
            match place(table, home) {
                Some(at) => {
                    let cell = &mut table.cells[at];
                    cell.words.extend(&piece.words);
                    cell.rect = cell.rect.union(&piece.bbox);
                }
                None => table.cells.push(TableCell {
                    row: table.rows - 1,
                    col: home,
                    rowspan: 1,
                    colspan: 1,
                    header: false,
                    words: piece.words.clone(),
                    rect: piece.bbox,
                }),
            }
            table.bbox = table.bbox.union(&piece.bbox);
        }
        table.cells.sort_by_key(|c| (c.row, c.col));
        bottom = below;
    }
    added
}

/// The column of each entry of a line, if every entry lies inside one of its
/// own and the line is not a label in the first column alone.
fn homes(line: &[Piece], columns: &[(f32, f32)], slack: f32) -> Option<Vec<u32>> {
    let mut homes = Vec::with_capacity(line.len());
    for piece in line {
        let inside = |column: &(f32, f32)| {
            piece.bbox.x > column.0 - slack && piece.bbox.right() < column.1 + slack
        };
        let mut met = (0..columns.len()).filter(|&at| inside(&columns[at]));
        match (met.next(), met.next()) {
            (Some(home), None) => homes.push(home as u32),
            _ => return None,
        }
    }
    let apart = homes.windows(2).all(|pair| pair[0] < pair[1]);
    (!homes.is_empty() && homes != [0] && apart).then_some(homes)
}

/// The cell of the last row that covers a column.
fn place(table: &TableNode, column: u32) -> Option<usize> {
    table.cells.iter().position(|c| {
        c.row + c.rowspan == table.rows && c.col <= column && column < c.col + c.colspan
    })
}

fn amount(ctx: &Ctx, words: &[u32]) -> bool {
    let text = |id: &u32| ctx.word(*id).text.chars();
    words.iter().flat_map(text).any(char::is_numeric)
        && !words.iter().flat_map(text).any(char::is_alphabetic)
}
