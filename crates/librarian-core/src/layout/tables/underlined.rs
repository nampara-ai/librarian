//! In financial statements the last word of each column heading and
//! each amount entering a total may be underlined individually. Recover
//! the schedules when both sets of marks and all the figures agree.
use super::super::Origin;
use super::{Ctx, Line, Rect, TableCell, TableNode, lines_from, series, union_all};

struct Band {
    // One word list per printed column. A group title occupies the
    // first column of its range. Its covered slots must stay empty.
    fields: Vec<Vec<u32>>,
    group: Option<(usize, usize)>,
}

fn ordinal(s: &str) -> Option<u32> {
    s.strip_prefix('(')?.strip_suffix(')')?.parse().ok()
}

fn numbered(ctx: &Ctx, band: &Band) -> bool {
    band.fields[0].is_empty() && consecutive(ctx, &band.fields[1..])
}

fn consecutive(ctx: &Ctx, fields: &[Vec<u32>]) -> bool {
    let mut prior = None;
    fields.iter().all(|words| {
        let [id] = words.as_slice() else { return false };
        let Some(n) = ordinal(&ctx.word(*id).text) else {
            return false;
        };
        let old = prior.replace(n);
        n > 0 && old.is_none_or(|last| last.checked_add(1) == Some(n))
    })
}

fn columns(
    ctx: &Ctx,
    line: &Line,
    edges: &[f32],
    rule: Option<Rect>,
    heading: bool,
) -> Option<Band> {
    let size = line.size.max(1.);
    let group = if let Some(r) = rule {
        let first = edges.partition_point(|&e| e < r.x);
        let end = edges.partition_point(|&e| e <= r.right() + 0.25 * size);
        if first == 0
            || end < first + 2
            || (edges[end - 1] - r.right()).abs() > size
            || (edges[first - 1] - r.x).abs() > size
        {
            return None;
        }
        Some((first, end))
    } else {
        None
    };
    let mut fields = vec![Vec::new(); edges.len()];
    for &id in &line.words {
        let w = ctx.word(id);
        let b = w.bbox;
        if w.origin != Origin::Native
            || w.hidden
            || w.reread
            || w.rotated
            || w.leftward
            || w.excluded.is_some()
            || !b.finite()
        {
            return None;
        }
        let c = edges.partition_point(|&e| e < b.cx() - 0.1 * size);
        if let (Some((first, end)), Some(r)) = (group, rule)
            && (first..end).contains(&c)
        {
            if b.x < r.x - 0.5 || b.right() > r.right() + 0.5 {
                return None;
            }
            fields[first].push(id);
            continue;
        }
        let slot = fields.get_mut(c)?;
        if c > 0 && b.x < edges[c - 1] - 0.15 * size {
            return None;
        }
        if !heading && (!slot.is_empty() || !series::field(&w.text)) {
            return None;
        }
        slot.push(id);
    }
    for (col, words) in fields.iter().enumerate() {
        if let (Some((first, _)), Some(r)) = (group, rule)
            && col == first
        {
            let bounds = union_all(words.iter().map(|&id| ctx.word(id).bbox));
            if words.is_empty() || (bounds.cx() - r.cx()).abs() > size {
                return None;
            }
        } else if let Some(&id) = words.last() {
            let max_gap = if !heading {
                0.25 * size
            } else if col == 0 || ordinal(&ctx.word(id).text).is_some() {
                size
            } else {
                0.4 * size
            };
            if (edges[col] - ctx.word(id).bbox.right()).abs() > max_gap {
                return None;
            }
        }
    }
    Some(Band { fields, group })
}

