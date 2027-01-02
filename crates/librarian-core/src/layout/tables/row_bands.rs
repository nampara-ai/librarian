//! Short rules give a second reading of the boundaries in a modelled
//! table. Keep the original geometry and text on any disagreement.
use super::{Ctx, Rect, TableCell, TableNode, lines_from, union_all};
use crate::layout::text::word_baseline;

fn simple(c: &TableCell) -> bool {
    !c.header && c.rowspan == 1 && c.colspan == 1
}

fn amount(ctx: &Ctx, c: &TableCell) -> Option<Rect> {
    let &id = c.words.last()?;
    let word = ctx.word(id);
    if !word.text.contains(char::is_numeric) || !super::numeric_field(&word.text) {
        return None;
    }
    Some(word.bbox)
}

// Parallel short rules below a single printed amount. Never use a
// full-width page break or a rule belonging to another column.
fn closing(ctx: &Ctx, c: &TableCell, word: Rect) -> bool {
    let em = ctx.stats.body;
    let mut lines = ctx.page.rules.iter().filter(|r| {
        r.h < 0.12 * em
            && r.y >= word.bottom() - 0.1 * em
            && r.y < word.bottom() + 0.65 * em
            && r.x >= c.rect.x - 0.2 * em
            && r.x <= word.x + 0.1 * em
            && r.right() <= c.rect.right() + 0.25 * em
            && r.right() >= word.right() - 0.1 * em
    });
    let (Some(a), Some(b), None) = (lines.next(), lines.next(), lines.next()) else {
        return false;
    };
    (0.09..=0.35).contains(&((a.y - b.y).abs() / em))
        && (a.x - b.x).abs() < em * 0.2
        && (a.right() - b.right()).abs() < em * 0.2
}

fn horizontal(ctx: &Ctx, top: f32, bottom: f32, left: f32, right: f32) -> bool {
    ctx.page.rules.iter().any(|r| {
        r.h < 0.18 * ctx.stats.body
            && r.w > ctx.stats.body
            && r.y > top
            && r.y < bottom
            && r.x < right
            && r.right() > left
    })
}

