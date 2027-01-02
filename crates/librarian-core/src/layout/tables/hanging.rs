//! Recover the physical record when neighboring amounts repeatedly close
//! hanging paragraphs. An empty field, a date or a blank band on its own
//! cannot prove where a record starts. Keep every word in its source column.
use super::{Ctx, Element, Rect, Role, union_all};
use crate::layout::{Cell, Evidence, Origin, blocks::compose_cell, text::word_baseline};
use std::collections::HashSet;

type Fields = [Vec<u32>; 3];

struct Band {
    y: f32,
    words: Fields,
    first: usize,
    last: usize,
}

impl Band {
    fn start(&self, ctx: &Ctx) -> Option<f32> {
        let &id = self.words[0].first()?;
        (!ctx.font(id).is_some_and(|f| f.bold)).then_some(ctx.word(id).bbox.x)
    }

    fn amount_end(&self, ctx: &Ctx, col: usize) -> Option<f32> {
        let ids = &self.words[col];
        let mut fields = ids
            .iter()
            .filter(|&&id| ctx.word(id).text.contains(char::is_numeric));
        let &id = fields.next()?;
        let w = ctx.word(id);
        (fields.next().is_none() && super::numeric_field(&w.text)).then_some(w.bbox.right())
    }
}

fn bands(ctx: &Ctx, e: &Element) -> Option<Vec<Band>> {
    let mut slots = Vec::new();
    for (i, c) in e.cells.iter().enumerate() {
        if c.row as usize != i / 3
            || c.col as usize != i % 3
            || c.legend_col.is_some()
            || c.rowspan != 1
            || c.colspan != 1
            || c.text.trim().is_empty() != c.words.is_empty()
        {
            return None;
        }
        if c.header {
            continue;
        }
        for &id in &c.words {
            let w = ctx.word(id);
            if w.origin != Origin::Native
                || w.rotated
                || w.leftward
                || w.hidden
                || w.hyphen
                || w.excluded.is_some()
                || !w.baseline.is_finite()
                || w.baseline <= 0.0
            {
                return None;
            }
            slots.push((word_baseline(w), w.bbox.x, id, i));
        }
    }
    slots.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
    let mut rows: Vec<Band> = Vec::new();
    for (y, _, id, i) in slots {
        if rows
            .last()
            .is_none_or(|line| y - line.y > 0.29 * e.font_size)
        {
            rows.push(Band {
                y,
                words: Fields::default(),
                first: i / 3,
                last: i / 3,
            });
        }
        let line = rows.last_mut()?;
        line.words[i % 3].push(id);
        line.first = line.first.min(i / 3);
        line.last = line.last.max(i / 3);
    }
    for line in &mut rows {
        for ids in &mut line.words {
            ids.sort_by(|&a, &b| {
                ctx.word(a)
                    .bbox
                    .x
                    .total_cmp(&ctx.word(b).bbox.x)
                    .then(a.cmp(&b))
            });
        }
    }
    Some(rows)
}

struct Holding {
    first: usize,
    end: usize,
    x: f32,
    tracks: [f32; 2],
}

fn paragraph(ctx: &Ctx, lines: &[Band], end: usize, em: f32) -> Option<Holding> {
    let close = &lines[end];
    let tracks = [close.amount_end(ctx, 1)?, close.amount_end(ctx, 2)?];
    for first in end.saturating_sub(6)..end {
        let Some(x) = lines[first].start(ctx) else {
            continue;
        };
        let hanging = (first + 1..=end).all(|k| {
            let top = &lines[k - 1];
            let line = &lines[k];
            let pitch = (line.y - top.y) / em;
            top.words[1].is_empty()
                && top.words[2].is_empty()
                && (0.8..=1.7).contains(&pitch)
                && line
                    .start(ctx)
                    .is_some_and(|left| (0.52..=3.2).contains(&((left - x) / em)))
        });
        if hanging {
            return Some(Holding {
                first,
                end,
                x,
                tracks,
            });
        }
    }
    None
}

impl Holding {
    fn short(&self) -> bool {
        self.first + 1 == self.end
    }
}

