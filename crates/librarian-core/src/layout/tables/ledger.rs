//! A summary, followed by a grid, can be predicted as a single table.
//! Use the independently located question block and drawn cell edges
//! only where they agree with the actual column labels and visible text.
use super::super::{
    Origin, PageInput, Rect, RegionKind,
    geom::union_all,
    lattice::{Grid, closed_cells},
};
use super::{Ctx, TableCell, TableNode};

// Use the same evidence at grid separation and at final layout. A
// standalone two-column prediction is not by itself permission to
// flatten OCR or cells with explicit word assignments.
pub(in crate::layout) fn question(page: &PageInput, key: &[u32], value: &[u32]) -> bool {
    let Some((&last, rest)) = key.split_last() else {
        return false;
    };
    if value.is_empty() {
        return false;
    }
    let word = |id: u32| &page.words[id as usize];
    let label = |id: u32| word(id).text.trim_end().ends_with(['?', ':']);
    let a = word(key[0]);
    let b = word(value[0]);
    label(last)
        && !rest.iter().copied().any(label)
        && key
            .iter()
            .any(|&id| word(id).text.chars().any(char::is_alphabetic))
        && key.iter().all(|&id| word(id).bbox.right() <= b.bbox.x)
        && key.iter().chain(value).all(|&id| {
            let w = word(id);
            w.origin == Origin::Native
                && !w.rotated
                && !w.reread
                && !w.hidden
                && !w.leftward
                && w.excluded.is_none()
                && (w.bbox.cy() - a.bbox.cy()).abs() <= 0.5 * a.size
        })
}

pub(in crate::layout) fn field_region(page: &PageInput, all: &Rect) -> bool {
    all.area() > 0.0
        && page.regions.iter().flatten().any(|r| {
            r.kind == RegionKind::KeyValueRegion
                && r.bbox.grow(2.0).intersection_area(all) > 0.98 * all.area()
                && r.bbox.area() < 1.25 * all.area()
        })
}

fn questions(ctx: &Ctx, t: &TableNode) -> Option<Vec<TableCell>> {
    let mut out = Vec::new();
    for row in t.cells.chunk_by(|a, b| a.row == b.row) {
        let mut occupied = row.iter().filter(|c| !c.words.is_empty());
        let key = occupied.next()?;
        let value = occupied.next()?;
        if occupied.next().is_some() {
            break;
        }
        if key.col != 0
            || value.col != 1
            || key.colspan != 1
            || value.colspan != 1
            || !question(ctx.page, &key.words, &value.words)
            || key.row as usize != out.len() / 2
        {
            return None;
        }
        for c in [key, value] {
            let mut field = c.clone();
            field.header = false;
            out.push(field);
        }
    }
    let all = union_all(
        out.iter()
            .flat_map(|c| c.words.iter())
            .map(|id| ctx.word(*id).bbox),
    );
    if out.len() < 4 || !field_region(ctx.page, &all) {
        return None;
    }
    Some(out)
}

