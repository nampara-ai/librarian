//! Two levels of column headings between horizontal rules. A centered
//! title can sit entirely in the whitespace between its value columns.
//! Keep the full interval of possible cuts until the titles are placed.
use super::{Ctx, Grid, Line, Rect, TableCell, TableNode, series, split_line, union_all};

#[derive(Clone, Copy)]
struct Gap {
    lo: f32,
    hi: f32,
}

impl Gap {
    fn intersect(self, other: Self) -> Option<Self> {
        let lo = self.lo.max(other.lo);
        let hi = self.hi.min(other.hi);
        (lo <= hi).then_some(Self { lo, hi })
    }
}

// Anchor the last group at the drawn right edge. Given an interval R
// for its right edge and title center x, its left edge lies in 2*x - R,
// widened by the centering tolerance. That edge also bounds the next
// group. Require exactly one partition of the value columns.
fn groups(titles: &[Line], gaps: &[Gap], right: f32, em: f32) -> Option<Vec<usize>> {
    let mut work = vec![(
        Gap {
            lo: right,
            hi: right,
        },
        vec![gaps.len()],
    )];
    // Bound the search even when closely spaced labels admit many cuts.
    let mut budget = 4096usize;
    for (i, title) in titles.iter().enumerate().rev() {
        let mut next = Vec::new();
        let b = title.bbox;
        for (edge, path) in work {
            let end = *path.last()?;
            let hi = edge.hi;
            let lo = edge.lo.max(b.right());
            if hi < lo {
                continue;
            }
            let left = Gap {
                lo: 2. * b.cx() - hi - em,
                hi: (2. * b.cx() - lo + em).min(b.x),
            };
            // Column zero contains the row labels. The remaining columns
            // must each have one parent. An alternative path is a dispute.
            let limit = if i == 0 { 2 } else { end };
            for (start, gap) in gaps.iter().enumerate().take(limit).skip(i + 1) {
                budget = budget.checked_sub(1)?;
                if let Some(bound) = gap.intersect(left) {
                    let mut path = path.clone();
                    path.push(start);
                    next.push((bound, path));
                }
            }
        }
        work = next;
    }
    if work.len() != 1 {
        return None;
    }
    let mut path = work.pop()?.1;
    path.reverse();
    Some(path)
}

fn named(ctx: &Ctx, line: &Line) -> bool {
    line.words
        .iter()
        .any(|&id| ctx.word(id).text.contains(char::is_alphabetic))
}

fn year(ctx: &Ctx, line: &Line) -> bool {
    matches!(line.words.as_slice(), [id] if ctx.word(*id).text.parse::<u16>()
        .is_ok_and(|v| (1900..=2099).contains(&v)))
}

fn record(ctx: &Ctx, row: &[Line], n: usize) -> Option<Vec<Line>> {
    let mut parts = Vec::new();
    let mut extra = Vec::new();
    for line in row {
        let fields = split_line(ctx, line, 0.8);
        if fields.len() == 1 && named(ctx, line) {
            extra.push(line);
        } else if !parts.is_empty() || !(2..=n).contains(&fields.len()) {
            return None;
        } else {
            parts = fields;
        }
    }
    let stub = parts.first_mut()?;
    if !named(ctx, stub) {
        return None;
    }
    // A detached sign or second amount cannot become a label continuation.
    for line in extra {
        if line.bbox.overlap_x(&stub.bbox) <= 0. {
            return None;
        }
        stub.words.extend_from_slice(&line.words);
    }
    stub.bbox = union_all(stub.words.iter().map(|&id| ctx.word(id).bbox));
    let mut digit = false;
    for field in &parts[1..] {
        let text = field.text(ctx);
        if !series::field(&text) {
            return None;
        }
        digit |= text.contains(char::is_numeric);
    }
    digit.then_some(parts)
}

fn aligned(col: &[Rect], em: f32) -> bool {
    let spread = |f: fn(&Rect) -> f32| {
        col.iter().map(f).fold(f32::NEG_INFINITY, f32::max)
            - col.iter().map(f).fold(f32::INFINITY, f32::min)
    };
    spread(|r| r.x)
        .min(spread(Rect::cx))
        .min(spread(Rect::right))
        <= 0.5 * em
}

fn slot(row: usize, col: usize, span: usize, p: Option<&Line>) -> TableCell {
    TableCell {
        row: row as u32,
        col: col as u32,
        rowspan: 1,
        colspan: span as u32,
        header: row < 2,
        words: p.map(|l| l.words.clone()).unwrap_or_default(),
        rect: p.map(|l| l.bbox).unwrap_or_default(),
    }
}