// A model line has cut across the middle of an open parenthetical.
// Require a printed figure at each end, the closing rule, and the
// following line to actually finish the expression before moving it.
fn open_phrase(ctx: &Ctx, rows: &mut [TableCell]) -> Option<()> {
    let [a, b, c, d] = rows else { return None };
    let em = ctx.stats.body;
    if a.col != 0
        || b.col != 1
        || c.col != 0
        || d.col != 1
        || a.row != b.row
        || c.row != d.row
        || a.row + 1 != c.row
        || !simple(a)
        || !simple(b)
        || !simple(c)
        || !simple(d)
        || b.words.len() != 1
        || d.words.len() != 1
        || a.words.len() + c.words.len() > 100
    {
        return None;
    }
    let (upper, lower) = (amount(ctx, b)?, amount(ctx, d)?);
    if (upper.right() - lower.right()).abs() > 0.35 * em || !closing(ctx, d, lower) {
        return None;
    }
    let mut ids = a.words.clone();
    ids.extend(&c.words);
    let lines = lines_from(ctx, &ids);
    let [one, two, three] = lines.as_slice() else {
        return None;
    };
    if lines.iter().map(|l| l.words.len()).sum::<usize>() != ids.len()
        || !one.words.iter().all(|k| a.words.contains(k))
        || !three.words.iter().all(|k| c.words.contains(k))
        || !two.words.iter().any(|k| a.words.contains(k))
        || !two.words.iter().any(|k| c.words.contains(k))
    {
        return None;
    }
    if (word_baseline(ctx.word(b.words[0])) - one.baseline).abs() > 0.18 * em
        || (word_baseline(ctx.word(d.words[0])) - three.baseline).abs() > 0.18 * em
        || (two.bbox.x - one.bbox.x).abs() > 0.25 * em
        || !(0.2..=2.).contains(&((three.bbox.x - two.bbox.x) / em))
        || two.bbox.w < 0.75 * a.rect.w
        || lines.windows(2).any(|v| {
            !(0.8..=1.6).contains(&((v[1].baseline - v[0].baseline) / em))
                || v[1].bbox.y < v[0].bbox.bottom() - 0.05 * em
        })
        || horizontal(ctx, one.baseline, three.baseline, a.rect.x, d.rect.right())
    {
        return None;
    }
    let text = |l: &super::Line| {
        l.words
            .iter()
            .map(|&id| ctx.word(id).text.as_str())
            .collect::<String>()
    };
    let (prior, start, end) = (text(one), text(two), text(three));
    // A hanging continuation of the first line can have precisely this
    // geometry above an unlabelled total. Require a fresh label.
    if prior.contains(['(', ')'])
        || prior.ends_with([',', ':', '-', '—', '–', '&', '/'])
        || !prior.contains(char::is_alphabetic)
        || !start.starts_with(char::is_uppercase)
    {
        return None;
    }
    if start.matches('(').count() != 1
        || start.contains(')')
        || end.contains('(')
        || end.matches(')').count() != 1
        || !end.starts_with(char::is_lowercase)
    {
        return None;
    }
    let cut = (upper.bottom().max(one.bbox.bottom()) + two.bbox.y) * 0.5;
    if cut <= upper.bottom() || cut >= two.bbox.y || cut <= a.rect.y || cut >= c.rect.bottom() {
        return None;
    }
    a.words = one.words.clone();
    c.words = two.words.iter().chain(&three.words).copied().collect();
    for cell in [a, b] {
        cell.rect.h = cut - cell.rect.y;
    }
    for cell in [c, d] {
        cell.rect.h = cell.rect.bottom() - cut;
        cell.rect.y = cut;
    }
    Some(())
}

fn bracketed(ctx: &Ctx, cell: &TableCell, top: f32, low: f32) -> bool {
    let em = ctx.stats.body;
    let Some(mark) = amount(ctx, cell) else {
        return false;
    };
    let hits = |y: f32| {
        ctx.page.rules.iter().filter(move |r| {
            r.h < 0.15 * em
                && (r.y - y).abs() < 0.28 * em
                && r.x >= cell.rect.x - 0.25 * em
                && r.x < mark.x + 0.2 * em
                && r.right() > mark.right() - 0.2 * em
                && r.right() <= cell.rect.right() + 0.25 * em
        })
    };
    hits(top).count() == 1 && hits(low).count() == 1
}

// Use only a single, positively written integer with complete groups.
// Do not complete a missing digit or infer a currency or scale.
fn integer(ctx: &Ctx, c: &TableCell) -> Option<u128> {
    let [id] = c.words.as_slice() else {
        return None;
    };
    let printed = &ctx.word(*id).text;
    let mut parts = printed.split(',');
    let first = parts.next()?;
    if first.is_empty()
        || (printed.contains(',') && first.len() > 3)
        || parts.any(|s| s.len() != 3)
        || !printed.bytes().all(|c| c.is_ascii_digit() || c == b',')
    {
        return None;
    }
    printed
        .replace(',', "")
        .parse::<u128>()
        .ok()
        .filter(|&x| x > 0)
}

