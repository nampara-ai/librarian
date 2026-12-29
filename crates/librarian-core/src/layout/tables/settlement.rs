//! An item grid can end in a narrow stack of amounts. Its labels are
//! printed just to the left, alongside unrelated payment instructions.
use super::{Ctx, Grid, Rect, TableCell, TableNode, lines_from};
use crate::layout::{Origin, lattice};
use crate::money::price;

fn matrix(xs: &[f32], ys: &[f32], heading: bool) -> TableNode {
    let mut cells = Vec::new();
    for (r, y) in ys.windows(2).enumerate() {
        for (c, x) in xs.windows(2).enumerate() {
            cells.push(TableCell {
                row: r as u32,
                col: c as u32,
                rowspan: 1,
                colspan: 1,
                header: heading && r == 0,
                words: Vec::new(),
                rect: Rect::from_edges(x[0], y[0], x[1], y[1]),
            });
        }
    }
    TableNode {
        bbox: Rect::from_edges(xs[0], ys[0], xs[xs.len() - 1], ys[ys.len() - 1]),
        rows: (ys.len() - 1) as u32,
        cols: (xs.len() - 1) as u32,
        cells,
        ruled: true,
        modelled: false,
        confidence: 0.95,
    }
}

fn amount(ctx: &Ctx, cell: &TableCell) -> Option<(char, f32)> {
    let lines = lines_from(ctx, &cell.words);
    let [line] = lines.as_slice() else {
        return None;
    };
    let (_, symbol) = price(&line.text(ctx))?;
    Some((symbol, line.bbox.right()))
}

