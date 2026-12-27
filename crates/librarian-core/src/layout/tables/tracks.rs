//! Some tables draw column dividers for only the middle of the body.
//! A regular series can confirm that those same dividers continue through
//! the last tier of headings and through records above and below the lines.
use super::super::text::word_baseline;
use super::{Ctx, Line, Rect, TableCell, TableNode, lines_from, median, series};

struct Band {
    line: Line,
    slots: Vec<Vec<u32>>,
}

fn place(ctx: &Ctx, line: Line, edges: &[f32]) -> Option<Band> {
    let mut slots = vec![vec![]; edges.len() - 1];
    for &id in &line.words {
        let x = ctx.word(id).bbox.cx();
        let col = edges.partition_point(|e| *e <= x).checked_sub(1)?;
        slots.get_mut(col)?.push(id);
    }
    Some(Band { line, slots })
}

// At least three repeated numbers establish each track. A missing number
// leaves a hole at its original position and never shifts the rest left.
fn measures(ctx: &Ctx, bands: &[Band], edges: &[f32], em: f32) -> Option<(usize, Vec<f32>)> {
    let cols = edges.len() - 1;
    let mut samples = vec![Vec::new(); cols];
    for band in bands {
        for (j, slot) in band.slots.iter().enumerate().skip(1) {
            if let [id] = slot.as_slice() {
                let word = ctx.word(*id);
                if series::field(&word.text)
                    && word.text.chars().any(char::is_numeric)
                    && word.bbox.x >= edges[j]
                    && word.bbox.right() <= edges[j + 1]
                {
                    samples[j].push(word.bbox.right());
                }
            }
        }
    }
    let min = (samples.iter().map(Vec::len).max()? * 2).div_ceil(3).max(3);
    let start = samples.iter().rposition(|v| v.len() < min)? + 1;
    if cols - start < 4 {
        return None;
    }
    let mut ends = vec![0.0; cols];
    for j in start..cols {
        ends[j] = median(&mut samples[j]);
    }
    let mut full = 0;
    for band in bands {
        // Do not cut a name across two label columns. A secondary stub
        // needs its own numeric code, separated from the label by a gutter.
        for (j, slot) in band.slots[..start].iter().enumerate() {
            for &id in slot {
                let word = ctx.word(id);
                if word.bbox.x < edges[j]
                    || word.bbox.right() > edges[j + 1]
                    || (j > 0
                        && (slot.len() != 1
                            || !word.text.chars().any(char::is_numeric)
                            || !word
                                .text
                                .chars()
                                .all(|c| c.is_numeric() || matches!(c, ',' | '.' | '-' | '–'))))
                {
                    return None;
                }
            }
        }
        let mut count = 0;
        for (j, slot) in band.slots.iter().enumerate().skip(start) {
            if slot.is_empty() {
                continue;
            }
            let [id] = slot.as_slice() else { return None };
            let w = ctx.word(*id);
            if !series::field(&w.text)
                || w.bbox.x < edges[j]
                || w.bbox.right() > edges[j + 1]
                || (w.bbox.right() - ends[j]).abs() > 0.22 * em
            {
                return None;
            }
            count += 1;
        }
        if count > 0 && (count * 2 < cols - start || band.slots[0].is_empty()) {
            return None;
        }
        full += usize::from(count == cols - start);
    }
    (full >= 3).then_some((start, ends))
}

