//! Some reports draw a single tall result beside a list of line items.
//! Exporters restart each side at every line, and the upper and lower
//! borders at the result's letter annotation. Those seams alone can make
//! one result appear to be two columns and many independent records.
use super::super::{
    Origin,
    lattice::{GridCell, closed_cells, painted},
};
use super::{Ctx, TableCell, TableNode, refine::columns_of};

fn number(text: &str) -> bool {
    text.bytes().any(|b| b.is_ascii_digit())
        && text
            .chars()
            .all(|ch| ch.is_ascii_digit() || matches!(ch, '.' | ',' | '+' | '-' | '−' | '%'))
}

fn annotated(ctx: &Ctx, left: &TableCell, right: &TableCell) -> bool {
    let ([v], [m]) = (left.words.as_slice(), right.words.as_slice()) else {
        return false;
    };
    let (value, mark) = (ctx.word(*v), ctx.word(*m));
    !left.header
        && !right.header
        && left.row == right.row
        && left.col + 1 == right.col
        && left.colspan == 1
        && right.colspan == 1
        && number(&value.text)
        && (1..=4).contains(&mark.text.len())
        && mark.text.bytes().all(|b| b.is_ascii_lowercase())
        && value.bbox.right() <= mark.bbox.x
        && mark.bbox.x - value.bbox.right() <= 3.0 * value.size
        && (value.bbox.cy() - mark.bbox.cy()).abs() <= 0.5 * value.size
}

// The supporting column heading must cross the apparent split. Within
// each frame only the first line bears a value. A value anywhere below
// disqualifies the span, even if it looks like a duplicate.
fn result(ctx: &Ctx, rows: &[&[TableCell]], frame: &GridCell) -> bool {
    if frame.rowspan < 2 || frame.colspan != 2 || frame.col == 0 {
        return false;
    }
    let start = frame.row as usize;
    let end = start + frame.rowspan as usize;
    let col = frame.col;
    let pair = |row: &[TableCell]| row.partition_point(|c| c.col < col);
    let cells = rows[start];
    let i = pair(cells);
    if i + 1 >= cells.len() || cells[i].col != col || !annotated(ctx, &cells[i], &cells[i + 1]) {
        return false;
    }
    let under = rows[start + 1..end].iter().all(|row| {
        let i = pair(row);
        row.get(i..i + 2).is_some_and(|p| {
            p[0].col == col
                && p[1].col == col + 1
                && p.iter()
                    .all(|c| !c.header && c.colspan == 1 && c.words.is_empty())
        })
    });
    under
        && rows[..start.min(6)].iter().any(|row| {
            row.iter().any(|c| {
                c.col == col
                    && c.colspan == 2
                    && !c.words.is_empty()
                    && (c.header
                        || painted(
                            &ctx.page.fills,
                            c.rect.x,
                            c.rect.right(),
                            c.rect.y,
                            c.rect.bottom(),
                        ))
            })
        })
}

// Letter annotations are a repeated alphabet of single letters, sometimes
// combined in ascending order. A column of units, initials or stock codes
// is insufficient to establish that convention.
fn letter_series(ctx: &Ctx, rows: &[&[TableCell]], records: &[&GridCell]) -> bool {
    let mut singles = 0u32;
    let mut used = 0u32;
    for f in records {
        let row = rows[f.row as usize];
        let at = row.partition_point(|c| c.col <= f.col);
        let s = ctx.word(row[at].words[0]).text.as_bytes();
        if s.windows(2).any(|p| p[0] >= p[1]) {
            return false;
        }
        for &b in s {
            used |= 1 << (b - b'a');
        }
        if s.len() == 1 {
            singles |= 1 << (s[0] - b'a');
        }
    }
    singles.count_ones() >= 2 && singles == used
}

