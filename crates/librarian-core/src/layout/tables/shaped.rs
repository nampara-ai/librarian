use super::refine::{
    drawn_rows, part_heading, pieces, release_title, settle_edges, settle_headers, snap_edges,
    split_columns, split_rows, unspan,
};
use super::{TableCell, TableNode, drop_empty_tracks};
use crate::layout::geom::median;
use crate::layout::text::Ctx;
use crate::layout::{ModelRegion, Rect, ShapeCell};

const REACH: f32 = 2.0;
const WHOLE: f32 = 0.6;

struct Axis {
    track: fn(&ShapeCell) -> (u32, u32),
    extent: fn(&Rect) -> (f32, f32),
}

const COLUMNS: Axis = Axis {
    track: |c| (c.col, c.colspan),
    extent: |r| (r.x, r.right()),
};
const ROWS: Axis = Axis {
    track: |c| (c.row, c.rowspan),
    extent: |r| (r.y, r.bottom()),
};

impl Axis {
    fn edges(&self, cells: &[ShapeCell], count: usize, low: f32, high: f32) -> Vec<f32> {
        let mut starts = vec![Vec::new(); count];
        let mut ends = vec![Vec::new(); count];
        for wanted_empty in [false, true] {
            for cell in cells.iter().filter(|c| c.empty == wanted_empty) {
                let (track, span) = (self.track)(cell);
                let track = track as usize;
                if span != 1 || track >= count || (wanted_empty && !starts[track].is_empty()) {
                    continue;
                }
                let (start, end) = (self.extent)(&cell.bbox);
                starts[track].push(start);
                ends[track].push(end);
            }
        }
        let typical = |values: &mut Vec<Vec<f32>>| -> Vec<Option<f32>> {
            values
                .iter_mut()
                .map(|v| (!v.is_empty()).then(|| median(v)))
                .collect()
        };
        let (starts, ends) = (typical(&mut starts), typical(&mut ends));
        let mut edges = vec![low];
        for track in 1..count {
            let before = ends[..track].iter().rev().find_map(|v| *v).unwrap_or(low);
            let after = starts[track..].iter().find_map(|v| *v).unwrap_or(high);
            let previous = edges[track - 1];
            edges.push(((before + after) / 2.0).clamp(previous, high.max(previous)));
        }
        edges.push(high);
        edges
    }
}

fn shared(edges: &[f32], from: f32, to: f32) -> impl Iterator<Item = (usize, f32)> + '_ {
    edges
        .windows(2)
        .enumerate()
        .map(move |(i, pair)| (i, to.min(pair[1]) - from.max(pair[0])))
        .filter(|(_, length)| *length > 0.0)
}

struct Frame<'a> {
    columns: &'a [f32],
    bands: &'a [f32],
    owner: &'a [Option<usize>],
}

impl Frame<'_> {
    fn home(&self, bbox: &Rect, cells: &[TableCell]) -> Option<(usize, f32)> {
        let width = self.columns.len() - 1;
        let mut shares: Vec<(usize, f32)> = Vec::new();
        for (row, height) in shared(self.bands, bbox.y, bbox.bottom()) {
            for (col, length) in shared(self.columns, bbox.x, bbox.right()) {
                let Some(cell) = self.owner[row * width + col] else {
                    continue;
                };
                match shares.iter_mut().find(|(c, _)| *c == cell) {
                    Some((_, area)) => *area += height * length,
                    None => shares.push((cell, height * length)),
                }
            }
        }
        shares
            .into_iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(cell, area)| (cell, area / bbox.area().max(f32::MIN_POSITIVE)))
            .or_else(|| {
                let distance = |cell: &TableCell| {
                    (cell.rect.cx() - bbox.cx()).hypot(cell.rect.cy() - bbox.cy())
                };
                (0..cells.len())
                    .min_by(|a, b| distance(&cells[*a]).total_cmp(&distance(&cells[*b])))
                    .map(|cell| (cell, 0.0))
            })
    }
}