// Project a cut through a bottom-tier heading only if each label occupies
// exactly one slot and its right edge agrees with the body. A phrase, date
// range or parent heading can still span several columns.
pub(super) fn heading(
    ctx: &Ctx,
    cell: &TableCell,
    edges: &[f32],
    ends: &[f32],
    em: f32,
) -> Option<Vec<TableCell>> {
    if cell.colspan < 2 || cell.words.len() != cell.colspan as usize {
        return None;
    }
    let line = Line::build(ctx, cell.words.clone());
    let mut split = Vec::new();
    for (i, id) in line.words.into_iter().enumerate() {
        let w = ctx.word(id);
        let j = cell.col as usize + i;
        if w.bbox.x < edges[j]
            || w.bbox.right() > edges[j + 1]
            || (w.bbox.right() - ends[j]).abs() > 0.25 * em
            || (word_baseline(w) - line.baseline).abs() > 0.22 * em
        {
            return None;
        }
        split.push(TableCell {
            row: cell.row,
            col: j as u32,
            rowspan: 1,
            colspan: 1,
            header: true,
            words: vec![id],
            rect: Rect::from_edges(edges[j], cell.rect.y, edges[j + 1], cell.rect.bottom()),
        });
    }
    Some(split)
}

// Wrapped item labels have a short hanging indent and resume mid-sentence.
// Keep independent lines as their own rows, including a completely blank set
// of measurements. Do not attach a heading merely because it precedes data.
fn continued(ctx: &Ctx, a: &Band, b: &Band, after: Option<&Band>, end: f32, em: f32) -> bool {
    let (Some(&first), Some(&next)) = (a.slots[0].first(), b.slots[0].first()) else {
        return false;
    };
    let left = ctx.word(first);
    let right = ctx.word(next);
    a.slots[1..].iter().all(Vec::is_empty)
        && b.line.baseline - a.line.baseline <= 1.45 * em
        && (0.3 * em..=1.6 * em).contains(&(right.bbox.x - left.bbox.x))
        && left.font == right.font
        && ctx.font(first).is_some()
        && right.text.starts_with(char::is_lowercase)
        && a.line.words.len() >= 2
        && a.line.bbox.w >= (end-left.bbox.x)*0.55
        && a.line.bbox.w >= em*8.0
        // A parent followed by siblings is independent, even if its
        // first child starts with a lowercase word.
        && after.is_none_or(|line|(line.line.bbox.x-right.bbox.x).abs()>0.25*em)
}

pub(super) fn same_words(table: &TableNode, cells: &[TableCell]) -> bool {
    let mut source: Vec<_> = table.words().collect();
    let mut output: Vec<_> = cells.iter().flat_map(|c| c.words.iter().copied()).collect();
    source.sort_unstable();
    output.sort_unstable();
    source == output && !output.windows(2).any(|pair| pair[0] == pair[1])
}

// After a failed split, look for two distinct tracks that still meet
// heading's horizontal criteria, even on different baselines.
fn multiple_tracks(ctx: &Ctx, head: &TableCell, edges: &[f32], ends: &[f32], em: f32) -> bool {
    if head.colspan < 2 || head.words.len() < 2 {
        return false;
    }
    (head.col as usize..ends.len())
        .take(head.colspan as usize)
        .filter(|&j| {
            head.words.iter().any(|&id| {
                let w = ctx.word(id);
                w.bbox.x >= edges[j]
                    && w.bbox.right() <= edges[j + 1]
                    && (w.bbox.right() - ends[j]).abs() <= 0.25 * em
            })
        })
        .nth(1)
        .is_some()
}