fn labels(ctx: &Ctx, lines: &[Line], edges: &[f32], pitch: f32) -> Option<Vec<Band>> {
    let mut rows = Vec::new();
    let mut labels = Band {
        fields: vec![Vec::new(); edges.len()],
        group: None,
    };
    let mut top = lines.last()?.baseline + pitch;
    let mut closed = false;
    for (i, line) in lines.iter().enumerate().rev().take(9) {
        if (top - line.baseline - pitch).abs() > 0.3 * pitch {
            break;
        }
        let mut across = ctx.page.rules.iter().filter(|r| {
            r.h <= 1.5
                && r.w > 2.0 * pitch
                && r.cy() >= line.baseline - 0.1 * pitch
                && r.cy() < top - 0.45 * pitch
                && edges
                    .iter()
                    .filter(|&&edge| edge >= r.x && edge <= r.right() + 0.2 * pitch)
                    .take(2)
                    .count()
                    == 2
        });
        let rule = across.next().copied();
        if across.next().is_some() {
            return None;
        }
        // A separate stack of centered, bold titles may run at exactly
        // the label pitch. Otherwise even one unplaced word over the
        // value columns might be part of a wrapped or grouped heading.
        let title = |l: &Line| {
            l.bold
                && l.bbox.w < 0.25 * ctx.page.width
                && (l.bbox.cx() - 0.5 * ctx.page.width).abs() < pitch
                && l.text(ctx).contains(char::is_alphabetic)
        };
        if rule.is_none()
            && !closed
            && lines.get(i + 1).is_some_and(|below| !below.bold)
            && title(line)
            && lines[..i].last().is_some_and(|prev| {
                (line.baseline - prev.baseline - pitch).abs() <= 0.3 * pitch && title(prev)
            })
        {
            break;
        }
        if lines.len() - i > 8 {
            return None;
        }
        let Some(mut band) = columns(ctx, line, edges, rule, true) else {
            if line.bbox.right() > edges[0] {
                return None;
            }
            break;
        };
        if numbered(ctx, &band) {
            rows.push(band);
            break;
        }
        if closed || !line.text(ctx).contains(char::is_alphabetic) {
            if line.bbox.right() > edges[0] {
                return None;
            }
            break;
        }
        if rule.is_some() {
            rows.push(band);
            closed = true;
        } else {
            for (next, prior) in band.fields.iter_mut().zip(&mut labels.fields) {
                next.append(prior);
                *prior = std::mem::take(next);
            }
        }
        top = line.baseline;
    }
    if labels.fields.iter().any(|words| {
        !words
            .iter()
            .any(|&id| ctx.word(id).text.contains(char::is_alphabetic))
    }) {
        return None;
    }
    rows.reverse();
    rows.push(labels);
    Some(rows)
}

// Derive actual cell limits from the empty space between adjacent
// observations, including their labels. Veto any ink crossing a cut.
fn build(ctx: &Ctx, rows: Vec<Band>, heading: usize) -> Option<TableNode> {
    let count = rows.len();
    let cols = rows.first()?.fields.len();
    let mut left = vec![f32::INFINITY; cols];
    let mut right = vec![f32::NEG_INFINITY; cols];
    let mut top = Vec::new();
    let mut bottom = Vec::new();
    for row in &rows {
        let mut above = f32::INFINITY;
        let mut below = f32::NEG_INFINITY;
        for (c, ids) in row.fields.iter().enumerate() {
            let end = row.group.filter(|(a, _)| *a == c).map_or(c + 1, |(_, b)| b);
            for &id in ids {
                let r = ctx.word(id).bbox;
                left[c] = left[c].min(r.x);
                right[end - 1] = right[end - 1].max(r.right());
                above = above.min(r.y);
                below = below.max(r.bottom());
            }
        }
        top.push(above);
        bottom.push(below);
    }
    let cuts = |a: &[f32], b: &[f32]| -> Option<Vec<f32>> {
        let mut limits = vec![a[0]];
        for j in 1..a.len() {
            if b[j - 1] > a[j] {
                return None;
            }
            limits.push(0.5 * (b[j - 1] + a[j]))
        }
        limits.push(*b.last()?);
        Some(limits)
    };
    let xs = cuts(&left, &right)?;
    let ys = cuts(&top, &bottom)?;
    let mut cells = Vec::with_capacity(cols * count);
    for (i, row) in rows.into_iter().enumerate() {
        for (c, words) in row.fields.into_iter().enumerate() {
            let mut end = c + 1;
            if let Some((a, b)) = row.group {
                if a == c {
                    end = b
                }
                if a < c && c < b {
                    if !words.is_empty() {
                        return None;
                    }
                    continue;
                }
            }
            cells.push(TableCell {
                row: i as u32,
                col: c as u32,
                rowspan: 1,
                colspan: (end - c) as u32,
                header: i < heading,
                rect: Rect::from_edges(xs[c], ys[i], xs[end], ys[i + 1]),
                words,
            });
        }
    }
    Some(TableNode {
        bbox: Rect::from_edges(xs[0], ys[0], xs[cols], ys[count]),
        rows: count as u32,
        cols: cols as u32,
        cells,
        ruled: false,
        modelled: false,
        confidence: 0.9,
    })
}