// The stub to the left may list several lines of quantities belonging
// to the same result. A shared identifier must occur only at the top
// of every group. A unit must occur beside its number on every line.
fn descriptions(
    ctx: &Ctx,
    rows: &[&[TableCell]],
    frames: &[GridCell],
    records: &[&GridCell],
    remove: &mut [bool],
) -> Vec<GridCell> {
    let mut parts = Vec::new();
    let start = records[0].col;
    let groups = records.iter().filter(|f| f.col == start);
    if start < 3
        || !groups.clone().all(|g| {
            frames.iter().any(|f| {
                f.row == g.row && f.rowspan == g.rowspan && f.col == 0 && f.colspan == start
            })
        })
    {
        return parts;
    }
    let lines = groups.clone().flat_map(|f| f.row..f.row + f.rowspan);
    if !lines.clone().all(|r| {
        let row = rows[r as usize];
        row.len() >= start as usize
            && row[..start as usize].iter().enumerate().all(|(i, c)| {
                c.col == i as u32 && c.colspan == 1 && (i == 0 || !c.words.is_empty())
            })
    }) {
        return parts;
    }
    let mut seen = std::collections::BTreeSet::new();
    if groups.clone().all(|g| {
        let [id] = rows[g.row as usize][0].words.as_slice() else {
            return false;
        };
        let number = ctx.word(*id).text.as_str();
        !number.is_empty()
            && number.bytes().all(|b| b.is_ascii_digit())
            && seen.insert(number)
            && (g.row + 1..g.row + g.rowspan).all(|r| rows[r as usize][0].words.is_empty())
    }) {
        for g in groups {
            let top = &rows[g.row as usize][0];
            let last = &rows[(g.row + g.rowspan - 1) as usize][0];
            parts.push(GridCell {
                row: g.row,
                col: 0,
                rowspan: g.rowspan,
                colspan: 1,
                rect: top.rect.union(&last.rect),
            });
        }
    }
    for col in 1..start as usize - 1 {
        let valid = lines.clone().all(|r| {
            let row = rows[r as usize];
            let [id] = row[col].words.as_slice() else {
                return false;
            };
            let amount = ctx.word(*id);
            let mut ratio = false;
            number(&amount.text)
                && row[col + 1].words.len() <= 3
                && row[col + 1].words.iter().all(|id| {
                    let w = ctx.word(*id);
                    ratio |= w.text.contains(['/', '%']);
                    w.text.len() <= 8
                        && w.text
                            .chars()
                            .all(|c| c.is_alphabetic() || matches!(c, '/' | '%' | '²' | '³'))
                        && (w.bbox.cy() - amount.bbox.cy()).abs() <= 0.5 * amount.size
                })
                && ratio
        });
        if !valid {
            continue;
        }
        // A second heading or separate printed frame vetoes the pairing.
        let mut titles = rows[..records[0].row as usize].iter().filter(|row| {
            row.iter().any(|c| c.col == col as u32 && c.colspan == 1)
                && row.iter().any(|c| c.col >= start && !c.words.is_empty())
        });
        let Some(header) = titles.next() else {
            continue;
        };
        if titles.next().is_some()
            || !frames.iter().any(|f| {
                f.row == header[0].row && f.rowspan == 1 && f.col == 0 && f.colspan == start
            })
        {
            continue;
        }
        let Some(heading) = header.get(col..col + 2) else {
            continue;
        };
        if heading[0].col != col as u32
            || heading[1].col != col as u32 + 1
            || heading[1].colspan != 1
            || heading[0].words.is_empty() == heading[1].words.is_empty()
        {
            continue;
        }
        remove[col + 1] = true;
        for r in lines.clone().chain(std::iter::once(header[0].row)) {
            let row = rows[r as usize];
            parts.push(GridCell {
                row: r,
                col: col as u32,
                rowspan: 1,
                colspan: 2,
                rect: row[col].rect.union(&row[col + 1].rect),
            });
        }
    }
    parts
}

