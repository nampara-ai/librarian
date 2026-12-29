//! A PDF can draw the column rules and paint one background for each
//! record, even a white one. Use that independent y axis only when it
//! tiles the body and agrees with the endpoints of every ruled cell.
use super::{Ctx, Rect, TableCell, TableNode, lines_from};

const EDGE: f32 = 1.5;

fn bands(ctx: &Ctx, table: &TableNode) -> Option<Vec<Rect>> {
    let bbox = table.bbox;
    if !table.ruled
        || table.modelled
        || !(2..=60).contains(&table.cols)
        || !(3..=4000).contains(&ctx.page.fills.len())
        || !bbox.finite()
    {
        return None;
    }
    let mut rows: Vec<_> = ctx
        .page
        .fills
        .iter()
        .copied()
        .filter(|r| {
            r.finite()
                && (r.x - bbox.x).abs() <= EDGE
                && (r.right() - bbox.right()).abs() <= EDGE
                && r.cy() > bbox.y
                && r.cy() < bbox.bottom()
        })
        .collect();
    if !(3..=400).contains(&rows.len()) {
        return None;
    }
    rows.sort_by(|a, b| a.y.total_cmp(&b.y));
    if rows[0].y <= bbox.y + EDGE
        || (rows.last()?.bottom() - bbox.bottom()).abs() > EDGE
        || rows.iter().any(|r| r.h <= 2.0 * EDGE)
        || rows
            .windows(2)
            .any(|pair| (pair[0].bottom() - pair[1].y).abs() > 0.25)
    {
        return None;
    }
    Some(rows)
}

/// Endpoints of an existing cell may lie on a stroke beside a fill.
/// The minimum band height makes the matching boundary unique.
fn edge(rows: &[Rect], y: f32) -> Option<usize> {
    let i = rows.partition_point(|r| r.y < y - EDGE);
    let edge = rows.get(i).map_or(rows.last()?.bottom(), |r| r.y);
    ((edge - y).abs() <= EDGE).then_some(i)
}

/// A split must separate at least two records with a label and an amount
/// in the same column. Never split a wrapped number, even inside one fill.
fn records(ctx: &Ctx, body: &[TableCell], cols: usize, spans: &[usize]) -> bool {
    let mut previous = vec![None; cols];
    let mut supported = false;
    let mut populated = 0;
    for (r, row) in body.chunks_exact(cols).enumerate() {
        if row[0].words.is_empty() {
            return false;
        }
        for (i, c) in row.iter().enumerate().skip(1) {
            if !c
                .words
                .iter()
                .any(|&id| ctx.word(id).text.chars().any(char::is_numeric))
                || c.words
                    .iter()
                    .any(|&id| ctx.word(id).text.chars().any(char::is_alphabetic))
            {
                continue;
            }
            if lines_from(ctx, &c.words).len() != 1 {
                return false;
            }
            let first = spans[r * cols + i];
            supported |= previous[i] == Some(first);
            previous[i] = Some(first);
        }
        populated += usize::from(row.iter().skip(1).any(|c| !c.words.is_empty()));
    }
    populated * 2 >= body.len() / cols && supported
}

// A date can sit across several measures, with the year and day over
// different columns. Recover the span from the original closed header
// before any text or numeric splitter has assigned individual words.
fn periods(ctx: &Ctx, head: &[TableCell], cols: usize) -> Option<()> {
    let (titles, labels) = head.split_at(head.len().checked_sub(cols)?);
    if labels
        .iter()
        .enumerate()
        .any(|(i, c)| c.row != 1 || c.rowspan != 1 || c.colspan != 1 || c.col as usize != i)
    {
        return None;
    }
    if titles.iter().any(|c| c.row != 0 || c.rowspan != 1)
        || titles.iter().map(|c| c.colspan as usize).sum::<usize>() != cols
    {
        return None;
    }
    let mut groups = titles.iter().filter(|c| c.colspan > 1);
    let first = groups.next()?;
    if first.col == 0 || first.col + first.colspan >= cols as u32 {
        return None;
    }
    let mut years = std::collections::HashSet::new();
    let mut next = first.col;
    let mut pattern = None;
    for c in std::iter::once(first).chain(groups) {
        if c.col != next || c.colspan != first.colspan {
            return None;
        }
        let mut dates = c
            .words
            .iter()
            .map(|&w| ctx.word(w).text.as_str())
            .filter(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()));
        let date = dates.next()?;
        if dates.next().is_some()
            || !years.insert(date)
            || !(1000..=2999).contains(&date.parse::<u32>().ok()?)
        {
            return None;
        }
        next += c.colspan;
        let fields = labels.get(c.col as usize..next as usize)?;
        if fields.iter().any(|leaf| leaf.words.is_empty()) {
            return None;
        }
        let names: Vec<Vec<_>> = fields
            .iter()
            .map(|leaf| {
                leaf.words
                    .iter()
                    .map(|&id| ctx.word(id).text.as_str())
                    .collect()
            })
            .collect();
        if names.windows(2).all(|w| w[0] == w[1])
            || pattern.as_ref().is_some_and(|same| same != &names)
        {
            return None;
        }
        pattern = Some(names);
    }
    (years.len() >= 2 && next as usize == cols).then_some(())
}

