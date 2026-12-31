//! Printed side-by-side schedules may have identical row and column
//! labels yet receive different header grids. A larger, centered caption
//! belongs above the entire panel, outside the individual leaf labels.
use super::{Ctx, Rect, TableCell, TableNode, lines_from, split_line, union_all};

struct Top {
    rows: u32,
    title: Vec<u32>,
    labels: Vec<Vec<u32>>,
    keys: Vec<Vec<u32>>,
    tracks: Vec<Rect>,
    edge: f32,
    bounds: Rect,
}

fn inspect(ctx: &Ctx, t: &TableNode) -> Option<Top> {
    let rows = t.cells.iter().filter(|c| !c.header).map(|c| c.row).min()?;
    if !(1..=2).contains(&rows)
        || rows + 4 > t.rows
        || t.cells.iter().any(|c| {
            c.header != (c.row < rows)
                || c.rowspan != 1
                || c.col >= t.cols
                || c.row >= t.rows
                || (!c.header && c.colspan != 1)
        })
    {
        return None;
    }
    let ids = || {
        t.cells
            .iter()
            .filter(|c| c.header)
            .flat_map(|c| c.words.iter().copied())
    };
    let first = ids()
        .map(|j| ctx.word(j))
        .min_by(|v, w| v.bbox.cy().total_cmp(&w.bbox.cy()))?;
    let height = first.size;
    if !height.is_finite() || height <= 0. {
        return None;
    }
    let mut title = Vec::new();
    let mut labels = vec![Vec::new(); t.cols as usize];
    // Only a complete, ordered body can witness a missing title tier.
    // Counting labels alone cannot rule out two labels in the same row.
    let mut body = t.cells.iter().filter(|c| !c.header);
    let mut keys = Vec::new();
    let mut tracks: Vec<Rect> = Vec::new();
    for row in rows..t.rows {
        for col in 0..t.cols {
            let cell = body.next()?;
            let r = cell.rect;
            if (cell.row, cell.col) != (row, col) || !r.finite() || r.w <= 0. || r.h <= 0. {
                return None;
            }
            if col == 0 {
                keys.push(cell.words.clone());
            }
            if row == rows {
                if let Some(last) = tracks.last()
                    && (r.x - last.right()).abs() > 0.5
                {
                    return None;
                }
                tracks.push(r);
            }
        }
    }
    if body.next().is_some() {
        return None;
    }
    let mut bottom = f32::INFINITY;
    for c in &t.cells {
        if !c.header {
            continue;
        }
        for &j in &c.words {
            let w = ctx.word(j);
            if (w.bbox.cy() - first.bbox.cy()).abs() < 0.27 * height {
                if (w.size - height).abs() > 0.1 * height {
                    return None;
                }
                title.push(j);
            } else {
                if c.colspan != 1 || w.size > 0.91 * height {
                    return None;
                }
                bottom = bottom.min(w.bbox.y);
                labels[c.col as usize].push(j);
            }
        }
    }

    if keys.iter().any(Vec::is_empty)
        || labels.iter().any(Vec::is_empty)
        || title.is_empty()
        || title.len() > 16
        || !title
            .iter()
            .any(|j| ctx.word(*j).text.contains(char::is_alphabetic))
    {
        return None;
    }
    let lines = lines_from(ctx, &title);
    let [line] = lines.as_slice() else {
        return None;
    };
    if line.words != title || split_line(ctx, line, 0.78).len() != 1 {
        return None;
    }
    let bounds = union_all(title.iter().map(|j| ctx.word(*j).bbox));
    if bounds.w > 0.84 * t.bbox.w
        || (bounds.cx() - t.bbox.cx()).abs() > 0.10 * t.bbox.w
        || bottom - bounds.bottom() < 0.2 * height
    {
        return None;
    }
    Some(Top {
        rows,
        title,
        labels,
        keys,
        tracks,
        edge: (bottom + bounds.bottom()) / 2.,
        bounds,
    })
}