fn body_cells(
    ctx: &Ctx,
    rows: &[&[Line]],
    labels: &[Line],
    left: f32,
    em: f32,
) -> Option<(Vec<TableCell>, Vec<Gap>)> {
    let n = labels.len();
    let mut cells = Vec::with_capacity(n * rows.len());
    let mut gaps = vec![Gap { lo: left, hi: left }];
    for pair in labels.windows(2) {
        gaps.push(Gap {
            lo: pair[0].bbox.right(),
            hi: pair[1].bbox.x,
        });
    }
    let mut pairs = vec![0; n];
    for (i, lines) in rows.iter().enumerate() {
        let row = record(ctx, lines, n)?;
        let mut entries = vec![None; n];
        entries[0] = Some(&row[0]);
        // Assign each amount to its nearest label. Two amounts under
        // the same name cannot populate a distant, empty column.
        for field in &row[1..] {
            let x = field.bbox.cx();
            let at = 1 + labels[1..].partition_point(|l| l.bbox.cx() < x);
            let col = if at == 1 {
                at
            } else if at == n {
                n - 1
            } else {
                let mid = (labels[at - 1].bbox.cx() + labels[at].bbox.cx()) / 2.;
                if (x - mid).abs() < 0.25 * em {
                    return None;
                }
                at - usize::from(x < mid)
            };
            if entries[col].replace(field).is_some() {
                return None;
            }
        }
        // Two adjacent entries in a row constrain one boundary. Different
        // pairs can supply the evidence when no single record is complete.
        for (k, pair) in entries.windows(2).enumerate() {
            if let [Some(a), Some(b)] = pair {
                pairs[k + 1] += 1;
                gaps[k + 1] = gaps[k + 1].intersect(Gap {
                    lo: a.bbox.right(),
                    hi: b.bbox.x,
                })?;
            }
        }
        for (col, entry) in entries.into_iter().enumerate() {
            cells.push(slot(i + 2, col, 1, entry));
        }
    }
    for k in 1..n {
        if pairs[k] < 2 || gaps[k].hi - gaps[k].lo < 0.5 * em {
            return None;
        }
        // Check isolated amounts at both extremes of the supported gap.
        // An ambiguous amount cannot participate in choosing its own side.
        let mut gap = gaps[k];
        let mut col = Vec::new();
        for row in cells.chunks_exact(n) {
            let (a, b) = (&row[k - 1], &row[k]);
            if !a.words.is_empty() {
                if a.rect.cx() >= gaps[k].lo {
                    return None;
                }
                gap.lo = gap.lo.max(a.rect.right());
            }
            if !b.words.is_empty() {
                if b.rect.cx() <= gaps[k].hi {
                    return None;
                }
                gap.hi = gap.hi.min(b.rect.x);
                col.push(b.rect);
            }
        }
        if gap.hi - gap.lo < 0.5 * em || !aligned(&col, em) {
            return None;
        }
        gaps[k] = gap;
    }
    Some((cells, gaps))
}

// The rules may enclose the two header lines together or separately.
// A single body band uses one record per line. Separate bands can also
// carry a continuation of the row label.
pub(super) fn read(ctx: &Ctx, grid: &Grid, bands: &[Vec<Line>]) -> Option<TableNode> {
    let (top, leaf, body) = match bands {
        [first, rest @ ..] if first.len() == 2 => (&first[0], &first[1], rest),
        [first, second, rest @ ..] if first.len() == 1 && second.len() == 1 => {
            (&first[0], &second[0], rest)
        }
        _ => return None,
    };
    if body.is_empty() || grid.ambiguous || top.words.len() > 240 || leaf.words.len() > 240 {
        return None;
    }
    let titles = split_line(ctx, top, 0.8);
    let labels = split_line(ctx, leaf, 0.8);
    let n = labels.len();
    if !(3..=60).contains(&n)
        || titles.is_empty()
        || titles.len() >= n
        || !titles.iter().all(|l| named(ctx, l) || year(ctx, l))
        // A first row of four-digit amounts can resemble years.
        || !labels.iter().all(|l| named(ctx, l))
    {
        return None;
    }
    let em = leaf.size.max(1.);
    let rows: Vec<&[Line]> = match body {
        [lines] => lines.chunks(1).collect(),
        _ => body.iter().map(Vec::as_slice).collect(),
    };
    if !(3..=400).contains(&rows.len()) || rows.iter().any(|r| !(1..=3).contains(&r.len())) {
        return None;
    }
    let (mut cells, gaps) = body_cells(ctx, &rows, &labels, grid.bbox.x, em)?;
    let stub = titles[0].bbox.right() <= gaps[1].lo;
    let names = &titles[usize::from(stub)..];
    if names.is_empty() || names.len() >= n - 1 {
        return None;
    }
    let path = groups(names, &gaps, grid.bbox.right(), em)?;
    let mut head = Vec::with_capacity(cells.len() + n + names.len() + 1);
    head.push(slot(0, 0, 1, stub.then_some(&titles[0])));
    for (name, pair) in names.iter().zip(path.windows(2)) {
        head.push(slot(0, pair[0], pair[1] - pair[0], Some(name)));
    }
    for (i, label) in labels.iter().enumerate() {
        head.push(slot(1, i, 1, Some(label)));
    }
    head.append(&mut cells);
    Some(TableNode {
        bbox: grid.bbox,
        rows: rows.len() as u32 + 2,
        cols: n as u32,
        cells: head,
        ruled: true,
        modelled: false,
        confidence: 0.85,
    })
}
