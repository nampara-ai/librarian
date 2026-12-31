//! A formula key can settle a heading when ordinary spacing is ambiguous.
//! Work on the final grid so a later column split cannot move the label.
use super::{Ctx, Rect, TableCell, TableNode, refine, union_all};

fn key(ctx: &Ctx, cell: &TableCell) -> Option<(f32, Rect)> {
    if cell.colspan != 1 || cell.rowspan != 1 || !cell.rect.finite() || cell.rect.w <= 0. {
        return None;
    }
    let word = ctx.word(*cell.words.first()?);
    (matches!(word.text.as_bytes(), [b'(', b'A'..=b'Z', b')'])
        && cell.rect.contains_center(&word.bbox))
    .then_some((word.bbox.cx(), cell.rect))
}

fn leaves(ctx: &Ctx, cell: &TableCell, keys: &[Option<(f32, Rect)>]) -> Option<Vec<TableCell>> {
    if cell.rowspan != 1 || cell.colspan < 2 || cell.words.len() < cell.colspan as usize {
        return None;
    }
    let parts = refine::pieces(ctx, &cell.words);
    if parts.len() != cell.colspan as usize
        || !parts.iter().flat_map(|part| &part.words).eq(&cell.words)
    {
        return None;
    }
    let mid = parts[0].anchor.cy();
    let mut left = cell.rect.x;
    let mut out = Vec::with_capacity(parts.len());
    for (offset, p) in parts.into_iter().enumerate() {
        let col = cell.col + offset as u32;
        let (axis, rect) = (*keys.get(col as usize)?)?;
        if (p.anchor.cy() - mid).abs() > 0.2 * p.size
            || (axis - p.anchor.cx()).abs() > 0.3 * p.size
            || (rect.x - left).abs() > 0.5
            || p.words.iter().any(|&id| ctx.word(id).rotated)
            || !p
                .words
                .iter()
                .any(|&id| ctx.word(id).text.contains(char::is_alphabetic))
        {
            return None;
        }
        left = rect.right();
        out.push(TableCell {
            col,
            colspan: 1,
            rect: Rect {
                x: rect.x,
                w: rect.w,
                ..cell.rect
            },
            words: p.words,
            ..*cell
        });
    }
    ((left - cell.rect.right()).abs() <= 0.5).then_some(out)
}

// Some PDFs draw the outer borders of each group but leave the internal
// tracks blank. Reunite a leading empty track only where the label is
// centered on the wider group and no rule separates its printed members.
fn extend(ctx: &Ctx, blank: &TableCell, title: &TableCell) -> bool {
    if !blank.words.is_empty()
        || blank.row != title.row
        || blank.rowspan != 1
        || blank.colspan != 1
        || blank.col + 1 != title.col
        || title.rowspan != 1
        || title.colspan < 2
        || title.words.is_empty()
        || title.words.len() > 16
        || (blank.rect.right() - title.rect.x).abs() > 0.5
        || (blank.rect.cy() - title.rect.cy()).abs() > 0.5
    {
        return false;
    }
    let expanded = blank.rect.union(&title.rect);
    let ink = union_all(title.words.iter().map(|id| ctx.word(*id).bbox));
    if (expanded.cx() - ink.cx()).abs() > 0.25 * ink.h
        || (title.rect.cx() - ink.cx()).abs() < ink.h
        || !expanded.contains_center(&ink)
    {
        return false;
    }
    let (mut left, mut right) = (false, false);
    for r in ctx.page.fills.iter().chain(&ctx.page.rules) {
        if r.h <= 4. * r.w
            || r.h < 0.6 * expanded.h
            || r.y >= expanded.cy()
            || r.bottom() <= expanded.cy()
        {
            continue;
        }
        let x = r.cx();
        if (x - expanded.x).abs() <= 1. {
            left = true
        } else if (x - expanded.right()).abs() <= 1. {
            right = true
        } else if expanded.x < x && x < expanded.right() {
            return false;
        }
    }
    left && right
}

