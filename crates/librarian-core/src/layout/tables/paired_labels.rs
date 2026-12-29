//! A printed group heading can cover two fields even when the model
//! gives both to one column. Require a repeated subheading in the next
//! group, measured dividers and independent alignment in the body.
use super::{Ctx, Rect, TableCell, TableNode, lines_from, union_all};

fn between(ctx: &Ctx, left: f32, right: f32, y: f32) -> Option<f32> {
    let mut centers = ctx
        .page
        .fills
        .iter()
        .chain(&ctx.page.rules)
        .filter(|r| {
            r.h > 4. * r.w
                && r.h > ctx.stats.body
                && r.y < y
                && r.bottom() > y
                && r.cx() > left
                && r.cx() < right
        })
        .map(Rect::cx);
    let center = centers.next()?;
    centers.all(|x| (x - center).abs() <= 1.).then_some(center)
}

fn split(ctx: &Ctx, rows: &[TableCell], n: usize, j: usize) -> Option<(f32, f32, f32)> {
    let (top, labels) = rows.split_at(n);
    let first = &labels[j];
    let next = &labels[j + 1];
    if top[j].words.is_empty()
        || labels[j - 1].words.is_empty()
        || next.words.len() < 2
        || next.words.len() >= first.words.len()
        || first.words.len() > 24
    {
        return None;
    }
    let (prefix, suffix) = first.words.split_at(first.words.len() - next.words.len());
    if !suffix
        .iter()
        .zip(&next.words)
        .all(|(&a, &b)| ctx.word(a).text == ctx.word(b).text)
    {
        return None;
    }
    let extent = |ids: &[u32]| union_all(ids.iter().map(|id| ctx.word(*id).bbox));
    let (heading, part, sub) = (extent(&top[j].words), extent(prefix), extent(suffix));
    let size = ctx.stats.body.max(1.);
    let tol = 0.35 * size;
    if !part.finite()
        || !heading.finite()
        || heading.w <= 0.
        || sub.x <= part.right()
        || (part.cy() - sub.cy()).abs() > tol
        || part.w < size
        || (sub.cy() - extent(&next.words).cy()).abs() > tol
    {
        return None;
    }
    let before = between(
        ctx,
        extent(&labels[j - 1].words).right(),
        part.x,
        heading.cy(),
    )?;
    let after = between(ctx, sub.right(), extent(&next.words).x, heading.cy())?;
    if (heading.cx() - (before + after) * 0.5).abs() > tol
        || heading.x < before
        || heading.right() > after
    {
        return None;
    }
    let at = 0.5 * (part.right() + sub.x);
    let mut pairs = 0;
    let mut count = 0;
    let mut right_edge = part.right();
    let mut gap = sub.x;
    for cell in labels.iter().skip(n + j).step_by(n) {
        let (a, b): (Vec<_>, Vec<_>) = cell
            .words
            .iter()
            .copied()
            .partition(|id| ctx.word(*id).bbox.cx() < at);
        if !a.is_empty() {
            let x = extent(&a);
            if x.x < before
                || x.right() >= at
                || (x.cx() - part.cx()).abs() > tol
                || lines_from(ctx, &a).len() != 1
            {
                return None;
            }

            right_edge = right_edge.max(x.right());
            count += 1;
        }
        if !b.is_empty() {
            let x = extent(&b);
            if x.x <= at || x.right() > after || (x.x - sub.x).abs() > tol {
                return None;
            }
            gap = gap.min(x.x);
            if !a.is_empty() {
                pairs += 1;
            }
        }
    }
    if pairs < 3 || count < 4 || gap - right_edge < 0.35 * size {
        return None;
    }
    Some((before, (gap + right_edge) * 0.5, after))
}

// A short emphasized parent may have been assigned to the same row
// as the first indented option. Require another option underneath, a
// matching parent afterwards and costs aligned only with the options.
fn subheading(ctx: &Ctx, rows: &[TableCell], n: usize) -> Option<(Vec<u32>, Vec<u32>, f32)> {
    if rows.len() < n * 3 {
        return None;
    }
    let lines = lines_from(ctx, &rows[0].words);
    let [label, option] = lines.as_slice() else {
        return None;
    };
    let below = lines_from(ctx, &rows[n].words);
    let peers = lines_from(ctx, &rows[2 * n].words);
    let ([other], [peer]) = (below.as_slice(), peers.as_slice()) else {
        return None;
    };
    let size = ctx.stats.body.max(1.);
    let tol = size * 0.35;
    let style = |l: &super::super::text::Line| (l.bold, l.italic);
    if !(label.bold || label.italic)
        || label.words.len() > 6
        || style(label) != style(peer)
        || style(label) == style(option)
        || style(option) != style(other)
        || (peer.bbox.x - label.bbox.x).abs() > tol
        || option.bbox.x - label.bbox.x < size * 0.7
        || (other.bbox.x - option.bbox.x).abs() > tol
        || option.bbox.y <= label.bbox.bottom()
        || ((option.baseline - label.baseline) - (other.baseline - option.baseline)).abs() > tol
        || label.words.len() + option.words.len() != rows[0].words.len()
    {
        return None;
    }
    let mut top = option.bbox.y;
    let mut matches = 0;
    for (x, y) in rows[1..n].iter().zip(&rows[n + 1..2 * n]) {
        if x.words.is_empty() && y.words.is_empty() {
            continue;
        }
        let current = lines_from(ctx, &x.words);
        let following = lines_from(ctx, &y.words);
        let ([a], [b]) = (current.as_slice(), following.as_slice()) else {
            return None;
        };
        if (a.baseline - option.baseline).abs() > tol
            || (b.baseline - other.baseline).abs() > tol
            || a.bbox.y <= label.bbox.bottom()
        {
            return None;
        }
        top = top.min(a.bbox.y);
        matches += 1;
    }
    if matches < 2 {
        return None;
    }
    let cut = (label.bbox.bottom() + top) * 0.5;
    (rows[..n]
        .iter()
        .all(|c| c.rect.y < cut && c.rect.bottom() > cut))
    .then(|| (label.words.clone(), option.words.clone(), cut))
}

