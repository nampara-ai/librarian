//! Adjacent schedules on a slide sometimes share an ornamental border.
//! A wide painted title, a row of column labels and longer record bands
//! can identify their individual boundaries without using the border.
use super::super::{
    Origin, RegionKind,
    geom::{median, merge_intervals, union_all},
    text::word_baseline,
};
use super::{Ctx, Rect, TableCell, TableNode};

fn same(a: &Rect, b: &Rect) -> bool {
    (a.x - b.x).abs() <= 1.0 && (a.right() - b.right()).abs() <= 1.0
}

fn bands(seq: &[Rect]) -> Option<usize> {
    let [top, labels, body, ..] = seq else {
        return None;
    };
    let stub = top.x - body.x;
    if !same(top, labels)
        || stub < top.h
        || stub > 0.5 * top.w
        || (body.right() - top.right()).abs() > 1.0
        || labels.h < 0.9 * top.h
        || (top.bottom() - labels.y).abs() > 1.0
        || (labels.bottom() - body.y).abs() > 1.0
    {
        return None;
    }
    let mut end = 3;
    while end < seq.len()
        && same(body, &seq[end])
        && (seq[end].y - seq[end - 1].bottom()).abs() <= 1.0
    {
        end += 1
    }
    (4..=64).contains(&end).then_some(end)
}