/// The last column has uninterrupted borders through the item grid
/// and the summary. The other columns stop together. Keep that seam,
/// even when the remaining payment terms form a single spanning cell.
pub(in crate::layout) fn read(
    ctx: &Ctx,
    grid: &Grid,
    available: &[bool],
) -> Option<[TableNode; 2]> {
    let width = grid.cols as usize;
    if grid.ambiguous || grid.rows_only || width < 3 || grid.rows < 3 {
        return None;
    }
    let span = grid.cells.iter().find(|c| {
        c.col == 0
            && c.colspan == grid.cols - 1
            && c.rowspan >= 2
            && c.row > 0
            && c.row + c.rowspan == grid.rows
    })?;
    let split = span.row as usize;
    let mut xs: Vec<_> = grid
        .cells
        .iter()
        .filter(|c| c.row == 0 && c.rowspan == 1 && c.colspan == 1)
        .map(|c| c.rect.x)
        .collect();
    if xs.len() != width {
        return None;
    }
    xs.sort_by(f32::total_cmp);
    xs.push(
        grid.cells
            .iter()
            .find(|c| c.row == span.row && c.col + 1 == grid.cols)?
            .rect
            .right(),
    );
    let (stub, rail, right) = (xs[width - 2], xs[width - 1], xs[width]);
    let ys = &grid.row_edges;
    let end = *ys.last()?;
    let foot = lattice::paired_foot(ctx.page, rail, right, ys[0], end)?;
    // Cover every proposed cell with real segments, including the blank
    // amount bands which generic empty-track removal might discard.
    if lattice::closed_cells(ctx.page, &xs, &ys[..=split]).len() != split * width
        || lattice::closed_cells(ctx.page, &[rail, right], &ys[split..]).len()
            != span.rowspan as usize
    {
        return None;
    }
    let mut lower = ys[split..].to_vec();
    // Endpoints below the last bar only establish a row if its height
    // agrees with the surrounding bands. Never reach down to a footer.
    if foot > end {
        let mut heights: Vec<_> = lower.windows(2).map(|y| y[1] - y[0]).collect();
        heights.sort_by(f32::total_cmp);
        let typical = heights[(heights.len() - 1) / 2];
        if typical <= 0.
            || !(0.5..=2.).contains(&((foot - end) / typical))
            || ctx.page.rules.iter().any(|r| {
                r.right() > stub
                    && r.x < rail - 1.
                    && r.y > end + 1.
                    && r.bottom() < foot - 1.
                    && r.w > 0.5 * (rail - stub)
            })
        {
            return None;
        }
    }
    if foot > end {
        lower.push(foot)
    }
    let mut upper = ys[..=split].to_vec();
    upper.insert(0, ys[0] - (ys[1] - ys[0]));
    let mut items = matrix(&xs, &upper, true);
    let mut summary = matrix(&[stub, rail, right], &lower, false);
    let em = ctx.stats.body;
    let mut headings = Vec::new();
    for (i, w) in ctx.page.words.iter().enumerate() {
        let b = w.bbox;
        let x = b.cx();
        let y = b.cy();
        let (t, edges, col, overhang) = if items.bbox.contains_center(&b) {
            let c = xs
                .partition_point(|v| *v <= x)
                .saturating_sub(1)
                .min(width - 1);
            (&mut items, &upper, c, false)
        } else if summary.bbox.contains_center(&b) {
            // A colon can sit just beyond the interrupted label column.
            let colon = x >= rail && w.text.trim() == ":" && b.right() <= rail + em;
            (
                &mut summary,
                &lower,
                usize::from(x >= rail && !colon),
                colon,
            )
        } else {
            // A fragment across the inferred left divider may continue
            // payment terms. Require a gutter, including on blank rows.
            if b.x < stub && b.right() >= stub - em && b.y < foot && b.bottom() > lower[0] {
                return None;
            }
            if b.intersection_area(&items.bbox) > 0. || b.intersection_area(&summary.bbox) > 0. {
                return None;
            }
            continue;
        };
        if !available[i]
            || w.rotated
            || w.hidden
            || w.excluded.is_some()
            || w.origin != Origin::Native
        {
            return None;
        }
        let r = edges
            .partition_point(|v| *v <= y)
            .saturating_sub(1)
            .min(edges.len() - 2);
        let c = &mut t.cells[r * t.cols as usize + col];
        let bounds = c.rect.grow(1.);
        if (!bounds.contains_point(b.x, b.y) || !bounds.contains_point(b.right(), b.bottom()))
            && (!overhang || b.y < c.rect.y || b.bottom() > c.rect.bottom())
        {
            return None;
        }
        if c.words.len() >= 128 {
            return None;
        }
        if c.header {
            headings.push(i as u32)
        }
        c.words.push(i as u32);
    }
    // Only take an outside heading when a single line of labels names
    // all columns and fits completely above the top edge.
    let first = &items.cells[..width];
    if first.iter().any(|c| {
        !c.words
            .iter()
            .any(|&i| ctx.word(i).text.chars().any(char::is_alphabetic))
    }) {
        return None;
    }
    let mut top = f32::INFINITY;
    let mut mid = f32::NEG_INFINITY;
    let mut base = f32::INFINITY;
    for id in headings {
        let b = ctx.word(id).bbox;
        top = top.min(b.y);
        mid = mid.max(b.y);
        base = base.min(b.bottom());
    }
    if mid >= base || ys[0] - base > 2. * em {
        return None;
    }
    items.bbox = Rect::from_edges(items.bbox.x, top, items.bbox.right(), items.bbox.bottom());
    for c in &mut items.cells[..width] {
        c.rect = Rect::from_edges(c.rect.x, top, c.rect.right(), c.rect.bottom())
    }
    let mut prices = items
        .cells
        .chunks_exact(width)
        .skip(1)
        .filter(|row| !row[width - 1].words.is_empty());
    let first = prices.next()?;
    let (symbol, edge) = amount(ctx, &first[width - 1])?;
    if first[0].words.is_empty()
        || prices.any(|row| {
            amount(ctx, &row[width - 1]).is_none_or(|(s, x)| s != symbol || (x - edge).abs() > em)
        })
    {
        return None;
    }
    let mut populated = 0;
    for (r, row) in summary.cells.chunks_exact(2).enumerate() {
        let label = lines_from(ctx, &row[0].words);
        let first = label.first()?.bbox;
        if label.len() > 2
            || label.iter().any(|l| (l.bbox.x - stub).abs() > em)
            || label.last()?.bbox.y - first.bottom() > em
            || row[0].words.iter().any(|&i| {
                let colon = ctx.word(i);
                colon.bbox.cx() >= rail
                    && (colon.text.trim() != ":"
                        || !row[0].words.iter().any(|&j| {
                            let w = ctx.word(j);
                            w.text.chars().any(char::is_alphabetic)
                                && w.bbox.overlap_y(&colon.bbox) > 0.
                                && (0.0..=em).contains(&(colon.bbox.x - w.bbox.right()))
                        }))
            })
            || !row[0]
                .words
                .iter()
                .any(|&i| ctx.word(i).text.chars().any(char::is_alphabetic))
        {
            return None;
        }
        if row[1].words.is_empty() {
            if r == 0 || r + 1 == summary.rows as usize {
                return None;
            }
            continue;
        }
        let (s, x) = amount(ctx, &row[1])?;
        let ink = ctx.word(row[1].words[0]).bbox;
        if s != symbol
            || (x - edge).abs() > em
            || !label.iter().any(|l| l.bbox.overlap_y(&ink) > 0.)
        {
            return None;
        }
        populated += 1;
    }
    if populated < 3 {
        return None;
    }
    super::drop_empty_tracks(&mut items);
    Some([items, summary])
}
