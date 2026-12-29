//! Attach an unlabeled panel of rates to the periods printed beside it.
//! A boxed group heading and the gap in the historical rows are both
//! evidence. Require a unique matching period for every rate row.
use super::{Ctx, Rect, TableCell, TableNode, union_all};

fn extent(ctx: &Ctx, cell: &TableCell) -> Rect {
    union_all(cell.words.iter().map(|&w| ctx.word(w).bbox))
}

fn plain(t: &TableNode) -> bool {
    let n = t.cols as usize;
    t.cells.len() == n * t.rows as usize
        && t.cells.iter().enumerate().all(|(i, c)| {
            c.row as usize == i / n && c.col as usize == i % n && c.rowspan == 1 && c.colspan == 1
        })
}

fn cap(ctx: &Ctx, group: Rect, values: Rect) -> Option<Rect> {
    let size = ctx.stats.body;
    let mut rules = ctx
        .page
        .rules
        .iter()
        .filter(|line| {
            line.w >= values.w
                && line.x <= values.x
                && line.right() >= values.right()
                && (line.cx() - group.cx()).abs() < size
                && (line.y - group.cy()).abs() < size * 1.5
        })
        .copied()
        .collect::<Vec<_>>();
    rules.sort_by(|a, b| a.y.total_cmp(&b.y));
    let [top, under] = rules.as_slice() else {
        return None;
    };
    if top.cy() >= group.y
        || under.cy() <= group.bottom()
        || (top.x - under.x).abs() > 1.
        || (top.right() - under.right()).abs() > 1.
        || top.w > values.w + 6. * size
    {
        return None;
    }
    for x in [top.x, top.right()] {
        if !ctx.page.rules.iter().any(|v| {
            (v.cx() - x).abs() <= 1.
                && v.y <= top.cy() + 1.
                && v.bottom() >= values.bottom()
                && v.w < size
        }) {
            return None;
        }
    }
    Some(Rect::from_edges(top.x, top.cy(), top.right(), under.cy()))
}

fn year(ctx: &Ctx, cell: &TableCell) -> Option<u32> {
    let id = *cell.words.last()?;
    let s = &ctx.word(id).text;
    if s.len() != 4 {
        return None;
    }
    s.parse().ok().filter(|n| (1800..=2299).contains(n))
}

fn rate(ctx: &Ctx, cell: &TableCell) -> bool {
    let Some(&last) = cell.words.last() else {
        return false;
    };
    ctx.word(last).text.ends_with('%')
        && cell
            .words
            .iter()
            .any(|&id| ctx.word(id).text.chars().any(|c| c.is_ascii_digit()))
        && cell.words.iter().all(|&id| {
            ctx.word(id)
                .text
                .chars()
                .all(|c| c.is_ascii_digit() || "%-+.,()−".contains(c))
        })
}