// A shorter record may print two fields on the same closing line.
// Compare the token shapes and their alignment to two consecutive
// numeric lines in a longer record. Never parse or rewrite their values.
fn compact_close(ctx: &Ctx, first: &Band, last: &Band, short: &Band, em: f32) -> bool {
    let Some((&one, &two)) = short.words[0].first().zip(short.words[0].get(1)) else {
        return false;
    };
    let Some((&upper, &lower)) = first.words[0].first().zip(last.words[0].first()) else {
        return false;
    };
    let gap = (ctx.word(two).bbox.x - ctx.word(one).bbox.right()) / em;
    (0.0..=1.0).contains(&gap)
        && (ctx.word(one).bbox.x - ctx.word(upper).bbox.x).abs() <= em * 0.3
        && ctx.word(lower).bbox.x > ctx.word(one).bbox.x + em * 0.5
        && same_field(ctx, one, upper, em)
        && same_field(ctx, two, lower, em)
}
fn same_field(ctx: &Ctx, i: u32, j: u32, em: f32) -> bool {
    let (a, b) = (ctx.word(i), ctx.word(j));
    let unit = |s: char| if s.is_ascii_digit() { '0' } else { s };
    a.font == b.font
        && (a.size - b.size).abs() <= em * 0.05
        && a.text.starts_with(|c: char| c.is_ascii_digit())
        && a.text.chars().filter(char::is_ascii_digit).take(2).count() == 2
        && a.text.chars().any(|c| c.is_ascii_punctuation())
        && a.text.chars().map(unit).eq(b.text.chars().map(unit))
}

// A name above an indented priced line might be a standalone parent.
// Never infer a two-line format from short pairs alone. Two independent
// longer paragraphs must support the same fields and amount columns.
fn corroborated(ctx: &Ctx, group: &[Holding], lines: &[Band], em: f32) -> bool {
    let same_type = |a: &Band, b: &Band| {
        let (Some(&first), Some(&other)) = (a.words[0].first(), b.words[0].first()) else {
            return false;
        };
        let w = ctx.word(first);
        let v = ctx.word(other);
        ctx.font(first).is_some()
            && w.font == v.font
            && (w.size - v.size).abs() <= 0.05 * em
            && (w.bbox.x - v.bbox.x).abs() <= 0.3 * em
    };
    let width = |h: &Holding| {
        lines[h.first].words[0]
            .last()
            .map_or(0., |&id| ctx.word(id).bbox.right() - h.x)
    };
    let indent = |h: &Holding| lines[h.end].start(ctx).map_or(0., |left| left - h.x);
    let pitch = |r: &Holding| lines[r.end].y - lines[r.end - 1].y;
    for (i, r) in group.iter().enumerate().filter(|(_, r)| r.short()) {
        // A heading above multiple indented children is not a
        // continuation. Require a reset after the pair if text follows.
        if let Some(after) = lines.get(r.end + 1)
            && after.words[0]
                .first()
                .is_none_or(|&id| ctx.word(id).bbox.x > r.x + 0.3 * em)
        {
            return false;
        }
        // Use nearby complete paragraphs as witnesses. The local window
        // keeps this linear even on extremely long schedules.
        let nearby = &group[i.saturating_sub(16)..group.len().min(i + 17)];
        let votes = |compact: bool| {
            nearby.iter().filter(|a| {
            !a.short()
                // The closing line should look like the numeric continuation
                // seen in the longer entries, not a new item under a heading.
                && width(r)>=0.5*width(a)
                && a.tracks.iter().zip(r.tracks).all(|(&x,y)|(x-y).abs()<=0.5*em)
                && same_type(&lines[r.first], &lines[a.first])
                && (if compact {compact_close(ctx,&lines[a.end-1],&lines[a.end],&lines[r.end],em)}
                    else {same_type(&lines[r.end], &lines[a.end]) && (indent(r)-indent(a)).abs()<=0.3*em
                        && same_field(ctx,lines[r.end].words[0][0],lines[a.end].words[0][0],em)})
                && (pitch(a) - pitch(r)).abs() <= 0.15 * em
        }).take(2).count()
        };
        if votes(false) < 2 && votes(true) < 2 {
            return false;
        }
    }
    true
}

fn write_row(ctx: &Ctx, template: &[Cell], fields: Fields) -> Option<[Cell; 3]> {
    let area = union_all(fields.iter().flatten().map(|&id| ctx.word(id).bbox));
    let mut cells = Vec::with_capacity(3);
    for (k, mut ids) in fields.into_iter().enumerate() {
        let composed = compose_cell(ctx, &mut ids, false);
        if composed.hyphens_kept != 0 || composed.hyphens_removed != 0 {
            return None;
        }
        let band = template[k].bbox;
        cells.push(Cell {
            legend_col: None,
            row: 0,
            col: k as u32,
            rowspan: 1,
            colspan: 1,
            header: false,
            text: composed.text,
            spans: composed.spans,
            words: ids,
            bbox: Rect::from_edges(band.x, area.y, band.right(), area.bottom()),
        });
    }
    cells.try_into().ok()
}

