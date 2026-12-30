//! Schedule headings sometimes sit inside a model's table box. Only
//! separate a heading when the printed column labels delimit both sides.
use super::{Ctx, Line, Rect, TableCell, TableNode, lines_from, union_all};

// A continued schedule may start with a record or its trailing prose.
// A local section divider and a matching record on the other side
// distinguish a carried paragraph from a wrapped column name.
pub(super) fn carried_records(ctx: &Ctx, table: &TableNode) -> bool {
    if table.rows < 3 || table.cols < 3 {
        return false;
    }
    let bold = |id: &u32| ctx.font(*id).is_some_and(|f| f.bold);
    let divider = |c: &TableCell| {
        c.col == 0
            && c.colspan == table.cols
            && c.rowspan == 1
            && !c.words.is_empty()
            && c.words.iter().all(bold)
    };
    let Some(band) = table.cells.iter().find(|c| c.row < 2 && divider(c)) else {
        return false;
    };
    let (left, right) = if band.row == 0 {
        // A spanning title over a real header is common. Require another
        // matching divider further down, each followed by body type.
        let Some(next) = table.cells.iter().find(|c| c.row > 1 && divider(c)) else {
            return false;
        };
        if ctx.word(next.words[0]).font != ctx.word(band.words[0]).font {
            return false;
        }
        (1, next.row + 1)
    } else {
        (0, 2)
    };
    let record = |row, fragment: bool| {
        let mut cells = table.cells.iter().filter(|c| c.row == row);
        let key = cells.next()?;
        if key.col != 0 || key.colspan != 1 || key.rowspan != 1 {
            return None;
        }
        if key.words.is_empty() {
            if !fragment || cells.clone().filter(|c| !c.words.is_empty()).count() != 1 {
                return None;
            }
        } else if key.words.len() > 16
            || !key.words.iter().all(bold)
            || lines_from(ctx, &key.words).len() != 1
        {
            return None;
        }
        let prose = cells.max_by_key(|c| c.words.len())?;
        let first = ctx.word(*prose.words.first()?);
        (prose.colspan == 1
            && prose.rowspan == 1
            && (12..=512).contains(&prose.words.len())
            && !bold(&prose.words[0])
            && prose.words.iter().all(|id| {
                let w = ctx.word(*id);
                w.font == first.font
                    && w.origin == crate::layout::Origin::Native
                    && !w.hidden
                    && !w.rotated
                    && !w.reread
            })
            && lines_from(ctx, &prose.words).len() >= 4)
            .then_some((prose.col, first.font))
    };
    record(right, false).is_some_and(|key| record(left, left == 0) == Some(key))
}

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
fn restart(ctx: &Ctx, t: &TableNode) -> Option<(TableNode, Vec<u32>, TableNode)> {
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

// The top rule tracks the panel width, not the length of its title.
// Require a bold, left-aligned label directly below it.
fn overline(ctx: &Ctx, frame: Rect, label: &Line) -> bool {
    let size = label.size;
    label.bold
        && label.words.len() > 1
        && (label.bbox.x - frame.x).abs() < size
        && ctx.page.rules.iter().any(|r| {
            r.h <= 1.5
                && (r.x - frame.x).abs() < size
                && (r.right() - frame.right()).abs() < size
                && r.cy() <= label.bbox.y
                && label.bbox.y - r.cy() < size
        })
}

// A bold title can share the first model cell with a column label.
// The other columns need their own underlined labels on that line.
fn titled(ctx: &Ctx, t: &TableNode) -> Option<Panel> {
    if t.cols < 3 || t.rows < 3 {
        return None;
    }
    let row = t.cells.get(..t.cols as usize)?;
    let first = row.first()?;
    if !row.iter().all(|c| c.header) {
        return None;
    }
    let lines = lines_from(ctx, &first.words);
    let [title, field] = lines.as_slice() else {
        return None;
    };
    if field.bbox.x - title.bbox.x < title.size
        || field.bbox.y - title.bbox.bottom() < title.size
        || !overline(ctx, t.bbox, title)
        || !labels(ctx, row, 0)
    {
        return None;
    }
    let mut table = t.clone();
    table.cells[0].words = field.words.clone();
    let y = bounds(ctx, &table.cells).y;
    if y - title.bbox.bottom() < title.size {
        return None;
    }
    start_at(&mut table, y)?;
    Some((title.words.clone(), table))
}

// A different layout stacks short label/value lists under separate
// rules. Both labels and figures must survive as unspanned pairs.
fn paired(ctx: &Ctx, t: &TableNode) -> Option<Vec<Panel>> {
    if t.cols != 2 || t.rows < 6 || t.cells.iter().any(|c| c.rowspan != 1) {
        return None;
    }
    let mut panels: Vec<Panel> = Vec::new();
    let mut rows = t
        .cells
        .chunk_by(|a, b| a.row == b.row)
        .enumerate()
        .peekable();
    while let Some((index, heading)) = rows.next() {
        let label = match heading {
            [a] if a.colspan == 2 => a,
            [a, b] if b.words.is_empty() => a,
            _ => return None,
        };
        let lines = lines_from(ctx, &label.words);
        let [title] = lines.as_slice() else {
            return None;
        };
        if panels
            .last()
            .is_some_and(|(_, p)| p.bbox.bottom() > title.bbox.y)
            || index != label.row as usize
            || label.col != 0
            || !overline(ctx, t.bbox, title)
        {
            return None;
        }
        let mut cells = Vec::new();
        while let Some((i, [key, value])) = rows.peek().copied() {
            if value.words.is_empty() {
                break;
            }
            if key.col != 0
                || value.col != 1
                || key.colspan != 1
                || value.colspan != 1
                || key.row as usize != i
                || key.header
                || value.header
            {
                return None;
            }
            let keys = lines_from(ctx, &key.words);
            let [name] = keys.as_slice() else { return None };
            if name.bold
                || name.bbox.x - title.bbox.x < title.size
                || !name.text(ctx).ends_with(':')
                || !value
                    .words
                    .iter()
                    .any(|&id| ctx.word(id).text.contains(|c: char| c.is_ascii_digit()))
                || value
                    .words
                    .iter()
                    .any(|&id| ctx.word(id).text.contains(char::is_alphabetic))
            {
                return None;
            }
            let row = (cells.len() / 2) as u32;
            cells.push(TableCell { row, ..key.clone() });
            cells.push(TableCell {
                row,
                ..value.clone()
            });
            rows.next();
        }
        if cells.len() < 4 {
            return None;
        }
        let ink = bounds(ctx, &cells);
        if ink.y - title.bbox.bottom() < title.size {
            return None;
        }
        let mut part = TableNode {
            rows: (cells.len() / 2) as u32,
            cells,
            ..*t
        };
        start_at(&mut part, ink.y)?;
        let bottom = part.cells.last()?.rect.bottom().min(t.bbox.bottom());
        if bottom < ink.bottom() {
            return None;
        }
        part.bbox.h = bottom - part.bbox.y;
        panels.push((title.words.clone(), part))
    }
    (panels.len() > 1).then_some(panels)
}

type Panel = (Vec<u32>, TableNode);

pub(in crate::layout) fn divide(ctx: &Ctx, t: &TableNode) -> Option<Vec<Panel>> {
    if ctx.page.rules.is_empty() {
        return None;
    }
    if t.cols == 2 {
        return paired(ctx, t);
    }
    if let Some((carry, caption, body)) = restart(ctx, t) {
        return Some(vec![(Vec::new(), carry), (caption, body)]);
    }
    titled(ctx, t).map(|panel| vec![panel])
}
