//! Unruled side-by-side schedules in a digital original. Read the short
//! heading rules and align the two *printed* ledgers independently. A
//! gutter or a pair of repeated labels alone cannot establish a partition.
use super::{Ctx, Rect, TableCell, TableNode, median, numeric_field, union_all};
use crate::layout::{Origin, PageInput, Word, text::word_baseline};

type Track = [Rect; 2];
type Fields = [Vec<u32>; 3];

struct Caption {
    rule: Rect,
    text: String,
}

/// Find just one possible translation of a pair of short underlines.
/// Bound work before comparing pairs on forms and engineering drawings.
fn bars(page: &PageInput, ids: &[u32], em: f32) -> Option<[Track; 2]> {
    let word = |i: u32| &page.words[i as usize];
    let mut titles = Vec::new();
    for &r in &page.rules {
        if !r.finite() || r.h > 0.2 * em || r.w <= em || r.w > 12. * em {
            continue;
        }
        let start = ids.partition_point(|&i| word(i).bbox.cy() < r.y - 2. * em);
        let mut label: Vec<_> = ids[start..]
            .iter()
            .copied()
            .take_while(|&i| word(i).bbox.cy() <= r.y + 0.5 * em)
            .filter(|&i| {
                let ink = word(i).bbox;
                (r.x..=r.right()).contains(&ink.cx())
                    && (-0.1 * em..=em).contains(&(r.y - ink.bottom()))
            })
            .collect();
        if label.is_empty() || label.len() > 12 {
            continue;
        }
        label.sort_by(|&a, &b| word(a).bbox.x.total_cmp(&word(b).bbox.x));
        let text = label
            .into_iter()
            .map(|i| word(i).text.trim())
            .collect::<String>();
        if text.chars().filter(|c| c.is_alphabetic()).take(2).count() < 2
            || text.contains(char::is_numeric)
        {
            continue;
        }
        titles.push(Caption { rule: r, text });
        if titles.len() > 128 {
            return None;
        }
    }
    titles.sort_by(|a, b| a.rule.x.total_cmp(&b.rule.x));
    let mut pairs = Vec::new();
    for (i, a) in titles.iter().enumerate() {
        for b in &titles[i + 1..] {
            if b.rule.x > a.rule.right() + 3. * em {
                break;
            }
            if b.rule.x >= a.rule.right() - 0.1 * em && (a.rule.y - b.rule.y).abs() <= 0.25 * em {
                pairs.push([a, b]);
                if pairs.len() > 128 {
                    return None;
                }
            }
        }
    }
    let mut answer = None;
    for (i, &[a, b]) in pairs.iter().enumerate() {
        for &[c, d] in &pairs[i + 1..] {
            if c.rule.x - b.rule.right() < 3. * em
                || !b.text.eq_ignore_ascii_case(&d.text)
                || (b.rule.y - d.rule.y).abs() > 1.8 * em
                || ((c.rule.right() - a.rule.right()) - (d.rule.right() - b.rule.right())).abs()
                    > em
            {
                continue;
            }
            if answer.is_some() {
                return None;
            }
            answer = Some([[a.rule, b.rule], [c.rule, d.rule]]);
        }
    }
    answer
}

fn amount(w: &Word, bar: Rect, em: f32) -> bool {
    let x = w.bbox.right();
    w.bbox.cy() > bar.y
        && w.bbox.x >= bar.x - 0.35 * em
        && (bar.right() - 0.92 * em..=bar.right() + 0.1 * em).contains(&x)
        && w.text.contains(char::is_numeric)
        && numeric_field(&w.text)
}

struct Schedule {
    table: TableNode,
    // Right-aligned quantity and price in the same printed band.
    active: Vec<f32>,
}

