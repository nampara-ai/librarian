//! Some schedules shade an unused span by filling individual future columns.
//! Preserve one blank when the header paints it as a unit, no rule crosses
//! it and no row assigns an independent value to any of its subdivisions.
use super::{Ctx, TableCell, TableNode};

fn supported(ctx: &Ctx, table: &TableNode, header: &TableCell) -> bool {
    let lo = header.col;
    let hi = lo + header.colspan;
    let gap = header.rect;
    let reaches = |cell: &TableCell| cell.col + cell.colspan;
    if !gap.finite()
        || gap.w < 8.
        || gap.h < 2.
        || hi >= table.cols
        || !table
            .cells
            .iter()
            .any(|c| c.row < header.row && c.col < lo && reaches(c) == hi && !c.words.is_empty())
        || !ctx.page.fills.iter().any(|r| {
            (r.x - gap.x).abs() < 1.
                && (r.y - gap.y).abs() < 1.
                && (r.right() - gap.right()).abs() < 1.
                && (r.bottom() - gap.bottom()).abs() < 1.
        })
        || ctx.page.rules.iter().any(|r| {
            r.h > 1.
                && r.w <= 2.
                && r.x > gap.x + 1.
                && r.x < gap.right() - 1.
                && r.y < table.bbox.bottom()
                && r.bottom() > gap.y
        })
    {
        return false;
    }

    let mut rows = 0;
    let mut repeated = 0;
    for row in table.cells.chunk_by(|a, b| a.row == b.row) {
        let mut inside = row.iter().filter(|c| c.col < hi && reaches(c) > lo);
        let Some(first) = inside.next() else {
            return false;
        };
        if first.col > lo || first.rowspan != 1 {
            return false;
        }
        rows += 1;
        if first.row < header.row {
            if reaches(first) < hi || inside.next().is_some() {
                return false;
            }
            continue;
        }
        if reaches(first) > hi || (first.col == lo && !first.words.is_empty()) {
            return false;
        }
        if first.col < lo
            && first
                .words
                .iter()
                .any(|&i| ctx.word(i).bbox.right() > gap.x + 1.)
        {
            return false;
        }
        let mut edge = reaches(first);
        for cell in inside {
            if cell.col != edge || cell.rowspan != 1 || !cell.words.is_empty() {
                return false;
            }
            edge = reaches(cell);
        }
        if edge != hi {
            return false;
        }
        if first.col == lo
            && first.colspan == 1
            && row.iter().any(|c| reaches(c) == lo && !c.words.is_empty())
            && row.iter().any(|c| c.col == hi && !c.words.is_empty())
        {
            repeated += 1;
        }
    }
    rows == table.rows && repeated >= 2
}

pub(super) fn join(ctx: &Ctx, table: &mut TableNode) {
    if table.cols < 4
        || table.rows < 5
        || table.cells.len() > 16000
        || ctx.page.fills.len() > 12000
        || ctx.page.rules.len() > 12000
        || ctx.page.fills.is_empty()
    {
        return;
    }
    let mut possible = table
        .cells
        .iter()
        .filter(|c| (1..=3).contains(&c.row) && c.col > 0 && c.colspan > 1 && c.words.is_empty())
        .take(17);
    if possible.clone().count() > 16 {
        return;
    }
    let Some(gap) = possible.find(|c| supported(ctx, table, c)) else {
        return;
    };
    let (start, end, right) = (gap.col, gap.col + gap.colspan, gap.rect.right());
    let removed = end - start - 1;
    table.cells.retain(|c| c.col <= start || c.col >= end);
    for cell in &mut table.cells {
        if cell.col >= end {
            cell.col -= removed;
        } else if cell.col + cell.colspan > start {
            if cell.col + cell.colspan >= end {
                cell.colspan -= removed;
            } else {
                cell.colspan = start + 1 - cell.col;
                cell.rect.w = right - cell.rect.x;
            }
        }
    }
    table.cols -= removed;
}
