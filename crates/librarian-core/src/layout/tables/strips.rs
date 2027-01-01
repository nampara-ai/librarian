//! The heading supplies column edges. The body uses painted rows instead of
//! vertical rules. A row can be a single rectangle or a run of adjacent
//! rectangles. Their interior joins need not coincide with column edges.
use super::{Grid, Rect, TableCell, TableNode, grouped, median, numeric_field};
use crate::layout::{Exclusion, Origin, PageInput, lattice, text::split_group};

const EDGE: f32 = 1.5;

fn rows(page: &PageInput, frame: Rect) -> Option<Vec<Rect>> {
    let mut fills: Vec<_> = page
        .fills
        .iter()
        .copied()
        .filter(|r| {
            r.finite()
                && r.h > 2.0 * EDGE
                && r.w > 0.
                && r.y >= frame.bottom() - EDGE
                && r.x >= frame.x - EDGE
                && r.right() <= frame.right() + EDGE
        })
        .collect();
    fills.sort_by(|a, b| a.x.total_cmp(&b.x));
    // A printer may tile the entire background with joins offset from
    // every heading. Only the outer border anchors a strip. Prove the
    // rest of its width below and still require independent numeric
    // alignment before assigning even one body cell.
    let mut rows: Vec<_> = fills
        .iter()
        .copied()
        .filter(|r| (r.x - frame.x).abs() <= EDGE)
        .collect();
    if !(5..=400).contains(&rows.len()) {
        return None;
    }
    rows.sort_by(|a, b| a.y.total_cmp(&b.y));
    if rows[0].y - frame.bottom() > 1.5 * rows[0].h
        || rows
            .windows(2)
            .any(|r| (r[0].bottom() - r[1].y).abs() > 0.35)
    {
        return None;
    }
    // Prove a continuous background across each record. Discard overlays
    // which start or stop inside a different record.
    for row in &rows {
        let mut edge = row.right();
        for r in &fills {
            if edge >= frame.right() - EDGE {
                break;
            }
            if r.x > edge + 0.5 {
                return None;
            }
            if (r.y - row.y).abs() <= 0.35 && (r.bottom() - row.bottom()).abs() <= 0.35 {
                edge = edge.max(r.right());
            }
        }
        if edge < frame.right() - EDGE {
            return None;
        }
    }
    Some(rows)
}

// A padded recognition box may protrude into the next column. Require one
// independent, undecodable native box at the same position and no contact
// with any other word. This establishes ownership only. Never trim either
// box or treat agreement on location as evidence for the digits.
fn padded(page: &PageInput, cell: &TableCell, index: usize, budget: &mut usize) -> bool {
    let w = &page.words[index];
    let r = cell.rect;
    let b = w.bbox;
    let over = b.right() - r.right();
    if cell.header
        || cell.col == 0
        || w.origin != Origin::Ocr
        || over <= 2.0
        || over > 0.1 * r.w
        || over > 0.6 * b.h
        || over > 0.25 * b.w
        || b.bottom() > r.bottom() + 2.0
        || *budget < page.words.len()
    {
        return false;
    }
    *budget -= page.words.len();
    let mut hits = page
        .words
        .iter()
        .enumerate()
        .filter(|(i, other)| *i != index && b.intersection_area(&other.bbox) > 0.);
    let Some((_, source)) = hits.next() else {
        return false;
    };
    let ink = source.bbox;
    let bounds = r.grow(1.);
    source.origin == Origin::Native
        && source.excluded == Some(Exclusion::Undecodable)
        && !source.rotated
        && !source.hidden
        && source.quarter_turns == 0
        && ink.finite()
        && ink.contains_center(&b)
        && ink.w > 0.
        && ink.h > 0.
        && (ink.w >= 0.55 * b.w
            || (ink.w >= 0.3 * b.w
                && w.text.len() <= 2
                && w.text.bytes().all(|v| v.is_ascii_digit())
                // Allow at most one extra character's width around a
                // narrow figure. Both layers must have the same length.
                && source.text.chars().count() == w.text.len()
                && b.w <= (w.text.len() + 1) as f32 * b.h))
        && ink.h >= 0.7 * b.h
        && bounds.contains_point(ink.x, ink.y)
        && bounds.contains_point(ink.right(), ink.bottom())
        && b.intersection_area(&ink) >= 0.85 * ink.area()
        && hits.next().is_none()
}