fn replace(ctx: &Ctx, e: &mut Element, lines: &[Band], records: &[Holding]) -> Option<()> {
    let slice = &lines[records.first()?.first..=records.last()?.end];
    let first = slice.iter().map(|b| b.first).min()?;
    let last = slice.iter().map(|b| b.last).max()?;
    let cells = e.cells.get(3 * first..3 * (last + 1))?;
    let top = slice.first()?.y;
    let bottom = slice.last()?.y;
    if cells.iter().any(|c| c.header)
        || ctx.page.rules.iter().any(|r| {
            r.y > top
                && r.y < bottom
                && r.x < e.bbox.right()
                && r.right() > e.bbox.x
                && r.w > e.font_size
        })
    {
        return None;
    }
    // Do not churn already coherent rows or a lone doubtful boundary.
    // A pair of standalone headings can each have a single priced child.
    // Count only independently broken long descriptions as evidence of
    // a damaged run. Short entries cannot establish the repair by themselves.
    if records
        .iter()
        .filter(|record| !record.short())
        .filter(|record| {
            let at = lines[record.first].first;
            lines[record.first..=record.end]
                .iter()
                .any(|line| line.first != at || line.last != at)
        })
        .take(2)
        .count()
        < 2
    {
        return None;
    }
    let mut owners = HashSet::new();
    if slice
        .iter()
        .flat_map(|b| b.words.iter().flatten())
        .any(|&id| !owners.insert(id))
    {
        return None;
    }
    // A printed section title sometimes shares the first predicted cell.
    // Admit a single bold title above the run. Never swallow an unpriced
    // holding or cut through another printed row.
    let mut title = Fields::default();
    for (k, c) in cells.iter().enumerate() {
        for &id in &c.words {
            if owners.remove(&id) {
                continue;
            }
            if k != 0
                || word_baseline(ctx.word(id)) >= top - e.font_size * 0.6
                || !ctx.font(id).is_some_and(|f| f.bold)
            {
                return None;
            }
            title[0].push(id);
        }
    }
    if !owners.is_empty() {
        return None;
    }
    let mut rebuilt = Vec::new();
    if !title[0].is_empty() {
        if super::super::text::lines_from(ctx, &title[0]).len() != 1 {
            return None;
        }
        rebuilt.extend(write_row(ctx, cells, title)?);
    }
    for entry in records {
        let mut fields = Fields::default();
        for line in &lines[entry.first..=entry.end] {
            for (out, ids) in fields.iter_mut().zip(&line.words) {
                out.extend(ids);
            }
        }
        rebuilt.extend(write_row(ctx, cells, fields)?);
    }
    if rebuilt.len() == cells.len() && rebuilt.iter().zip(cells).all(|(a, b)| a.words == b.words) {
        return None;
    }
    e.cells.splice(3 * first..3 * (last + 1), rebuilt);
    Some(())
}

pub(in crate::layout) fn restore(ctx: &Ctx, e: &mut Element, underlined: bool) {
    if e.role != Role::Table
        || (!underlined && e.evidence != Evidence::Model)
        || e.cols != 3
        || e.rows < 4
        || e.cells.len() != e.rows as usize * 3
        || e.font_size <= 0.
    {
        return;
    }
    let Some(lines) = bands(ctx, e) else { return };
    let em = e.font_size;
    let records: Vec<_> = (0..lines.len())
        .filter_map(|i| paragraph(ctx, &lines, i, em))
        .collect();
    let mut changed = false;
    let mut limit = e.rows as usize;
    let accept = |e: &mut Element, group: &[Holding], limit: usize| -> Option<usize> {
        if group.len() < 4 {
            return None;
        }
        let anchor = &group[0];
        if group.iter().any(|r| {
            (r.x - anchor.x).abs() > 0.3 * em
                || r.tracks
                    .iter()
                    .zip(anchor.tracks)
                    .any(|(&x, y)| (x - y).abs() > em)
        }) {
            return None;
        }
        let run = &lines[anchor.first..=group.last()?.end];
        if run.iter().any(|l| l.last >= limit) {
            return None;
        }
        let start = run.iter().map(|b| b.first).min()?;
        replace(ctx, e, &lines, group)?;
        Some(start)
    };
    // Work from the bottom so preceding source rows keep their addresses.
    // First try a complete, corroborated run. If a short pair conflicts,
    // evaluate the original uninterrupted runs against unmodified cells.
    for group in records.chunk_by(|a, b| a.end + 1 == b.first).rev() {
        if group.len() < 4 {
            continue;
        }
        if group.iter().any(Holding::short)
            && corroborated(ctx, group, &lines, em)
            && let Some(next) = accept(e, group, limit)
        {
            limit = next;
            changed = true;
            continue;
        }
        for prior in group.rsplit(Holding::short) {
            if let Some(next) = accept(e, prior, limit) {
                limit = next;
                changed = true;
            }
        }
    }
    if changed {
        e.rows = (e.cells.len() / 3) as u32;
        e.words.clear();
        for (i, c) in e.cells.iter_mut().enumerate() {
            c.row = (i / 3) as u32;
            e.words.extend(&c.words);
        }
        e.text = super::super::overprint::table_text(&e.cells);
    }
}

