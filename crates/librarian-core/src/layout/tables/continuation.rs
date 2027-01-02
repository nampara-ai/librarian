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

// A sparse column of reference marks can fool the model into making a
// table out of just the stubs. A rule over the full width and two
// independent, headed columns of numbers can establish the missing body.
// Read the original baselines. Never use the sequence of amounts alone
// to decide which group a short row belongs to.
pub(in crate::layout) fn trailing(
    ctx: &Ctx,
    seed: &TableNode,
    free: &[bool],
    barriers: impl Iterator<Item = Rect>,
) -> Option<TableNode> {
    use crate::layout::{Origin, text::word_baseline};
    let em = ctx.stats.body;
    let page = ctx.page;
    if !seed.modelled
        || seed.ruled
        || seed.cols != 2
        || !(8..=400).contains(&seed.rows)
        || !em.is_finite()
        || em <= 0.
        || !seed.bbox.finite()
        || page.rules.len() > 2000
        || page.words.len() > 12000
        || page.words.len() != free.len()
    {
        return None;
    }
    let stub = seed.bbox;
    let marks = seed
        .cells
        .iter()
        .filter(|c| c.col == 0)
        .flat_map(|c| c.words.iter());
    let reference = |i: u32| {
        let w = ctx.word(i);
        w.size < 0.85 * em
            && w.text.chars().count() <= 3
            && w.text
                .chars()
                .all(|ch| matches!(ch, '*' | '†' | '‡' | '⁎' | '§' | '•'))
    };
    if marks.clone().count() < 2 || !marks.copied().all(reference) {
        return None;
    }
    let mut rules = page.rules.iter().filter(|r| {
        r.finite()
            && r.h < 0.18 * em
            && (r.x - stub.x).abs() < em
            && (r.y - stub.y).abs() < 0.8 * em
            && r.right() > stub.right() + 8. * em
    });
    let rule = *rules.next()?;
    if rules.next().is_some() || rule.right() > page.width + 0.1 * em {
        return None;
    }

    let mut owned = vec![false; free.len()];
    for i in seed.words() {
        if std::mem::replace(owned.get_mut(i as usize)?, true) {
            return None;
        }
    }
    let edge = |i: u32| ctx.word(i).bbox.right();
    let left = |i: u32| ctx.word(i).bbox.x;
    let base = |i: u32| word_baseline(ctx.word(i));
    let digit = |i: u32| {
        let label = &ctx.word(i).text;
        super::series::field(label) && label.chars().any(|c| c.is_ascii_digit())
    };
    let mut heads = Vec::new();
    let mut ids = Vec::new();
    let mut raised = Vec::new();
    for (j, w) in page.words.iter().enumerate() {
        let b = w.bbox;
        if b.cx() < rule.x - 0.25 * em
            || b.cx() > rule.right() + 0.25 * em
            || b.cy() < rule.y - 3. * em
            || b.cy() > stub.bottom()
        {
            if owned[j] {
                return None;
            }
            continue;
        }
        if !(owned[j] || free[j])
            || w.origin != Origin::Native
            || !b.finite()
            || b.h <= 0.
            || b.w <= 0.
            || w.hidden
            || w.excluded.is_some()
            || w.leftward
            || w.rotated
            || !w.size.is_finite()
            || w.size <= 0.
            || !w.baseline.is_finite()
            || w.baseline <= 0.
            || b.x < rule.x - 0.25 * em
            || b.right() > rule.right() + 0.25 * em
        {
            return None;
        }
        let id = j as u32;
        if b.cy() < rule.y {
            if owned[j]
                || b.bottom() > rule.y
                || b.x <= stub.right()
                || !w.text.chars().any(char::is_alphabetic)
                || w.text.contains(char::is_numeric)
            {
                return None;
            }
            heads.push(id);
        } else if reference(id) && owned[j] {
            raised.push(id);
        } else if (0.8..=1.2).contains(&(w.size / em))
            && b.y >= rule.y - 0.1 * em
            && (owned[j] || (b.x > stub.right() && digit(id)))
        {
            ids.push(id);
        } else {
            return None;
        }
    }
    if !(2..=10).contains(&heads.len()) || !(24..=5000).contains(&ids.len()) {
        return None;
    }

    ids.sort_by(|&a, &b| base(a).total_cmp(&base(b)));
    let mut lines: Vec<Vec<u32>> = Vec::new();
    for id in ids {
        if let Some(line) = lines.last_mut() {
            let delta = base(id) - base(line[0]);
            if delta < 0.12 * em {
                line.push(id);
                continue;
            }
            if !(0.85..=2.5).contains(&(delta / em)) {
                return None;
            }
        }
        lines.push(vec![id]);
    }
    if !(8..=400).contains(&lines.len()) {
        return None;
    }
    for id in raised {
        let mut hits = lines
            .iter_mut()
            .filter(|row| (0.1..=0.6).contains(&((base(row[0]) - base(id)) / em)));
        let row = hits.next()?;
        if hits.next().is_some() {
            return None;
        }
        row.push(id);
    }
    let mut rows: Vec<[Vec<u32>; 3]> = Vec::new();
    let mut anchors = Vec::new();
    let mut amounts = Vec::new();
    let mut extents = Vec::new();
    let mut right = Vec::new();
    let mut last_rule = false;
    let mut separators = vec![rule];
    for mut line in lines {
        line.sort_by(|&a, &b| left(a).total_cmp(&left(b)));
        if line.windows(2).any(|w| edge(w[0]) > left(w[1]) + 0.1 * em) {
            return None;
        }
        let rect = super::union_all(line.iter().map(|&i| ctx.word(i).bbox));
        let at = line.iter().take_while(|&&k| owned[k as usize]).count();
        let (name, fields) = line.split_at(at);
        if fields.iter().any(|&k| owned[k as usize] || !digit(k)) {
            return None;
        }
        // Footnote marks need to precede the name in physical order.
        // The PDF may paint the reference marks in either order.
        let plain = name.iter().take_while(|&&k| reference(k)).count();
        if name[plain..].iter().any(|&k| reference(k))
            || name
                .get(plain)
                .is_some_and(|&k| name[..plain].iter().any(|&m| edge(m) > left(k)))
        {
            return None;
        }
        let alpha = name
            .iter()
            .any(|&k| ctx.word(k).text.contains(char::is_alphabetic));
        let record = match fields {
            &[a, b] if alpha && left(a) > stub.right() + em && left(b) > edge(a) + em * 0.5 => {
                anchors.push(left(*name.get(plain)?));
                amounts.push(edge(a));
                right.push(edge(b));
                last_rule = false;
                [name.to_vec(), vec![a], vec![b]]
            }
            &[b] if name.is_empty() && !last_rule && !anchors.is_empty() => {
                // A separate, ruled figure. Do not carry a previous
                // description into an unlabelled subtotal.
                let prev: &Rect = extents.last()?;
                let mut short = page.rules.iter().filter(|r| {
                    r.h < 0.18 * em
                        && r.y > prev.bottom()
                        && r.y < rect.y
                        && r.right() >= edge(b)
                        && r.x <= left(b)
                        && r.x > amounts.last().copied().unwrap_or(rule.x)
                });
                separators.push(*short.next()?);
                if short.next().is_some() {
                    return None;
                }
                right.push(edge(b));
                last_rule = true;
                [vec![], vec![], vec![b]]
            }
            [] if alpha
                && last_rule
                && left(name[0]) + 0.65 * em < *anchors.last()?
                && name.iter().all(|&k| !reference(k)) =>
            {
                // An outdented group following a ruled subtotal.
                last_rule = false;
                [name.to_vec(), vec![], vec![]]
            }
            _ => return None,
        };
        extents.push(rect);
        rows.push(record);
    }
    let paired = anchors.len();
    if paired < 8 || 5 * paired < 4 * rows.len() || rows.last()?[1].is_empty() {
        return None;
    }
    let tight = |a: &mut [f32]| {
        let centre = super::median(a);
        a.iter()
            .all(|&x| (x - centre).abs() < 0.33 * em)
            .then_some(centre)
    };
    tight(&mut anchors)?;
    let one = tight(&mut amounts)?;
    let two = tight(&mut right)?;
    if two - one < 3. * em || rule.right() - two > 2. * em {
        return None;
    }
    let mut head = [vec![], vec![], vec![]];
    heads.sort_by(|&a, &b| {
        base(a)
            .total_cmp(&base(b))
            .then(left(a).total_cmp(&left(b)))
    });
    let heading = super::union_all(heads.iter().map(|&k| ctx.word(k).bbox));
    for id in heads {
        let lane = if edge(id) <= one + 0.6 * em { 1 } else { 2 };
        head[lane].push(id);
    }
    let mut previous = None;
    for (lane, axis) in [(1, one), (2, two)] {
        let (&bottom, above) = head[lane].split_last()?;
        // One compact heading, possibly stacked on two baselines.
        // An unrelated sentence above the rule must stay outside.
        let height = ctx.word(bottom).size;
        if !(0.55..=1.25).contains(&(height / em))
            || above.len() > 1
            || above.iter().any(|&k| {
                let pitch = (base(bottom) - base(k)) / em;
                (ctx.word(k).size - height).abs() > 0.12 * em
                    || !(pitch < 0.12 && (0.0..=0.6).contains(&((left(bottom) - edge(k)) / em))
                        || (0.85..=1.5).contains(&pitch)
                            && (edge(bottom) - edge(k)).abs() < 0.4 * em
                            && ctx.word(k).bbox.bottom() <= ctx.word(bottom).bbox.y + 0.1 * em)
            })
        {
            return None;
        }
        if (axis - edge(bottom)).abs() > 0.6 * em
            || rule.y - base(bottom) > 1.1 * em
            || previous.is_some_and(|p: f32| (p - base(bottom)).abs() > 0.2 * em)
        {
            return None;
        }
        previous = Some(base(bottom));
    }
    rows.insert(0, head);
    let gap = |lane: usize| {
        rows.iter()
            .flat_map(|r| r[lane].iter())
            .map(|&i| left(i))
            .reduce(f32::min)
    };
    let mut x = [stub.x.min(rule.x), 0., 0., rule.right()];
    let mut before = stub.right();
    for (lane, cut) in x.iter_mut().enumerate().take(3).skip(1) {
        let lo = gap(lane)?;
        if lo - before <= 0.45 * em {
            return None;
        }
        *cut = (lo + before) * 0.5;
        before = rows
            .iter()
            .flat_map(|r| r[lane].iter())
            .map(|&k| edge(k))
            .reduce(f32::max)?;
    }
    let mut y = vec![heading.y, rule.y];
    for span in extents.windows(2) {
        if span[0].bottom() > span[1].y || span[1].y <= span[0].y {
            return None;
        }
        y.push((span[0].bottom() + span[1].y) * 0.5);
    }
    y.push(extents.last()?.bottom().max(stub.bottom()));
    let bbox = Rect::from_edges(x[0], y[0], x[3], *y.last()?);
    if barriers
        .filter(|r| r.intersection_area(&stub) < 0.9 * r.area().max(stub.area()))
        .chain(page.images.iter().copied())
        .any(|r| r.intersection_area(&bbox) > 0.)
        || page.rules.iter().any(|r| {
            !separators.contains(r)
                && ((r.x > bbox.x && r.x < bbox.right() && r.h > em && r.overlap_y(&bbox) > em)
                    || (r.y > bbox.y && r.y < bbox.bottom() && r.w > em && r.overlap_x(&bbox) > em))
        })
    {
        return None;
    }

    let mut cells = Vec::with_capacity(rows.len() * 3);
    for (ri, row) in rows.into_iter().enumerate() {
        for (ci, words) in row.into_iter().enumerate() {
            let rect = Rect::from_edges(x[ci], y[ri], x[ci + 1], y[ri + 1]);
            if rect.w <= 0.
                || rect.h <= 0.
                || words
                    .iter()
                    .any(|&id| !rect.contains_center(&ctx.word(id).bbox))
            {
                return None;
            }
            cells.push(TableCell {
                row: ri as u32,
                col: ci as u32,
                rowspan: 1,
                colspan: 1,
                header: ri == 0,
                words,
                rect,
            });
        }
    }
    Some(TableNode {
        bbox,
        rows: y.len() as u32 - 1,
        cols: 3,
        cells,
        modelled: true,
        ruled: false,
        confidence: seed.confidence,
    })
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
