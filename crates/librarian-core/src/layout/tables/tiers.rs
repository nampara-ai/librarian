//! One or two levels of column headings between horizontal rules. A centered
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

fn year(ctx: &Ctx, line: &Line) -> Option<i32> {
    let [id] = line.words.as_slice() else {
        return None;
    };
    let text = &ctx.word(*id).text;
    if text.len() != 4 {
        return None;
    }
    text.parse::<i32>()
        .ok()
        .filter(|n| (1900..=2099).contains(n))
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
        // Keep a printed date or currency amount together as a single
        // observation. No date parsing or numeric normalization is needed.
        if !(series::field(&text)
            || text.contains(char::is_numeric)
                && text
                    .chars()
                    .all(|c| c.is_numeric() || "/.-,+%()$€£¥₹".contains(c)))
        {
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

fn slot(row: usize, col: usize, span: usize, p: Option<&Line>, header: bool) -> TableCell {
    TableCell {
        row: row as u32,
        col: col as u32,
        rowspan: 1,
        colspan: span as u32,
        header,
        words: p.map(|l| l.words.clone()).unwrap_or_default(),
        rect: p.map(|l| l.bbox).unwrap_or_default(),
    }
}

fn body_cells(
    rows: &[Vec<Line>],
    labels: &[Rect],
    em: f32,
    first: usize,
) -> Option<(Vec<TableCell>, Vec<Gap>)> {
    let n = labels.len();
    let mut cells = Vec::with_capacity(n * rows.len());
    let mut gaps = vec![Gap {
        lo: labels[0].x,
        hi: labels[0].x,
    }];
    for pair in labels.windows(2) {
        gaps.push(Gap {
            lo: pair[0].right(),
            hi: pair[1].x,
        });
    }
    let mut pairs = vec![0; n];
    for (i, row) in rows.iter().enumerate() {
        let mut entries = vec![None; n];
        entries[0] = Some(&row[0]);
        // Assign each amount to its nearest label. Two amounts under
        // the same name cannot populate a distant, empty column.
        for field in &row[1..] {
            let x = field.bbox.cx();
            let at = 1 + labels[1..].partition_point(|l| l.cx() < x);
            let col = if at == 1 {
                at
            } else if at == n {
                n - 1
            } else {
                let mid = (labels[at - 1].cx() + labels[at].cx()) / 2.;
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
            cells.push(slot(i + first, col, 1, entry, false));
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

// Bare four-digit observations can be amounts. A repeated sequence of
// distinct consecutive years under different titles can identify periods.
fn repeated_periods(ctx: &Ctx, names: &[Line], path: &[usize]) -> bool {
    let Some(years) = names
        .iter()
        .map(|l| year(ctx, l))
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    if path.len() < 3 || years.len() < 2 {
        return false;
    }
    let step = years[1] - years[0];
    step.abs() == 1
        && path.windows(2).all(|pair| {
            let group = &years[pair[0] - 1..pair[1] - 1];
            group.len() >= 2
                && group[0] == years[0]
                && group.windows(2).all(|p| p[1] - p[0] == step)
        })
}

// A sparse line with blank neighbors can resemble grouped titles.
// Require evidence for the tier itself before accepting its partition.
// At least one group must have its center between printed child names
// or repeat its sequence of children under an independent title.
// Column zero is the stub. The label slice starts at column one.
fn supported_tier<'a>(
    ctx: &Ctx,
    titles: &[Line],
    path: &[usize],
    labels: &[Rect],
    words: impl Fn(usize) -> &'a [u32],
) -> bool {
    let same = |i, j| {
        let text = |id: &u32| ctx.word(*id).text.as_str();
        words(i).iter().map(text).eq(words(j).iter().map(text))
    };
    titles.iter().zip(path.windows(2)).any(|(title, range)| {
        let start = range[0] - 1;
        let end = range[1] - 1;
        let x = title.bbox.cx();
        let pad = 0.5 * title.size;
        if end - start < 2 {
            return false;
        }
        labels[start..end]
            .windows(2)
            .any(|pair| x > pair[0].right() + pad && x < pair[1].x - pad)
            || path.windows(2).any(|other| {
                other[0] != range[0]
                    && other[1] - other[0] == end - start
                    && (0..end - start).all(|i| same(start + i, other[0] - 1 + i))
            })
    })
}

// The rules may enclose the two header lines together or separately.
// A single body band uses one record per line. Separate bands can also
// carry a continuation of the row label.
pub(super) fn read(ctx: &Ctx, grid: &Grid, bands: &[Vec<Line>]) -> Option<TableNode> {
    if grid.ambiguous {
        return None;
    }
    let first = bands.first()?;
    if let [top, leaf] = first.as_slice() {
        return assemble(ctx, Some(grid.bbox), Some(top), leaf, &bands[1..]);
    }
    let [line] = first.as_slice() else {
        return None;
    };
    if let Some([leaf]) = bands.get(1).map(Vec::as_slice)
        && let Some(table) = assemble(ctx, Some(grid.bbox), Some(line), leaf, &bands[2..])
    {
        return Some(table);
    }
    // A single tier needs a physical boundary for every record.
    if bands.len() < 4 {
        return None;
    }
    assemble(ctx, Some(grid.bbox), None, line, &bands[1..])
}

pub(super) fn assemble(
    ctx: &Ctx,
    frame: Option<Rect>,
    top: Option<&Line>,
    leaf: &Line,
    body: &[Vec<Line>],
) -> Option<TableNode> {
    if body.is_empty() || top.is_some_and(|l| l.words.len() > 240) || leaf.words.len() > 240 {
        return None;
    }
    let labels = split_line(ctx, leaf, 0.8);
    if !(2..=60).contains(&labels.len())
        || !labels
            .iter()
            .all(|l| named(ctx, l) || year(ctx, l).is_some())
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
    // A blank corner is supported only when every record places its
    // label entirely to the left of the first printed column name.
    let records = rows
        .iter()
        .map(|r| record(ctx, r, labels.len() + 1))
        .collect::<Option<Vec<_>>>()?;
    let bbox = frame.unwrap_or_else(|| {
        union_all(
            top.into_iter()
                .chain([leaf])
                .chain(body.iter().flatten())
                .map(|l| l.bbox),
        )
    });
    let left = labels[0].bbox.x;
    let blank = records
        .iter()
        .all(|row| row[0].bbox.right() + em <= left && row[1].bbox.cx() > left - em);
    let mut boxes = Vec::new();
    if blank {
        boxes.push(Rect::new(bbox.x, leaf.bbox.y, 0., 0.));
    }
    boxes.extend(labels.iter().map(|l| l.bbox));
    let n = boxes.len();
    if !(3..=60).contains(&n) || (!blank && !named(ctx, &labels[0])) {
        return None;
    }
    let names = &labels[usize::from(!blank)..];
    let periods = !names.iter().all(|l| named(ctx, l));
    let first = 1 + usize::from(top.is_some());
    let (mut cells, gaps) = body_cells(&records, &boxes, em, first)?;
    let mut head = Vec::with_capacity(cells.len() + 2 * n);
    if let Some(top) = top {
        let titles = split_line(ctx, top, 0.8);
        if titles.is_empty()
            || titles.len() >= n
            || !titles
                .iter()
                .all(|l| named(ctx, l) || year(ctx, l).is_some())
        {
            return None;
        }
        let stub = titles[0].bbox.right() <= gaps[1].lo;
        let groups_above = &titles[usize::from(stub)..];
        if groups_above.is_empty() || groups_above.len() >= n - 1 {
            return None;
        }
        let path = if let Some(frame) = frame {
            groups(groups_above, &gaps, frame.right(), em)?
        } else {
            centered(groups_above, &boxes[1..])?
        };
        if (periods && !repeated_periods(ctx, names, &path))
            || !supported_tier(ctx, groups_above, &path, &boxes[1..], |i| &names[i].words)
        {
            return None;
        }
        head.push(slot(0, 0, 1, stub.then_some(&titles[0]), true));
        for (title, pair) in groups_above.iter().zip(path.windows(2)) {
            head.push(slot(0, pair[0], pair[1] - pair[0], Some(title), true));
        }
    } else if periods {
        return None;
    }
    head.push(slot(first - 1, 0, 1, (!blank).then_some(&labels[0]), true));
    for (i, label) in names.iter().enumerate() {
        head.push(slot(first - 1, i + 1, 1, Some(label), true));
    }
    head.append(&mut cells);
    Some(TableNode {
        bbox,
        rows: (rows.len() + first) as u32,
        cols: n as u32,
        cells: head,
        ruled: frame.is_some(),
        modelled: false,
        confidence: 0.85,
    })
}

// The first row may combine adjacent names or fragment one title.
// A complete second tier can establish the spans independently of
// the body. Keep existing groups when every title already has a span.
pub(in crate::layout) fn restore(ctx: &Ctx, table: &mut TableNode) {
    if table.modelled || table.rows < 4 || !(5..=60).contains(&table.cols) {
        return;
    }
    let n = table.cols as usize;
    let end = table.cells.partition_point(|c| c.row == 0);
    let top = &table.cells[..end];
    let Some(labels) = table.cells.get(end..end + n) else {
        return;
    };
    if top.len() < 2
        || top[0].col != 0
        || top[0].colspan != 1
        || top
            .iter()
            .any(|c| c.row != 0 || !c.header || c.rowspan != 1)
        || labels.iter().enumerate().any(|(j, c)| {
            c.row != 1
                || !c.header
                || c.col as usize != j
                || c.colspan != 1
                || c.rowspan != 1
                || (j > 0 && c.words.is_empty())
        })
    {
        return;
    }
    let ids: Vec<_> = top[1..]
        .iter()
        .flat_map(|c| c.words.iter().copied())
        .collect();
    if !(2..=240).contains(&ids.len()) || ids.iter().any(|&id| ctx.word(id).rotated) {
        return;
    }
    let lines = super::lines_from(ctx, &ids);
    let [line] = lines.as_slice() else { return };
    let em = line.size.max(1.);
    if ctx.page.rules.iter().any(|r| {
        r.h > r.w && r.x > line.bbox.x && r.x < line.bbox.right() && r.overlap_y(&line.bbox) > 0.
    }) {
        return;
    }
    let titles = split_line(ctx, line, 1.);
    if titles.len() < 2
        || titles.len() * 2 > n - 1
        || (titles.len() == top.len() - 1
            && top[1..]
                .iter()
                .all(|c| c.colspan > 1 && !c.words.is_empty()))
        || titles
            .iter()
            .any(|l| !named(ctx, l) && year(ctx, l).is_none())
    {
        return;
    }
    let leaves: Vec<_> = labels[1..]
        .iter()
        .map(|c| union_all(c.words.iter().map(|&id| ctx.word(id).bbox)))
        .collect();
    if leaves.windows(2).any(|p| p[1].x < p[0].right() + 0.5 * em)
        || leaves.iter().any(|b| b.y < line.bbox.bottom())
    {
        return;
    }
    if let Some(path) = centered(&titles, &leaves)
        && supported_tier(ctx, &titles, &path, &leaves, |i| &labels[1 + i].words)
    {
        let result = titles
            .iter()
            .zip(path.windows(2))
            .map(|(title, pair)| slot(0, pair[0], pair[1] - pair[0], Some(title), true));
        table.cells.splice(1..end, result);
    }
}

// With no drawn right edge, use both outer child centers of each title.
fn centered(titles: &[Line], leaves: &[Rect]) -> Option<Vec<usize>> {
    let mut path = vec![1];
    let mut start = 0;
    for title in titles {
        let left = leaves.get(start)?;
        // Adjacent candidate group centers differ by half a column
        // pitch. Refuse near-ties and widths that miss the entire title.
        let mut choices = (start + 1..leaves.len()).filter(|&last| {
            let b = leaves[last];
            let pitch = (b.cx() - left.cx()) / (last - start) as f32;
            let center = (left.cx() + b.cx()) * 0.5;
            (title.bbox.cx() - center).abs() <= 0.18 * pitch
                && title.bbox.x >= left.cx() - pitch * 0.5
                && title.bbox.right() <= b.cx() + pitch * 0.5
        });
        let last = choices.next()?;
        if choices.next().is_some() {
            return None;
        }
        start = last + 1;
        path.push(start + 1);
    }
    (start == leaves.len()).then_some(path)
}