// A model boundary can run right through a printed line. Reunite it
// only when the neighboring numeric lanes or a distinct bold heading
// establish the break. Numeric words stay in their original cells.
fn divided(ctx: &Ctx, rows: &[super::TableCell], cols: usize) -> Option<Vec<super::TableCell>> {
    let (a, b) = rows.split_at(cols);
    let em = ctx.stats.body;
    if a[0].words.is_empty()
        || b[0].words.is_empty()
        || rows.iter().any(|c| {
            c.header
                || c.words.iter().any(|&i| {
                    let w = ctx.word(i);
                    w.origin != Origin::Native
                        || w.rotated
                        || w.leftward
                        || w.hidden
                        || w.hyphen
                        || w.excluded.is_some()
                        || !w.baseline.is_finite()
                        || w.baseline <= 0.
                })
        })
    {
        return None;
    }
    let y = |i| word_baseline(ctx.word(i));
    let (last, first) = (
        a[0].words.iter().copied().map(y).reduce(f32::max)?,
        b[0].words.iter().copied().map(y).reduce(f32::min)?,
    );
    let shared = (last - first).abs() <= 0.12 * em;
    // When both models put the whole indented line in the title,
    // the title and its child can still have separate printed rows.
    if !shared
        && (!(0.8..=1.8).contains(&((first - last) / em))
            || a[1..].iter().any(|c| !c.words.is_empty()))
    {
        return None;
    }
    let split = if shared { (last + first) * 0.5 } else { last };
    let mut prior = vec![];
    let mut above = vec![];
    let mut label = vec![];
    let mut below = vec![];
    for &id in a[0].words.iter().chain(&b[0].words) {
        let d = (y(id) - split) / em;
        if d.abs() <= 0.12 {
            label.push(id);
        } else if (-1.8..=-0.8).contains(&d) {
            above.push(id);
        } else if (-3.6..-1.8).contains(&d) {
            prior.push(id);
        } else if (0.8..=1.8).contains(&d) {
            below.push(id);
        } else {
            return None;
        }
    }
    if label.len() < 2 || below.is_empty() {
        return None;
    }
    for line in [&mut prior, &mut above, &mut label, &mut below] {
        line.sort_by(|&i, &j| ctx.word(i).bbox.x.total_cmp(&ctx.word(j).bbox.x));
        if line.windows(2).any(|p| {
            (y(p[0]) - y(p[1])).abs() > em * 0.12
                || ctx.word(p[0]).bbox.right() > ctx.word(p[1]).bbox.x + em * 0.2
        }) {
            return None;
        }
    }
    let amount = |c: &super::TableCell| -> Option<f32> {
        let [id] = c.words.as_slice() else {
            return None;
        };
        let s = &ctx.word(*id).text;
        (s.contains(char::is_numeric) && super::numeric_field(s)).then(|| y(*id))
    };
    let bold = |line: &[u32]| {
        !line.is_empty() && line.iter().all(|&i| ctx.font(i).is_some_and(|f| f.bold))
    };
    let body = |line: &[u32]| {
        !line.is_empty() && line.iter().all(|&i| ctx.font(i).is_some_and(|f| !f.bold))
    };
    let aligned = |row: &[super::TableCell], at: f32| {
        row[1..]
            .iter()
            .all(|c| amount(c).is_some_and(|v| (v - at).abs() < em * 0.12))
    };
    let start = |line: &[u32]| ctx.word(line[0]).bbox.x;
    let ruled = |c: &super::TableCell, low: f32, high: f32| {
        let [id] = c.words.as_slice() else {
            return None;
        };
        let w = ctx.word(*id).bbox;
        ctx.page
            .rules
            .iter()
            .find(|r| {
                r.y > low
                    && r.y < high
                    && r.w >= w.w
                    && r.h < em * 0.2
                    && r.x >= c.rect.x - em * 0.25
                    && r.right() <= c.rect.right() + em * 0.25
                    && r.x <= w.x + 0.2 * em
                    && r.right() >= w.right() - 0.2 * em
            })
            .map(|r| r.y)
    };
    let mut rebuilt = rows.to_vec();
    let top = a[0].rect.y;
    let bottom = b[0].rect.bottom();
    let low = y(below[0]);
    let mut cuts = vec![top];

    let no_rule = |lo: f32, hi: f32| {
        !ctx.page.rules.iter().any(|r| {
            r.y > lo
                && r.y < hi
                && r.w > em
                && r.x < b[cols - 1].rect.right()
                && r.right() > a[0].rect.x
        })
    };
    // A subtotal can be indented farther than its constituents. Allow
    // the shift only if the two owners alternate *within* one continuous
    // printed line, below a row of rules with a second row of rules
    // directly beneath the new amounts. A font or baseline change vetoes it.
    let interleaved = || {
        if label.len() < 3 || label.len() > 64 || cols < 3 {
            return false;
        }
        let w = ctx.word(label[0]);
        let offset = (start(&label) - start(&prior)) / em;
        if !(0.2..=2.).contains(&offset)
            || !label.iter().all(|&id| {
                let v = ctx.word(id);
                v.line == w.line
                    && v.font == w.font
                    && (v.size - w.size).abs() < 0.05 * em
                    && (v.baseline - w.baseline).abs() < 0.05 * em
                    && v.bbox.finite()
            })
            || label
                .windows(2)
                .any(|p| ctx.word(p[1]).bbox.x - ctx.word(p[0]).bbox.right() > 0.65 * em)
        {
            return false;
        }
        let upper = |id: &u32| a[0].words.contains(id);
        if label
            .windows(2)
            .filter(|p| upper(&p[0]) != upper(&p[1]))
            .take(2)
            .count()
            < 2
        {
            return false;
        }
        let top = label
            .iter()
            .map(|&id| ctx.word(id).bbox.y)
            .fold(f32::INFINITY, f32::min);
        let Some(edge) = ruled(&b[1], low, low + 0.65 * em) else {
            return false;
        };
        a[1..]
            .iter()
            .all(|c| ruled(c, y(above[0]), split).is_some_and(|r| r <= top))
            && b[1..].iter().all(|c| {
                ruled(c, low, low + 0.65 * em).is_some_and(|r| (r - edge).abs() < 0.1 * em)
            })
    };
    if shared
        && body(&prior)
        && body(&above)
        && body(&label)
        && body(&below)
        && start(&above) > start(&prior) + 0.25 * em
        && (((start(&prior) - start(&label)).abs() < 0.2 * em
            && (start(&above) - start(&below)).abs() < 0.2 * em)
            || interleaved())
        && ((start(&above) - start(&prior)) - (start(&below) - start(&label))).abs() < 0.2 * em
        && ((y(above[0]) - y(prior[0])) - (low - split)).abs() < em * 0.2
        && no_rule(y(prior[0]), y(above[0]))
        && aligned(a, y(above[0]))
        && aligned(b, low)
        && no_rule(split, low)
        && a[1..].iter().all(|c| {
            ruled(c, y(above[0]), split)
                .zip(ruled(&a[1], y(above[0]), split))
                .is_some_and(|(v, u)| (v - u).abs() < 0.1 * em)
        })
        && start(&below) > start(&label) + 0.25 * em
    {
        // Two complete sets of amounts with the same rules separating them.
        cuts.push((y(above[0]) + split - em * 0.6) * 0.5);
        prior.extend(above);
        rebuilt[0].words = prior;
        label.extend(below);
        rebuilt[cols].words = label;
    } else if shared
        && prior.is_empty()
        && above.is_empty()
        && bold(&label)
        && body(&below)
        && start(&below) > start(&label) + 0.5 * em
        && a[1..cols - 1].iter().all(|c| c.words.is_empty())
        && aligned(b, low)
    {
        // A value ruled above and below with no stub. A separate heading
        // follows it. Do not assign the heading to the preceding subtotal.
        let last = &a[cols - 1];
        let at = amount(last)?;
        if !(0.9..=1.8).contains(&((split - at) / em))
            || ruled(last, at - (split - at), at).is_none()
            || ruled(last, at, split).is_none()
        {
            return None;
        }
        cuts.push((at + split - em * 0.6) * 0.5);
        cuts.push((split + low - em * 0.6) * 0.5);
        rebuilt[0].words.clear();
        rebuilt[cols].words = below;
        let mut heading = a.to_vec();
        heading[0].words = label;
        heading[cols - 1].words.clear();
        rebuilt.splice(cols..cols, heading);
    } else if prior.is_empty()
        && bold(&above)
        && body(&label)
        && body(&below)
        && start(&label) > start(&above) + 0.5 * em
        && (start(&above) - start(&below)).abs() < 0.25 * em
        && a[1..]
            .iter()
            .chain(&b[1..cols - 1])
            .all(|c| c.words.is_empty())
        && (amount(&b[cols - 1])? - low).abs() <= em * 0.12
        && ruled(&b[cols - 1], low, low + em).is_some()
        && no_rule(split, low)
        && below
            .iter()
            .any(|&id| ctx.word(id).text.contains(char::is_numeric))
    {
        // Keep three physical rows. Preserve the number on its actual
        // baseline without inferring which preceding title it belongs to.
        cuts.push((y(above[0]) + split - em * 0.6) * 0.5);
        cuts.push((split + low - em * 0.6) * 0.5);
        rebuilt[0].words = above;
        rebuilt[cols].words = below;
        let mut child = a.to_vec();
        child[0].words = label;
        rebuilt.splice(cols..cols, child);
    } else {
        return None;
    }
    cuts.push(bottom);
    // A baseline estimate is only an initial cut. When both rows have
    // measurable ink, leave whole glyphs on their own side of the gap.
    let envelopes = rebuilt
        .chunks_exact(cols)
        .map(|row| {
            let mut top = f32::INFINITY;
            let mut bottom = f32::NEG_INFINITY;
            for id in row.iter().flat_map(|c| &c.words) {
                let b = ctx.word(*id).bbox;
                if !b.finite() {
                    return None;
                }
                top = top.min(b.y);
                bottom = bottom.max(b.bottom());
            }
            (top < bottom).then_some((top, bottom))
        })
        .collect::<Option<Vec<_>>>()?;
    for (cut, pair) in cuts.iter_mut().skip(1).zip(envelopes.windows(2)) {
        if pair[0].1 <= pair[1].0 {
            *cut = cut.clamp(pair[0].1, pair[1].0);
        }
    }
    for (row, c) in rebuilt.chunks_mut(cols).zip(cuts.windows(2)) {
        if c[1] - c[0] < 0.7 * em {
            return None;
        }
        for cell in row {
            if cell.words.iter().any(|&i| {
                let m = ctx.word(i).bbox;
                m.y + m.h * 0.5 < c[0] || m.y + m.h * 0.5 > c[1]
            }) {
                return None;
            }
            cell.rect = Rect::from_edges(cell.rect.x, c[0], cell.rect.right(), c[1]);
        }
    }
    Some(rebuilt)
}

