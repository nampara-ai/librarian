//! Restore a short tail cut off by a predicted table boundary. Another
//! schedule on this page must have the same columns and row names. It
//! provides a cross-check only. Every word must come from below the
//! incomplete table, including the names of the additional rows.
use super::{Ctx, Rect, TableCell, TableNode, lines_from};
use crate::layout::RegionKind;

fn same(ctx: &Ctx, a: &TableCell, b: &TableCell) -> bool {
    let text = |id: &u32| ctx.word(*id).text.as_str();
    !a.words.is_empty() && a.words.iter().map(text).eq(b.words.iter().map(text))
}

fn simple(t: &TableNode) -> bool {
    let n = t.cols as usize;
    t.cells.len() == n * t.rows as usize
        && t.cells.iter().enumerate().all(|(i, c)| {
            c.col as usize == i % n
                && c.row as usize == i / n
                && c.colspan == 1
                && c.rowspan == 1
                && c.header == (c.row == 0)
        })
}

fn continuation(ctx: &Ctx, t: &TableNode, other: &TableNode, em: f32) -> bool {
    let n = t.cols as usize;
    t.cols == other.cols
        && other.rows > t.rows
        && other.rows - t.rows <= 4
        && (t.bbox.x - other.bbox.x).abs() < em
        && (t.bbox.right() - other.bbox.right()).abs() < em
        && t.bbox.overlap_y(&other.bbox) == 0.
        && simple(other)
        && t.cells
            .iter()
            .zip(&other.cells)
            .enumerate()
            .all(|(i, (a, b))| {
                if i < n {
                    return (a.rect.cx() - b.rect.cx()).abs() < em && same(ctx, a, b);
                }
                a.col != 0 || same(ctx, a, b)
            })
}

pub(in crate::layout) fn complete<'a>(
    ctx: &Ctx,
    t: &TableNode,
    others: impl Iterator<Item = &'a TableNode>,
    free: &[bool],
) -> Option<Vec<TableCell>> {
    if t.rows < 4 || t.cols < 3 || !simple(t) {
        return None;
    }
    let n = t.cols as usize;
    let last = t.cells.last()?;
    let em = ctx.word(*last.words.first()?).size.max(1.);
    let mut matches = others.filter(|o| continuation(ctx, t, o, em));
    let reference = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    let sample = &reference.cells[t.cells.len()..];
    let tracks = &t.cells[t.cells.len() - n..];

    // Require a separate text detection covering the full width. Never
    // extend into a competing table, picture or annotated footnote.
    let regions = ctx.page.regions.as_ref()?;
    let bottom = t.bbox.bottom();
    let text = regions.iter().find(|r| {
        r.kind == RegionKind::Text
            && r.bbox.y >= bottom
            && r.bbox.y - bottom < em
            && r.bbox.overlap_x(&t.bbox) > 0.85 * t.bbox.w
            && r.bbox.h < 3. * em * (reference.rows - t.rows) as f32
    })?;
    let strip = Rect::from_edges(
        t.bbox.x,
        bottom,
        t.bbox.right(),
        text.bbox.bottom() + 0.3 * em,
    );
    if regions.iter().any(|r| {
        matches!(
            r.kind,
            RegionKind::Table | RegionKind::Picture | RegionKind::Footnote
        ) && strip.intersection_area(&r.bbox) > 0.
    }) {
        return None;
    }
    let mut ids = Vec::new();
    for (i, w) in ctx.page.words.iter().enumerate() {
        if strip.contains_center(&w.bbox) {
            if !free[i] || w.rotated {
                return None;
            }
            ids.push(i as u32);
        }
    }
    let lines = lines_from(ctx, &ids);
    if lines.len() * n != sample.len() {
        return None;
    }
    let mut tail = Vec::with_capacity(sample.len());
    let mut top = last.rect.bottom();
    for (i, (line, row)) in lines.iter().zip(sample.chunks_exact(n)).enumerate() {
        if line.bbox.y < top || line.bbox.y - top > em || line.bbox.bottom() - top > 3. * em {
            return None;
        }
        let edge = lines
            .get(i + 1)
            .map_or(line.bbox.bottom(), |l| (line.bbox.bottom() + l.bbox.y) / 2.);
        let mut words = line.words.iter().copied().peekable();
        let mut numbers = 0;
        for (track, pattern) in tracks.iter().zip(row) {
            let mut c = TableCell {
                row: t.rows + i as u32,
                col: track.col,
                rowspan: 1,
                colspan: 1,
                header: false,
                words: Vec::new(),
                rect: Rect::from_edges(track.rect.x, top, track.rect.right(), edge),
            };
            while let Some(id) = words.next_if(|&id| ctx.word(id).bbox.cx() < c.rect.right()) {
                let b = ctx.word(id).bbox;
                if b.x < c.rect.x || b.right() > c.rect.right() {
                    return None;
                }
                c.words.push(id);
            }
            if c.words.is_empty() {
                return None;
            }
            let numeric = |cell: &TableCell| {
                cell.words
                    .iter()
                    .any(|&id| ctx.word(id).text.contains(|x: char| x.is_ascii_digit()))
            };
            if c.col > 0 && numeric(pattern) && numeric(&c) {
                numbers += 1;
            } else if !same(ctx, &c, pattern) {
                return None;
            }
            tail.push(c);
        }
        if words.next().is_some() || numbers < 2 {
            return None;
        }
        top = edge;
    }
    Some(tail)
}