fn read(ctx: &Ctx, lines: &[Line], head: &[Rect], total: &[Rect]) -> Option<TableNode> {
    if total.len() >= head.len() || total.len() * 2 < head.len() {
        return None;
    }
    let edges: Vec<_> = head.iter().map(|r| r.right()).collect();
    let rule = head[0].cy();
    let first = lines.partition_point(|l| l.baseline < rule);
    let foot = lines.partition_point(|l| l.baseline < total[0].cy());
    if first == 0 || !(3..=400).contains(&foot.saturating_sub(first)) || foot >= lines.len() {
        return None;
    }
    let pitch = lines[first + 1].baseline - lines[first].baseline;
    let size = lines[first].size.max(1.0);
    if !(0.7 * size..=2.0 * size).contains(&pitch)
        || rule - lines[first - 1].baseline > 0.45 * pitch
        || total[0].cy() - lines[foot - 1].baseline > 0.45 * pitch
        || edges.windows(2).any(|w| w[1] - w[0] < 2.0 * size)
    {
        return None;
    }
    let mut rows = labels(ctx, &lines[..first], &edges, pitch)?;
    let heading = rows.len();
    for i in first..=foot {
        if (lines[i].baseline - lines[i - 1].baseline - pitch).abs() > 0.25 * pitch {
            return None;
        }
        let band = columns(ctx, &lines[i], &edges, None, false)?;
        // A complete ordinal row under the rules is ambiguous. Keep
        // genuine parenthesized amounts in all other numeric records.
        if i == first && consecutive(ctx, &band.fields) {
            return None;
        }
        if i == foot {
            let used: Vec<_> = band
                .fields
                .iter()
                .enumerate()
                .filter(|(_, v)| !v.is_empty())
                .map(|(c, _)| edges[c])
                .collect();
            if !band.fields[0].is_empty()
                || used.len() != total.len()
                || total
                    .iter()
                    .zip(used)
                    .any(|(r, x)| (r.right() - x).abs() > 0.25 * size)
            {
                return None;
            }
        } else if band.fields.iter().any(|ids| ids.is_empty()) {
            return None;
        }
        rows.push(band);
    }
    // Don't consume only the part preceding a subtotal. Check the next
    // few baselines, allowing the next schedule's numbered header.
    for line in lines[foot + 1..]
        .iter()
        .take_while(|l| l.baseline - lines[foot].baseline <= 3.0 * pitch)
    {
        if let Some(band) = columns(ctx, line, &edges, None, false)
            && !numbered(ctx, &band)
            && band
                .fields
                .iter()
                .filter(|v| !v.is_empty())
                .nth(1)
                .is_some()
        {
            return None;
        }
    }
    build(ctx, rows, heading)
}

fn same_series(ctx: &Ctx, a: &TableNode, b: &TableNode) -> bool {
    if a.cols != b.cols || a.bbox.bottom() >= b.bbox.y {
        return false;
    }
    let labels = |t: &TableNode| {
        t.cells
            .iter()
            .filter(|c| c.col == 0 && !c.words.is_empty())
            .flat_map(|c| &c.words)
            .map(|&id| ctx.word(id).text.as_str())
            .collect::<Vec<_>>()
    };
    labels(a) == labels(b)
}

// A numbered summary can sit beside two columns of explanations. The
// numbers continue the last schedule's sequence, while a rule above
// the explanations ends to the left of the summary. Never absorb text
// from that side or turn a parenthesized amount alone into a reference.
fn summary(ctx: &Ctx, body: &TableNode, lines: &[Line]) -> Option<TableNode> {
    let mut previous: Option<u32> = None;
    let refs = body.cells.iter().take_while(|c| c.row == 0).skip(1);
    for cell in refs {
        let [id] = cell.words.as_slice() else {
            return None;
        };
        let n = ordinal(&ctx.word(*id).text)?;
        if previous.is_some_and(|n0| n0.checked_add(1) != Some(n)) {
            return None;
        }
        previous = Some(n);
    }
    let mut number = previous?;
    let size = ctx.stats.body.max(1.0);
    let after = lines.partition_point(|l| l.baseline <= body.bbox.bottom());
    let top = lines.get(after)?;
    if top.baseline - body.bbox.bottom() > 4.0 * size {
        return None;
    }
    let mut marks = ctx.page.rules.iter().filter(|r| {
        r.h <= 1.5
            && r.w > 0.5 * body.bbox.w
            && (r.cy() - top.baseline).abs() <= size
            && r.right() < top.bbox.x - size
            && r.x <= body.bbox.x + size
    });
    let cut = marks.next()?.right();
    if marks.next().is_some() {
        return None;
    }
    let mut fields = Vec::new();
    let mut prior = top.baseline;
    let right = |id: u32| ctx.word(id).bbox.right();
    let mut anchors = None;
    for line in &lines[after..] {
        if line.baseline - prior > 3.5 * size {
            break;
        }
        let start = line
            .words
            .partition_point(|&id| ctx.word(id).bbox.cx() < cut);
        if start == line.words.len() {
            continue;
        }
        let [label @ .., amount, index] = &line.words[start..] else {
            return None;
        };
        if label.is_empty()
            || !ctx.word(*label.last()?).text.ends_with(':')
            || !label
                .iter()
                .any(|&id| ctx.word(id).text.contains(char::is_alphabetic))
            || !series::field(&ctx.word(*amount).text)
            || !ctx.word(*amount).text.contains(char::is_numeric)
            || line.words[start..].iter().any(|&id| {
                let w = ctx.word(id);
                w.bbox.x < cut
                    || w.origin != Origin::Native
                    || w.hidden
                    || w.reread
                    || w.rotated
                    || w.leftward
                    || w.excluded.is_some()
            })
        {
            return None;
        }
        number = number.checked_add(1)?;
        if ordinal(&ctx.word(*index).text) != Some(number) {
            return None;
        }
        let x = [right(*label.last()?), right(*amount), right(*index)];
        if (x[1] - body.bbox.right()).abs() > 0.5 * size
            || anchors
                .get_or_insert(x)
                .iter()
                .zip(x)
                .any(|(a, b)| (*a - b).abs() > 0.5 * size)
        {
            return None;
        }
        fields.push(Band {
            fields: vec![label.to_vec(), vec![*amount], vec![*index]],
            group: None,
        });
        prior = line.baseline;
    }
    if !(3..=64).contains(&fields.len()) {
        return None;
    }
    build(ctx, fields, 0)
}

