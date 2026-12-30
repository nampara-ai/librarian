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

pub(in crate::layout) fn restore(ctx: &Ctx, table: &mut TableNode) {
    if table.modelled || table.cells.len() > 16_384 {
        return;
    }
    let Some(row) = refine::formula_row(ctx, table) else {
        return;
    };
    if !(2..=5).contains(&row) || row + 2 >= table.rows {
        return;
    }
    let mut keys = vec![None; table.cols as usize];
    for c in table.cells.iter().filter(|c| c.row == row) {
        if let Some(slot) = keys.get_mut(c.col as usize) {
            *slot = key(ctx, c)
        }
    }
    if keys.iter().flatten().count() * 2 < keys.len() {
        return;
    }
    let mut result = Vec::with_capacity(table.cells.len());
    let mut splits = 0;
    let mut groups = 0;
    for mut c in std::mem::take(&mut table.cells) {
        if c.row + 1 == row
            && let Some(cells) = leaves(ctx, &c, &keys)
        {
            splits += 1;
            result.extend(cells);
            continue;
        }
        if c.row < row - 1
            && let Some(blank) = result.last()
            && extend(ctx, blank, &c)
        {
            groups += 1;
            c.rect = c.rect.union(&blank.rect);
            c.col = blank.col;
            c.colspan += 1;
            result.pop();
        }
        result.push(c);
    }
    // A formula tier is a heading only if the upper groups and leaf
    // labels corroborate it. Protect preceding rows of numeric records.
    if splits > 0
        && groups >= 2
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
    }
    table.cells = result;
}