// The model can extend the final company across an unlabelled total.
// Require an isolated group, a label on the upper line only, two
// short rules across the amount and the exact independent group sum.
fn extra_stub(ctx: &Ctx, cells: &[TableCell], i: usize) -> Option<(Rect, TableCell)> {
    let em = ctx.stats.body;
    let [a, b, c, d, e, head, empty, blank] = cells.get(i..i + 8)? else {
        return None;
    };
    if a.col != 0
        || a.rowspan != 2
        || a.colspan != 1
        || a.header
        || a.words.is_empty()
        || [b, c, d, e, head, empty, blank]
            .iter()
            .any(|cell| !simple(cell))
        || b.col != 1
        || c.col != 2
        || d.col != 1
        || e.col != 2
        || head.col != 0
        || empty.col != 1
        || blank.col != 2
        || b.row != a.row
        || c.row != a.row
        || d.row != a.row + 1
        || e.row != d.row
        || head.row != e.row + 1
        || empty.row != head.row
        || blank.row != head.row
        || !d.words.is_empty()
        || head.words.is_empty()
        || !empty.words.is_empty()
        || !blank.words.is_empty()
        || amount(ctx, b).is_none()
        || !bracketed(ctx, e, e.rect.y, e.rect.bottom())
    {
        return None;
    }
    let target = integer(ctx, e)?;
    let cut = d.rect.y;
    let by = word_baseline(ctx.word(b.words[0]));
    if !(a.rect.y < cut && cut < a.rect.bottom())
        || (cut - b.rect.bottom()).abs() > 0.15 * em
        || (cut - c.rect.bottom()).abs() > 0.15 * em
        || (cut - e.rect.y).abs() > 0.15 * em
        || a.words.iter().chain(&c.words).any(|&k| {
            (word_baseline(ctx.word(k)) - by).abs() > 0.2 * em || ctx.word(k).bbox.bottom() > cut
        })
    {
        return None;
    }
    let mut sum = integer(ctx, c)?;
    let mut count = 1;
    let mut found = false;
    let mut end = i;
    for row in cells[..i].rchunks_exact(3).take(96) {
        let [stub, qty, value] = row else {
            return None;
        };
        if row.iter().any(|v| !simple(v))
            || stub.col != 0
            || qty.col != 1
            || value.col != 2
            || stub.words.is_empty()
            || qty.row != stub.row
            || value.row != stub.row
            || stub.row + 1 != cells[end].row
        {
            return None;
        }
        if qty.words.is_empty() && value.words.is_empty() {
            found = true;
            break;
        }
        amount(ctx, qty)?;
        sum = sum.checked_add(integer(ctx, value)?)?;
        end -= 3;
        count += 1;
    }
    if !found || count < 3 || sum != target {
        return None;
    }
    let mut bottom = a.clone();
    let mut top = a.rect;
    top.h = cut - top.y;
    bottom.row += 1;
    bottom.rowspan = 1;
    bottom.words.clear();
    bottom.rect.h = a.rect.bottom() - cut;
    bottom.rect.y = cut;
    Some((top, bottom))
}

