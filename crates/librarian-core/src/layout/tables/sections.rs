//! Schedule headings sometimes sit inside a model's table box. Only
//! separate a heading when the printed column labels delimit both sides.
use super::{Ctx, Line, Rect, TableCell, TableNode, lines_from, union_all};

fn marked(ctx: &Ctx, line: &Line) -> bool {
    line.words.iter().all(|&id| ctx.word(id).marks.underline)
}

// A complete, unspanned band with one independently underlined label
// per column. The underlines must terminate on a common baseline.
fn labels(ctx: &Ctx, cells: &[TableCell], row: u32) -> bool {
    let mut base: Option<f32> = None;
    cells.iter().enumerate().all(|(col, c)| {
        if c.row != row || c.col as usize != col || c.rowspan != 1 || c.colspan != 1 {
            return false;
        }
        let lines = lines_from(ctx, &c.words);
        let Some(last) = lines.last() else {
            return false;
        };
        let y = *base.get_or_insert(last.baseline);
        (last.baseline - y).abs() < 0.35 * last.size
            && marked(ctx, last)
            && c.words
                .iter()
                .any(|&id| ctx.word(id).text.contains(char::is_alphabetic))
    })
}

fn bounds(ctx: &Ctx, cells: &[TableCell]) -> Rect {
    union_all(
        cells
            .iter()
            .flat_map(|c| &c.words)
            .map(|&id| ctx.word(id).bbox),
    )
}

// Limit the upper edge of the table and the cells that touch it to
// the new first row. Leave horizontal cell addresses unchanged.
fn start_at(t: &mut TableNode, y: f32) -> Option<()> {
    if y >= t.bbox.bottom() {
        return None;
    }
    t.bbox = Rect::from_edges(t.bbox.x, y, t.bbox.right(), t.bbox.bottom());
    for c in t.cells.iter_mut().filter(|c| c.row == 0) {
        if y >= c.rect.bottom() {
            return None;
        }
        c.rect = Rect::from_edges(c.rect.x, y, c.rect.right(), c.rect.bottom());
    }
    Some(())
}

/// A carried heading at the top of a sheet can have no data under it.
/// Keep it as a header-only table. The following schedule has its own
/// caption and labels, which can differ from the carried ones.
pub(in crate::layout) fn restart(
    ctx: &Ctx,
    t: &TableNode,
) -> Option<(TableNode, Vec<u32>, TableNode)> {
    if t.cols < 3 || t.rows < 4 {
        return None;
    }
    let n = t.cols as usize;
    let end = t.cells.iter().position(|c| !c.header)?;
    let banner = t.cells.get(end)?;
    if end < n
        || banner.col != 0
        || banner.colspan != t.cols
        || banner.rowspan != 1
        || banner.row == 0
        || end != banner.row as usize * n
        || banner.row + 2 >= t.rows
    {
        return None;
    }
    let (carry, rest) = t.cells.split_at(end);
    let (first, data) = (carry.get(..n)?, rest.get(1..)?);
    let next = data.get(..n)?;
    if !labels(ctx, &carry[end - n..], banner.row - 1)
        || !labels(ctx, next, banner.row + 1)
        || !carry.iter().enumerate().all(|(i, c)| {
            c.row as usize == i / n
                && c.col as usize == i % n
                && c.rowspan == 1
                && c.colspan == 1
                && !c.words.is_empty()
        })
        || data.iter().any(|c| c.row <= banner.row || c.header)
    {
        return None;
    }
    let lines = lines_from(ctx, &banner.words);
    let (caption, extras) = lines.split_first()?;
    let above = bounds(ctx, carry);
    let below = bounds(ctx, next);
    if !marked(ctx, caption)
        || caption.bbox.w < 0.35 * t.bbox.w
        || (caption.bbox.x - t.bbox.x).abs() > caption.size
        || above.bottom() >= caption.bbox.y
        || caption.bbox.bottom() >= below.y
    {
        return None;
    }

    // Collapse only stacked, one-to-one column labels. A group heading
    // spanning more than one column makes the entire split ambiguous.
    let mut head = TableNode {
        cells: first.to_vec(),
        rows: 1,
        bbox: above,
        ..*t
    };
    let mut body = TableNode {
        cells: data.to_vec(),
        rows: t.rows - banner.row - 1,
        ..*t
    };
    for c in &mut body.cells {
        c.row -= banner.row + 1;
        c.header = c.row == 0;
    }
    for (col, c) in head.cells.iter_mut().enumerate() {
        for prior in carry.iter().skip(n + col).step_by(n) {
            c.words.extend_from_slice(&prior.words);
        }
        c.rect = Rect::from_edges(c.rect.x, above.y, c.rect.right(), above.bottom());
    }
    head.bbox = Rect::from_edges(t.bbox.x, above.y, t.bbox.right(), above.bottom());

    // The model can put the top word of a tall label in the caption.
    // Require the exact same printed line at the top of that column
    // above, as well as horizontal and vertical agreement below.
    let y = match extras {
        [] => below.y,
        [tip] if tip.bbox.y > caption.bbox.bottom() && tip.bbox.bottom() < below.y => {
            let col = next
                .iter()
                .position(|c| c.rect.x <= tip.bbox.x && c.rect.right() >= tip.bbox.right())?;
            let prior = lines_from(ctx, &head.cells[col].words);
            let label = lines_from(ctx, &next[col].words);
            let top = label.first()?;
            if prior.first()?.text(ctx) != tip.text(ctx)
                || (top.bbox.cx() - tip.bbox.cx()).abs() > tip.size
                || top.baseline - tip.baseline > 2.5 * tip.size
            {
                return None;
            }
            body.cells[col].words.splice(..0, tip.words.iter().copied());
            tip.bbox.y
        }
        _ => return None,
    };
    start_at(&mut body, y)?;
    Some((head, caption.words.clone(), body))
}