fn contains(ctx: &Ctx, cell: &TableCell) -> bool {
    let area = cell.rect.grow(EDGE);
    cell.words.iter().all(|&w| {
        let word = ctx.word(w);
        let b = word.bbox;
        !word.rotated
            && b.finite()
            && b.w > 0.0
            && b.h > 0.0
            && b.x >= area.x
            && b.y >= area.y
            && b.right() <= area.right()
            && b.bottom() <= area.bottom()
    })
}

// Preserve both levels of the original header before generic column
// or row splitters can remove blank cells or divide period captions.
pub(super) fn dated(ctx: &Ctx, table: &TableNode) -> Option<TableNode> {
    if table.cols < 5 || table.rows < 3 || !table.cells.iter().any(|c| c.row == 0 && c.colspan > 1)
    {
        return None;
    }
    let mut out = split(ctx, table, 2)?;
    let n = out.cells.partition_point(|c| c.row < 2);
    periods(ctx, &out.cells[..n], out.cols as usize)?;
    if !out.cells.iter().all(|c| contains(ctx, c)) {
        return None;
    }
    for c in &mut out.cells[..n] {
        c.header = true;
    }
    Some(out)
}

/// Preserve every original column and the leading, unpainted header.
/// Reject any ambiguous, missing or overlapping destination before making
/// a change. Numbers are only a check on the boundaries, never a sort key.
pub(super) fn read(ctx: &Ctx, table: &TableNode) -> Option<TableNode> {
    split(ctx, table, 1)
}

fn split(ctx: &Ctx, table: &TableNode, header: u32) -> Option<TableNode> {
    let rows = bands(ctx, table)?;
    let cols = table.cols as usize;
    let slots = rows.len() * cols;
    let count: usize = table.cells.iter().map(|cell| cell.words.len()).sum();
    if slots > 4 * (count + cols) {
        return None;
    }
    let mut body = vec![None; slots];
    let mut head = Vec::new();
    let mut spans = vec![0; slots];
    for c in &table.cells {
        let rect = c.rect;
        if !rect.finite() {
            return None;
        }
        if rect.bottom() <= rows[0].y + EDGE {
            if c.row >= header
                || c.rowspan != 1
                || (c.row + 1 == header && (rect.bottom() - rows[0].y).abs() > EDGE)
            {
                return None;
            }
            head.push(c.clone());
            continue;
        }
        if c.colspan != 1 || c.col >= table.cols || c.row < header {
            return None;
        }
        let start = edge(&rows, rect.y)?;
        let end = edge(&rows, rect.bottom())?;
        if end <= start {
            return None;
        }

        for (r, b) in rows.iter().enumerate().take(end).skip(start) {
            let pos = r * cols + c.col as usize;
            spans[pos] = start;
            let dest = &mut body[pos];
            if dest.is_some() {
                return None;
            }
            *dest = Some(TableCell {
                row: header + r as u32,
                col: c.col,
                rowspan: 1,
                colspan: 1,
                header: false,
                words: Vec::new(),
                rect: Rect::new(rect.x, b.y, rect.w, b.h),
            });
        }
        for &id in &c.words {
            let w = ctx.word(id);
            let r = rows.partition_point(|b| b.bottom() <= w.bbox.cy());
            if !(start..end).contains(&r)
                || w.rotated
                || !w.bbox.finite()
                || w.bbox.h <= 0.0
                || rows[r].overlap_y(&w.bbox) < 0.8 * w.bbox.h
            {
                return None;
            }
            body[r * cols + c.col as usize].as_mut()?.words.push(id);
        }
    }
    let body = body.into_iter().collect::<Option<Vec<_>>>()?;
    if head.is_empty() || !records(ctx, &body, cols, &spans) {
        return None;
    }
    head.extend(body);
    Some(TableNode {
        rows: header + rows.len() as u32,
        cells: head,
        bbox: table.bbox,
        cols: table.cols,
        ruled: true,
        modelled: false,
        confidence: table.confidence,
    })
}
