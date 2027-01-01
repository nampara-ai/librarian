//! A hanging series can end at a new, less indented record, or at a
//! short heading over the next series. Require independent evidence on
//! both sides. Never use a new boundary to justify a subsequent one.
use super::{
    Alignment, Break, Ctx, TableCell, TableNode, anchor, find_break, lines_from, place, siblings,
};

// Only introduce a physical row when both the heading and its entire
// first child can be recovered. Work on a copy until the heading test,
// the numeric lanes and the word partitions all agree.
fn heading(ctx: &Ctx, cells: &[TableCell], style: Break, rules: &[f32]) -> Option<Vec<TableCell>> {
    let n = cells.len() / 3;
    let (a, rest) = cells.split_at(n);
    let b = &rest[..n];
    let price = anchor(ctx, a, 0)?;
    if price.wrapped || anchor(ctx, b, 0)?.wrapped || style.alignment != Alignment::Bottom {
        return None;
    }
    let ids: Vec<_> = a[0].words.iter().chain(&b[0].words).copied().collect();
    let lines = lines_from(ctx, &ids);
    let em = style.em;
    let pos = lines
        .iter()
        .position(|l| (l.baseline - price.y).abs() <= 0.25 * em)?;
    let [end, name, lead, ..] = &lines[pos..] else {
        return None;
    };
    let pitch = lead.baseline - name.baseline;
    let cut = (end.bbox.bottom() + name.bbox.y) / 2.;
    let split = (name.bbox.bottom() + lead.bbox.y) / 2.;
    let word = ctx.word(*lead.words.first()?).bbox.w;
    if name.bbox.right() + 0.75 * em + word > a[0].rect.right()
        || (end.bbox.x - style.indent).abs() > 0.3 * em
        || end.bbox.bottom() >= name.bbox.y
        || name.bbox.bottom() >= lead.bbox.y
        || (name.baseline - end.baseline - pitch).abs() > 0.2 * em
        || a[0].rect.bottom() <= cut
        || rules
            .iter()
            .any(|&y| y >= cut - 0.5 && y <= a[0].rect.bottom().max(split) + 0.5)
        || a.iter().zip(b).any(|(a, b)| {
            (a.rect.x - b.rect.x).abs() > 1. || (a.rect.right() - b.rect.right()).abs() > 1.
        })
    {
        return None;
    }

    let mut trial = cells.to_vec();
    let (prev, rest) = trial.split_at_mut(n);
    place(ctx, prev, &mut rest[..n], &Break { y: cut, ..style });
    if rest
        .iter()
        .take(n)
        .any(|c| c.rect.y != cut || c.rect.bottom() <= split)
        || !rest[0].words.contains(name.words.first()?)
    {
        return None;
    }
    let mut label = rest[..n].to_vec();
    for (title, value) in label.iter_mut().zip(rest.iter_mut()) {
        title.rect.h = split - cut;
        title.words.clear();
        value.rect.h = value.rect.bottom() - split;
        value.rect.y = split;
    }
    label[0].words = std::mem::take(&mut rest[0].words);
    for c in rest {
        c.row += 1;
    }
    trial.splice(n..n, label);
    siblings(ctx, &mut trial[n..], style, rules)?;
    Some(trial)
}

// The next table section is evidence only if it already has a printed
// heading and two anchored entries, or if two more measured hanging
// paragraphs follow. An isolated change in indentation is insufficient.
pub(super) fn settle(
    ctx: &Ctx,
    table: &mut TableNode,
    candidates: &[(usize, Option<Break>)],
    groups: &[(usize, Break)],
    rules: &[f32],
) {
    let n = table.cols as usize;
    if groups.is_empty()
        || table.cells.len() > 8192
        || candidates.len() * n != table.cells.len()
        || table.cells.iter().enumerate().any(|(i, c)| {
            c.col as usize != i % n || c.row as usize != i / n || c.colspan != 1 || c.rowspan != 1
        })
    {
        return;
    }
    let mut inserts = Vec::new();
    for &(start, style) in groups {
        let mut last = start + 2;
        let agrees = |i: usize| {
            candidates
                .get(i)
                .and_then(|m| m.1)
                .is_some_and(|b| b.agrees(&style))
        };
        while agrees(last) {
            last += 1;
        }
        if candidates.get(last).is_none_or(|v| v.1.is_some()) {
            continue;
        }
        let pos = last * n;
        if let Ok(i) = groups.binary_search_by_key(&(last + 2), |g| g.0)
            && style.agrees(&groups[i].1)
        {
            let (a, b) = table.cells[pos..pos + 2 * n].split_at_mut(n);
            if let Some(cut) = find_break(ctx, a, b, Some(style)) {
                let before = a[0].rect.bottom();
                if cut.y < before
                    && !rules
                        .iter()
                        .any(|y| *y >= cut.y - 0.5 && *y <= before + 0.5)
                {
                    place(ctx, a, b, &cut);
                }
            }
        } else if agrees(last + 1)
            && agrees(last + 2)
            && let Some(next) = candidates[last + 1].1
            && let Some(rows) = heading(ctx, &table.cells[pos..pos + 3 * n], next, rules)
        {
            inserts.push((pos, rows));
        }
    }
    // Apply in reverse so the measured row numbers remain valid.
    for (pos, rows) in inserts.into_iter().rev() {
        let end = pos + 3 * n;
        for c in &mut table.cells[end..] {
            c.row += 1;
        }
        table.cells.splice(pos..end, rows);
        table.rows += 1;
    }
}