// A complete shaded banner can introduce several rows of column
// headings. Stop before the first full-width section caption. Require
// both a leaf label for each result track and a label for the stub.
fn headings(
    ctx: &Ctx,
    original: &[&[TableCell]],
    records: &[&GridCell],
    cells: &mut [TableCell],
    width: u32,
) {
    let limit = records[0].row;
    let count = records.iter().take_while(|f| f.row == limit).count() as u32;
    if !(2..=7).contains(&limit)
        || count >= width
        || cells.iter().any(|c| c.header && c.row >= limit)
    {
        return;
    }
    let rows: Vec<_> = cells
        .chunk_by(|a, b| a.row == b.row)
        .take(limit as usize)
        .collect();
    if rows.len() != limit as usize {
        return;
    }
    let band = |row: &&[TableCell]| row.len() == 1 && row[0].colspan == width;
    let mut end = limit as usize;
    if band(&rows[end - 1]) {
        end -= 1;
    }
    if !(2..=6).contains(&end)
        || rows[1..end].iter().any(band)
        || !rows[0].iter().all(|c| c.header)
        || rows[end..]
            .iter()
            .flat_map(|row| row.iter())
            .any(|c| c.header)
        || rows[..end]
            .iter()
            .any(|row| row.iter().any(|c| c.words.is_empty()))
        || !rows[..end].iter().any(|row| {
            row.iter()
                .filter(|c| c.col >= width - count && c.colspan == 1)
                .count()
                == count as usize
        })
        || !rows[end - 1].iter().any(|c| {
            c.col == 0
                && c.colspan == 1
                && c.words
                    .iter()
                    .any(|id| ctx.word(*id).text.chars().any(char::is_alphabetic))
        })
    {
        return;
    }
    if original[..end].iter().any(|row| {
        row.iter().any(|c| {
            let r = c.rect;
            !ctx.page.fills.iter().any(|fill| {
                fill.x <= r.x + 1.0
                    && fill.right() >= r.right() - 1.0
                    && (fill.y - r.y).abs() <= 1.0
                    && (fill.bottom() - r.bottom()).abs() <= 1.0
            })
        })
    }) {
        return;
    }
    for cell in cells.iter_mut().take_while(|c| c.row < end as u32) {
        cell.header = true
    }
}