fn side(
    page: &PageInput,
    ids: &[u32],
    track: Track,
    em: f32,
    left: f32,
    right: f32,
) -> Option<Schedule> {
    let word = |i: u32| &page.words[i as usize];
    let [a, b] = track;
    let between = |&i: &u32| word(i).bbox.x >= left && word(i).bbox.right() <= right;
    let bottom = ids
        .iter()
        .copied()
        .filter(between)
        .filter(|&i| amount(word(i), b, em))
        .map(|i| word_baseline(word(i)))
        .max_by(f32::total_cmp)?;
    let mut top = a.y;
    for &i in ids.iter().rev() {
        let w = word(i);
        if w.bbox.cy() < top - 1.7 * em || w.bbox.cy() < a.y - 4.1 * em {
            break;
        }
        if between(&i)
            && w.bbox.cy() <= a.y
            && w.bbox.x >= a.x - 0.25 * em
            && w.bbox.right() <= b.right() + 0.2 * em
        {
            top = w.bbox.cy();
        }
    }
    if top >= a.y {
        return None;
    }
    let mut body = Vec::new();
    let mut head = Fields::default();
    for i in ids.iter().copied().filter(between) {
        let w = word(i);
        if w.bbox.cy() < top - 0.08 * em || word_baseline(w) > bottom + 0.25 * em {
            continue;
        }
        if w.bbox.cy() <= a.y {
            if !w.text.contains(char::is_alphabetic)
                || w.text.contains(char::is_numeric)
                || w.bbox.cx() < a.x
            {
                return None;
            }
            head[if w.bbox.cx() >= b.x { 2 } else { 1 }].push(i);
        } else {
            body.push(i);
        }
    }
    if head[1].is_empty() || head[2].is_empty() {
        return None;
    }
    body.sort_by(|&i, &j| word_baseline(word(i)).total_cmp(&word_baseline(word(j))));
    let mut body = body.as_slice();
    let mut rows = vec![head];
    let mut active = Vec::new();
    let mut names = 0;
    while let Some(&first) = body.first() {
        let y = word_baseline(word(first));
        let n = body.partition_point(|&i| word_baseline(word(i)) <= y + 0.29 * em);
        let mut fields = Fields::default();
        let mut hits = [false; 2];
        for &i in &body[..n] {
            for (k, &bar) in track.iter().enumerate() {
                if amount(word(i), bar, em) && std::mem::replace(&mut hits[k], true) {
                    return None;
                }
            }
        }
        if hits == [true, false] {
            return None;
        }
        if hits == [true, true] {
            active.push(y);
        }
        let caption = !hits[0]
            && !hits[1]
            && body[..n].iter().all(|&i| {
                let w = word(i);
                w.bbox.x >= a.x - 0.25 * em
                    && w.bbox.right() <= a.right()
                    && w.text.contains(char::is_alphabetic)
            });
        for &i in &body[..n] {
            let w = word(i);
            let k = if hits[1] && w.bbox.cx() >= b.x {
                2
            } else if caption || hits[0] && w.bbox.cx() >= a.x {
                1
            } else {
                0
            };
            fields[k].push(i);
        }
        if fields[0].iter().any(|&i| {
            word(i)
                .text
                .chars()
                .filter(|c| c.is_alphabetic())
                .take(2)
                .count()
                == 2
        }) {
            names += 1;
        }
        for (k, v) in fields[1..].iter().enumerate() {
            if !hits[k] {
                continue;
            }
            if v.is_empty() || v.len() > 2 {
                return None;
            }
            for &i in v {
                let w = word(i);
                if !amount(w, track[k], em)
                    && !w
                        .text
                        .chars()
                        .all(|c| matches!(c, '$' | '£' | '€' | '¥') || c.is_ascii_uppercase())
                {
                    return None;
                }
            }
        }
        rows.push(fields);
        body = &body[n..];
        if rows.len() > 512 {
            return None;
        }
    }

    if names < 4 || active.len() < 4 || active.len() * 8 < rows.len() - 1 {
        return None;
    }
    let bounds = union_all(rows.iter().flatten().flatten().map(|&i| word(i).bbox));
    if bounds.x + 3. * em > a.x || bounds.right() < b.right() - em {
        return None;
    }
    let mut cells = Vec::with_capacity(rows.len() * 3);
    let count = rows.len() as u32;
    for (row, mut fields) in rows.into_iter().enumerate() {
        let band = union_all(fields.iter().flatten().map(|&i| word(i).bbox));
        let mut edges = [bounds.x, a.x, b.x, bounds.right()];
        for (k, field) in fields.iter_mut().enumerate() {
            if row != 0 {
                field.sort_by(|&i, &j| word(i).bbox.x.total_cmp(&word(j).bbox.x));
            }
            if field.is_empty() {
                continue;
            }
            let area = union_all(field.iter().map(|&i| word(i).bbox));
            if k > 0 {
                edges[k] = edges[k].min(area.x);
            }
            if k < 2 {
                edges[k + 1] = edges[k + 1].max(area.right());
            }
        }
        for (k, words) in fields.into_iter().enumerate() {
            let rect = Rect::from_edges(edges[k], band.y, edges[k + 1], band.bottom());
            if rect.w <= 0. || words.iter().any(|&i| !rect.contains_center(&word(i).bbox)) {
                return None;
            }
            cells.push(TableCell {
                row: row as u32,
                col: k as u32,
                rowspan: 1,
                colspan: 1,
                header: row == 0,
                words,
                rect,
            });
        }
    }
    let table = TableNode {
        bbox: bounds,
        rows: count,
        cols: 3,
        cells,
        ruled: false,
        modelled: false,
        confidence: 0.8,
    };
    Some(Schedule { table, active })
}

