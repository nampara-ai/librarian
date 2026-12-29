//! Distinct period comparisons are sometimes predicted as one wide cell.
//! Restore the printed division only when separate strokes support it,
//! the period labels repeat in the columns below and their measures agree.
use super::super::Rect;
use super::{Ctx, TableCell, TableNode};

fn periods<'a>(ctx: &'a Ctx, words: &[u32]) -> Vec<&'a str> {
    words
        .iter()
        .map(|&id| ctx.word(id).text.as_str())
        .filter(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()))
        .collect()
}

fn labels(ctx: &Ctx, title: &TableCell, leaves: &[TableCell]) -> Option<Vec<TableCell>> {
    if title.words.len() < 4
        || title.words.len() > 64
        || !title.header
        || title.rowspan != 1
        || title.colspan as usize != leaves.len()
        || leaves.iter().enumerate().any(|(i, c)| {
            c.col != title.col + i as u32
                || !c.header
                || c.colspan != 1
                || c.rowspan != 1
                || c.words.is_empty()
        })
    {
        return None;
    }
    let words = |cell: &TableCell| {
        cell.words
            .iter()
            .map(|&id| ctx.word(id).text.as_str())
            .collect::<Vec<_>>()
    };
    let first = ctx.word(title.words[0]);
    let size = first.size.max(1.0);
    let mut runs: Vec<_> = ctx
        .page
        .rules
        .iter()
        .filter(|r| {
            r.h <= 1.5
                && r.w > 3.0 * size
                && (r.cy() - title.rect.bottom()).abs() <= size
                && r.cy() >= first.bbox.bottom() - 0.5
                && r.x >= title.rect.x - size
                && r.right() <= title.rect.right() + size
        })
        .collect();
    runs.sort_by(|a, b| a.x.total_cmp(&b.x));
    runs.dedup_by(|a, b| {
        (a.x - b.x).abs() < 1.0
            && (a.right() - b.right()).abs() < 1.0
            && (a.cy() - b.cy()).abs() < 1.0
    });
    if runs.len() < 2
        || !leaves.len().is_multiple_of(runs.len())
        || runs
            .windows(2)
            .any(|p| p[1].x <= p[0].right() || (p[1].cy() - p[0].cy()).abs() > 1.0)
    {
        return None;
    }
    let width = leaves.len() / runs.len();
    if width < 3 {
        return None;
    }
    let groups = leaves.chunks_exact(width);
    let mut seen = std::collections::BTreeSet::new();
    let mut result = Vec::new();
    let mut rest = title.words.as_slice();
    for (g, r) in groups.zip(runs) {
        let left = g[0].rect.x;
        let right = g.last()?.rect.right();
        if (r.x - left).abs() > 2.0 * size || (r.right() - right).abs() > 2.0 * size {
            return None;
        }
        let n = rest
            .iter()
            .take_while(|&&id| ctx.word(id).bbox.cx() <= r.right())
            .count();
        let (part, remaining) = rest.split_at(n);
        if part.iter().any(|&id| {
            let w = ctx.word(id);
            w.bbox.x < r.x - 1.0
                || w.bbox.right() > r.right() + 1.0
                || (w.bbox.cy() - first.bbox.cy()).abs() > 0.5 * size
        }) {
            return None;
        }
        let dates = periods(ctx, part);
        if dates.len() < 2 || dates.len() >= width || !seen.insert(dates.clone()) {
            return None;
        }
        for (cell, date) in g.iter().zip(&dates) {
            if periods(ctx, &cell.words) != [*date] {
                return None;
            }
        }
        for (i, measure) in g.iter().enumerate().skip(dates.len()) {
            if words(measure) != words(&leaves[i])
                || !words(measure)
                    .iter()
                    .any(|s| s.contains(char::is_alphabetic))
            {
                return None;
            }
        }
        result.push(TableCell {
            col: g[0].col,
            colspan: width as u32,
            rect: Rect::from_edges(left, title.rect.y, right, title.rect.bottom()),
            words: part.to_vec(),
            ..title.clone()
        });
        rest = remaining;
    }
    rest.is_empty().then_some(result)
}

pub(super) fn separate(ctx: &Ctx, t: &mut TableNode) {
    if !(6..=32).contains(&t.cols) || t.rows < 3 || ctx.page.rules.is_empty() {
        return;
    }
    let upper = t.cells.partition_point(|c| c.row == 0);
    if !(1..=2).contains(&upper) {
        return;
    }
    let title = &t.cells[upper - 1];
    if title.colspan < 6 || title.col + title.colspan != t.cols {
        return;
    }
    let lower = t.cells.iter().take_while(|c| c.row <= 1).count();
    let start = t.cells[..lower].partition_point(|c| c.row == 0 || c.col < title.col);
    if t.cells[..lower].iter().flat_map(|c| &c.words).any(|&id| {
        let w = ctx.word(id);
        w.origin != super::super::Origin::Native
            || w.hidden
            || w.reread
            || w.rotated
            || w.leftward
            || w.excluded.is_some()
    }) {
        return;
    }
    if let Some(cells) = labels(ctx, title, &t.cells[start..lower]) {
        t.cells.splice(upper - 1..upper, cells);
    }
}