// A heading band starts to the right of the records' label column.
// Both schedules must exhibit each interior gutter in every record.
// Exclude the spanning titles when measuring these common gutters.
fn paired(
    ctx: &Ctx,
    seq: &[Rect],
    split: usize,
    available: &[bool],
    area: Rect,
) -> Option<[TableNode; 2]> {
    let mut rows = vec![Vec::new(); seq.len()];
    let mut ink = Vec::new();
    let mut sizes = Vec::new();
    let cut = seq[0].x;
    for (id, w) in ctx.page.words.iter().enumerate() {
        let b = w.bbox;
        if !area.contains_center(&b) {
            continue;
        }
        if !available[id]
            || w.origin != Origin::Native
            || w.hidden
            || w.rotated
            || w.leftward
            || w.reread
            || w.excluded.is_some()
            || !b.finite()
            || !w.size.is_finite()
            || w.size <= 0.0
        {
            return None;
        }
        let i = seq.partition_point(|r| r.y <= b.cy()).checked_sub(1)?;
        let band = seq[i].grow(0.75);
        if !band.contains_point(b.x, b.y) || !band.contains_point(b.right(), b.bottom()) {
            return None;
        }
        if i != 0 && i != split {
            if b.x >= cut - 0.75 {
                ink.push((b.x, b.right()));
                sizes.push(w.size);
            } else if b.right() > cut + 0.75 {
                return None;
            }
        }
        rows[i].push(id as u32);
    }
    let em = median(&mut sizes);
    let tracks = merge_intervals(ink, 0.8 * em);
    if !(3..=24).contains(&tracks.len()) {
        return None;
    }
    let mut xs = vec![seq[2].x, cut];
    for pair in tracks.windows(2) {
        xs.push(0.5 * (pair[0].1 + pair[1].0));
    }
    xs.push(seq[2].right());
    let cols = xs.len() - 1;
    if xs.windows(2).any(|a| a[1] - a[0] < 2.0 * em) {
        return None;
    }
    let build = |section: &[Rect], words: &[Vec<u32>]| -> Option<TableNode> {
        let mut cells = Vec::new();
        for (row, (band, ids)) in section.iter().zip(words).enumerate() {
            // A background can cover multiple records. This path only
            // supports one aligned numeric line per body strip.
            if row >= 2 {
                let base = word_baseline(ctx.word(*ids.first()?));
                if ids
                    .iter()
                    .any(|&id| (word_baseline(ctx.word(id)) - base).abs() > 0.5 * em)
                {
                    return None;
                }
            }
            let start = cells.len();
            let count = if row == 0 { 2 } else { cols };
            for c in 0..count {
                let end = if c + 1 == count { cols } else { c + 1 };
                cells.push(TableCell {
                    row: row as u32,
                    col: c as u32,
                    rowspan: 1,
                    colspan: (end - c) as u32,
                    header: row < 2,
                    rect: Rect::from_edges(xs[c], band.y, xs[end], band.bottom()),
                    words: Vec::new(),
                });
            }
            for &id in ids {
                let b = ctx.word(id).bbox;
                let c = if row == 0 {
                    1
                } else {
                    xs.partition_point(|x| *x <= b.cx()).checked_sub(1)?
                };
                let cell = cells[start..].get_mut(c)?;
                if b.x < cell.rect.x - 0.75 || b.right() > cell.rect.right() + 0.75 {
                    return None;
                }
                cell.words.push(id);
            }
            for cell in &cells[start..] {
                if cell.col == 0 && row < 2 {
                    if !cell.words.is_empty() {
                        return None;
                    }
                    continue;
                }
                if cell.words.is_empty() {
                    return None;
                }
                // One wide value must not bridge an otherwise clear
                // gutter and collapse two independent columns.
                if cell.col > 0
                    && row > 0
                    && merge_intervals(
                        cell.words
                            .iter()
                            .map(|&id| {
                                let b = ctx.word(id).bbox;
                                (b.x, b.right())
                            })
                            .collect(),
                        0.8 * em,
                    )
                    .len()
                        != 1
                {
                    return None;
                }
                let bounds = union_all(cell.words.iter().map(|&id| ctx.word(id).bbox));
                if cell.col > 0 && (bounds.cx() - cell.rect.cx()).abs() > 0.95 * em {
                    return None;
                }
                if cell.col > 0
                    && row >= 2
                    && !cell
                        .words
                        .iter()
                        .any(|&id| ctx.word(id).text.bytes().any(|v| v.is_ascii_digit()))
                {
                    return None;
                }
            }
        }
        Some(TableNode {
            bbox: union_all(section.iter().copied()),
            rows: section.len() as u32,
            cols: cols as u32,
            cells,
            ruled: false,
            modelled: false,
            confidence: 0.9,
        })
    };
    let a = build(&seq[..split], &rows[..split])?;
    let b = build(&seq[split..], &rows[split..])?;
    let labels = |t: &TableNode| {
        t.cells
            .iter()
            .filter(|c| c.row == 1 && c.col != 0)
            .map(|c| {
                c.words
                    .iter()
                    .map(|&id| ctx.word(id).text.as_str())
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };
    let matches = labels(&a)
        .into_iter()
        .zip(labels(&b))
        .filter(|(x, y)| x == y)
        .count();
    (2 * matches >= cols - 1).then_some([a, b])
}

// Work on small sets of horizontally painted strips only. A model can
// mark the entire panel as artwork, even when all its data is native.
// No inferred boundary may displace a spelled cell or a raster image.
pub(in crate::layout) fn panels(ctx: &Ctx, available: &[bool]) -> Vec<(Rect, [TableNode; 2])> {
    let page = ctx.page;
    let Some(regions) = &page.regions else {
        return Vec::new();
    };
    if !(8..=4096).contains(&page.fills.len()) || regions.len() > 512 {
        return Vec::new();
    }
    let mut strips: Vec<_> = page
        .fills
        .iter()
        .copied()
        .filter(|r| r.finite() && r.w >= page.width * 0.3 && r.h >= 0.5 * ctx.stats.body)
        .collect();
    if !(8..=128).contains(&strips.len()) {
        return Vec::new();
    }
    strips.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut out = Vec::new();
    let mut i = 0;
    while i + 8 <= strips.len() {
        let seq = &strips[i..];
        i += 1;
        let Some(n) = bands(seq) else { continue };
        let Some(m) = bands(&seq[n..]) else { continue };
        if !same(&seq[0], &seq[n])
            || !same(&seq[2], &seq[n + 2])
            || (seq[n].y - seq[n - 1].bottom()).abs() > 1.0
        {
            continue;
        }
        let seq = &seq[..n + m];
        let area = union_all(seq.iter().copied());
        let supports = regions.iter().any(|r| {
            (r.tabular() || r.kind == RegionKind::Picture)
                && r.bbox.intersection_area(&area) > 0.95 * area.area().max(0.65 * r.bbox.area())
        });
        if !supports
            || regions
                .iter()
                .any(|r| r.bbox.intersection_area(&area) > 0.0 && r.spelled())
            || page
                .images
                .iter()
                .any(|img| img.intersection_area(&area) > 0.0)
        {
            continue;
        }
        // Every model box that the panel would displace must be fully
        // accounted for. A pair at the top of a larger table is unsafe.
        let displaced: Vec<_> = regions
            .iter()
            .filter(|r| {
                let overlap = r.bbox.intersection_area(&area);
                (r.tabular() && overlap > 0.5 * area.area().min(r.bbox.area()))
                    || (r.kind == RegionKind::Picture && overlap > 0.5 * r.bbox.area())
            })
            .collect();
        if displaced.len() > 8
            || displaced.iter().any(|r| {
                page.words
                    .iter()
                    .any(|w| r.bbox.contains_center(&w.bbox) && !area.contains_center(&w.bbox))
                    || page
                        .images
                        .iter()
                        .any(|b| b.intersection_area(&r.bbox) > 0.0)
            })
        {
            continue;
        }
        if let Some(tables) = paired(ctx, seq, n, available, area) {
            out.push((area, tables));
            i += n + m - 1;
        }
    }
    out
}

// A section heading printed to the left of two schedules names both.
// Reserve it before whitespace segmentation can group the entire left
// margin into a separate reading column. Restore it with its own flow.
pub(in crate::layout) fn side_heading(
    ctx: &Ctx,
    panel: Rect,
    available: &[bool],
) -> Option<Vec<u32>> {
    let p = ctx.page;
    let mut labels = p.regions.as_ref()?.iter().filter(|r| {
        let b = r.bbox;
        r.kind == RegionKind::SectionHeader
            && b.right() <= panel.x
            && b.w <= panel.w * 0.33
            && panel.x - b.right() <= panel.w * 0.15
            && b.y >= panel.y
            && b.bottom() <= panel.bottom()
            && (b.cy() - panel.cy()).abs() <= 0.15 * panel.h
    });
    let region = labels.next()?.bbox;
    if labels.next().is_some()
        || p.regions.iter().flatten().any(|r| {
            (r.tabular() || r.kind == RegionKind::Picture || r.spelled())
                && r.bbox.intersection_area(&region) > 0.0
        })
    {
        return None;
    }
    let bounds = region.grow(2.0);
    let mut words = Vec::new();
    for (id, w) in p.words.iter().enumerate() {
        let b = w.bbox;
        if !region.contains_center(&b) {
            continue;
        }
        if !available[id]
            || w.origin != Origin::Native
            || w.rotated
            || w.leftward
            || w.hidden
            || w.reread
            || w.excluded.is_some()
            || !bounds.contains_point(b.x, b.y)
            || !bounds.contains_point(b.right(), b.bottom())
            || w.size < ctx.stats.body
        {
            return None;
        }
        words.push(id as u32);
    }
    ((1..=12).contains(&words.len())
        && words
            .iter()
            .any(|&id| ctx.word(id).text.chars().any(char::is_alphabetic)))
    .then_some(words)
}
