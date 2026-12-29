//! Tabular records under a ruled title and a panel of key/value fields.
//! The first rule can be well above the table. Keep the panel as text
//! only if the lower band and multiple independent records agree.
use super::super::{
    Origin, RegionKind,
    geom::merge_intervals,
    lattice::Grid,
    text::{Line, lines_from},
};
use super::{Ctx, Rect, TableCell, TableNode, split_line};

pub(in crate::layout) struct Register {
    pub labels: Vec<Vec<u32>>,
    pub body: TableNode,
}

// Split only at visible gutters. The last heading baseline names each
// column. Stacked fragments must overlap a single column below.
fn lane(head: &[Line], r: Rect) -> Option<usize> {
    let mut hit = head
        .iter()
        .enumerate()
        .filter(|(_, h)| h.bbox.overlap_x(&r) > 0.);
    let (i, h) = hit.next()?;
    (hit.next().is_none() && h.bbox.overlap_x(&r) >= 0.4 * r.w.min(h.bbox.w)).then_some(i)
}

fn headings(ctx: &Ctx, lines: &[Line]) -> Option<Vec<Line>> {
    let (last, upper) = lines.split_last()?;
    if !(1..=4).contains(&upper.len()) {
        return None;
    }
    let mut head = split_line(ctx, last, 0.5);
    if !(5..=48).contains(&head.len()) {
        return None;
    }
    for line in upper.iter().rev() {
        let mut cursor = 0;
        for mut field in split_line(ctx, line, 0.5) {
            let col = lane(&head, field.bbox)?;
            if col < cursor {
                return None;
            }
            cursor = col + 1;
            let h = &mut head[col];
            h.bbox = h.bbox.union(&field.bbox);
            field.words.append(&mut h.words);
            h.words = field.words;
        }
    }
    Some(head)
}

// Fit dividers using dense records only. A comment may cross dividers
// on its own baseline but cannot move one or close a blank track.
fn cuts(head: &[Line], rows: &[Vec<Line>], body: Rect, em: f32) -> Option<Vec<f32>> {
    let mut spans: Vec<_> = head.iter().map(|h| h.bbox).collect();
    let mut hits = vec![0; head.len()];
    let mut records = 0;
    for row in rows {
        if row.len() * 4 < head.len() * 3 {
            continue;
        }
        let mut cursor = 0;
        for f in row {
            let i = lane(head, f.bbox)?;
            if i < cursor {
                return None;
            }
            cursor = i + 1;
            hits[i] += 1;
            spans[i] = spans[i].union(&f.bbox);
        }
        records += 1;
    }
    if records < 2 || hits.iter().filter(|&&n| n >= 2).count() * 4 < head.len() * 3 {
        return None;
    }
    let mut xs = vec![body.x];
    for pair in spans.windows(2) {
        let (x, y) = (pair[0].right(), pair[1].x);
        if y - x < 0.25 * em {
            return None;
        }
        xs.push((x + y) * 0.5)
    }
    xs.push(body.right());
    Some(xs)
}
fn cells(
    row: u32,
    fields: Vec<Line>,
    xs: &[f32],
    top: f32,
    bottom: f32,
    out: &mut Vec<TableCell>,
) -> Option<()> {
    if bottom <= top {
        return None;
    }
    let mut add = |col: usize, end: usize, words| {
        out.push(TableCell {
            row,
            col: col as u32,
            rowspan: 1,
            colspan: (end - col) as u32,
            words,
            header: row == 0,
            rect: Rect::from_edges(xs[col], top, xs[end], bottom),
        })
    };
    let mut cursor = 0;
    for f in fields {
        let start = xs.partition_point(|x| *x <= f.bbox.x).saturating_sub(1);
        let end = xs
            .partition_point(|x| *x < f.bbox.right())
            .min(xs.len() - 1);
        if start < cursor || start >= end || (row == 0 && (start != cursor || end != start + 1)) {
            return None;
        }
        for i in cursor..start {
            add(i, i + 1, Vec::new())
        }
        add(start, end, f.words);
        cursor = end;
    }
    for i in cursor..xs.len() - 1 {
        add(i, i + 1, Vec::new())
    }
    Some(())
}

