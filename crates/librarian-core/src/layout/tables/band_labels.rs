//! Borders restarted at every corner can imply columns through a printed
//! section label. Require a single closed frame around the entire band and
//! a word cut by one of the proposed dividers before joining its fragments.
use super::{Ctx, Grid, TableCell, TableNode, lines_from, split_line};
use crate::layout::{Origin, lattice::closed_cells};

fn label(ctx: &Ctx, band: &[TableCell], cols: u32) -> bool {
    if band.len() != cols as usize
        || band
            .iter()
            .enumerate()
            .any(|(i, c)| c.col as usize != i || c.colspan != 1 || c.rowspan != 1)
        || band.iter().filter(|c| !c.words.is_empty()).nth(1).is_none()
    {
        return false;
    }
    let words: Vec<_> = band
        .iter()
        .flat_map(|c| c.words.iter().copied())
        .take(65)
        .collect();
    if words.len() > 64 {
        return false;
    }
    let Some(&start) = words.first() else {
        return false;
    };
    let first = ctx.word(start);
    let mut crosses = false;
    for &id in &words {
        let word = ctx.word(id);
        if word.origin != Origin::Native
            || word.hidden
            || word.excluded.is_some()
            || word.rotated
            || word.leftward
            || word.reread
            || word.line != first.line
        {
            return false;
        }
        let margin = word.size.max(1.) * 0.15;
        if word.text.contains(char::is_alphabetic)
            && band[1..]
                .iter()
                .any(|c| word.bbox.x + margin < c.rect.x && word.bbox.right() - margin > c.rect.x)
        {
            crosses = true;
        }
    }
    if !crosses {
        return false;
    }
    let lines = lines_from(ctx, &words);
    matches!(lines.as_slice(),[line] if line.words==words && split_line(ctx,line,0.65).len()==1)
}

pub(super) fn restore(ctx: &Ctx, grid: &Grid, t: &mut TableNode, columns: &[f32]) {
    if grid.ambiguous
        || grid.cols != t.cols
        || t.cols < 3
        || t.rows < 3
        || grid.row_edges.len() != t.rows as usize + 1
    {
        return;
    }
    let mut wanted = vec![false; t.rows as usize];
    for band in t.cells.chunk_by(|a, b| a.row == b.row) {
        if label(ctx, band, t.cols) {
            wanted[band[0].row as usize] = true;
        }
    }
    if !wanted.contains(&true) {
        return;
    }
    let frames = closed_cells(ctx.page, columns, &grid.row_edges);
    let mut spans = vec![None; t.rows as usize];
    for frame in frames {
        if frame.colspan == t.cols && frame.rowspan == 1 && wanted[frame.row as usize] {
            spans[frame.row as usize] = Some(frame.rect);
        }
    }
    for band in t.cells.chunk_by_mut(|a, b| a.row == b.row) {
        let Some((first, rest)) = band.split_first_mut() else {
            continue;
        };
        if let Some(rect) = spans[first.row as usize] {
            first.colspan = t.cols;
            first.rect = rect;
            for other in rest {
                first.words.append(&mut other.words);
            }
        }
    }
    t.cells
        .retain(|c| c.col == 0 || spans[c.row as usize].is_none());
}
