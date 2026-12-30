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

// A sparse caption column can get folded into the centered period
// column. Separate it only if both alignments recur and at least one
// row prints both. A subtotal across the period stays a single span.
fn caption_column(ctx: &Ctx, left: &TableNode) -> Option<Vec<TableCell>> {
    let size = ctx.stats.body;
    let first = || left.cells.iter().filter(|c| c.col == 0);
    let title = extent(ctx, first().nth(1)?);
    let mut edge = title.x;
    let mut end = None::<f32>;
    let mut margin = None::<f32>;
    let mut spans = 0;
    let mut shortest = f32::INFINITY;
    let mut cuts = Vec::new();
    for (i, c) in first().enumerate() {
        if i < 2 {
            cuts.push(Some(0));
            continue;
        }
        if c.words.is_empty() {
            return None;
        }
        let bounds = extent(ctx, c);
        let label = |words: &[u32]| {
            words
                .iter()
                .any(|&w| ctx.word(w).text.chars().any(char::is_alphabetic))
        };
        if year(ctx, c).is_none() {
            if !label(&c.words) {
                return None;
            }
            spans += 1;
            shortest = shortest.min(bounds.right());
            cuts.push(None);
        } else {
            let mut start = c.words.len() - 1;
            while start > 0 {
                let before = ctx.word(c.words[start - 1]);
                if ctx.word(c.words[start]).bbox.x - before.bbox.right() > size {
                    break;
                }
                if !before
                    .text
                    .chars()
                    .all(|ch| ch.is_ascii_digit() || "-–./".contains(ch))
                {
                    return None;
                }
                start -= 1;
            }
            let period = union_all(c.words[start..].iter().map(|&w| ctx.word(w).bbox));
            if (period.cx() - title.cx()).abs() > size * 0.6 || period.h > size * 1.75 {
                return None;
            }
            edge = edge.min(period.x);
            cuts.push(Some(start));
            if start == 0 {
                continue;
            }
            let caption = union_all(c.words[..start].iter().map(|&w| ctx.word(w).bbox));
            if !label(&c.words[..start]) || (caption.cy() - period.cy()).abs() > size * 0.5 {
                return None;
            }
            end = Some(end.unwrap_or(0.).max(caption.right()));
        }
        if (bounds.x - *margin.get_or_insert(bounds.x)).abs() > size {
            return None;
        }
    }
    let last = end?;
    if spans < 2 || edge < last + size * 2. {
        return None;
    }
    let x = (edge + last) * 0.5;
    // The heading is centered over the dates. A subtotal may stop
    // before that heading but must actually cross the proposed divider.
    if shortest <= x {
        return None;
    }
    let mut cells = Vec::new();
    for mut c in left.cells.iter().cloned() {
        if c.col != 0 {
            c.col += 1;
            cells.push(c);
            continue;
        }
        let cut = *cuts.get(c.row as usize)?;
        if let Some(k) = cut {
            let rect = c.rect;
            if x <= rect.x || x >= rect.right() {
                return None;
            }
            let mut period = c.clone();
            period.words = c.words.split_off(k);
            period.col = 1;
            period.rect = Rect::from_edges(x, rect.y, rect.right(), rect.bottom());
            c.rect = Rect::from_edges(rect.x, rect.y, x, rect.bottom());
            cells.extend([c, period]);
        } else {
            c.colspan = 2;
            cells.push(c);
        }
    }
    Some(cells)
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
    if let Some(cells) = caption_column(ctx, &result) {
        result.cells = cells;
        result.cols += 1;
    }
    Some(result)
}

