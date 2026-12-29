//! Resolve broken headers against the columns of an existing table.
use super::{Ctx, Element, Role, TableCell, TableNode, union_all};

/// Column labels can be printed immediately outside a ruled grid. Require
/// a compact bold block and independent alignment with the occupied columns.
pub(in crate::layout) fn attach(ctx: &Ctx, table: &mut TableNode, label: &Element) -> bool {
    let em = label.font_size.max(1.);
    let gap = table.bbox.y - label.bbox.bottom();
    let width = table.cols as usize;
    if label.role != Role::Paragraph
        || !label.bold
        || table.rows < 3
        || !(2..=64).contains(&width)
        || label.words.is_empty()
        || label.words.len() > 4 * width
        || label.words.iter().any(|&i| {
            ctx.word(i)
                .text
                .ends_with(['-', '\u{ad}', '\u{2010}', '\u{2011}'])
        })
        || !(-0.25 * em..=em).contains(&gap)
        || label.bbox.h > 3. * em
        || label.text.contains(char::is_numeric)
        || table.cells.iter().any(|c| c.header && c.row > 0)
    {
        return false;
    }
    let row: Vec<_> = table.cells.iter().filter(|c| c.row == 0).collect();
    if row.len() != width
        || row.iter().enumerate().any(|(i, c)| {
            c.col as usize != i
                || c.words.is_empty()
                || c.rowspan != 1
                || c.colspan != 1
                || c.words
                    .iter()
                    .any(|&id| ctx.font(id).is_some_and(|f| f.bold))
        })
        || row.windows(2).any(|w| w[0].rect.cx() >= w[1].rect.cx())
    {
        return false;
    }
    // Test the center of each complete phrase, including multiword labels.
    let mut words = vec![Vec::new(); width];
    for id in &label.words {
        let x = ctx.word(*id).bbox.cx();
        let col = row.partition_point(|c| c.rect.cx() < x);
        let nearest =
            if col == width || (col > 0 && x - row[col - 1].rect.cx() < row[col].rect.cx() - x) {
                col - 1
            } else {
                col
            };
        words[nearest].push(*id);
    }
    let sparse = width == 2 && words[0].is_empty() && label.bbox.w < 0.4 * table.bbox.w;
    if !sparse && words.iter().any(Vec::is_empty) {
        return false;
    }
    let mut top = Vec::with_capacity(width);
    for (col, words) in words.into_iter().enumerate() {
        let rect = union_all(words.iter().map(|id| ctx.word(*id).bbox));
        if !words.is_empty() && (rect.cx() - row[col].rect.cx()).abs() > em {
            return false;
        }
        top.push(TableCell {
            row: 0,
            col: col as u32,
            rowspan: 1,
            colspan: 1,
            header: true,
            words,
            rect,
        });
    }
    for c in &mut table.cells {
        c.row += 1;
        c.header = false;
    }
    table.rows += 1;
    table.bbox = table.bbox.union(&label.bbox);
    top.append(&mut table.cells);
    table.cells = top;
    true
}

/// Repair column headings before composing text, preserving all word IDs.
pub(in crate::layout) fn regroup(ctx: &Ctx, table: &mut TableNode) {
    if !(6..=80).contains(&table.cols) {
        return;
    }
    if table.ruled {
        restore_tier(ctx, table);
        return;
    }
    let Some(last) = table
        .cells
        .iter()
        .filter(|c| c.header)
        .map(|c| c.row)
        .max()
        .filter(|r| (1..=8).contains(r))
    else {
        return;
    };
    let last = reunite(ctx, table, last);
    if last == 0 {
        return;
    }
    axis(ctx, table, last);
    repeated(ctx, table, last);
}