fn attach(ctx: &Ctx, left: &TableNode, right: &TableNode) -> Option<TableNode> {
    if !(3..=24).contains(&left.cols)
        || !(2..=16).contains(&right.cols)
        || !(10..=400).contains(&left.rows)
        || !(8..=left.rows - 2).contains(&right.rows)
        || left.bbox.right() >= right.bbox.x
        || (left.bbox.y - right.bbox.y).abs() > ctx.stats.body
        || !plain(left)
        || !plain(right)
    {
        return None;
    }
    let n = left.cols as usize;
    let m = right.cols as usize;
    let size = ctx.stats.body;
    let mut titles = right.cells[..m].iter().filter(|c| !c.words.is_empty());
    let title = titles.next()?;
    if titles.next().is_some()
        || !left.cells[0].words.is_empty()
        || left.cells[1..2 * n].iter().any(|c| c.words.is_empty())
        || (extent(ctx, title).cy() - extent(ctx, &left.cells[1]).cy()).abs() > 0.4 * size
    {
        return None;
    }
    let mut labels = Vec::new();
    let mut rows = right.cells[m..].chunks_exact(m).peekable();
    while let Some(row) = rows.peek() {
        if row.iter().all(|c| rate(ctx, c)) {
            break;
        }
        if labels.len() >= 2
            || row.iter().any(|c| {
                c.words.is_empty()
                    || c.words
                        .iter()
                        .any(|&i| ctx.word(i).text.chars().any(|c| c.is_ascii_digit()))
            })
        {
            return None;
        }
        labels.push(rows.next()?);
    }
    if labels.is_empty() || rows.len() < 5 || !rows.clone().flatten().all(|c| rate(ctx, c)) {
        return None;
    }
    let values = union_all(rows.clone().flatten().map(|c| extent(ctx, c)));
    let group = cap(ctx, extent(ctx, title), values)?;
    if group.x <= left.bbox.right() {
        return None;
    }
    let mut fields = Vec::new();
    for j in 0..m {
        let boxes = labels
            .iter()
            .map(|r| extent(ctx, &r[j]))
            .chain(rows.clone().map(|r| extent(ctx, &r[j])));
        let field = union_all(boxes);
        if field.x < group.x
            || field.right() > group.right()
            || fields
                .last()
                .is_some_and(|prev: &Rect| prev.right() >= field.x)
        {
            return None;
        }
        fields.push(field);
    }
    let mut aligned = vec![None; left.rows as usize];
    let mut prior = None;
    let mut run = 0;
    let mut longest = 0;
    for row in rows {
        let y = extent(ctx, &row[0]).cy();
        if row
            .iter()
            .any(|c| (extent(ctx, c).cy() - y).abs() > 0.4 * size)
        {
            return None;
        }
        let mut choices = left
            .cells
            .chunks_exact(n)
            .enumerate()
            .skip(2)
            .filter(|(_, cells)| (extent(ctx, &cells[1]).cy() - y).abs() < 0.4 * size);
        let (i, cells) = choices.next()?;
        let period = year(ctx, &cells[0])?;
        if choices.next().is_some()
            || !rate(ctx, cells.last()?)
            || (ctx.word(*cells[0].words.last()?).bbox.cy() - y).abs() > 0.5 * size
            || prior.is_some_and(|(idx, yr)| i <= idx || period <= yr)
        {
            return None;
        }
        run = if prior.is_some_and(|(idx, yr)| i == idx + 1 && period == yr + 1) {
            run + 1
        } else {
            1
        };
        longest = longest.max(run);
        prior = Some((i, period));
        aligned[i] = Some(row);
    }
    if longest < 5 || aligned.last()?.is_none() {
        return None;
    }
    let mut result = left.clone();
    let mut cells = Vec::new();
    for (i, row) in left.cells.chunks_exact(n).enumerate() {
        cells.extend(row.iter().cloned());
        if i == 0 {
            cells.push(TableCell {
                row: 0,
                col: left.cols,
                colspan: right.cols,
                rowspan: 1,
                words: title.words.clone(),
                rect: group,
                header: true,
            });
            continue;
        }
        for (j, field) in fields.iter().enumerate() {
            let words: Vec<u32> = if i == 1 {
                labels
                    .iter()
                    .flat_map(|r| r[j].words.iter().copied())
                    .collect()
            } else if let Some(values) = aligned[i] {
                values[j].words.clone()
            } else {
                Vec::new()
            };
            let rect = if words.is_empty() {
                let r = row[1].rect;
                let y = r.y.max(extent(ctx, &labels.last()?[j]).bottom());
                if y >= r.bottom() {
                    return None;
                }
                Rect::from_edges(field.x, y, field.right(), r.bottom())
            } else {
                union_all(words.iter().map(|&id| ctx.word(id).bbox))
            };
            cells.push(TableCell {
                row: i as u32,
                col: left.cols + j as u32,
                colspan: 1,
                rowspan: 1,
                words,
                rect,
                header: i == 1,
            });
        }
    }
    result.cols += right.cols;
    result.cells = cells;
    result.bbox = left.bbox.union(&right.bbox).union(&group);
    result.confidence = left.confidence.min(right.confidence);
    result.modelled |= right.modelled;
    result.ruled = false;
    Some(result)
}

pub(in crate::layout) fn join(ctx: &Ctx, left: &mut TableNode, right: &TableNode) -> bool {
    if let Some(full) = attach(ctx, left, right) {
        *left = full;
        true
    } else {
        false
    }
}