// A raised reference can precede a printed value. Do not join two
// independent measurements or let the reference vote on alignment.
fn value(page: &PageInput, cell: &TableCell) -> Option<Option<f32>> {
    let word = |i: u32| &page.words[i as usize];
    let id = match cell.words.as_slice() {
        [] => return Some(None),
        [id] => *id,
        [a, b] => {
            let (mark, main) = if word(*a).bbox.x < word(*b).bbox.x {
                (*a, *b)
            } else {
                (*b, *a)
            };
            let left = word(mark);
            let right = word(main);
            if split_group(page, mark, main) {
                return Some(None);
            }
            if left.bbox.h > 0.7 * right.bbox.h
                || left.bbox.cy() >= right.bbox.cy()
                || left.bbox.right() > right.bbox.x + 0.5
                || left.text.chars().count() > 2
                || !left
                    .text
                    .chars()
                    .all(|c| c.is_numeric() || matches!(c, '*' | '†' | '‡'))
            {
                return None;
            }
            main
        }
        _ => return None,
    };
    let w = word(id);
    if w.bbox.right() > cell.rect.right() + 2.0 {
        return Some(None);
    }
    Some((numeric_field(&w.text) && w.text.chars().any(char::is_numeric)).then_some(w.bbox.right()))
}

// Every column must independently agree with the proposed partition. A
// printed dash or a doubtful OCR fragment can occupy a cell but cannot
// establish it. Section labels do not count as populated records.
fn aligned(page: &PageInput, cells: &[TableCell], cols: usize) -> Option<()> {
    let word = |i: u32| &page.words[i as usize];
    let mut edges = vec![Vec::new(); cols - 1];
    let mut dense = 0;
    for row in cells.chunks_exact(cols) {
        if !row[0]
            .words
            .iter()
            .any(|&i| word(i).text.chars().any(char::is_alphabetic))
        {
            return None;
        }
        let mut figures = 0;
        for (cell, xs) in row[1..].iter().zip(&mut edges) {
            if let Some(right) = value(page, cell)? {
                xs.push(right);
                figures += 1;
            }
        }
        dense += usize::from(figures >= 2);
    }
    if dense * 2 < cells.len() / cols {
        return None;
    }
    for mut xs in edges {
        let edge = median(&mut xs);
        let close = xs
            .iter()
            .filter(|&&x| (x - edge).abs() <= EDGE * 1.5)
            .count();
        if close < 3 || 4 * close < 3 * xs.len() {
            return None;
        }
    }
    Some(())
}

fn records(page: &PageInput, grid: &Grid, available: &[bool]) -> Option<TableNode> {
    let word = |i: u32| &page.words[i as usize];
    if !(1..=3).contains(&grid.rows)
        || !(3..=32).contains(&grid.cols)
        || grid.rows_only
        || grid.ambiguous
        || !grid.bbox.finite()
        || !(5..=4000).contains(&page.fills.len())
    {
        return None;
    }
    // Preserve the physical header cells before dropping empty tracks or
    // splitting labels written on two lines. One legible cell is enough
    // when the other cells have unreadable native evidence.
    let mut table = TableNode {
        bbox: grid.bbox,
        cols: grid.cols,
        rows: grid.rows,
        ruled: true,
        modelled: false,
        confidence: 0.9,
        cells: grid
            .cells
            .iter()
            .map(|c| TableCell {
                row: c.row,
                col: c.col,
                rowspan: c.rowspan,
                colspan: c.colspan,
                header: true,
                rect: c.rect,
                words: Vec::new(),
            })
            .collect(),
    };
    let (xs, _) = grouped::tracks(&table)?;
    let bands = rows(page, grid.bbox)?;
    let cols = grid.cols as usize;
    table.bbox.h = bands.last()?.bottom() - table.bbox.y;
    if page
        .regions
        .iter()
        .flatten()
        .any(|r| r.bbox.intersection_area(&table.bbox) > 0. && (r.spelled() || r.tabular()))
    {
        return None;
    }
    let mut body = Vec::with_capacity(cols * bands.len());
    for (i, band) in bands.iter().enumerate() {
        for (j, pair) in xs.windows(2).enumerate() {
            body.push(TableCell {
                row: grid.rows + i as u32,
                col: j as u32,
                rowspan: 1,
                colspan: 1,
                header: false,
                words: Vec::new(),
                rect: Rect::from_edges(pair[0], band.y, pair[1], band.bottom()),
            });
        }
    }
    let mut uncertain = Vec::new();
    // Bound the total work of checking overlaps on dense or hostile pages.
    let mut comparisons = 2_000_000;
    for (i, w) in page.words.iter().enumerate() {
        let b = w.bbox;
        if !available[i] || !table.bbox.contains_center(&b) {
            continue;
        }
        if w.rotated || !b.finite() || b.w <= 0. || b.h <= 0. {
            return None;
        }
        let cell = if grid.bbox.contains_center(&b) {
            let mut hits = table
                .cells
                .iter_mut()
                .filter(|c| c.rect.contains_center(&b));
            let cell = hits.next()?;
            if hits.next().is_some() {
                return None;
            }
            cell
        } else {
            let row = bands.partition_point(|r| r.y <= b.cy()).checked_sub(1)?;
            let band = bands[row];
            if b.cy() >= band.bottom() || b.y < band.y - EDGE || b.bottom() > band.bottom() + EDGE {
                return None;
            }
            let j = xs.partition_point(|&x| x <= b.cx()).checked_sub(1)?;
            if j >= cols {
                return None;
            }
            let cell = body.get_mut(row * cols + j)?;
            // A single doubtful OCR box can cover a series of printed
            // placeholders. Keep it whole. It cannot supply any amount.
            if j > 0
                && w.origin == Origin::Ocr
                && w.confidence < 0.7
                && !w.text.chars().any(char::is_numeric)
                && b.w > cell.rect.w
            {
                let a = xs.partition_point(|&x| x <= b.x + EDGE).checked_sub(1)?;
                let end = xs.partition_point(|&x| x < b.right() - EDGE);
                if a == 0 || end > cols || end <= a + 1 {
                    return None;
                }
                uncertain.push((row * cols + a, row * cols + end, i as u32));
                continue;
            }
            cell
        };
        let bounds = cell.rect.grow(2.0);
        if !bounds.contains_point(b.x, b.y) {
            return None;
        }
        if !bounds.contains_point(b.right(), b.bottom()) {
            if !padded(page, cell, i, &mut comparisons) {
                return None;
            }
            table.confidence = 0.55;
        }
        cell.words.push(i as u32);
    }
    if !table
        .words()
        .any(|id| word(id).text.chars().any(char::is_alphabetic))
    {
        return None;
    }
    if table.cells.iter().any(|c| c.words.is_empty()) {
        let excluded: Vec<_> = page
            .words
            .iter()
            .filter(|w| w.excluded == Some(Exclusion::Undecodable))
            .collect();
        if table.cells.iter().any(|c| {
            c.words.is_empty() && !excluded.iter().any(|w| c.rect.contains_center(&w.bbox))
        }) {
            return None;
        }
        table.confidence = 0.55;
    }
    aligned(page, &body, cols)?;
    for (a, b, id) in uncertain {
        let span = body.get_mut(a..b)?;
        if span.iter().any(|c| !c.words.is_empty() || c.colspan != 1) {
            return None;
        }
        let right = span.last()?.rect.right();
        span[0].rect.w = right - span[0].rect.x;
        span[0].colspan = span.len() as u32;
        span[0].words.push(id);
        for c in &mut span[1..] {
            c.colspan = 0;
        }
        table.confidence = 0.55;
    }
    table
        .cells
        .extend(body.into_iter().filter(|c| c.colspan > 0));
    table.rows += bands.len() as u32;
    table.ruled = false;
    Some(table)
}