/// A missing horizontal rule can swallow the lower row of a repeated header.
/// Keep the actual words in both groups. The intact group supplies a vertical
/// cut and a check on the labels. Only the body below supplies column edges.
fn restore_tier(ctx: &Ctx, table: &mut TableNode) {
    let Some(last) = table
        .cells
        .iter()
        .filter(|c| c.header)
        .map(|c| c.row)
        .max()
        .filter(|r| (1..=8).contains(r))
    else {
        return;
    };
    let width = table.cols as usize;
    let Some(body) = table.cells.windows(width).find(|row| {
        row[0].row > last
            && row[0].col == 0
            && row.iter().enumerate().all(|(i, c)| {
                c.row == row[0].row
                    && c.col as usize == i
                    && !c.header
                    && c.colspan == 1
                    && c.rowspan == 1
                    && !c.words.is_empty()
                    && c.rect.w > 0.
            })
    }) else {
        return;
    };
    let heads: Vec<_> = table
        .cells
        .iter()
        .filter(|c| c.header && c.row == last - 1)
        .collect();
    let leaves: Vec<_> = table
        .cells
        .iter()
        .filter(|c| c.header && c.row == last)
        .collect();
    if heads.len() > width || leaves.len() > width {
        return;
    }
    let mut fixes = Vec::new();
    for &span in &heads {
        let n = span.colspan;
        if span.rowspan != 2 || !(3..=24).contains(&n) || span.words.len() != n as usize + 1 {
            continue;
        }
        for &peer in &heads {
            if peer.rowspan != 1
                || peer.colspan != n
                || peer.col.abs_diff(span.col) != n
                || peer.words.len() != 1
                || (peer.rect.y - span.rect.y).abs() > 0.1
            {
                continue;
            }
            if let Some(cells) = split_tier(ctx, span, peer, &leaves, body) {
                fixes.push((span.col, cells));
                break;
            }
        }
    }
    if fixes.is_empty() {
        return;
    }
    table
        .cells
        .retain(|c| c.row != last - 1 || !fixes.iter().any(|(col, _)| *col == c.col));
    for (_, cells) in fixes {
        table.cells.extend(cells);
    }
    table.cells.sort_by_key(|c| (c.row, c.col));
}

fn split_tier(
    ctx: &Ctx,
    span: &TableCell,
    peer: &TableCell,
    leaves: &[&TableCell],
    body: &[TableCell],
) -> Option<Vec<TableCell>> {
    let cut = peer.rect.bottom();
    let top = span.rect.y;
    let bottom = span.rect.bottom();
    let (&title, labels) = span.words.split_first()?;
    let heading = ctx.word(title);
    let other = ctx.word(peer.words[0]);
    if !(top < cut && cut < bottom)
        || heading.text.trim().is_empty()
        || heading.text != other.text
        || heading.bbox.y < top
        || heading.bbox.bottom() > cut
        || (heading.bbox.cy() - other.bbox.cy()).abs() > 0.25 * (cut - top)
        || !(span.rect.x..span.rect.right()).contains(&heading.bbox.cx())
    {
        return None;
    }
    let stripes = body.get(span.col as usize..)?.get(..labels.len())?;
    if (stripes.first()?.rect.x - span.rect.x).abs() > 0.1
        || (stripes.last()?.rect.right() - span.rect.right()).abs() > 0.1
        || stripes
            .windows(2)
            .any(|c| (c[0].rect.right() - c[1].rect.x).abs() > 0.1)
    {
        return None;
    }
    let mut result = Vec::with_capacity(labels.len() + 1);
    result.push(TableCell {
        rowspan: 1,
        words: vec![title],
        rect: super::Rect::from_edges(span.rect.x, top, span.rect.right(), cut),
        ..span.clone()
    });
    for (i, (&id, stripe)) in labels.iter().zip(stripes).enumerate() {
        let leaf = leaves.iter().find(|c| c.col == peer.col + i as u32)?;
        let word = ctx.word(id);
        if leaf.colspan != 1
            || leaf.rowspan != 1
            || leaf.words.len() != 1
            || (leaf.rect.y - cut).abs() > 0.1
            || (leaf.rect.bottom() - bottom).abs() > 0.1
            || word.text.trim().is_empty()
            || word.text != ctx.word(leaf.words[0]).text
            || labels[..i].iter().any(|&j| ctx.word(j).text == word.text)
            || word.bbox.y < cut
            || word.bbox.bottom() > bottom
            || word.bbox.x < stripe.rect.x
            || word.bbox.right() > stripe.rect.right()
            || (word.bbox.cy() - ctx.word(leaf.words[0]).bbox.cy()).abs() > 0.25 * (bottom - cut)
        {
            return None;
        }
        result.push(TableCell {
            row: leaf.row,
            col: stripe.col,
            header: true,
            colspan: 1,
            rowspan: 1,
            words: vec![id],
            rect: super::Rect::from_edges(stripe.rect.x, cut, stripe.rect.right(), bottom),
        });
    }
    Some(result)
}