pub(in crate::layout) fn restore(ctx: &Ctx, t: &mut TableNode) {
    if !t.ruled
        || t.modelled
        || !(5..=60).contains(&t.cols)
        || !(5..=400).contains(&t.rows)
        || t.cells.len() > (t.cols * t.rows) as usize
        || ctx.page.fills.len().saturating_mul(t.cells.len()) > 4_000_000
        || t.cells.iter().any(|c| {
            c.rowspan != 1 || c.col >= t.cols || c.colspan == 0 || c.colspan > t.cols - c.col
        })
        || t.cells
            .windows(2)
            .filter(|p| annotated(ctx, &p[0], &p[1]))
            .nth(3)
            .is_none()
        || t.words().any(|id| {
            let w = ctx.word(id);
            w.origin != Origin::Native || w.rotated || w.reread || w.excluded.is_some() || w.hidden
        })
    {
        return;
    }
    let rows: Vec<_> = t.cells.chunk_by(|a, b| a.row == b.row).collect();
    if rows.len() != t.rows as usize
        || rows.iter().enumerate().any(|(i, r)| {
            r[0].row as usize != i
                || r[0].col != 0
                || r.last().is_none_or(|c| c.col + c.colspan != t.cols)
                || r.windows(2).any(|p| p[0].col + p[0].colspan != p[1].col)
        })
    {
        return;
    }
    let xs = columns_of(t);
    let mut ys: Vec<_> = rows.iter().map(|r| r[0].rect.y).collect();
    ys.push(t.bbox.bottom());
    // Reject gaps left by a suppressed empty track. Never expand a box
    // to claim the space between unconnected rules.
    if t.cells.iter().any(|c| {
        let r = c.rect;
        let i = c.row as usize;
        (r.x - xs[c.col as usize]).abs() > 1.0
            || (r.right() - xs[(c.col + c.colspan) as usize]).abs() > 1.0
            || (r.y - ys[i]).abs() > 1.0
            || (r.bottom() - ys[i + 1]).abs() > 1.0
    }) {
        return;
    }
    let frames = closed_cells(ctx.page, &xs, &ys);
    let matches: Vec<_> = frames.iter().filter(|f| result(ctx, &rows, f)).collect();
    // One pair or one annotated row is insufficient. Look for the
    // same occupied tracks in successive physical records.
    let mut spans = vec![Vec::new(); rows.len()];
    let mut remove = vec![false; xs.len()];
    let mut series = None;
    let mut groups = 0;
    let mut records = Vec::new();
    for pairs in matches.chunk_by(|a, b| a.row == b.row && a.rowspan == b.rowspan) {
        if pairs.len() < 2 || !pairs.windows(2).all(|p| p[0].col + 2 == p[1].col) {
            continue;
        }
        let tracks = (pairs[0].col, pairs.len());
        if series.replace(tracks).is_some_and(|prev| prev != tracks) {
            return;
        }
        groups += 1;
        records.extend_from_slice(pairs);
        for f in pairs {
            let col = f.col as usize;
            remove[col + 1] = true;
            for row in f.row..f.row + f.rowspan {
                spans[row as usize].push(*f);
            }
        }
    }
    if groups < 2 || !letter_series(ctx, &rows, &records) {
        return;
    }
    let stub = descriptions(ctx, &rows, &frames, &records, &mut remove);
    for f in &stub {
        for r in f.row..f.row + f.rowspan {
            spans[r as usize].push(f)
        }
    }
    // A shaded section heading crosses all the inferred dividers. Do
    // not merge adjacent labels merely because they share a background.
    for f in &frames {
        let r = f.rect;
        if f.rowspan != 1
            || !((f.col == 0 && f.colspan == t.cols)
                || (f.col == records[0].col && f.colspan >= 2 && f.row < records[0].row))
            || !painted(&ctx.page.fills, r.x, r.right(), r.y, r.bottom())
        {
            continue;
        }
        let row = rows[f.row as usize];
        let begin = row.partition_point(|c| c.col < f.col);
        let end = row.partition_point(|c| c.col < f.col + f.colspan);
        let row = &row[begin..end];
        let words: Vec<_> = row
            .iter()
            .flat_map(|c| c.words.iter().map(|id| ctx.word(*id)))
            .collect();
        if row.len() > 1
            && row.iter().all(|c| c.header == row[0].header)
            && words
                .iter()
                .any(|w| w.text.chars().any(char::is_alphabetic))
            && words.windows(2).all(|p| {
                let (left, right) = (p[0], p[1]);
                let size = left.size.min(right.size);
                (left.bbox.cy() - right.bbox.cy()).abs() < 0.5 * size
                    && right.bbox.x >= left.bbox.x
                    && right.bbox.x - left.bbox.right() < 0.6 * size
            })
        {
            spans[f.row as usize].push(f);
        }
    }
    let mut out = Vec::new();
    let mut cuts = Vec::with_capacity(xs.len());
    let mut width = 0;
    for skip in &remove {
        cuts.push(width);
        if !skip {
            width += 1
        }
    }
    for (index, row) in rows.iter().enumerate() {
        let mut at = 0;
        while let Some(c) = row.get(at) {
            let mut next = c.clone();
            if let Some(&f) = spans[index].iter().find(|f| f.col == c.col) {
                let end = row.partition_point(|m| m.col < f.col + f.colspan);
                let members = &row[at..end];
                let Some(last) = members.last() else { return };
                if last.col + last.colspan != f.col + f.colspan {
                    return;
                }
                at = end;
                if c.row != f.row {
                    if members.iter().any(|m| !m.words.is_empty()) {
                        return;
                    }
                    continue;
                }
                for member in &members[1..] {
                    next.words.extend_from_slice(&member.words)
                }
                next.colspan = f.colspan;
                next.rowspan = f.rowspan;
                next.rect = f.rect;
            } else {
                at += 1;
            }
            let (first, last) = (next.col as usize, (next.col + next.colspan) as usize);
            if remove[first] || remove[last] {
                return;
            }
            next.col = cuts[first];
            next.colspan = cuts[last] - cuts[first];
            out.push(next);
        }
    }
    let width = cuts[t.cols as usize];
    headings(ctx, &rows, &records, &mut out, width);
    t.cols = width;
    t.cells = out;
}