fn clear(ctx: &Ctx, t: &TableNode) -> bool {
    let p = ctx.page;
    !p.images.iter().any(|b| b.intersection_area(&t.bbox) > 0.)
        && !p.regions.iter().flatten().any(|r| {
            r.bbox.intersection_area(&t.bbox) > 0.
                && (r.spelled() || r.kind == super::super::RegionKind::Picture)
        })
        && p.words
            .iter()
            .filter(|w| t.bbox.intersection_area(&w.bbox) > 0.)
            .count()
            == t.words().count()
}

pub(in crate::layout) fn schedules(ctx: &Ctx, available: &[bool]) -> Vec<TableNode> {
    let p = ctx.page;
    let Some(regions) = &p.regions else {
        return Vec::new();
    };
    if !(16..=2048).contains(&p.rules.len())
        || p.words.len() > 12000
        || !regions.iter().any(|r| r.tabular() && !r.spelled())
    {
        return Vec::new();
    }
    let mut rules: Vec<_> = p
        .rules
        .iter()
        .copied()
        .filter(|r| r.finite() && r.h <= 1.5 && r.w > 2.0)
        .collect();
    rules.sort_by(|a, b| a.cy().total_cmp(&b.cy()));
    let mut tiers = Vec::new();
    for group in rules.chunk_by_mut(|a, b| (a.cy() - b.cy()).abs() <= 0.25) {
        if !(3..=48).contains(&group.len()) || group.last().unwrap().cy() - group[0].cy() > 0.75 {
            continue;
        }
        group.sort_by(|a, b| a.x.total_cmp(&b.x));
        if group.windows(2).all(|w| w[0].right() < w[1].x) {
            tiers.push(&*group)
        }
    }
    if !(4..=48).contains(&tiers.len()) {
        return Vec::new();
    }
    let ids: Vec<_> = available
        .iter()
        .enumerate()
        .filter_map(|(i, &ok)| ok.then_some(i as u32))
        .collect();
    let lines = lines_from(ctx, &ids);
    let mut found = Vec::new();
    for pair in tiers.windows(2) {
        if pair[0].len() < 5 {
            continue;
        }
        let Some(t) = read(ctx, &lines, pair[0], pair[1]) else {
            continue;
        };
        if !clear(ctx, &t) {
            continue;
        }
        found.push(t);
    }
    // Never rely on a single series of marks. Require two independent
    // labels and the same printed keys in the same order in both bodies.
    if let [a, b] = &found[..]
        && same_series(ctx, a, b)
        && regions.iter().any(|r| {
            r.tabular()
                && found
                    .iter()
                    .any(|t| r.bbox.intersection_area(&t.bbox) > 0.75 * t.bbox.area())
        })
    {
        if let Some(extra) =
            summary(ctx, b, &lines).filter(|t| clear(ctx, t) && t.bbox.y > b.bbox.bottom())
        {
            found.push(extra);
        }
        return found;
    }
    Vec::new()
}