/// Repeated leaf titles identify the width of the groups above them. Rejoin
/// pieces of a single centered phrase only if every group fits the same grid.
fn repeated(ctx: &Ctx, table: &mut TableNode, last: u32) {
    let n = table.cols as usize;
    let leaf: Vec<_> = table.cells.iter().filter(|c| c.row == last).collect();
    if leaf.len() != n
        || leaf
            .iter()
            .enumerate()
            .any(|(i, c)| c.col as usize != i || c.rowspan != 1 || c.colspan != 1)
    {
        return;
    }
    let labels: Vec<_> = leaf
        .iter()
        .map(|c| {
            c.words
                .iter()
                .map(|&id| ctx.word(id).text.as_str())
                .collect::<String>()
        })
        .collect();
    for start in 0..=n - 4 {
        for size in 2..=(n - start) / 2 {
            let labels = &labels[start..];
            if !labels.len().is_multiple_of(size)
                || labels.iter().any(String::is_empty)
                || labels[size..] != labels[..labels.len() - size]
                || labels[..size].iter().all(|s| s == &labels[0])
            {
                continue;
            }
            let mut groups = Vec::new();
            let mut split = false;
            for col in (start..n).step_by(size) {
                let parts: Vec<_> = table
                    .cells
                    .iter()
                    .filter(|c| c.row == last - 1 && (col..col + size).contains(&(c.col as usize)))
                    .collect();
                if parts.iter().any(|c| {
                    c.rowspan != 1 || !c.header || (c.col + c.colspan) as usize > col + size
                }) || parts.iter().map(|c| c.colspan as usize).sum::<usize>() != size
                {
                    return;
                }
                let words: Vec<u32> = parts.iter().flat_map(|c| c.words.iter().copied()).collect();
                let rect = union_all(words.iter().map(|id| ctx.word(*id).bbox));
                let span = leaf[col].rect.union(&leaf[col + size - 1].rect);
                if words.is_empty()
                    || rect.w > span.w
                    || (rect.cx() - span.cx()).abs() > 0.18 * span.w
                {
                    return;
                }
                let lines = super::lines_from(ctx, &words);
                if lines.len() != 1 || super::split_line(ctx, &lines[0], 0.8).len() != 1 {
                    return;
                }
                split |= parts.iter().filter(|c| !c.words.is_empty()).count() > 1;
                groups.push(TableCell {
                    row: last - 1,
                    col: col as u32,
                    colspan: size as u32,
                    rowspan: 1,
                    header: true,
                    words,
                    rect,
                });
            }
            if split {
                table
                    .cells
                    .retain(|c| c.row != last - 1 || (c.col as usize) < start);
                table.cells.extend(groups);
                table.cells.sort_by_key(|c| (c.row, c.col));
            }
            return;
        }
    }
}