fn rebuild(ctx: &Ctx, t: &mut TableNode, top: Top) -> Option<()> {
    fn holds(r: Rect, ink: Rect) -> bool {
        let b = r.grow(0.5);
        r.finite()
            && r.w > 0.
            && r.h > 0.
            && ink.finite()
            && b.x <= ink.x
            && b.right() >= ink.right()
            && b.y <= ink.y
            && b.bottom() >= ink.bottom()
    }
    let caption = Rect::from_edges(t.bbox.x, t.bbox.y, t.bbox.right(), top.edge);
    if !holds(caption, top.bounds) {
        return None;
    }
    let mut cells = Vec::new();
    cells.push(TableCell {
        row: 0,
        col: 0,
        colspan: t.cols,
        rowspan: 1,
        header: true,
        words: top.title,
        rect: caption,
    });
    for (col, words) in top.labels.into_iter().enumerate() {
        let track = top.tracks[col];
        let rect = Rect::from_edges(track.x, top.edge, track.right(), track.y);
        if words.iter().any(|id| !holds(rect, ctx.word(*id).bbox)) {
            return None;
        }
        cells.push(TableCell {
            row: 1,
            col: col as u32,
            colspan: 1,
            rowspan: 1,
            header: true,
            words,
            rect,
        });
    }
    for mut cell in std::mem::take(&mut t.cells)
        .into_iter()
        .filter(|c| !c.header)
    {
        cell.row = cell.row - top.rows + 2;
        cells.push(cell);
    }
    t.cells = cells;
    t.rows = t.rows - top.rows + 2;
    Some(())
}

pub(in crate::layout) fn align(ctx: &Ctx, a: &mut TableNode, b: &mut TableNode) {
    if !a.modelled
        || !b.modelled
        || a.ruled
        || b.ruled
        || a.cols != b.cols
        || !(3..=32).contains(&a.cols)
        || a.cells.len().max(b.cells.len()) > 8192
        || a.bbox.right() > b.bbox.x + 0.04 * b.bbox.w
        || b.bbox.x - a.bbox.right() > 0.5 * b.bbox.w
        || (a.bbox.w - b.bbox.w).abs() > 0.13 * b.bbox.w
        || (a.bbox.y - b.bbox.y).abs() > 0.04 * b.bbox.h
    {
        return;
    }
    let (Some(l), Some(r)) = (inspect(ctx, a), inspect(ctx, b)) else {
        return;
    };
    let matches = |x: &[u32], y: &[u32]| {
        x.iter()
            .map(|i| &ctx.word(*i).text)
            .eq(y.iter().map(|i| &ctx.word(*i).text))
    };
    if l.rows == r.rows
        || l.keys.len() != r.keys.len()
        || (l.bounds.cy() - r.bounds.cy()).abs() > 0.4 * l.bounds.h
        || l.tracks.iter().zip(&r.tracks).any(|(x, y)| {
            let track = |v: &Rect, b: Rect| (v.cx() - b.x) / b.w;
            (track(x, a.bbox) - track(y, b.bbox)).abs() > 0.13
                || (x.y - y.y).abs() > 0.5 * x.h.min(y.h)
        })
        || l.keys.iter().zip(&r.keys).any(|(x, y)| {
            let a = ctx.word(x[0]).bbox;
            let b = ctx.word(y[0]).bbox;
            (a.cy() - b.cy()).abs() > 0.5 * a.h.min(b.h)
        })
        || matches(&l.title, &r.title)
        || !l
            .labels
            .iter()
            .zip(&r.labels)
            .chain(l.keys.iter().zip(&r.keys))
            .all(|(x, y)| matches(x, y))
    {
        return;
    }
    let (mut left, mut right) = (a.clone(), b.clone());
    if rebuild(ctx, &mut left, l).is_some() && rebuild(ctx, &mut right, r).is_some() {
        *a = left;
        *b = right;
    }
}