fn table(ctx: &Ctx, bbox: Rect, edge: f32, ids: Vec<u32>) -> Option<TableNode> {
    let (top, below): (Vec<_>, Vec<_>) =
        ids.into_iter().partition(|&i| ctx.word(i).bbox.cy() < edge);
    let head = headings(ctx, &lines_from(ctx, &top))?;
    let lines = lines_from(ctx, &below);
    if !(2..=300).contains(&lines.len()) {
        return None;
    }
    let rows: Vec<_> = lines.iter().map(|l| split_line(ctx, l, 0.5)).collect();
    let xs = cuts(&head, &rows, bbox, lines.first()?.size)?;
    let cols = head.len() as u32;
    let mut grid = Vec::new();
    cells(0, head, &xs, bbox.y, edge, &mut grid)?;
    let mut y = edge;
    for (i, row) in rows.into_iter().enumerate() {
        let b = lines[i].bbox;
        let end = lines
            .get(i + 1)
            .map_or(bbox.bottom(), |next| (b.bottom() + next.bbox.y) * 0.5);
        cells(i as u32 + 1, row, &xs, y, end, &mut grid)?;
        y = end;
    }
    Some(TableNode {
        bbox,
        rows: lines.len() as u32 + 1,
        cols,
        cells: grid,
        modelled: false,
        ruled: false,
        confidence: 0.88,
    })
}

// A two-band grid above a deep table prediction can be a letterhead
// and column headings. The prediction supplies a boundary, never words.
pub(in crate::layout) fn read(ctx: &Ctx, grid: &Grid, available: &[bool]) -> Option<Register> {
    let [top, split, edge] = grid.row_edges[..] else {
        return None;
    };
    if !grid.rows_only || grid.ambiguous || edge <= split || split - top <= edge - split {
        return None;
    }
    let pred = ctx.page.regions.as_ref()?;
    let mut tables = pred.iter().filter(|r| r.tabular());
    let given = tables.next()?;
    let b = given.bbox;
    let g = grid.bbox;
    if given.table.is_some()
        || tables.next().is_some()
        || b.y >= split
        || b.overlap_x(&g) < 0.95 * b.w.max(g.w)
        || b.bottom() - edge < 2. * (edge - split)
    {
        return None;
    }
    let bbox = Rect::from_edges(g.x, split, g.right(), b.bottom());
    let panel = Rect::from_edges(g.x, top, g.right(), split);
    let mut keys = Vec::new();
    for r in pred {
        if r.bbox.intersection_area(&bbox) > 0.
            && (r.spelled()
                || matches!(
                    r.kind,
                    RegionKind::Picture | RegionKind::KeyValueRegion | RegionKind::Footnote
                ))
        {
            return None;
        }
        if r.kind == RegionKind::KeyValueRegion && panel.contains_center(&r.bbox) {
            keys.push(r.bbox)
        }
    }
    if !(2..=16).contains(&keys.len()) {
        return None;
    }
    keys.sort_by(|a, b| a.x.total_cmp(&b.x));
    if keys.windows(2).any(|w| w[0].right() >= w[1].x) {
        return None;
    }
    let mut entries = vec![vec![]; keys.len()];
    let mut titles = Vec::new();
    let mut ids = Vec::new();
    for (i, w) in ctx.page.words.iter().enumerate() {
        let id = i as u32;
        let r = w.bbox;
        if bbox.contains_center(&r) {
            if !available[i]
                || w.origin != Origin::Native
                || w.rotated
                || w.reread
                || w.hidden
                || w.excluded.is_some()
                || w.leftward
                || r.x < bbox.x
                || r.right() > bbox.right()
            {
                return None;
            }
            ids.push(id);
        } else if panel.contains_center(&r) && available[i] {
            if let Some(k) = keys.iter().position(|key| key.contains_center(&r)) {
                entries[k].push(id);
            } else if r.cy() < keys.iter().map(|k| k.y).fold(split, f32::min)
                || w.origin == Origin::Ocr
            {
                titles.push(id);
            } else {
                return None;
            }
        }
    }
    if entries.iter().any(|words| words.len() < 2) || titles.len() > 200 || ids.len() > 10000 {
        return None;
    }
    let groups = merge_intervals(
        titles
            .iter()
            .map(|&id| {
                let r = ctx.word(id).bbox;
                (r.x, r.right())
            })
            .collect(),
        ctx.stats.body,
    );
    let mut labels = vec![vec![]; groups.len()];
    for id in titles {
        let x = ctx.word(id).bbox.cx();
        labels[groups.iter().position(|&(a, b)| a <= x && x <= b)?].push(id);
    }
    // Separate lines of form fields can have the same margins and
    // type size. Joining them as prose can assign a value to the next label.
    let labels = labels
        .into_iter()
        .chain(entries)
        .flat_map(|v| lines_from(ctx, &v))
        .map(|line| line.words)
        .collect();
    let count = ids.len();
    let body = table(ctx, bbox, edge, ids)?;
    (body.words().count() == count).then_some(Register { labels, body })
}