fn schedule(ctx: &Ctx, table: &TableNode, g: &Grid, start: u32) -> Option<TableNode> {
    let cols = g.cols as usize;
    if g.rows_only
        || g.ambiguous
        || g.cells.len() != cols * g.rows as usize
        || g.cells.iter().any(|c| c.rowspan != 1 || c.colspan != 1)
    {
        return None;
    }
    let mut xs: Vec<_> = g.cells.iter().take(cols).map(|c| c.rect.x).collect();
    xs.push(g.bbox.right());
    if closed_cells(ctx.page, &xs, &g.row_edges).len() != g.cells.len() {
        return None;
    }
    let mut data = vec![Vec::new(); g.cells.len() + 2 * cols];
    let mut lo = g.bbox.y;
    let mut hi = g.bbox.bottom();
    // The physical grid may correct column boundaries. Never collapse
    // distinct predicted transactions into one record or one footer.
    let mut source = vec![None; g.rows as usize + 2];
    for (src, id) in table
        .cells
        .iter()
        .filter(|c| c.row >= start)
        .flat_map(|c| c.words.iter().map(|&id| (c.row, id)))
    {
        let w = ctx.word(id);
        let r = w.bbox;
        let col = xs.partition_point(|&x| x <= r.cx()).checked_sub(1)?;
        if col >= cols || r.x < xs[col] - 1.0 || r.right() > xs[col + 1] + 1.0 {
            return None;
        }
        let row = g.row_edges.partition_point(|&y| y <= r.cy());
        if row > 0 && source.get_mut(row)?.replace(src).is_some_and(|r| r != src) {
            return None;
        }
        if row == 0 {
            if !ctx.font(id)?.bold || r.bottom() > g.bbox.y + 1.0 {
                return None;
            }
            lo = lo.min(r.y);
        } else if row == g.row_edges.len() {
            if r.y < g.bbox.bottom() - 1.0 {
                return None;
            }
            hi = hi.max(r.bottom());
        } else if r.y < g.row_edges[row - 1] - 1.0 || r.bottom() > g.row_edges[row] + 1.0 {
            return None;
        }
        data[row * cols + col].push(id);
    }
    // A complete heading aligned with the first record. A second body
    // label or a sentence below the grid must not become a total.
    let size = ctx.stats.body.max(1.0);
    if lo >= g.bbox.y || g.bbox.y - lo > 2.5 * size || hi - g.bbox.bottom() > 2.5 * size {
        return None;
    }
    let mut ys = vec![lo];
    ys.extend_from_slice(&g.row_edges);
    if hi > g.bbox.bottom() {
        let footer = &data[data.len() - cols..];
        let anchor = ctx.word(*footer[0].first()?).bbox.cy();
        if footer
            .iter()
            .flatten()
            .any(|&id| (ctx.word(id).bbox.cy() - anchor).abs() > 0.5 * size)
            || footer[1].is_empty()
            || footer[2..].iter().any(|c| !c.is_empty())
            || !footer[0]
                .iter()
                .any(|&id| ctx.word(id).text.chars().any(char::is_alphabetic))
            || !footer[1]
                .iter()
                .any(|&id| ctx.word(id).text.chars().any(|c| c.is_ascii_digit()))
        {
            return None;
        }
        ys.push(hi);
    } else {
        data.truncate(data.len() - cols)
    }
    for i in 0..cols {
        let header = &data[i];
        let head = union_all(header.iter().map(|&id| ctx.word(id).bbox));
        let value = union_all(data[i + cols].iter().map(|&id| ctx.word(id).bbox));
        if header.is_empty()
            || data[i + cols].is_empty()
            || (head.x - value.x).abs() > size
            || !header
                .iter()
                .any(|&id| ctx.word(id).text.chars().any(char::is_alphabetic))
        {
            return None;
        }
    }
    let cells = data
        .into_iter()
        .enumerate()
        .map(|(i, words)| {
            let row = i / cols;
            let col = i % cols;
            TableCell {
                row: row as u32,
                col: col as u32,
                rowspan: 1,
                colspan: 1,
                header: row == 0,
                words,
                rect: Rect::from_edges(xs[col], ys[row], xs[col + 1], ys[row + 1]),
            }
        })
        .collect();
    Some(TableNode {
        bbox: Rect::from_edges(xs[0], lo, xs[cols], hi),
        rows: ys.len() as u32 - 1,
        cols: g.cols,
        cells,
        ruled: true,
        modelled: true,
        confidence: table.confidence,
    })
}

pub(in crate::layout) fn separate(
    ctx: &Ctx,
    t: &mut TableNode,
    grids: &[Grid],
) -> Option<TableNode> {
    if !t.modelled
        || !(3..=24).contains(&t.cols)
        || !(4..=128).contains(&t.rows)
        || t.cells.iter().any(|c| c.rowspan != 1)
        || t.words().any(|id| {
            let w = ctx.word(id);
            w.origin != Origin::Native
                || w.rotated
                || w.reread
                || w.hidden
                || w.leftward
                || w.excluded.is_some()
        })
        || ctx
            .page
            .regions
            .iter()
            .flatten()
            .any(|r| r.spelled() && r.bbox.intersection_area(&t.bbox) > 0.0)
    {
        return None;
    }
    let mut frames = grids.iter().filter(|g| {
        g.cols == t.cols
            && g.rows <= t.rows
            && g.bbox.w >= 0.9 * t.bbox.w
            && t.bbox.grow(2.0).intersection_area(&g.bbox) > 0.99 * g.bbox.area()
    });
    let g = frames.next()?;
    if frames.next().is_some() {
        return None;
    }
    let fields = questions(ctx, t)?;
    let rows = (fields.len() / 2) as u32;
    let sheet = schedule(ctx, t, g, rows)?;
    let rect = union_all(fields.iter().map(|c| c.rect));
    if rect.bottom() > sheet.bbox.y
        || fields.iter().map(|c| c.words.len()).sum::<usize>() + sheet.words().count()
            != t.words().count()
    {
        return None;
    }
    t.cells = fields;
    t.rows = rows;
    t.cols = 2;
    t.bbox = rect;
    Some(sheet)
}