// A plain line could be a subtitle over one or more indented children.
// Look for a return to the original margin. If the next word would fit
// with a full em to spare, require positive support for the wrap from
// the next priced paragraph and an unfinished first line.
fn continuation(
    ctx: &Ctx,
    following: &[TableCell],
    lead: &super::Line,
    wrap: &super::Line,
    right: f32,
) -> Option<()> {
    let label = following.first()?;
    if label.col != 0
        || label.header
        || label.words.is_empty()
        || label.words.len() > 192
        || !label.words.iter().all(|&id| super::upright(ctx.word(id)))
    {
        return None;
    }
    let em = lead.size;
    let lines = lines_from(ctx, &label.words);
    let start = lines.first()?;
    if (start.bbox.x - lead.bbox.x).abs() > 0.3 * em
        || ctx
            .word(*lead.words.last()?)
            .text
            .ends_with([':', ')', ';', '.'])
    {
        return None;
    }
    let room = right - lead.bbox.right();
    if room > em + ctx.word(*wrap.words.first()?).bbox.w {
        let price = anchor(ctx, following, 0)?;
        if price.wrapped
            || !ctx.word(*lead.words.last()?).text.ends_with(',')
            || (lines.get(1)?.bbox.x - wrap.bbox.x).abs() > 0.3 * em
            || (lines.last()?.baseline - price.y).abs() > 0.25 * em
        {
            return None;
        }
    }
    Some(())
}

// An unpriced label can contain a section title plus part or all of the
// next record's first line. Require a complete change of face and a
// hanging paragraph ending alongside two numeric fields. Reconstruct
// the lead first: the prediction can cut *between* words on that line.
pub(super) fn printed_title(
    ctx: &Ctx,
    upper: &mut [TableCell],
    lower: &mut [TableCell],
    following: &[TableCell],
    rules: &[f32],
) -> Option<()> {
    let left = &upper[0];
    if left.words.len() < 2
        || lower[0].words.is_empty()
        || upper[1..].iter().any(|c| !c.words.is_empty())
        || upper
            .iter()
            .zip(lower.iter())
            .enumerate()
            .any(|(i, (a, b))| {
                a.header
                    || a.rowspan != 1
                    || a.colspan != 1
                    || a.col as usize != i
                    || b.row != a.row + 1
                    || (a.rect.x - b.rect.x).abs() > 1.
                    || (a.rect.right() - b.rect.right()).abs() > 1.
                    || (a.rect.bottom() - b.rect.y).abs() > 1.
            })
        || lower[1..]
            .iter()
            .filter(|c| {
                c.words
                    .iter()
                    .any(|&id| ctx.word(id).text.contains(char::is_numeric))
            })
            .count()
            < 2
    {
        return None;
    }
    let price = anchor(ctx, lower, 0)?;
    let ids: Vec<_> = left.words.iter().chain(&lower[0].words).copied().collect();
    if ids.len() > 192
        || price.wrapped
        || !left.words.iter().all(|&id| super::upright(ctx.word(id)))
        || super::link(ctx, &ids) != Some(None)
    {
        return None;
    }
    let lines = lines_from(ctx, &ids);
    let [name, lead, tail @ ..] = lines.as_slice() else {
        return None;
    };
    let wrap = tail.first()?;
    let em = lead.size;
    let pitch = wrap.baseline - lead.baseline;
    let y = (name.bbox.bottom() + lead.bbox.y) / 2.;
    let alpha = |id: &u32| ctx.word(*id).text.contains(char::is_alphabetic);
    if !name.words.iter().any(alpha)
        || !left
            .words
            .iter()
            .any(|&id| ctx.word(id).bbox.cy() > y && alpha(&id))
        || !name
            .words
            .iter()
            .all(|&id| ctx.font(id).is_some_and(|f| f.bold))
        || !lines[1..]
            .iter()
            .flat_map(|line| &line.words)
            .all(|&id| ctx.font(id).is_some_and(|f| !f.bold))
        || lead.words.iter().filter(|id| alpha(id)).count() < 2
        || !wrap.words.iter().any(alpha)
        || (lead.bbox.x - name.bbox.x).abs() > 0.3 * em
        || !(0.5 * em..=2.5 * em).contains(&(wrap.bbox.x - lead.bbox.x))
        || !(0.9 * em..=1.8 * em).contains(&pitch)
        || (tail.last()?.baseline - price.y).abs() > 0.25 * em
        || lines.windows(2).any(|pair| {
            pair[0].bbox.bottom() >= pair[1].bbox.y
                || (pair[1].baseline - pair[0].baseline - pitch).abs() > 0.25 * em
        })
        || tail
            .iter()
            .any(|line| (line.bbox.x - wrap.bbox.x).abs() > 0.25 * em)
        || left
            .words
            .iter()
            .any(|&id| ctx.word(id).bbox.cy() >= wrap.bbox.y)
        || y >= left.rect.bottom()
        || rules
            .iter()
            .any(|&p| p >= y - 0.5 && p <= left.rect.bottom() + 0.5)
    {
        return None;
    }
    if following.first()?.row != lower[0].row + 1 || following.last()?.row != following[0].row {
        return None;
    }
    continuation(ctx, following, lead, wrap, left.rect.right())?;
    let cut = Break {
        column: 0,
        alignment: Alignment::Bottom,
        start: lead.bbox.x,
        indent: wrap.bbox.x,
        em,
        y,
    };
    place(ctx, upper, lower, &cut);
    if lower[0].rect.y != y {
        return None;
    }
    let order: std::collections::HashMap<_, _> = lines
        .iter()
        .flat_map(|l| &l.words)
        .enumerate()
        .map(|(i, &id)| (id, i))
        .collect();
    lower[0].words.sort_by_key(|id| order.get(id).copied());
    Some(())
}