/// A row consisting of one apparent span may be multiple, widely separated,
/// first lines of labels. Rejoin each fragment with its own centered label.
fn reunite(ctx: &Ctx, table: &mut TableNode, mut leaf: u32) -> u32 {
    while leaf > 0 {
        let upper: Vec<_> = table.cells.iter().filter(|c| c.row == leaf - 1).collect();
        if upper.iter().any(|c| !c.header || c.rowspan != 1) {
            break;
        }
        let mut occupied = upper.iter().filter(|c| !c.words.is_empty());
        let Some(top) = occupied.next() else { break };
        if occupied.next().is_some() || top.colspan < 3 || top.words.len() < 2 {
            break;
        }
        let lines = super::lines_from(ctx, &top.words);
        if lines.len() != 1 {
            break;
        }
        let fragments = super::split_line(ctx, &lines[0], 1.5);
        if !(2..=top.colspan as usize).contains(&fragments.len()) {
            break;
        }
        let mut placements = Vec::new();
        for frag in fragments {
            let found: Vec<_> = table
                .cells
                .iter()
                .enumerate()
                .filter(|(_, c)| {
                    c.row == leaf
                        && c.header
                        && c.rowspan == 1
                        && c.colspan == 1
                        && !c.words.is_empty()
                        && c.col >= top.col
                        && c.col < top.col + top.colspan
                        && (c.rect.cx() - frag.bbox.cx()).abs() < 0.75 * frag.size
                        && c.rect.y >= frag.bbox.y
                        && c.rect.y - frag.bbox.bottom() < frag.size
                })
                .collect();
            let [(idx, _)] = found.as_slice() else {
                return leaf;
            };
            placements.push((*idx, frag));
        }
        if placements.windows(2).any(|p| p[0].0 >= p[1].0)
            || table
                .cells
                .iter()
                .any(|c| c.row < leaf - 1 && c.row + c.rowspan >= leaf)
        {
            break;
        }
        for (idx, mut frag) in placements {
            let c = &mut table.cells[idx];
            c.rect = c.rect.union(&frag.bbox);
            frag.words.append(&mut c.words);
            c.words = frag.words;
        }
        table.cells.retain(|c| c.row != leaf - 1);
        for c in &mut table.cells {
            if c.row >= leaf {
                c.row -= 1;
            }
        }
        table.rows -= 1;
        leaf -= 1;
    }
    leaf
}

/// A regular axis of numeric labels can be much wider than its printed title.
/// If the first label has inherited a blank slot to its left, recover that
/// empty slot from the pitch of the following labels.
fn axis(ctx: &Ctx, table: &mut TableNode, last: u32) {
    let labels: Vec<_> = table.cells.iter().filter(|c| c.row == last).collect();
    let Some(index) = labels.iter().position(|c| c.colspan > 1) else {
        return;
    };
    let run = &labels[index..];
    if run.len() < 4
        || run[0].colspan != 2
        || run.iter().skip(1).any(|c| c.colspan != 1)
        || run
            .iter()
            .any(|c| !c.header || c.rowspan != 1 || c.words.len() != 1)
    {
        return;
    }
    let start = run[0].col + 1;
    if start + run.len() as u32 != table.cols {
        return;
    }
    let number = |c: &TableCell| ctx.word(c.words[0]).text.trim().parse::<i32>().ok();
    let pitch = run[1].rect.cx() - run[0].rect.cx();
    let (Some(first), Some(second)) = (number(run[0]), number(run[1])) else {
        return;
    };
    let step = i64::from(second) - i64::from(first);
    if step == 0
        || pitch <= 0.
        || run.iter().enumerate().any(|(i, c)| {
            number(c).map(i64::from) != Some(i64::from(first) + i as i64 * step)
                || (c.rect.cx() - run[0].rect.cx() - pitch * i as f32).abs() > 0.35 * pitch
        })
    {
        return;
    }
    let top: Vec<_> = table
        .cells
        .iter()
        .filter(|c| c.row == last - 1 && c.col >= start)
        .collect();
    if !top
        .first()
        .is_some_and(|c| c.col == start && !c.words.is_empty())
        || top.iter().any(|c| !c.header || c.rowspan != 1)
        || top.iter().map(|c| c.colspan).sum::<u32>() != table.cols - start
    {
        return;
    }
    let words: Vec<u32> = top.iter().flat_map(|c| c.words.iter().copied()).collect();
    let lines = super::lines_from(ctx, &words);
    if lines.len() != 1 || super::split_line(ctx, &lines[0], 0.85).len() != 1 {
        return;
    }
    let mut parent = top[0].clone();
    parent.words = words;
    parent.rect = lines[0].bbox;
    parent.colspan = table.cols - start;
    let mut blank = run[0].clone();
    blank.words.clear();
    blank.rect = Default::default();
    blank.colspan = 1;
    table.cells.retain(|c| c.row != last - 1 || c.col < start);
    for c in &mut table.cells {
        if c.row == last && c.col == start - 1 {
            c.col = start;
            c.colspan = 1;
        }
    }
    table.cells.extend([blank, parent]);
    table.cells.sort_by_key(|c| (c.row, c.col));
}