// A leader that runs from a percentage through an otherwise empty
// quantity column to a final amount belongs to the whole description.
// Require the same stop in consecutive records, independent of the
// predicted location of the empty column.
fn leader(ctx: &Ctx, cells: &[TableCell]) -> Option<(Vec<u32>, f32)> {
    let [a, b, c] = cells else { return None };
    let em = ctx.stats.body;
    if a.col != 0
        || b.col != 1
        || c.col != 2
        || a.row != b.row
        || a.row != c.row
        || !cells.iter().all(simple)
        || a.words.is_empty()
        || a.words.len() + b.words.len() > 192
        || c.words.len() > 2
        || c.words.first().is_some_and(|&i| {
            c.words.len() == 2 && !matches!(ctx.word(i).text.as_str(), "$" | "£" | "€" | "¥" | "₹")
        })
    {
        return None;
    }
    let number = amount(ctx, c)?;
    let y = word_baseline(ctx.word(*c.words.last()?));
    let dot = |id| matches!(ctx.word(id).text.as_str(), "." | ".." | "..." | "…" | "·");
    if b.words
        .iter()
        .any(|&id| !dot(id) && !ctx.word(id).text.ends_with('%'))
    {
        return None;
    }
    let mut ids = a.words.clone();
    ids.extend(&b.words);
    ids.sort_by(|&u, &v| ctx.word(u).bbox.x.total_cmp(&ctx.word(v).bbox.x));
    let stop = ctx.word(*ids.last()?).bbox.right();
    let run = ids.iter().rev().take_while(|&&id| dot(id)).count();
    if run < 4 || ids.len() < run + 3 {
        return None;
    }
    let at = ids.len() - run - 1;
    let percent = ctx.word(ids[at]);
    // Require a single percentage printed to the left of the quantity
    // column and a continuous leader to the same stop as its neighbour.
    if !matches!(ctx.word(ids[at - 1]).text.as_str(), "—" | "–" | "-")
        || !a.words.contains(&ids[at - 1])
        || !percent.text.ends_with('%')
        || !super::numeric_field(&percent.text)
        || percent.bbox.right() > a.rect.right()
        || ids
            .iter()
            .map(|&id| ctx.word(id).text.matches('%').count())
            .sum::<usize>()
            != 1
        || ids[at - 1..]
            .windows(2)
            .any(|p| ctx.word(p[1]).bbox.x - ctx.word(p[0]).bbox.right() > 0.63 * em)
        || stop < b.rect.x
        || stop > number.x
        || ids
            .iter()
            .any(|&k| (word_baseline(ctx.word(k)) - y).abs() > 0.18 * em)
        || ids
            .windows(2)
            .any(|p| ctx.word(p[0]).bbox.right() > ctx.word(p[1]).bbox.x + 0.07 * em)
        || !ids
            .iter()
            .any(|&id| ctx.word(id).text.contains(char::is_alphabetic))
        || ctx.page.rules.iter().any(|r| {
            r.h > em
                && r.w < 0.2 * em
                && r.x > a.rect.x
                && r.x < b.rect.right()
                && r.y < y
                && r.bottom() > y
        })
    {
        return None;
    }
    Some((ids, stop))
}

fn span_leaders(ctx: &Ctx, cells: &mut Vec<TableCell>) {
    let mut runs = Vec::new();
    for (start, c) in cells.iter().enumerate() {
        if c.col != 0 || c.header {
            continue;
        }
        if let Some((ids, x)) = cells.get(start..start + 3).and_then(|s| leader(ctx, s)) {
            runs.push((start, ids, x));
        }
    }
    let near = |a: &(usize, Vec<u32>, f32), b: &(usize, Vec<u32>, f32)| {
        a.0.abs_diff(b.0) == 3 && (a.2 - b.2).abs() < 0.35 * ctx.stats.body
    };
    for i in (0..runs.len()).rev() {
        if i > 0 && near(&runs[i - 1], &runs[i])
            || i + 1 < runs.len() && near(&runs[i], &runs[i + 1])
        {
            let (start, ids, _) = &mut runs[i];
            let old = cells.remove(*start + 1);
            let description = &mut cells[*start];
            description.rect = description.rect.union(&old.rect);
            description.colspan = 2;
            description.words = std::mem::take(ids);
        }
    }
}

// Some statements put a description on one line and a parenthetical
// qualifier next to the amount below. Short rules in the amount column
// delimit the record. The previous subtotal can lack a label altogether.
struct Entry {
    start: usize,
    label: f32,
    detail: f32,
    pitch: f32,
    cut: f32,
    subtotal: bool,
}