// A predicted rectangle may cover only the rightmost measured
// columns. Reconnect a missing measure and its key when even the
// headings and the interruptions in the row spacing line up.
pub(in crate::layout) fn leading(
    ctx: &Ctx,
    t: &TableNode,
    free: &[bool],
    barriers: impl Iterator<Item = Rect>,
) -> Option<TableNode> {
    use super::series::field;
    use crate::layout::text::word_baseline;
    let n = t.cols as usize;
    if !t.modelled || t.ruled || n < 2 || !(8..=400).contains(&t.rows) || !simple(t) {
        return None;
    }
    let word = |i: u32| ctx.word(i);
    let numeric = |i| field(&word(i).text) && word(i).text.chars().any(char::is_numeric);
    let lines: Vec<_> = t.cells.chunks_exact(n).collect();
    let heading = lines.iter().position(|row| {
        row.iter()
            .all(|c| matches!(c.words.as_slice(),[i] if numeric(*i)))
    })?;
    if !(1..=3).contains(&heading) || lines.len() - heading < 6 {
        return None;
    }
    let em = word(*lines[heading][0].words.first()?).size.max(1.);
    let mut levels = Vec::new();
    for (i, row) in lines.iter().enumerate() {
        let y = word_baseline(word(*row[0].words.first()?));
        for c in *row {
            if c.words.is_empty()
                || c.words.iter().any(|&id| {
                    let w = word(id);
                    w.rotated
                        || (word_baseline(w) - y).abs() > 0.3 * em
                        || if i < heading {
                            super::missing_measurement(&w.text)
                                || !w.text.chars().any(char::is_alphabetic)
                        } else {
                            !numeric(id)
                        }
                })
            {
                return None;
            }
        }
        levels.push(y);
    }
    if levels.windows(2).any(|p| p[1] - p[0] < 0.8 * em) {
        return None;
    }
    let mut gaps: Vec<_> = levels[heading..].windows(2).map(|p| p[1] - p[0]).collect();
    let step = super::median(&mut gaps);
    if !gaps.iter().any(|g| *g > step * 1.5) {
        return None;
    }

    let join = lines[0][0].rect.x;
    let left = barriers
        .chain(ctx.page.rules.iter().copied().filter(|r| r.h > em))
        .filter(|r| r.x < join && r.overlap_y(&t.bbox) > em)
        .map(|r| r.right())
        .fold(0., f32::max);
    if join - left < 4. * em {
        return None;
    }
    let mut extra = vec![Vec::new(); levels.len()];
    for (i, w) in ctx.page.words.iter().enumerate() {
        let b = w.bbox;
        if b.cx() < left || b.cx() >= join || b.cy() < t.bbox.y || b.cy() > t.bbox.bottom() {
            continue;
        }
        let y = word_baseline(w);
        let r = levels.partition_point(|v| *v < y - 0.3 * em);
        if !free[i]
            || w.rotated
            || (w.size - em).abs() > 0.25 * em
            || b.right() > join
            || (levels.get(r)? - y).abs() > 0.3 * em
        {
            return None;
        }
        extra[r].push(i as u32);
    }
    for row in &mut extra {
        row.sort_by(|&a, &b| word(a).bbox.x.total_cmp(&word(b).bbox.x))
    }
    // Every record must supply a separate, right-aligned figure to
    // the left of the cropped table. A run of prose is not a column.
    let mut key_end = left;
    let mut measure = join;
    let edge = word(*extra[heading].last()?).bbox.right();
    if join - edge < em || join - edge > lines[0][0].rect.w {
        return None;
    }
    for row in &extra[heading..] {
        let (&id, key) = row.split_last()?;
        let b = word(id).bbox;
        if !numeric(id) || (b.right() - edge).abs() > 0.35 * em {
            return None;
        }
        measure = measure.min(b.x);
        key_end = key_end.max(word(*key.last()?).bbox.right());
    }
    if key_end + em >= measure {
        return None;
    }
    // A numeric key is common in the body. Longer subtotal labels
    // can occupy the same field without voting for the alignment.
    let mut centers = extra[heading..]
        .iter()
        .filter_map(|row| {
            row.get(row.len().checked_sub(2)?)
                .copied()
                .filter(|&id| numeric(id))
        })
        .map(|i| word(i).bbox.cx())
        .collect::<Vec<_>>();
    let center = super::median(&mut centers);
    if centers
        .iter()
        .filter(|&&x| (x - center).abs() <= 0.5 * em)
        .count()
        * 2
        <= lines.len() - heading
    {
        return None;
    }
    let cut = (key_end + measure) / 2.;
    let mut key = Vec::new();
    let mut fields = Vec::new();
    for row in extra {
        let at = row.partition_point(|&id| word(id).bbox.right() <= cut);
        if row[at..].iter().any(|&id| word(id).bbox.x < cut) {
            return None;
        }
        key.push(row[..at].to_vec());
        fields.push(row[at..].to_vec());
    }
    // Do not borrow the label from a different line to justify a blank
    // or missing-value record between the heading and the numeric rows.
    if (0..heading).any(|row| {
        let mut ids = key[row].iter().chain(&fields[row]);
        !ids.clone()
            .any(|&id| word(id).text.chars().any(char::is_alphabetic))
            || ids.any(|&id| super::missing_measurement(&word(id).text))
    }) {
        return None;
    }
    for col in [&key, &fields] {
        let mut label = col[..heading].iter().flatten();
        if !label
            .clone()
            .any(|&id| word(id).text.chars().any(char::is_alphabetic))
            || label.any(|&id| word(id).text.chars().any(char::is_numeric))
        {
            return None;
        }
    }
    let origin = key
        .iter()
        .flatten()
        .map(|&id| word(id).bbox.x)
        .fold(cut, f32::min);
    if ctx.page.rules.iter().any(|r| {
        r.w > em
            && r.x < join
            && r.right() > origin
            && r.cy() > t.bbox.y
            && r.cy() < t.bbox.bottom()
            && r.w > cut - origin
    }) {
        return None;
    }
    let mut cells = Vec::new();
    for (r, row) in lines.iter().enumerate() {
        let band = row[0].rect;
        let header = r < heading;
        for (col, ids, x, x2) in [
            (0, &mut key[r], origin, cut),
            (1, &mut fields[r], cut, join),
        ] {
            cells.push(TableCell {
                row: r as u32,
                col,
                colspan: 1,
                rowspan: 1,
                header,
                words: std::mem::take(ids),
                rect: Rect::from_edges(x, band.y, x2, band.bottom()),
            });
        }
        cells.extend(row.iter().map(|c| TableCell {
            col: c.col + 2,
            header,
            ..c.clone()
        }));
    }
    let mut bbox = t.bbox;
    bbox.w = bbox.right() - origin;
    bbox.x = origin;
    Some(TableNode {
        bbox,
        cols: t.cols + 2,
        cells,
        rows: t.rows,
        modelled: true,
        ruled: false,
        confidence: t.confidence,
    })
}
