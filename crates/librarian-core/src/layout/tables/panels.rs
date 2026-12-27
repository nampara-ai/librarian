//! Stacked statistical panels can share measurement positions, even where
//! one panel draws several dividers and another draws only the group border.
//! Use the full-width horizontal rules to distinguish headings from records.
//! Require each panel to prove the same set of right edges independently.
use super::{Ctx, Rect, TableCell, TableNode, median, series, tracks};

struct Row<'a> {
    cells: Vec<&'a TableCell>,
    values: Vec<u32>,
}

struct Panel {
    heading: usize,
    body: usize,
    end: usize,
}

fn panels(ctx: &Ctx, table: &TableNode, rows: &[Row<'_>]) -> Option<Vec<Panel>> {
    let r = table.bbox;
    let mut dividers: Vec<_> = ctx
        .page
        .rules
        .iter()
        .filter(|rule| {
            rule.h <= 2.5
                && rule.overlap_x(&r) >= 0.97 * r.w
                && rule.cy() > r.y + 2.5
                && rule.cy() < r.bottom() - 2.5
        })
        .map(|rule| rule.cy())
        .collect();
    if !(3..=15).contains(&dividers.len()) {
        return None;
    }
    dividers.sort_by(f32::total_cmp);
    let mut bounds = Vec::new();
    for y in dividers {
        let i = rows.partition_point(|row| row.cells[0].rect.cy() < y);
        if i == 0
            || i == rows.len()
            || (rows[i - 1].cells[0].rect.bottom() - y) > 1.0
            || y - rows[i].cells[0].rect.y > 1.0
        {
            return None;
        }
        if bounds.last() != Some(&i) {
            bounds.push(i);
        }
    }
    bounds.push(rows.len());
    let mut out = vec![];
    let mut heading = 0;
    for pair in bounds.chunks(2) {
        let &[body, end] = pair else { return None };
        if !(1..=8).contains(&(body - heading)) || end - body < 3 {
            return None;
        }
        out.push(Panel { heading, body, end });
        heading = end;
    }
    (out.len() >= 2).then_some(out)
}

fn alignment(ctx: &Ctx, rows: &[Row<'_>], panels: &[Panel], n: usize, em: f32) -> Option<Vec<f32>> {
    let mut samples = vec![Vec::new(); n];
    for p in panels {
        let mut full = 0;
        for row in &rows[p.body..p.end] {
            if row.cells[0].words.is_empty()
                || row.values.len() > n
                || row
                    .values
                    .iter()
                    .any(|&i| !series::field(&ctx.word(i).text))
            {
                return None;
            }
            if row.values.len() == n {
                full += 1;
                for (col, &id) in samples.iter_mut().zip(&row.values) {
                    col.push(ctx.word(id).bbox.right());
                }
            }
        }
        if full < 3 {
            return None;
        }
    }
    let ends: Vec<_> = samples.iter_mut().map(|v| median(v)).collect();
    if ends.windows(2).any(|e| e[1] - e[0] < 2. * em) {
        return None;
    }
    Some(ends)
}

// Keep existing dividers. For positions sharing a wide cell, take the
// midpoint of the actual whitespace between adjacent fields. Account for
// the width of the measured leaf headings as well as the body figures.
fn cuts(
    ctx: &Ctx,
    table: &TableNode,
    rows: &[Row<'_>],
    panels: &[Panel],
    ends: &[f32],
    em: f32,
) -> Option<Vec<f32>> {
    let n = ends.len();
    let mut original = vec![None::<f32>; n + 1];
    let mut left = ends.to_vec();
    for row in rows {
        for c in &row.cells {
            let j = if c.col == 0 {
                0
            } else {
                1 + ends.partition_point(|&x| x < c.rect.x)
            };
            let x = original.get_mut(j)?;
            if (*x.get_or_insert(c.rect.x) - c.rect.x).abs() > 0.75 {
                return None;
            }
        }
    }
    for p in panels {
        for row in &rows[p.body - 1..p.end] {
            for &id in &row.values {
                let r = ctx.word(id).bbox;
                let i = ends.partition_point(|&x| x < r.right() - 0.25 * em);
                if i < n && (ends[i] - r.right()).abs() <= 0.25 * em {
                    left[i] = left[i].min(r.x);
                }
            }
        }
    }
    let mut xs = vec![table.bbox.x, original[1]?];
    for i in 1..n {
        if left[i] < ends[i - 1] + 0.35 * em {
            return None;
        }
        xs.push(original[i + 1].unwrap_or((ends[i - 1] + left[i]) * 0.5));
    }
    xs.push(table.bbox.right());
    if xs.windows(2).any(|p| p[1] - p[0] < 1.5 * em) {
        return None;
    }
    Some(xs)
}

fn records(
    ctx: &Ctx,
    rows: &[Row<'_>],
    edges: &[f32],
    ends: &[f32],
    em: f32,
    cells: &mut Vec<TableCell>,
) -> Option<()> {
    for row in rows {
        let name = row.cells[0];
        if let Some(&first) = row.values.first() {
            let baseline = super::super::text::word_baseline;
            if row
                .values
                .iter()
                .any(|&id| (baseline(ctx.word(id)) - baseline(ctx.word(first))).abs() > 0.22 * em)
            {
                return None;
            }
        }
        if name
            .words
            .iter()
            .any(|&i| ctx.word(i).bbox.right() > edges[1])
        {
            return None;
        }
        cells.push(name.clone());
        let mut slots = vec![Vec::new(); ends.len()];
        for &id in &row.values {
            let bbox = ctx.word(id).bbox;
            let j = ends.partition_point(|&x| x < bbox.right() - 0.22 * em);
            if (ends.get(j)? - bbox.right()).abs() > 0.22 * em
                || bbox.x < edges[j + 1]
                || bbox.right() > edges[j + 2]
                || !slots[j].is_empty()
            {
                return None;
            }
            slots[j].push(id);
        }
        for (j, words) in slots.into_iter().enumerate() {
            cells.push(TableCell {
                row: name.row,
                col: j as u32 + 1,
                rowspan: 1,
                colspan: 1,
                header: false,
                rect: Rect::from_edges(edges[j + 1], name.rect.y, edges[j + 2], name.rect.bottom()),
                words,
            });
        }
    }
    Some(())
}

pub(super) fn read(ctx: &Ctx, table: &TableNode) -> Option<TableNode> {
    if !(3..=96).contains(&table.cols)
        || !(8..=400).contains(&table.rows)
        || !table
            .cells
            .iter()
            .any(|c| c.col > 0 && c.colspan == 1 && c.words.len() >= 3)
    {
        return None;
    }
    let mut rows: Vec<Row<'_>> = (0..table.rows)
        .map(|_| Row {
            cells: Vec::new(),
            values: Vec::new(),
        })
        .collect();
    for c in &table.cells {
        if c.rowspan != 1
            || (c.col == 0 && c.colspan != 1)
            || c.words.iter().any(|&id| {
                let w = ctx.word(id);
                w.ocr_typography() || w.rotated || !c.rect.grow(0.75).contains_center(&w.bbox)
            })
        {
            return None;
        }
        let row = rows.get_mut(c.row as usize)?;
        if c.col > 0 {
            row.values.extend_from_slice(&c.words);
        }
        row.cells.push(c);
    }
    for row in &rows {
        let first = row.cells.first()?;
        if first.col != 0
            || row
                .cells
                .iter()
                .any(|c| (c.rect.cy() - first.rect.cy()).abs() > 0.75)
        {
            return None;
        }
    }
    if rows
        .windows(2)
        .any(|r| r[0].cells[0].rect.cy() >= r[1].cells[0].rect.cy())
    {
        return None;
    }
    let panels = panels(ctx, table, &rows)?;
    let n = panels
        .iter()
        .flat_map(|p| &rows[p.body..p.end])
        .map(|r| r.values.len())
        .max()?;
    if n < table.cols as usize || n > 96 || (n + 1) * rows.len() > 32_768 {
        return None;
    }
    let mut sizes = Vec::new();
    for row in &mut rows {
        if row.values.len() > 192 {
            return None;
        }
        for &id in &row.values {
            let w = ctx.word(id);

            sizes.push(w.size);
        }
        row.values
            .sort_by(|a, b| ctx.word(*a).bbox.x.total_cmp(&ctx.word(*b).bbox.x));
    }
    let em = median(&mut sizes);
    if em < 1. {
        return None;
    }
    let ends = alignment(ctx, &rows, &panels, n, em)?;
    let edges = cuts(ctx, table, &rows, &panels, &ends, em)?;
    let mut targets = vec![0.];
    targets.extend_from_slice(&ends);
    let mut cells = Vec::new();
    for p in panels {
        let mut witnessed = false;
        for row in &rows[p.heading..p.body] {
            let mut col = 0;
            for src in &row.cells {
                let end = ends.partition_point(|&x| x < src.rect.right()) + 1;
                if end <= col || (src.rect.right() - edges[end]).abs() > 0.75 {
                    return None;
                }
                let item = TableCell {
                    header: true,
                    col: col as u32,
                    colspan: (end - col) as u32,
                    ..(*src).clone()
                };
                if src.row as usize + 1 == p.body && col > 0 && end - col > 1 {
                    cells.extend(tracks::heading(ctx, &item, &edges, &targets, em)?);
                    // A subtotal may be ruled off just like a new heading.
                    // The figures alone cannot establish another panel.
                    let named = src
                        .words
                        .iter()
                        .filter(|&&id| ctx.word(id).text.chars().any(char::is_alphabetic))
                        .take(2)
                        .count();
                    witnessed |= end - col > src.colspan as usize && named == 2;
                } else {
                    cells.push(item);
                }
                col = end;
            }
            if col != n + 1 {
                return None;
            }
        }
        if !witnessed {
            return None;
        }
        records(ctx, &rows[p.body..p.end], &edges, &ends, em, &mut cells)?;
    }
    if !tracks::same_words(table, &cells) {
        return None;
    }
    Some(TableNode {
        bbox: table.bbox,
        rows: table.rows,
        cols: (n + 1) as u32,
        cells,
        ruled: true,
        modelled: table.modelled,
        confidence: table.confidence,
    })
}