fn qualified(ctx: &Ctx, rows: &[TableCell], start: usize) -> Option<Entry> {
    let [a, b, c, d, e, f] = rows.get(start..start + 6)? else {
        return None;
    };
    if [a, b, c, d, e, f]
        .iter()
        .enumerate()
        .any(|(i, v)| !simple(v) || v.col as usize != i % 3 || v.row != a.row + (i / 3) as u32)
        || !a.words.is_empty()
        || !d.words.is_empty()
        || !(2..=18).contains(&b.words.len())
        || !(2..=40).contains(&e.words.len())
        || f.words.len() > 6
    {
        return None;
    }
    let em = ctx.stats.body;
    let y = |id| word_baseline(ctx.word(id));
    let start_y = y(b.words[0]);
    let end_y = y(e.words[0]);
    let label = ctx.word(b.words[0]).bbox.x;
    let detail = ctx.word(e.words[0]).bbox.x;
    let pitch = end_y - start_y;
    let amount_box = amount(ctx, f)?;
    let (_, prefix) = f.words.split_last()?;
    let mut isolated = None;
    let leader = match prefix.split_last() {
        Some((&id, dots)) if matches!(ctx.word(id).text.as_str(), "$" | "£" | "€" | "¥" | "₹") => {
            dots
        }
        Some((&id, dots))
            if !dots.is_empty()
                && c.words.is_empty()
                && ctx.word(id).text.chars().count() == 1
                && ctx.word(id).text.starts_with(char::is_alphabetic) =>
        {
            isolated = Some(ctx.word(id).bbox);
            dots
        }
        _ => prefix,
    };
    if leader
        .iter()
        .any(|&id| !matches!(ctx.word(id).text.as_str(), "." | ".." | "..." | "…" | "·"))
        || f.words
            .windows(2)
            .any(|pair| ctx.word(pair[0]).bbox.right() > ctx.word(pair[1]).bbox.x + 0.1 * em)
    {
        return None;
    }
    let indent = (detail - label) / em;
    let slop = 0.18 * em;
    if !(0.2..=1.8).contains(&indent)
        || !(0.85..=1.8).contains(&(pitch / em))
        || b.words.iter().any(|&id| {
            let s = &ctx.word(id).text;
            (y(id) - start_y).abs() > slop
                || !s.contains(char::is_uppercase)
                || s.contains(char::is_lowercase)
                || s.contains(char::is_numeric)
        })
        || e.words.iter().chain(&f.words).any(|&id| {
            let w = ctx.word(id);
            if w.baseline > 0. {
                (y(id) - end_y).abs() > slop
            } else {
                w.bbox.cy() < end_y - em || w.bbox.cy() > end_y + slop
            }
        })
        || horizontal(ctx, start_y, end_y, b.rect.x, f.rect.right())
    {
        return None;
    }
    let text = e
        .words
        .iter()
        .map(|&id| ctx.word(id).text.as_str())
        .collect::<String>();
    let (open, rest) = text.strip_prefix('(')?.split_once(')')?;
    if !open.starts_with(char::is_lowercase)
        || open.contains('(')
        || !(rest.is_empty()
            || rest.strip_prefix(['—', '–', '-']).is_some_and(|s| {
                s.ends_with('%') && s.contains(char::is_numeric) && super::numeric_field(s)
            }))
    {
        return None;
    }
    let top = union_all(b.words.iter().map(|&id| ctx.word(id).bbox)).y;
    let short = |r: &Rect| {
        r.h < slop
            && r.x >= f.rect.x - 0.2 * em
            && r.x < amount_box.x + 0.2 * em
            && r.right() >= amount_box.right() - 0.2 * em
            && r.right() <= f.rect.right() + 0.25 * em
    };
    let mut breaks = ctx
        .page
        .rules
        .iter()
        .filter(|r| short(r) && r.y <= top + 0.05 * em && r.y >= top - 0.95 * em);
    let cut = breaks.next()?;
    if breaks.next().is_some()
        || !ctx.page.rules.iter().any(|r| {
            short(r)
                && (r.x - cut.x).abs() < slop
                && (r.right() - cut.right()).abs() < slop
                && r.y >= amount_box.bottom() - 0.08 * em
                && r.y < amount_box.bottom() + 0.58 * em
        })
    {
        return None;
    }
    if let Some(mark) = isolated {
        // A mark at the left end of a double-ruled amount may be an
        // uncertain reading. Join the two description lines only. Never
        // interpret the mark or change its text, cell or source.
        if (mark.x - cut.x).abs() > 0.12 * em
            || mark.w > em
            || (mark.bottom() - end_y).abs() > 0.18 * em
            || !(0.3..=2.).contains(&((amount_box.x - mark.right()) / em))
            || !closing(ctx, f, amount_box)
        {
            return None;
        }
    }
    let subtotal = !c.words.is_empty();
    if subtotal {
        let prior = amount(ctx, c)?;
        if c.words.len() != 1
            || prior.bottom() > cut.y
            || prior.y <= a.rect.y
            || (prior.right() - amount_box.right()).abs() > 0.35 * em
            || !bracketed(ctx, c, c.rect.y, cut.y)
        {
            return None;
        }
    }
    Some(Entry {
        start,
        label,
        detail,
        pitch,
        cut: cut.y,
        subtotal,
    })
}