/// Select the same table before and after a local optical pass. Short
/// rulings may frame subtotals, but a second independent grid vetoes it.
pub(in crate::layout) fn read(
    page: &PageInput,
    grids: &[Grid],
    available: &[bool],
) -> Option<TableNode> {
    if grids.len() > 32 {
        return None;
    }
    let grid = grids.iter().min_by(|a, b| a.bbox.y.total_cmp(&b.bbox.y))?;
    let table = records(page, grid, available)?;
    grids
        .iter()
        .all(|g| {
            std::ptr::eq(g, grid)
                || (g.bbox.y >= grid.bbox.bottom()
                    && g.bbox.x > table.bbox.x
                    && g.bbox.right() <= table.bbox.right() + 2.5
                    && g.bbox.bottom() <= table.bbox.bottom() + 2.5)
        })
        .then_some(table)
}

/// A failed native mapping puts ink inside a ruled heading that the
/// optical reader missed. Only suggest empty cells of a measured table.
/// Never request a value, an occupied cell or a conjectural boundary.
pub fn unread_header_cells(page: &PageInput) -> Vec<Rect> {
    if !(5..=4000).contains(&page.fills.len())
        || !(5..=4000).contains(&page.rules.len())
        || page.words.len() > 20000
        || !page
            .words
            .iter()
            .any(|w| w.excluded == Some(Exclusion::Undecodable))
    {
        return Vec::new();
    }
    let available: Vec<_> = page.words.iter().map(|w| w.excluded.is_none()).collect();
    let grids = lattice::grids(page, &[]);
    let Some(table) = read(page, &grids, &available) else {
        return Vec::new();
    };
    let bounded = lattice::drawn_frame(&page.rules);
    table
        .cells
        .iter()
        .filter(|cell| cell.header && cell.words.is_empty())
        .map(|cell| cell.rect)
        .filter(|r| {
            bounded(*r)
                && !page.words.iter().any(|w| {
                    w.bbox.intersection_area(r) > 0.
                        && (w.excluded != Some(Exclusion::Undecodable)
                            || w.rotated
                            || !r.contains_center(&w.bbox))
                })
        })
        .take(4)
        .collect()
}
