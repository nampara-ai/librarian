//! Only a contents list with observed, repeated cell boundaries can
//! override the ordinary index reading. Full-width row shading alone
//! says nothing about column count.
use super::{Ctx, Rect, TableCell, TableNode, lines_from};
use crate::layout::RegionKind;

fn columns(ctx: &Ctx, region: Rect) -> Option<[f32; 4]> {
    let mut fills: Vec<_> = ctx
        .page
        .fills
        .iter()
        .copied()
        .filter(|r| {
            r.finite()
                && region.contains_center(r)
                && r.h >= 0.5 * ctx.stats.body
                && r.w > ctx.stats.body
                && r.w < 0.9 * region.w
        })
        .collect();
    if !(9..=1200).contains(&fills.len()) {
        return None;
    }
    fills.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut edges = None;
    for band in fills.chunk_by_mut(|a, b| (a.y - b.y).abs() < 0.5) {
        band.sort_by(|a, b| a.x.total_cmp(&b.x));
        let [left, middle, right] = band else {
            return None;
        };
        let xs = [left.x, middle.x, right.x, right.right()];
        if middle.w < region.w * 0.5
            || right.w > region.w * 0.2
            || (left.x - region.x).abs() > ctx.stats.body
            || (right.right() - region.right()).abs() > ctx.stats.body
            || (left.right() - middle.x).abs() > 1.0
            || (middle.right() - right.x).abs() > 1.0
            || (left.bottom() - middle.bottom()).abs() > 0.5
            || (middle.bottom() - right.bottom()).abs() > 0.5
            || edges
                .get_or_insert(xs)
                .iter()
                .zip(xs)
                .any(|(&x, y)| (x - y).abs() > 1.0)
        {
            return None;
        }
    }
    edges
}

fn read(ctx: &Ctx, region: Rect, usable: &[bool]) -> Option<TableNode> {
    let edges = columns(ctx, region)?;
    let [left, label, page, right] = edges;
    let mut ids = Vec::new();
    for (i, w) in ctx.page.words.iter().enumerate() {
        if !region.contains_center(&w.bbox) {
            continue;
        }
        if !usable[i] || w.rotated || w.bbox.x < left - 1. || w.bbox.right() > right + 1. {
            return None;
        }
        ids.push(i as u32);
    }
    let lines = lines_from(ctx, &ids);
    if !(8..=800).contains(&lines.len()) {
        return None;
    }
    let first = lines.first()?.bbox;
    // Require a ruled page-number label and at least two sections, each
    // followed by entries. No label or language is inferred from the text.
    if first.x < page
        || !ctx.page.rules.iter().any(|r| {
            r.w > 4. * r.h
                && (r.x - page).abs() <= 1.
                && (r.right() - right).abs() <= 1.
                && (-1.0..=ctx.stats.body).contains(&(r.cy() - first.bottom()))
        })
    {
        return None;
    }
    let mut cells: Vec<TableCell> = Vec::new();
    let mut row = 0;
    let mut folio = 0;
    let mut groups = 0;
    let mut entries = 0;
    let mut was_entry = false;
    let mut bottom = first.y;
    for line in lines {
        let r = line.bbox;
        if r.y < bottom - 0.25 * ctx.stats.body || r.y - bottom > 2.5 * ctx.stats.body {
            return None;
        }
        let mut slots: [Vec<u32>; 3] = Default::default();
        for &id in &line.words {
            let word = ctx.word(id).bbox;
            let col = edges
                .windows(2)
                .position(|e| word.x >= e[0] - 1. && word.right() <= e[1] + 1.)?;
            slots[col].push(id);
        }
        let mut span = false;
        if row > 0 {
            match slots.each_ref().map(Vec::is_empty) {
                [false, false, false] if groups > 0 => {
                    let [number] = slots[2].as_slice() else {
                        return None;
                    };
                    let next = ctx.word(*number).text.parse::<u32>().ok()?;
                    if next == 0
                        || next < folio
                        || r.x - left > ctx.stats.body
                        || ctx.word(slots[1][0]).bbox.x - label > ctx.stats.body
                    {
                        return None;
                    }
                    folio = next;
                    was_entry = true;
                    entries += 1;
                }
                [true, false, true]
                    if (r.cx() - (left + right) * 0.5).abs() < ctx.stats.body
                        && r.w < 0.5 * (page - label)
                        && (row == 1 || was_entry) =>
                {
                    span = true;
                    groups += 1;
                    was_entry = false;
                }
                [true, false, true]
                    if was_entry
                        && r.x < label + 2. * ctx.stats.body
                        && r.y - bottom < 0.6 * ctx.stats.body =>
                {
                    let len = cells.len();
                    let last = cells.get_mut(len.checked_sub(3)?..)?;
                    last[1].words.extend(line.words);
                    for cell in last {
                        cell.rect.h = r.bottom() - cell.rect.y;
                    }
                    bottom = r.bottom();
                    continue;
                }
                _ => return None,
            }
        }
        if span {
            cells.push(TableCell {
                row,
                col: 0,
                rowspan: 1,
                colspan: 3,
                header: false,
                rect: Rect::from_edges(left, r.y, right, r.bottom()),
                words: line.words,
            });
        } else {
            for (j, words) in slots.into_iter().enumerate() {
                cells.push(TableCell {
                    row,
                    col: j as u32,
                    rowspan: 1,
                    colspan: 1,
                    header: row == 0,
                    rect: Rect::from_edges(edges[j], r.y, edges[j + 1], r.bottom()),
                    words,
                });
            }
        }
        row += 1;
        bottom = r.bottom();
    }
    if groups < 2 || entries < 5 || !was_entry {
        return None;
    }
    Some(TableNode {
        rows: row,
        cols: 3,
        cells,
        bbox: Rect::from_edges(left, first.y, right, bottom),
        confidence: 0.9,
        modelled: true,
        ruled: false,
    })
}

pub(in crate::layout) fn painted_index(ctx: &Ctx, usable: &[bool]) -> Option<TableNode> {
    if ctx.page.fills.len() < 9 {
        return None;
    }
    let mut indices = ctx
        .page
        .regions
        .iter()
        .flatten()
        .filter(|r| r.kind == RegionKind::DocumentIndex && r.score >= 0.7);
    let region = indices.next()?.bbox;
    if indices.next().is_some() {
        return None;
    }
    read(ctx, region, usable)
}
