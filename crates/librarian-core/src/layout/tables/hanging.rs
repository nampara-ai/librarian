//! Recover the physical record when neighboring amounts repeatedly close
//! hanging paragraphs. An empty field, a date or a blank band on its own
//! cannot prove where a record starts. Keep every word in its source column.
use super::{Ctx, Element, Rect, Role, union_all};
use crate::layout::{Cell, Evidence, Origin, blocks::cell_text, text::word_baseline};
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
    for first in end.saturating_sub(6)..end.saturating_sub(1) {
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

fn write_row(ctx: &Ctx, template: &[Cell], fields: Fields) -> Option<[Cell; 3]> {
    let area = union_all(fields.iter().flatten().map(|&id| ctx.word(id).bbox));
    let mut cells = Vec::with_capacity(3);
    for (k, ids) in fields.into_iter().enumerate() {
        let composed = cell_text(ctx, &ids);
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
    if records
        .iter()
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
    // Work from the bottom so preceding source rows keep their addresses.
    for group in records.chunk_by(|a, b| a.end + 1 == b.first).rev() {
        if group.len() < 4 {
            continue;
        }
        let anchor = &group[0];
        if group.iter().any(|r| {
            (r.x - anchor.x).abs() > 0.3 * em
                || r.tracks
                    .iter()
                    .zip(anchor.tracks)
                    .any(|(&x, y)| (x - y).abs() > em)
        }) {
            continue;
        }
        let run = &lines[anchor.first..=group.last().unwrap().end];
        if run.iter().any(|l| l.last >= limit) {
            continue;
        }
        if replace(ctx, e, &lines, group).is_some() {
            changed = true;
            limit = run.iter().map(|b| b.first).min().unwrap();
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
