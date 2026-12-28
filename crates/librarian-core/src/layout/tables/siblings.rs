//! A drawn border can cover two measurements. Read the repeated leaf
//! headings inside that border before inferring columns from whitespace.
use super::super::text::word_baseline;
use super::{Ctx, Grid, Rect, TableCell, TableNode, expand_data_bands, series, tracks};
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
struct Pair {
    centers: [f32; 2],
    cut: f32,
}

fn pair(ctx: &Ctx, cell: &TableCell) -> Option<[u32; 2]> {
    let [a, b] = *cell.words.as_slice() else {
        return None;
    };
    let (left, right) = if ctx.word(a).bbox.x < ctx.word(b).bbox.x {
        (a, b)
    } else {
        (b, a)
    };
    let (a, b) = (ctx.word(left), ctx.word(right));
    let em = a.size.min(b.size);
    if a.bbox.right() + em * 0.3 > b.bbox.x
        || (word_baseline(a) - word_baseline(b)).abs() > em * 0.25
        || a.bbox.x < cell.rect.x
        || b.bbox.right() > cell.rect.right()
    {
        return None;
    }
    Some([left, right])
}

// A column must be entirely empty or an independently supported group.
// Do not infer separators from a row of amounts alone.
fn group<'a>(ctx: &'a Ctx, column: &[&TableCell]) -> Option<(Pair, [&'a str; 2])> {
    let [top, leaves, records @ ..] = column else {
        return None;
    };
    if top.row != 0 || leaves.row != 1 || column.iter().any(|cell| cell.rowspan != 1) {
        return None;
    }
    let [parent] = *top.words.as_slice() else {
        return None;
    };
    let ids = pair(ctx, leaves)?;
    let [left, right] = ids.map(|id| ctx.word(id));
    // Two words in one label, such as “Net cost”, do not establish lanes.
    if right.bbox.x - left.bbox.right() < 0.9 * left.size.max(right.size) {
        return None;
    }
    let centers = ids.map(|id| ctx.word(id).bbox.cx());
    let gap = centers[1] - centers[0];
    let cut = (centers[0] + centers[1]) * 0.5;
    let head = ctx.word(parent);
    let names = ids.map(|id| ctx.word(id).text.trim());
    if names[0] == names[1]
        || names
            .iter()
            .any(|name| !name.chars().any(char::is_alphabetic))
        || head.text.trim().is_empty()
        || gap < leaves.rect.w * 0.28
        || (head.bbox.cx() - cut).abs() > 0.2 * gap
        || (cut - leaves.rect.cx()).abs() > 0.2 * gap
    {
        return None;
    }
    let lanes = Pair { centers, cut };
    let mut numeric = 0;
    for cell in records {
        let fields = pair(ctx, cell)?;
        // A short printed placeholder can occupy an established position.
        // Only a complete row of numbers contributes evidence.
        let mut complete = true;
        for id in fields {
            let text = ctx.word(id).text.trim();
            let figure = series::field(text);
            if !(figure || super::missing_measurement(text)) {
                return None;
            }
            // Splitting one negative amount across a thousands space can
            // leave a balanced-looking pair of unbalanced fragments.
            if text.contains(['(', ')']) {
                let inner = text.strip_prefix('(')?.strip_suffix(')')?;
                if inner.contains(['(', ')']) || !inner.chars().any(char::is_numeric) {
                    return None;
                }
            }
            complete &= figure && text.chars().any(char::is_numeric);
        }
        numeric += usize::from(complete);
    }
    (numeric >= 3 && numeric * 5 >= records.len() * 4).then_some((lanes, names))
}

fn enclosed(ctx: &Ctx, grid: &Grid, source: &TableNode) -> bool {
    let sides = source.cells.iter().filter(|c| c.row == 2);
    let rules = &ctx.page.rules;
    if rules.len() > 4096 {
        return false;
    }
    let drawn = |x: f32| {
        rules.iter().any(|r| {
            r.w.abs() <= 1.5
                && (r.cx() - x).abs() <= 1.
                && r.y <= grid.bbox.y + 1.
                && r.bottom() >= grid.bbox.bottom() - 1.
        })
    };
    drawn(grid.bbox.right()) && sides.map(|c| c.rect.x).all(drawn)
}

fn split(ctx: &Ctx, cell: &TableCell, pair_info: Pair, start: u32) -> Option<[TableCell; 2]> {
    let words = pair(ctx, cell)?;
    let Pair { centers, cut } = pair_info;
    let span = centers[1] - centers[0];
    let edges = [cell.rect.x, cut, cell.rect.right()];
    for j in 0..2 {
        let rect = ctx.word(words[j]).bbox;
        if rect.x < edges[j]
            || rect.right() > edges[j + 1]
            || (rect.cx() - centers[j]).abs() > 0.30 * span
        {
            return None;
        }
    }
    Some([0usize, 1].map(|j| TableCell {
        row: cell.row,
        col: start + j as u32,
        rowspan: 1,
        colspan: 1,
        header: cell.row == 1,
        words: vec![words[j]],
        rect: Rect::from_edges(edges[j], cell.rect.y, edges[j + 1], cell.rect.bottom()),
    }))
}

pub(super) fn read(ctx: &Ctx, grid: &Grid, source: &TableNode) -> Option<TableNode> {
    if grid.ambiguous
        || grid.rows_only
        || grid.rows != 3
        || !(3..=32).contains(&grid.cols)
        || source.cols != grid.cols
        || source.cells.iter().any(|c| c.colspan != 1)
        || source.words().take(32_769).count() > 32_768
    {
        return None;
    }
    if source
        .cells
        .iter()
        .filter(|c| c.row == 1 && c.words.len() == 2)
        .take(2)
        .count()
        < 2
        || source.words().any(|id| {
            let w = ctx.word(id);
            w.hidden || w.rotated || w.leftward || w.quarter_turns != 0 || w.excluded.is_some()
        })
        || !enclosed(ctx, grid, source)
    {
        return None;
    }
    let mut table = source.clone();
    expand_data_bands(ctx, &mut table);
    if table.rows < 5 || table.confidence < source.confidence {
        return None;
    }
    let mut cols = vec![Vec::new(); table.cols as usize];
    for cell in &table.cells {
        cols[cell.col as usize].push(cell);
    }
    let stub: Vec<_> = cols[0].iter().copied().filter(|c| c.row >= 2).collect();
    // A third pair of values in the first column is not a row label.
    if group(ctx, &cols[0]).is_some()
        || stub.len() != table.rows as usize - 2
        || stub.iter().any(|c| c.words.is_empty() || c.words.len() > 5)
    {
        return None;
    }
    let mut output = Vec::new();
    let mut parents = BTreeSet::new();
    let mut names = None;
    let mut start = 0;
    for (index, col) in cols.iter().enumerate() {
        if index == 0 || col.iter().all(|c| c.words.is_empty()) {
            output.extend(col.iter().map(|cell| TableCell {
                col: start,
                header: cell.row < 2,
                ..(**cell).clone()
            }));
            start += 1;
            continue;
        }
        let (lanes, labels) = group(ctx, col)?;
        if names.replace(labels).is_some_and(|other| labels != other)
            || !parents.insert(ctx.word(col[0].words[0]).text.trim())
        {
            return None;
        }
        output.push(TableCell {
            col: start,
            colspan: 2,
            header: true,
            ..(*col[0]).clone()
        });
        for cell in &col[1..] {
            if cell.row >= 2 {
                let label = ctx.word(stub[cell.row as usize - 2].words[0]);
                let value = ctx.word(*cell.words.first()?);
                if (word_baseline(label) - word_baseline(value)).abs()
                    > 0.35 * label.size.max(value.size)
                {
                    return None;
                }
            }
            output.extend(split(ctx, cell, lanes, start)?);
        }
        start += 2;
    }
    if parents.len() < 2
        || !tracks::same_words(source, &output)
        || output.iter().any(|cell| {
            cell.words
                .iter()
                .any(|&id| !cell.rect.grow(0.75).contains_center(&ctx.word(id).bbox))
        })
    {
        return None;
    }
    output.sort_by_key(|c| (c.row, c.col));
    table.cells = output;
    table.cols = start;
    Some(table)
}
