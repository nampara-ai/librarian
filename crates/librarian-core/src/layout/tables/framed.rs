use super::{Ctx, Grid, Line, TableCell, TableNode, lines_from, split_line};

pub(super) fn framed(ctx: &Ctx, grid: &Grid, inside: &[u32]) -> Option<TableNode> {
    let lines = lines_from(ctx, inside);
    if !(4..=90).contains(&lines.len())
        || lines.iter().map(|l| l.words.len()).sum::<usize>() != inside.len()
    {
        return None;
    }
    let rows: Vec<_> = lines.iter().map(|l| split_line(ctx, l, 0.75)).collect();
    let labels = &rows[0];
    if lines[0].bold
        && labels.len() == 2
        && labels[1].bbox.right() >= grid.bbox.right() - 2.0 * lines[0].size
        && rows[1..].iter().all(|r| {
            r.len() == 1
                && (r[0].bbox.x - labels[0].bbox.x).abs() < r[0].size
                && r[0].bbox.right() <= labels[1].bbox.x - r[0].size * 0.5
        })
    {
        let mut cells = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            for j in 0..2 {
                cells.push(slot(row.get(j), i, j, i == 0));
            }
        }
        return Some(TableNode {
            bbox: grid.bbox,
            rows: rows.len() as u32,
            cols: 2,
            cells,
            ruled: true,
            modelled: false,
            confidence: 0.55,
        });
    }
    let tracks = rows.last()?;
    let cols = tracks.len();
    if !(3..=64).contains(&cols) {
        return None;
    }
    let aligned = |l: &Line, r: &Line| {
        let a = l.bbox;
        let b = r.bbox;
        let d = (a.x - b.x)
            .abs()
            .min((a.cx() - b.cx()).abs())
            .min((a.right() - b.right()).abs());
        d <= l.size.max(r.size)
    };
    let start = rows
        .iter()
        .rposition(|r| r.len() != cols || r.iter().zip(tracks).any(|(l, r)| !aligned(l, r)))
        .map_or(0, |i| i + 1);
    if start + 2 > rows.len()
        || start > 5
        || !rows[start..].iter().any(|r| {
            r.iter()
                .filter(|l| l.text(ctx).chars().any(|c| c.is_numeric()))
                .count()
                * 2
                >= cols
        })
    {
        return None;
    }
    let stub = start > 1
        && rows[start - 1].len() == cols - 1
        && rows[start - 1]
            .iter()
            .zip(&tracks[1..])
            .all(|(a, b)| aligned(a, b));
    let head = if stub { start } else { start + 1 };
    if head + 2 > rows.len() {
        return None;
    }
    let mut cells = Vec::new();
    let mut stub_found = false;
    let left = usize::from(stub);
    let mut partitions = Vec::from_iter(std::iter::once(left..cols));
    for (i, row) in rows.iter().enumerate() {
        if i >= head - 1 {
            for (j, entry) in row.iter().enumerate() {
                cells.push(slot(
                    Some(entry),
                    i,
                    j + usize::from(row.len() != cols),
                    i < head,
                ));
            }
            continue;
        }
        let group = if stub && aligned(&row[0], &tracks[0]) {
            if stub_found {
                return None;
            }
            let mut label = slot(Some(&row[0]), 0, 0, true);
            label.rowspan = head as u32;
            cells.push(label);
            stub_found = true;
            &row[1..]
        } else {
            &row[..]
        };
        if group.is_empty() || group.len() < partitions.len() {
            return None;
        }
        let mut groups = Vec::new();
        let mut a = left;
        for (j, entry) in group.iter().enumerate() {
            let b = if j + 1 < group.len() {
                let x = (entry.bbox.right() + group[j + 1].bbox.x) * 0.5;
                tracks.partition_point(|t| t.bbox.cx() < x)
            } else {
                cols
            };
            if b <= a || !partitions.iter().any(|p| p.start <= a && p.end >= b) {
                return None;
            }
            let span = tracks[a].bbox.union(&tracks[b - 1].bbox);
            if (entry.bbox.cx() - span.cx()).abs() > entry.size.max(0.2 * span.w) {
                return None;
            }
            let mut cell = slot(Some(entry), i, a, true);
            cell.colspan = (b - a) as u32;
            cells.push(cell);
            groups.push(a..b);
            a = b;
        }
        partitions = groups;
    }
    if stub && !stub_found {
        return None;
    }
    cells.sort_by_key(|c| (c.row, c.col));
    Some(TableNode {
        bbox: grid.bbox,
        rows: rows.len() as u32,
        cols: cols as u32,
        cells,
        ruled: true,
        modelled: false,
        confidence: 0.8,
    })
}

fn slot(label: Option<&Line>, row: usize, col: usize, header: bool) -> TableCell {
    TableCell {
        row: row as u32,
        col: col as u32,
        rowspan: 1,
        colspan: 1,
        header,
        words: label.map(|l| l.words.clone()).unwrap_or_default(),
        rect: label.map(|l| l.bbox).unwrap_or_default(),
    }
}