fn expand(ctx: &Ctx, t: &mut TableNode, j: usize, before: f32, cut: f32, after: f32) -> Option<()> {
    let n = t.cols as usize;
    let rows = t.cells.chunks_exact(n);
    let merged = j == 2
        && !t.cells[0].words.is_empty()
        && t.cells[1].words.is_empty()
        && ctx.page.fills.iter().any(|r| {
            (r.x - t.bbox.x).abs() < 2.
                && (r.right() - before).abs() < 2.
                && r.y < t.cells[0].rect.cy()
                && r.bottom() > t.cells[0].rect.cy()
                && r.h > ctx.stats.body
        });
    let mut result = Vec::with_capacity(t.cells.len() + t.rows as usize);
    let mut start = 0;
    let mut extra = 0;
    for (index, row) in rows.enumerate() {
        let header = row[0].row == 0;
        let separate = if index >= 2 {
            subheading(ctx, &t.cells[index * n..], n)
        } else {
            None
        };
        for (i, c) in row.iter().enumerate() {
            // Inspect both halves before assigning any words. Edges outside
            // this group are unchanged and may already have label overhang.
            if c.words.iter().any(|&id| {
                let w = ctx.word(id);
                let x = w.bbox;
                w.rotated
                    || (i + 1 == j && x.right() > before + 1.)
                    || (i == j + 1 && x.x < after - 1.)
                    || (i == j
                        && (x.x < before - 1.
                            || x.right() > after + 1.
                            || (!header && x.x < cut && x.right() > cut)))
            }) {
                return None;
            }
            let mut field = c.clone();
            if header && merged && i < j {
                if i == 1 {
                    continue;
                }
                field.colspan = 2;
                field.rect.w = before - field.rect.x;
            } else if i + 1 == j {
                field.rect.w = before - field.rect.x;
            } else if i == j {
                field.rect.x = before;
                if header {
                    field.colspan = 2;
                    field.rect.w = after - before;
                } else {
                    let (left, right) = c
                        .words
                        .iter()
                        .copied()
                        .partition(|id| ctx.word(*id).bbox.cx() < cut);
                    field.words = left;
                    field.rect.w = cut - before;
                    result.push(field);
                    field = TableCell {
                        words: right,
                        col: c.col + 1,
                        rect: Rect::new(cut, c.rect.y, after - cut, c.rect.h),
                        ..c.clone()
                    };
                }
            } else if i > j {
                field.col += 1;
                if i == j + 1 {
                    field.rect.w = field.rect.right() - after;
                    field.rect.x = after;
                }
            }
            if field.rect.w <= 0. {
                return None;
            }
            result.push(field);
        }
        let last = result.len();
        for cell in &mut result[start..] {
            cell.row += extra;
        }
        if let Some((label, option, y)) = separate {
            for index in start..last {
                let cell = &mut result[index];
                let mut next = cell.clone();
                next.row += 1;
                next.rect.h = next.rect.bottom() - y;
                next.rect.y = y;
                cell.rect.h = y - cell.rect.y;
                cell.words.clear();
                result.push(next);
            }
            result[start].words = label;
            result[last].words = option;
            extra += 1;
        }
        start = result.len();
    }
    t.rows += extra;
    t.cells = result;
    t.cols += 1;
    Some(())
}

pub(super) fn grouped(ctx: &Ctx, table: &mut TableNode) {
    if !(3..=48).contains(&table.cols) || !(6..=400).contains(&table.rows) {
        return;
    }
    let n = table.cols as usize;
    if table.cells.len() != table.rows as usize * n
        || table.cells.iter().enumerate().any(|(i, c)| {
            c.col as usize != i % n
                || c.row as usize != i / n
                || c.colspan != 1
                || c.rowspan != 1
                || c.header != (c.row < 2)
        })
    {
        return;
    }
    let mut options =
        (1..n - 1).filter_map(|j| split(ctx, &table.cells, n, j).map(|edges| (j, edges)));
    if let Some((j, (left, mid, right))) = options.next()
        && options.next().is_none()
    {
        let _ = expand(ctx, table, j, left, mid, right);
    }
}