// Preserve the original heading groups. Restore only the dividers proved
// by both a run of independent data and an aligned tier of leaf headings.
pub(super) fn read(ctx: &Ctx, table: &TableNode) -> Option<TableNode> {
    let cols = table.cols as usize;
    if !(5..=96).contains(&cols)
        || !table
            .cells
            .iter()
            .any(|c| c.colspan > 1 && c.words.len() >= 2)
    {
        return None;
    }
    let bounds = table.bbox;
    let split = ctx
        .page
        .rules
        .iter()
        .filter(|r| {
            r.cy() > bounds.y + 2.5
                && r.cy() < bounds.bottom() - 2.5
                && r.overlap_x(&bounds) >= bounds.w * 0.97
                && r.h <= 2.5
        })
        .map(|r| r.cy())
        .min_by(f32::total_cmp)?;
    let rows = table
        .cells
        .iter()
        .filter(|c| c.rect.y < split - 0.75)
        .map(|c| c.row + 1)
        .max()?;
    if rows > 8 || rows >= table.rows {
        return None;
    }
    let mut cuts = vec![None::<f32>; cols];
    let mut body = Vec::new();
    let mut merged = false;
    for cell in &table.cells {
        let x = cuts.get_mut(cell.col as usize)?;
        if (cell.rect.x - *x.get_or_insert(cell.rect.x)).abs() > 0.75
            || (cell.row < rows && cell.row + cell.rowspan > rows)
        {
            return None;
        }
        for &id in &cell.words {
            let w = ctx.word(id);
            if (w.bbox.cy() < split) != (cell.row < rows) || w.ocr_typography() || w.rotated {
                return None;
            }
        }
        if cell.row >= rows {
            merged |= cell.colspan >= 2
                && cell.col > 0
                && cell.words.len() >= 2
                && cell
                    .words
                    .iter()
                    .all(|&id| series::field(&ctx.word(id).text));
            body.extend_from_slice(&cell.words);
        }
    }
    if !merged || body.len() > 32_000 {
        return None;
    }
    let mut edges = cuts.into_iter().collect::<Option<Vec<_>>>()?;
    edges.push(bounds.right());
    let lines = lines_from(ctx, &body);
    if lines.len() < 3 || lines.len() * cols > 32_768 {
        return None;
    }
    let em = median(&mut lines.iter().map(|l| l.size).collect::<Vec<_>>());
    if em < 1. || edges.windows(2).any(|p| p[1] - p[0] < 1.5 * em) {
        return None;
    }
    let bands = lines
        .into_iter()
        .map(|line| place(ctx, line, &edges))
        .collect::<Option<Vec<_>>>()?;
    let (start, ends) = measures(ctx, &bands, &edges, em)?;
    let mut cells = Vec::new();
    let mut divided = false;
    let mut labels = false;
    for head in table.cells.iter().filter(|c| c.row < rows) {
        let leaf = head.row + 1 == rows && head.col as usize >= start;
        // A full-width rule below the first record is not evidence
        // that the figures in that record are column names.
        if leaf
            && head
                .words
                .iter()
                .any(|&id| ctx.word(id).text.chars().any(char::is_alphabetic))
        {
            labels = true;
        }
        if leaf && let Some(split) = heading(ctx, head, &edges, &ends, em) {
            cells.extend(split);
            divided = true;
        } else if leaf && multiple_tracks(ctx, head, &edges, &ends, em) {
            // A split elsewhere cannot establish a shared label here.
            return None;
        } else {
            cells.push(TableCell {
                header: true,
                ..head.clone()
            });
        }
    }
    if !divided || !labels {
        return None;
    }
    let mut row = rows;
    let mut top = split;
    let mut bands = bands.into_iter();
    while let Some(mut band) = bands.next() {
        if let [next, rest @ ..] = bands.as_slice()
            && continued(ctx, &band, next, rest.first(), edges[1], em)
        {
            let mut wrapped = bands.next()?;
            band.slots[0].append(&mut wrapped.slots[0]);
            wrapped.slots[0] = std::mem::take(&mut band.slots[0]);
            band = wrapped;
        }
        let bottom = bands.as_slice().first().map_or(bounds.bottom(), |next| {
            (band.line.bbox.bottom() + next.line.bbox.y) * 0.5
        });
        if bottom <= top {
            return None;
        }
        for (j, words) in band.slots.into_iter().enumerate() {
            cells.push(TableCell {
                row,
                col: j as u32,
                rowspan: 1,
                colspan: 1,
                header: false,
                words,
                rect: Rect::from_edges(edges[j], top, edges[j + 1], bottom),
            });
        }
        top = bottom;
        row += 1;
    }
    if !same_words(table, &cells) {
        return None;
    }
    Some(TableNode {
        bbox: bounds,
        rows: row,
        cols: table.cols,
        cells,
        ruled: true,
        modelled: table.modelled,
        confidence: table.confidence,
    })
}