// In a ruled group of hanging descriptions, the amounts can be correct
// while each model row has swallowed the start of the following entry.
// Only rebuild the stub column. Require the whole run from a distinct
// heading down to a common rule, with no missing amounts or spare text.
fn closed_group(
    ctx: &Ctx,
    cells: &[super::TableCell],
    cols: usize,
) -> Option<(usize, Vec<super::TableCell>)> {
    let em = ctx.stats.body;
    let first = &cells[..cols];
    if first[0].header
        || first[0].words.is_empty()
        || first[1..].iter().any(|c| !c.words.is_empty())
    {
        return None;
    }
    let y = |id| word_baseline(ctx.word(id));
    let left = first[0].rect.x;
    let right = first[cols - 1].rect.right();
    let mut rule = None;
    let mut data: Vec<(usize, f32)> = vec![];
    let mut end = 0;
    let mut edges: Vec<Option<f32>> = vec![None; cols - 1];
    let mut ids: Vec<u32> = vec![];
    for (i, row) in cells.chunks_exact(cols).take(96).enumerate() {
        if row[0].words.is_empty()
            || row[0].words.len() > 128
            || row.iter().any(|c| {
                c.header
                    || c.words.iter().any(|&id| {
                        let w = ctx.word(id);
                        w.origin != Origin::Native
                            || w.rotated
                            || w.leftward
                            || w.hidden
                            || w.hyphen
                            || w.excluded.is_some()
                            || !w.baseline.is_finite()
                            || w.baseline <= 0.
                    })
            })
        {
            return None;
        }
        ids.extend_from_slice(&row[0].words);
        if data.is_empty() && i < 2 && row[1..].iter().all(|c| c.words.is_empty()) {
            continue;
        }
        let [mark] = row[1].words.as_slice() else {
            return None;
        };
        let at = y(*mark);
        let mut numbers = 0;
        for (lane, c) in edges.iter_mut().zip(&row[1..]) {
            let [id] = c.words.as_slice() else {
                return None;
            };
            let w = ctx.word(*id);
            if (y(*id) - at).abs() > 0.12 * em {
                return None;
            }
            if matches!(w.text.as_str(), "-" | "–" | "—") {
                continue;
            }
            if !super::numeric_field(&w.text) || !w.text.contains(char::is_numeric) {
                return None;
            }
            let x = w.bbox.right();
            if (*lane.get_or_insert(x) - x).abs() > em * 0.6 {
                return None;
            }
            numbers += 1;
        }
        if numbers < 2 || data.last().is_some_and(|&(_, prev)| at - prev < em * 1.65) {
            return None;
        }
        data.push((i, at));
        if let Some(line) = ctx.page.rules.iter().find(|r| {
            r.y > at
                && r.y < at + em * 0.75
                && r.x < right
                && r.right() > left
                && r.w > em
                && r.h < em * 0.2
        }) {
            if !row[1..].iter().all(|c| {
                ctx.page.rules.iter().any(|r| {
                    (r.y - line.y).abs() < 0.1 * em
                        && r.h < 0.2 * em
                        && r.w >= 0.5 * c.rect.w
                        && r.x > c.rect.x - em * 0.3
                        && r.right() < c.rect.right() + em * 0.3
                        && r.x < ctx.word(c.words[0]).bbox.x + em * 0.3
                        && r.right() > ctx.word(c.words[0]).bbox.right() - em * 0.3
                })
            }) {
                return None;
            }
            rule = Some(line.y);
            end = (i + 1) * cols;
            break;
        }
    }
    let bottom = rule?;
    if data.len() < 4 || edges.iter().any(Option::is_none) {
        return None;
    }
    ids.sort_by(|&a, &b| y(a).total_cmp(&y(b)));
    let mut lines = vec![];
    let mut rest = ids.as_mut_slice();
    while let Some(&a) = rest.first() {
        let next = rest.partition_point(|&b| y(b) - y(a) <= em * 0.12);
        if next == 0 {
            return None;
        }
        let (line, more) = rest.split_at_mut(next);
        line.sort_by(|&a, &b| ctx.word(a).bbox.x.total_cmp(&ctx.word(b).bbox.x));
        if line
            .windows(2)
            .any(|q| ctx.word(q[0]).bbox.right() > ctx.word(q[1]).bbox.x + 0.2 * em)
        {
            return None;
        }
        lines.push((y(a), ctx.word(line[0]).bbox.x, &*line));
        rest = more;
    }
    let &(top, title, heading) = lines.first()?;
    if !heading
        .iter()
        .any(|&id| ctx.word(id).text.contains(char::is_uppercase))
        || heading.iter().any(|&id| {
            ctx.word(id).text.contains(char::is_lowercase)
                || ctx.word(id).text.contains(char::is_numeric)
        })
        || ctx.page.rules.iter().any(|r| {
            r.y > top && r.y < bottom - em * 0.1 && r.w > em && r.x < right && r.right() > left
        })
        || lines
            .windows(2)
            .any(|q| !(0.8..=1.8).contains(&((q[1].0 - q[0].0) / em)))
    {
        return None;
    }
    let lead = lines.get(1)?.1;
    let inset = lines.get(2)?.1;
    if lead < title + em * 0.45 || !(0.28..=2.).contains(&((inset - lead) / em)) {
        return None;
    }
    let mut rebuilt = first.to_vec();
    rebuilt[0].words = heading.to_vec();
    let mut cuts = vec![first[0].rect.y];
    let mut cursor = 1;
    let mut displaced = 0;
    let sample = ctx.word(lines[1].2[0]);
    let rightmost = lines[1..]
        .iter()
        .filter_map(|q| q.2.last())
        .map(|&i| ctx.word(i).bbox.right())
        .reduce(f32::max)?;
    let mut opening_wraps = 0;
    let pitch = lines[2].0 - lines[1].0;
    let count = data.len();
    for (row, at) in data {
        let start = cursor;
        while cursor < lines.len() && lines[cursor].0 <= at + 0.12 * em {
            let (_, x, words) = lines[cursor];
            let want = if cursor == start { lead } else { inset };
            if (x - want).abs() > 0.15 * em
                || (cursor > start && x - lines[start].1 < 0.25 * em)
                || !words
                    .iter()
                    .any(|&id| ctx.word(id).text.contains(char::is_alphabetic))
                || words.iter().any(|&id| ctx.font(id).is_none_or(|f| f.bold))
            {
                return None;
            }
            cursor += 1;
        }
        if !(2..=6).contains(&(cursor - start)) || (lines[cursor - 1].0 - at).abs() > 0.12 * em {
            return None;
        }
        // Independent evidence of a drifting row boundary. The model
        // must split a later entry across *priced* rows at least twice.
        // A separate parent without an amount is not such a witness.
        if cursor < lines.len() {
            let own = &cells[row * cols].words;
            if lines[cursor - 1].2.iter().all(|id| own.contains(id))
                && lines[cursor].2.iter().all(|id| own.contains(id))
            {
                displaced += 1;
            }
        }
        // An unpriced parent followed by an indented priced item can
        // imitate wrapping. Require tight leading inside each entry, a
        // distinct step between entries and long, matching body lines.
        if start > 1 && lines[start].0 - lines[start - 1].0 < pitch + 0.04 * em {
            return None;
        }
        for j in start..cursor {
            let (base, x, line) = lines[j];
            let word = ctx.word(line[0]);
            if word.font != sample.font || (word.size - sample.size).abs() > em * 0.12 {
                return None;
            }
            if j + 1 == cursor {
                break;
            }
            let next = lines[j + 1];
            let edge = ctx.word(*line.last()?).bbox.right();
            if (next.0 - base - pitch).abs() > em * 0.07 || edge - x < (rightmost - x) * 0.72 {
                return None;
            }
            if j == start {
                if edge + ctx.word(next.2[0]).bbox.w + 0.25 * em > rightmost {
                    opening_wraps += 1;
                } else if start == 1 && row > 1 {
                    return None;
                }
            }
        }
        let slot = rebuilt.len();
        rebuilt.extend_from_slice(&cells[row * cols..(row + 1) * cols]);
        rebuilt[slot].words = lines[start..cursor]
            .iter()
            .flat_map(|q| q.2.iter().copied())
            .collect();
        cuts.push((lines[start - 1].0 + lines[start].0 - 0.6 * em) * 0.5);
    }
    if cursor != lines.len() || displaced < 2 || opening_wraps < 2 || opening_wraps * 2 < count {
        return None;
    }
    cuts.push(cells[end - 1].rect.bottom());
    for (row, c) in rebuilt.chunks_mut(cols).zip(cuts.windows(2)) {
        if c[1] - c[0] < 0.7 * em {
            return None;
        }
        for cell in row {
            if cell.words.iter().any(|&id| {
                let b = ctx.word(id).bbox;
                !(c[0]..=c[1]).contains(&(b.y + b.h * 0.5))
            }) {
                return None;
            }
            cell.rect = Rect::from_edges(cell.rect.x, c[0], cell.rect.right(), c[1]);
        }
    }
    Some((end, rebuilt))
}