// A common row edge can bisect a printed line. Letters with descenders
// then vote for the lower cell while the rest of the same phrase votes
// for the upper one. Check the independent boxes from this column before
// letting that vote separate a label.
fn divided_line(ctx: &Ctx, upper: &TableCell, lower: &TableCell) -> Option<Vec<u32>> {
    let base = |id: &&u32| ctx.word(**id).baseline;
    let end = upper
        .words
        .iter()
        .max_by(|a, b| base(a).total_cmp(&base(b)))?;
    let start = lower
        .words
        .iter()
        .min_by(|a, b| base(a).total_cmp(&base(b)))?;
    let first = ctx.word(*end);
    let em = first.size;
    let aligned = |id: &u32| (ctx.word(*id).baseline - first.baseline).abs() <= 0.08 * em;
    if !aligned(start) || first.baseline <= 0. || em <= 0. {
        return None;
    }
    physical_line(
        ctx,
        upper,
        first,
        upper
            .words
            .iter()
            .chain(&lower.words)
            .copied()
            .filter(aligned)
            .collect(),
    )
}

fn physical_line(
    ctx: &Ctx,
    upper: &TableCell,
    first: &crate::layout::Word,
    mut line: Vec<u32>,
) -> Option<Vec<u32>> {
    let em = first.size;
    if !first.baseline.is_finite() || first.baseline <= 0. || em <= 0. || !em.is_finite() {
        return None;
    }
    let rect = |id: &u32| ctx.word(*id).bbox;
    line.sort_by(|a, b| rect(a).x.total_cmp(&rect(b).x));
    if line.len() > 128
        || !line.windows(2).all(|w| {
            if w[0].checked_add(1) != Some(w[1]) {
                return false;
            }
            let gap = rect(&w[1]).x - rect(&w[0]).right();
            (-0.1 * em..=0.62 * em).contains(&gap)
        })
    {
        return None;
    }
    let mut letters = 0;
    for &id in &line {
        let w = ctx.word(id);
        if w.origin != crate::layout::Origin::Native
            || w.rotated
            || w.quarter_turns != 0
            || w.leftward
            || w.hidden
            || w.excluded.is_some()
            || !w.scripts.is_empty()
            || w.line != first.line
            || w.font != first.font
            || (w.size - em).abs() > 0.08 * em
            || w.bbox.x < upper.rect.x
            || w.bbox.right() > upper.rect.right()
        {
            return None;
        }
        letters += usize::from(w.text.contains(char::is_alphabetic));
    }
    (letters >= 2).then_some(line)
}

// A number can travel only as part of an intact linked text line.
// All words must share one tight annotation and cannot straddle links.
fn one_phrase(ctx: &Ctx, line: &[u32]) -> bool {
    let has_digits = line
        .iter()
        .any(|&id| ctx.word(id).text.contains(char::is_numeric));
    let mut covering = None;
    if ctx.page.links.len() > 1024 {
        return false;
    }
    for &id in line {
        let w = &ctx.word(id).bbox;
        let mut links = ctx
            .page
            .links
            .iter()
            .enumerate()
            .filter(|(_, l)| l.rect.contains_center(w));
        let hit = links.next();
        let key = hit.map(|p| p.0);
        if links.next().is_some() || *covering.get_or_insert(key) != key {
            return false;
        }
    }
    match covering.flatten() {
        Some(i) => {
            let link = &ctx.page.links[i];
            let first = ctx.word(line[0]);
            let last = ctx.word(line[line.len() - 1]);
            link.uri.as_ref().is_some_and(|u| !u.is_empty())
                && link.rect.h <= 1.5 * first.size
                && (first.bbox.x - link.rect.x).abs() <= 0.5 * first.size
                && (last.bbox.right() - link.rect.right()).abs() <= 0.5 * first.size
        }
        None => !has_digits,
    }
}

// The line must be wholly inside one detector box, with clear vertical
// separation from its neighbor. Competing explanations leave the seam.
fn line_above(ctx: &Ctx, line: &[u32], a: &ShapeCell, b: &ShapeCell) -> Option<bool> {
    if a.empty || b.empty || a.bbox.bottom() >= b.bbox.y {
        return None;
    }
    let fits = |own: &ShapeCell| {
        line.iter()
            .all(|&id| own.bbox.contains_center(&ctx.word(id).bbox))
    };
    match (fits(a), fits(b)) {
        (true, false) if line.iter().all(|&id| ctx.word(id).bbox.bottom() < b.bbox.y) => Some(true),
        (false, true) if line.iter().all(|&id| ctx.word(id).bbox.y > a.bbox.bottom()) => {
            Some(false)
        }
        _ => None,
    }
}

