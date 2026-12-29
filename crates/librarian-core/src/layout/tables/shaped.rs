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

fn led(ctx: &Ctx, words: &[u32], place: &Rect, cells: &[TableCell]) -> Option<usize> {
    let dots = |id: &u32| {
        ctx.word(*id)
            .text
            .chars()
            .all(|c| matches!(c, '.' | '·' | '_'))
    };
    if !words.iter().all(dots) {
        return None;
    }
    let before = |id: &u32| {
        let spot = &ctx.word(*id).bbox;
        (spot.cx() < place.x && (spot.bottom() - place.bottom()).abs() < 0.5 * spot.h)
            .then_some(spot.right())
    };
    (0..cells.len())
        .filter_map(|cell| {
            let nearest = cells[cell]
                .words
                .iter()
                .filter_map(before)
                .max_by(f32::total_cmp)?;
            Some((nearest, cell))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, cell)| cell)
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
    snap_edges(&mut bands, &drawn_rows(ctx, &region.bbox));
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
        if spelled && let Some(home) = led(ctx, &piece.words, &piece.anchor, &cells) {
            cells[home].words.extend(piece.words);
            continue;
        }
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
        super::periods::separate(ctx, &mut table);
    }
    Some(table)
}

/// A table from the author's tags. Few authors mark the header cells, so the
/// header is read from the table when no leading row is marked.
pub(crate) fn declared(ctx: &Ctx, region: &ModelRegion, usable: &[bool]) -> Option<TableNode> {
    let mut table = from_shape(ctx, region, usable)?;
    if !table.cells.iter().any(|cell| cell.header) {
        settle_headers(ctx, &mut table);
    }
    Some(table)
}