fn join_qualifiers(ctx: &Ctx, t: &mut TableNode) {
    if t.cells.iter().any(|v| v.rowspan != 1) {
        return;
    }
    let entries = t
        .cells
        .iter()
        .enumerate()
        .filter(|(_, c)| c.col == 0)
        .filter_map(|(i, _)| qualified(ctx, &t.cells, i))
        .collect::<Vec<_>>();
    for k in entries.iter().rev() {
        let same = |a: f32, b: f32| (a - b).abs() < 0.24 * ctx.stats.body;
        if !entries.iter().any(|q| {
            q.start.abs_diff(k.start) >= 6
                && same(k.label, q.label)
                && same(k.detail, q.detail)
                && same(k.pitch, q.pitch)
        }) {
            continue;
        }
        let start = k.start;
        let (upper, lower) = t.cells[start..start + 6].split_at_mut(3);
        let mut ids = std::mem::take(&mut upper[1].words);
        ids.append(&mut lower[1].words);
        lower[1].words = ids;
        for (a, b) in upper.iter_mut().zip(lower) {
            if k.subtotal {
                a.rect.h = k.cut - a.rect.y;
                b.rect.h = b.rect.bottom() - k.cut;
                b.rect.y = k.cut;
            } else {
                b.rect = a.rect.union(&b.rect);
            }
        }
        if !k.subtotal {
            t.cells.drain(start..start + 3);
            for c in &mut t.cells[start..] {
                c.row -= 1;
            }
            t.rows -= 1;
        }
    }
}

pub(in crate::layout) fn align(ctx: &Ctx, t: &mut TableNode) {
    if !t.modelled
        || t.ruled
        || !(2..=3).contains(&t.cols)
        || !(3..=400).contains(&t.rows)
        || !ctx.stats.body.is_finite()
        || ctx.stats.body <= 0.
        || ctx.page.rules.is_empty()
        || ctx.page.rules.len() > 2048
        || t.cells.len() > 1200
        || t.cells.iter().any(|c| {
            c.row >= t.rows
                || c.col >= t.cols
                || !c.rect.finite()
                || c.words.iter().any(|&id| {
                    let w = ctx.word(id);
                    w.hidden
                        || w.excluded.is_some()
                        || w.rotated
                        || w.leftward
                        || !w.bbox.finite()
                        || !w.baseline.is_finite()
                })
        })
    {
        return;
    }
    if t.cols == 2 {
        for i in 0..t.cells.len().saturating_sub(3) {
            if t.cells[i].col == 0 {
                let _ = open_phrase(ctx, &mut t.cells[i..i + 4]);
            }
        }
        return;
    }
    for i in (0..t.cells.len()).rev() {
        if t.cells[i].rowspan == 2
            && let Some((r, new)) = extra_stub(ctx, &t.cells, i)
        {
            t.cells[i].rowspan = 1;
            t.cells[i].rect = r;
            t.cells.insert(i + 3, new);
        }
    }
    join_qualifiers(ctx, t);
    span_leaders(ctx, &mut t.cells);
}