// Use the remaining ink in both records, including other columns, to
// find a common clear gap. No word outside the one phrase changes hands.
fn protect_pair(
    ctx: &Ctx,
    rows: &mut [TableCell],
    original: &[ShapeCell],
    rules: &[f32],
) -> Option<()> {
    let n = rows.len() / 2;
    let (a, b) = rows.split_at_mut(n);
    if a[0].row + 1 != b[0].row
        || [&*a, &*b].iter().any(|r| {
            r.iter().enumerate().any(|(j, c)| {
                c.row != r[0].row
                    || c.col as usize != j
                    || c.colspan != 1
                    || c.rowspan != 1
                    || c.header
            })
        })
    {
        return None;
    }
    let mut options = a
        .iter()
        .zip(&*b)
        .enumerate()
        .filter_map(|(i, (x, y))| divided_line(ctx, x, y).map(|line| (i, line)));
    let divided = options.next();
    let (j, line, whole) = if let Some((j, line)) = divided {
        if options.next().is_some() {
            return None;
        }
        (j, line, false)
    } else {
        let (j, tail) = super::paragraphs::linked_end(ctx, a, b)?;
        let start = ctx.word(*tail.first()?);
        (j, physical_line(ctx, &a[j], start, tail)?, true)
    };
    if !one_phrase(ctx, &line) {
        return None;
    }
    let above = line_above(ctx, &line, &original[j], &original[n + j])?;
    if whole
        && (!above
            || a[j]
                .words
                .iter()
                .any(|&id| !original[j].bbox.contains_center(&ctx.word(id).bbox)))
    {
        return None;
    }
    let edge = a[j].rect.bottom();
    let mut top = a[0].rect.y;
    let mut bottom = b[0].rect.bottom();
    let ids: std::collections::BTreeSet<_> = line.iter().copied().collect();
    // Neither record can lose its whole description, and each must
    // retain an independent word in its original detector box.
    if ids.len() != line.len()
        || [(j, &a[j]), (n + j, &b[j])].iter().any(|(k, c)| {
            !c.words.iter().any(|id| {
                !ids.contains(id) && original[*k].bbox.contains_center(&ctx.word(*id).bbox)
            })
        })
    {
        return None;
    }

    for (is_upper, row) in [(true, &*a), (false, &*b)] {
        let mut other = 0;
        for c in row {
            if c.col as usize != j && !c.words.is_empty() {
                other += 1;
            }
            for &id in &c.words {
                let rect = ctx.word(id).bbox;
                let upper = if ids.contains(&id) { above } else { is_upper };
                if upper {
                    top = top.max(rect.bottom());
                } else {
                    bottom = bottom.min(rect.y);
                }
            }
        }
        if other < 2 {
            return None;
        }
    }
    if top >= bottom {
        return None;
    }
    let cut = (top + bottom) * 0.5;
    let crosses = |y: f32| y >= edge.min(cut) - 0.5 && y <= edge.max(cut) + 0.5;
    let em = ctx.word(line[0]).size;
    if above != (cut > edge)
        || (cut - edge).abs() > em * 1.5
        || rules.iter().any(|&y| crosses(y))
        || ctx.page.fills.len() > 4000
        || ctx.page.fills.iter().any(|r| {
            r.h > 0.5 * em
                && r.right() > a[0].rect.x
                && r.x < a[n - 1].rect.right()
                && (crosses(r.y) || crosses(r.bottom()))
        })
    {
        return None;
    }
    // Only regroup the selected line. Concatenating the two old
    // cells would order these words by ink height instead of x.
    a[j].words.retain(|id| !ids.contains(id));
    b[j].words.retain(|id| !ids.contains(id));
    if above {
        a[j].words.extend(line);
    } else {
        b[j].words.splice(..0, line);
    }
    for c in a {
        c.rect.h = cut - c.rect.y;
    }
    for c in b {
        c.rect.h = c.rect.bottom() - cut;
        c.rect.y = cut;
    }
    Some(())
}

// Only compare two flat adjacent records, before any inference that
// changes their shape or numbering. Indexes still match the PDF model.
fn protect_lines(ctx: &Ctx, table: &mut TableNode, original: &[ShapeCell], rules: &[f32]) {
    let n = table.cols as usize;
    if n < 3 || table.rows < 3 || table.cells.len() != original.len() {
        return;
    }
    let mut start = 0;
    while start < table.cells.len() {
        let row = table.cells[start].row;
        let end = start
            + table.cells[start..]
                .iter()
                .take_while(|c| c.row == row)
                .count();
        if end - start == n && end + n <= table.cells.len() {
            protect_pair(
                ctx,
                &mut table.cells[start..end + n],
                &original[start..end + n],
                rules,
            );
        }
        start = end;
    }
}

