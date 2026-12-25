//! Some spreadsheets paint each cell background, including white cells.
//! Recover the rows before text segmentation can detach labels or mistake
//! a single wrapped label for several different records.
use super::{Ctx, Rect, TableCell, TableNode, grouped};

const EDGE: f32 = 1.0;

fn bands(ctx: &Ctx, head: &TableNode, xs: &[f32]) -> Option<Vec<Rect>> {
    let top = head.bbox.bottom();
    let cols = xs.len() - 1;
    let mut cells = Vec::new();
    for &r in &ctx.page.fills {
        if !r.finite() || r.y < top - 0.5 || r.h < 0.5 * ctx.stats.body {
            continue;
        }
        let j = xs.partition_point(|&x| x < r.x - EDGE);
        if j < cols && (r.x - xs[j]).abs() <= EDGE && (r.right() - xs[j + 1]).abs() <= EDGE {
            cells.push(r);
        }
    }
    if cells.len() < 3 * cols || cells.len() > 400 * cols || !cells.len().is_multiple_of(cols) {
        return None;
    }
    cells.sort_by(|a, b| a.y.total_cmp(&b.y));
    // The top and bottom of every cell must agree with the whole row.
    // A gap may separate groups but may not contain other text.
    let mut bottom = top;
    for row in cells.chunks_exact_mut(cols) {
        row.sort_by(|a, b| a.x.total_cmp(&b.x));
        let band = row[0];
        if !(-0.5..=1.5 * ctx.stats.body).contains(&(band.y - bottom))
            || row.iter().enumerate().any(|(j, r)| {
                (r.x - xs[j]).abs() > EDGE
                    || (r.y - band.y).abs() > 0.25
                    || (r.bottom() - band.bottom()).abs() > 0.25
            })
        {
            return None;
        }
        bottom = band.bottom();
    }
    Some(cells)
}

pub(in crate::layout) fn records(
    ctx: &Ctx,
    head: &TableNode,
    usable: &[bool],
) -> Option<TableNode> {
    let (xs, _) = grouped::tracks(head)?;
    let cols = head.cols as usize;
    if ctx.page.fills.len() < 3 * cols {
        return None;
    }
    let rects = bands(ctx, head, &xs)?;
    let bbox = super::union_all(rects.iter().copied());
    let rows = rects.len() / cols;
    let starts: Vec<_> = rects.chunks_exact(cols).map(|row| row[0].y).collect();
    let mut cells: Vec<_> = rects
        .iter()
        .enumerate()
        .map(|(i, &rect)| TableCell {
            row: (i / cols) as u32,
            col: (i % cols) as u32,
            rowspan: 1,
            colspan: 1,
            header: false,
            rect,
            words: Vec::new(),
        })
        .collect();
    // Every readable word under the header must belong to one cell.
    // Any loose text or ink crossing a boundary invalidates the extension.
    let region = Rect::from_edges(bbox.x, head.bbox.bottom(), bbox.right(), bbox.bottom());
    // from_grid accepts centers just outside a rule. Never spend one
    // of those same words a second time in the first record.
    if head
        .words()
        .any(|id| region.contains_center(&ctx.word(id).bbox))
    {
        return None;
    }
    for (id, w) in ctx.page.words.iter().enumerate() {
        if !usable[id] || !region.contains_center(&w.bbox) {
            continue;
        }
        let row = starts
            .partition_point(|&y| y <= w.bbox.cy())
            .checked_sub(1)?;
        let band = &mut cells[row * cols..(row + 1) * cols];
        let mut hits = band
            .iter_mut()
            .filter(|cell| cell.rect.contains_center(&w.bbox));
        let cell = hits.next()?;
        if hits.next().is_some() {
            return None;
        }
        let outer = cell.rect.grow(0.5);
        if w.rotated
            || !outer.contains_point(w.bbox.x, w.bbox.y)
            || !outer.contains_point(w.bbox.right(), w.bbox.bottom())
        {
            return None;
        }
        cell.words.push(id as u32);
    }
    Some(TableNode {
        bbox,
        rows: rows as u32,
        cols: head.cols,
        cells,
        ruled: false,
        modelled: false,
        confidence: head.confidence.min(0.9),
    })
}