fn separate(a: &[f32], b: &[f32], em: f32) -> bool {
    a.iter()
        .filter(|&&y| {
            let at = b.partition_point(|&v| v < y - 0.4 * em);
            b.get(at).is_none_or(|&v| v > y + 0.4 * em)
        })
        .take(2)
        .count()
        == 2
}

pub(crate) fn read(page: &PageInput) -> Option<[TableNode; 2]> {
    if !(4..=1024).contains(&page.rules.len()) || !(24..=12000).contains(&page.words.len()) {
        return None;
    }
    let mut ids = Vec::new();
    let mut sizes = Vec::new();
    for (i, w) in page.words.iter().enumerate() {
        if w.excluded.is_some() || w.hidden || w.text.trim().is_empty() {
            continue;
        }
        if w.origin != Origin::Native
            || w.rotated
            || !w.bbox.finite()
            || !w.baseline.is_finite()
            || w.baseline <= 0.
            || !w.size.is_finite()
            || w.size <= 0.
        {
            return None;
        }
        ids.push(i as u32);
        sizes.push(w.size);
    }
    if ids.len() < 24 {
        return None;
    }
    let em = median(&mut sizes);
    ids.sort_by(|&a, &b| {
        page.words[a as usize]
            .bbox
            .cy()
            .total_cmp(&page.words[b as usize].bbox.cy())
    });
    let [a, b] = bars(page, &ids, em)?;
    let seam = a[1].right() + 0.5 * em;
    let l = side(page, &ids, a, em, 0., seam)?;
    let r = side(page, &ids, b, em, seam, page.width)?;
    if !separate(&l.active, &r.active, em) || !separate(&r.active, &l.active, em) {
        return None;
    }
    let area = l.table.bbox.union(&r.table.bbox);
    if page
        .rules
        .iter()
        .any(|v| v.y >= area.y && v.y <= area.bottom() && v.x < seam && v.right() > seam)
        || ids.iter().any(|&i| {
            let v = page.words[i as usize].bbox;
            v.cy() >= area.y && v.cy() <= area.bottom() && v.x < seam && v.right() > seam
        })
    {
        return None;
    }
    Some([l.table, r.table])
}

pub(in crate::layout) fn unclaimed(ctx: &Ctx, available: &[bool]) -> Option<[TableNode; 2]> {
    let pair = read(ctx.page)?;
    if pair
        .iter()
        .flat_map(|t| t.words())
        .any(|i| !available[i as usize])
    {
        return None;
    }
    Some(pair)
}

// Kept small enough to cache while walking a saved project. Indices are
// meaningful only within this page. Never attach a current reading to it.
pub(crate) fn membership(page: &PageInput) -> Option<Vec<Option<usize>>> {
    let pair = read(page)?;
    let mut map = vec![None; page.words.len()];
    for (side, table) in pair.iter().enumerate() {
        for slot in table.words() {
            map[slot as usize] = Some(side);
        }
    }
    Some(map)
}