pub(in crate::layout) fn reunite(ctx: &Ctx, t: &mut super::TableNode) {
    let cols = t.cols as usize;
    if !t.modelled
        || !(3..=8).contains(&cols)
        || t.rows < 3
        || ctx.stats.body <= 0.
        || t.cells.len() != t.rows as usize * cols
        || t.cells.len() > 4096
        || ctx.page.rules.len() > 2048
        || t.cells.iter().enumerate().any(|(i, c)| {
            c.rowspan != 1
                || c.colspan != 1
                || i % cols != c.col as usize
                || i / cols != c.row as usize
        })
    {
        return;
    }
    if !t.ruled && t.rows >= 5 && !ctx.page.rules.is_empty() && ctx.stats.body.is_finite() {
        let mut start = 0;
        while start + 5 * cols <= t.cells.len() {
            if let Some((used, rows)) = closed_group(ctx, &t.cells[start..], cols) {
                let advance = rows.len();
                t.cells.splice(start..start + used, rows);
                start += advance;
            } else {
                start += cols;
            }
        }
        for (i, c) in t.cells.iter_mut().enumerate() {
            c.row = (i / cols) as u32;
        }
        t.rows = (t.cells.len() / cols) as u32;
    }
    let mut patches = vec![];
    let mut end = t.cells.len();
    for at in (0..t.rows as usize - 1).rev().map(|i| i * cols) {
        if at + 2 * cols <= end
            && let Some(rows) = divided(ctx, &t.cells[at..at + 2 * cols], cols)
        {
            patches.push((at, rows));
            end = at;
        }
    }
    if patches.is_empty() {
        return;
    }
    for (at, rows) in patches {
        t.cells.splice(at..at + 2 * cols, rows);
    }
    for (i, c) in t.cells.iter_mut().enumerate() {
        c.row = (i / cols) as u32;
    }
    t.rows = (t.cells.len() / cols) as u32;
}