// A spanning formula cell sometimes contains several keys on one line
// and their expressions on the line below. Resolve only whole printed
// pairs against two independent rows of data. A track with no pair stays
// blank. Do not distribute a wrapped or ambiguous expression by character.
fn expressions(
    ctx: &Ctx,
    cell: &TableCell,
    tracks: &[[Option<Rect>; 2]],
) -> Option<Vec<TableCell>> {
    if cell.rowspan != 1
        || !(2..=16).contains(&cell.colspan)
        || !cell.words.len().is_multiple_of(2)
        || !(4..=32).contains(&cell.words.len())
    {
        return None;
    }
    let (keys, expressions) = cell.words.split_at(cell.words.len() / 2);
    if keys.len() > cell.colspan as usize {
        return None;
    }
    let mut left = cell.rect.x;
    let mut result = Vec::new();
    for col in cell.col..cell.col + cell.colspan {
        let [Some(a), Some(b)] = *tracks.get(col as usize)? else {
            return None;
        };
        if !a.finite()
            || !b.finite()
            || a.w <= 0.
            || b.w <= 0.
            || (a.x - left).abs() > 0.5
            || (a.x - b.x).abs() > 0.5
            || (a.right() - b.right()).abs() > 0.5
        {
            return None;
        }
        left = a.right();
        result.push(TableCell {
            col,
            colspan: 1,
            rect: Rect {
                x: a.x,
                w: a.w,
                ..cell.rect
            },
            words: Vec::new(),
            ..*cell
        });
    }
    if (cell.rect.right() - left).abs() > 0.5 {
        return None;
    }
    let mut from = 0;
    for (&id, &value) in keys.iter().zip(expressions) {
        let k = ctx.word(id);
        let e = ctx.word(value);
        if !matches!(k.text.as_bytes(), [b'(', b'A'..=b'Z', b')'])
            || k.rotated
            || e.rotated
            || !e.text.contains(['+', '-', '*', '/', '^', '='])
            || !e.text.contains('(')
            || !e.text.contains(')')
            || e.bbox.y < k.bbox.cy()
            || (e.bbox.cx() - k.bbox.cx()).abs() > 0.3 * k.bbox.h
        {
            return None;
        }
        let offset = result[from..]
            .iter()
            .position(|c| c.rect.contains_center(&k.bbox))?
            + from;
        let c = &mut result[offset];
        if !c.rect.contains_center(&e.bbox)
            || (k.bbox.cx() - c.rect.cx()).abs() > 0.6 * k.bbox.h
            || k.bbox.w >= c.rect.w
            || k.bbox.h <= 0.
        {
            return None;
        }
        c.words.extend([id, value]);
        from = offset + 1;
    }
    Some(result)
}

fn evidence(ctx: &Ctx, table: &TableNode, row: u32) -> Vec<[Option<Rect>; 2]> {
    let mut tracks = vec![[None; 2]; table.cols as usize];
    for c in &table.cells {
        if c.row <= row
            || c.row > row + 2
            || c.rowspan != 1
            || c.colspan != 1
            || c.col >= table.cols
            || !c
                .words
                .iter()
                .any(|&id| ctx.word(id).text.contains(|v: char| v.is_ascii_digit()))
        {
            continue;
        }
        tracks[c.col as usize][(c.row - row - 1) as usize] = Some(c.rect);
    }
    tracks
}

pub(in crate::layout) fn restore(ctx: &Ctx, table: &mut TableNode) -> bool {
    if table.modelled
        || table.cells.len() > 16_384
        || ctx.page.fills.len().saturating_add(ctx.page.rules.len()) > 16_384
    {
        return false;
    }
    let Some(row) = refine::formula_row(ctx, table) else {
        return false;
    };
    if !(2..=5).contains(&row) || row + 2 >= table.rows {
        return false;
    }
    if table
        .cells
        .iter()
        .any(|c| c.row <= row && c.rowspan > row + 1 - c.row)
        || table
            .cells
            .iter()
            .try_fold(65_536usize, |n, c| n.checked_sub(c.words.len()))
            .is_none()
    {
        return false;
    }
    let tracks = evidence(ctx, table, row);
    let mut keys = vec![None; table.cols as usize];
    for c in table.cells.iter().filter(|c| c.row == row) {
        if let Some(slot) = keys.get_mut(c.col as usize) {
            *slot = key(ctx, c)
        }
    }
    if keys.iter().flatten().count() * 2 < keys.len() {
        return false;
    }
    let mut result = Vec::with_capacity(table.cells.len());
    let mut splits = Vec::new();
    let mut groups = Vec::new();
    // Keep the original until both geometry and header status have
    // independent support. A declined correction must leave it intact.
    for mut c in table.cells.iter().cloned() {
        if c.row == row
            && let Some(pairs) = expressions(ctx, &c, &tracks)
        {
            result.extend(pairs);
            continue;
        }
        if c.row + 1 == row
            && let Some(cells) = leaves(ctx, &c, &keys)
        {
            splits.push(c.col..c.col + c.colspan);
            result.extend(cells);
            continue;
        }
        if c.row < row - 1
            && let Some(blank) = result.last()
            && extend(ctx, blank, &c)
        {
            groups.push(blank.col..c.col + c.colspan);
            c.rect = c.rect.union(&blank.rect);
            c.col = blank.col;
            c.colspan += 1;
            result.pop();
        }
        result.push(c);
    }
    // A formula tier is a heading only if the upper groups and leaf
    // labels corroborate it. Protect preceding rows of numeric records.
    if !splits.is_empty()
        && groups.len() >= 2
        && result.len() <= 16384
        && splits
            .iter()
            .all(|s| groups.iter().any(|g| g.start <= s.start && g.end >= s.end))
        && !result.iter().any(|c| c.header && c.row > row)
        && (0..row).all(|r| {
            let mut names = 0;
            let mut other = 0;
            for c in result.iter().filter(|c| c.row == r && !c.words.is_empty()) {
                if c.words
                    .iter()
                    .any(|&id| ctx.word(id).text.contains(char::is_alphabetic))
                {
                    names += 1
                } else {
                    other += 1
                }
            }
            names > 0 && names >= 3 * other
        })
    {
        for cell in &mut result {
            cell.header = cell.row <= row
        }
        table.cells = result;
        return true;
    }
    false
}