// A long list of codes can cross the predicted divider. Move its tail
// only if every row supplies a separate, right-aligned decimal value.
// An actual printed border or a label touching a value takes priority.
pub(in crate::layout) fn reunite(ctx: &Ctx, t: &mut TableNode) {
    if !t.modelled
        || t.ruled
        || t.cols != 2
        || !(3..=128).contains(&t.rows)
        || t.cells.len() != t.rows as usize * 2
        || t.cells.iter().enumerate().any(|(i, c)| {
            c.row as usize != i / 2 || c.col as usize != i % 2 || c.rowspan != 1 || c.colspan != 1
        })
    {
        return;
    }
    let mut entries = 0;
    let mut settled = 0;
    let mut left = f32::NEG_INFINITY;
    let mut right = f32::INFINITY;
    let mut edge = None;
    let mut em = 0_f32;
    for [a, b] in t.cells.as_chunks::<2>().0 {
        if a.header && b.header && entries == 0 {
            for &id in &a.words {
                left = left.max(ctx.word(id).bbox.right());
            }
            for &id in &b.words {
                right = right.min(ctx.word(id).bbox.x);
            }
            continue;
        }
        let Some((&last, tail)) = b.words.split_last() else {
            return;
        };
        let value = ctx.word(last);
        let Some((unit, part)) = value.text.trim_end_matches('%').split_once('.') else {
            return;
        };
        let Some(&end) = a.words.last() else {
            return;
        };
        if a.header
            || b.header
            || unit.is_empty()
            || !(2..=4).contains(&part.len())
            || !unit.bytes().chain(part.bytes()).all(|x| x.is_ascii_digit())
            || !(value.size >= 1. && value.size.is_finite())
            || a.words.iter().chain(&b.words).any(|&i| {
                let w = ctx.word(i);
                w.origin != crate::layout::Origin::Native
                    || w.rotated
                    || w.hidden
                    || w.leftward
                    || w.reread
                    || !w.bbox.finite()
                    || (w.baseline - value.baseline).abs() > 0.2 * value.size
            })
        {
            return;
        }
        let stop = *edge.get_or_insert(value.bbox.right());
        if (stop - value.bbox.right()).abs() > 0.5 * value.size {
            return;
        }
        entries += 1;
        em = em.max(value.size);
        right = right.min(value.bbox.x);
        for &i in a.words.iter().chain(tail) {
            left = left.max(ctx.word(i).bbox.right());
        }
        if tail.is_empty() {
            settled += 1;
            continue;
        }
        // Confirm a single uninterrupted list across the predicted cut.
        let mut previous = ctx.word(end);
        for &id in tail {
            let word = ctx.word(id);
            let gap = word.bbox.x - previous.bbox.right();
            if previous.font != word.font
                || !previous.text.ends_with(',')
                || !(-0.05 * value.size..=0.7 * value.size).contains(&gap)
                || !word.text.chars().any(|c| c.is_ascii_digit())
                || !word
                    .text
                    .bytes()
                    .all(|c| c.is_ascii_digit() || b",-/".contains(&c))
            {
                return;
            }
            previous = word;
        }
    }
    if settled < 2 || settled == entries || right - left < 2. * em {
        return;
    }
    let mid = (left + right) * 0.5;
    if t.cells.iter().any(|c| {
        if c.col == 0 {
            c.rect.x >= left
        } else {
            c.rect.right() <= right
        }
    }) || ctx.page.rules.iter().any(|r| {
        r.h >= em
            && r.w <= 1.5
            && r.bottom() > t.bbox.y
            && r.y < t.bbox.bottom()
            && r.cx() >= t.cells[1].rect.x - 1.
            && r.cx() <= right
    }) {
        return;
    }
    for [a, b] in t.cells.as_chunks_mut::<2>().0 {
        if !b.header && b.words.len() > 1 {
            a.words.extend(b.words.drain(..b.words.len() - 1));
        }
        a.rect.w = mid - a.rect.x;
        b.rect.w = b.rect.right() - mid;
        b.rect.x = mid;
    }
}

pub(in crate::layout) fn join(ctx: &Ctx, left: &mut TableNode, right: &TableNode) -> bool {
    if let Some(full) = attach(ctx, left, right) {
        *left = full;
        true
    } else {
        false
    }
}