pub(crate) fn from_shape(ctx: &Ctx, region: &ModelRegion, usable: &[bool]) -> Option<TableNode> {
    let shape = region.table.as_ref()?;
    let (rows, cols) = (shape.rows as usize, shape.cols as usize);
    let area = region.bbox.grow(REACH);
    let mut inside: Vec<u32> = (0..ctx.page.words.len() as u32)
        .filter(|id| usable[*id as usize] && area.contains_center(&ctx.word(*id).bbox))
        .collect();
    if inside.len() < 2 || rows * cols < 2 || shape.cells.is_empty() {
        return None;
    }
    let parts = pieces(ctx, &inside);
    let extents: Vec<(f32, f32)> = parts
        .iter()
        .filter(|p| {
            !shape.cells.iter().any(|c| {
                c.colspan > 1 && c.bbox.intersection_area(&p.anchor) > 0.3 * p.anchor.area()
            })
        })
        .map(|p| (p.anchor.x, p.anchor.right()))
        .collect();
    let mut columns = COLUMNS.edges(&shape.cells, cols, area.x, area.right());
    settle_edges(&mut columns, &extents);
    let mut bands = ROWS.edges(&shape.cells, rows, area.y, area.bottom());
    let rules = drawn_rows(ctx, &region.bbox);
    snap_edges(&mut bands, &rules);
    let mut free: Vec<bool> = vec![false; usable.len()];
    inside.iter().for_each(|&id| free[id as usize] = true);
    let mut owner = vec![None; rows * cols];
    let mut cells: Vec<TableCell> = Vec::with_capacity(shape.cells.len());
    for cell in &shape.cells {
        let (row, col) = (cell.row as usize, cell.col as usize);
        let (bottom, right) = (row + cell.rowspan as usize, col + cell.colspan as usize);
        if cell.rowspan == 0 || cell.colspan == 0 || bottom > rows || right > cols {
            return None;
        }
        for r in row..bottom {
            for c in col..right {
                owner[r * cols + c].get_or_insert(cells.len());
            }
        }
        let mut words = cell.words.clone();
        words.retain(|&id| free.get_mut(id as usize).is_some_and(std::mem::take));
        cells.push(TableCell {
            row: cell.row,
            col: cell.col,
            rowspan: cell.rowspan,
            colspan: cell.colspan,
            header: cell.header,
            words,
            rect: Rect::from_edges(columns[col], bands[row], columns[right], bands[bottom]),
        });
    }
    let frame = Frame {
        columns: &columns,
        bands: &bands,
        owner: &owner,
    };
    let spelled = region.spelled();
    let left = if spelled {
        inside.retain(|&id| free[id as usize]);
        pieces(ctx, &inside)
    } else {
        parts
    };
    for piece in left {
        let (home, share) = frame.home(&piece.anchor, &cells)?;
        if share >= WHOLE || piece.words.len() == 1 {
            cells[home].words.extend(piece.words);
            continue;
        }
        for id in piece.words {
            let (home, _) = frame.home(&ctx.word(id).bbox, &cells)?;
            cells[home].words.push(id);
        }
    }
    if cells.iter().filter(|c| !c.words.is_empty()).count() < 2 {
        return None;
    }
    let mut table = TableNode {
        bbox: region.bbox,
        rows: shape.rows,
        cols: shape.cols,
        cells,
        ruled: false,
        modelled: true,
        confidence: region.score.clamp(0.0, 0.95),
    };
    if !spelled {
        protect_lines(ctx, &mut table, &shape.cells, &rules);
    }
    release_title(ctx, &mut table);
    unspan(ctx, &mut table, &columns);
    if !spelled {
        split_rows(ctx, &mut table);
        part_heading(ctx, &mut table);
    }
    split_columns(ctx, &mut table);
    if !spelled {
        super::refine::isolate_schedule(ctx, &mut table);
    }
    drop_empty_tracks(&mut table);
    if !spelled {
        settle_headers(ctx, &mut table);
        super::group_divider::separate(ctx, &mut table);
        super::paragraphs::settle(ctx, &mut table, &rules);
        super::periods::separate(ctx, &mut table);
        super::paired_labels::grouped(ctx, &mut table);
        super::tiers::separate(ctx, &mut table);
    }
    Some(table)
}
