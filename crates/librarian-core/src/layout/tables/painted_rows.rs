//! A PDF can draw the column rules and paint one background for each
//! record, even a white one. Use that independent y axis only when it
//! tiles the body and agrees with the endpoints of every ruled cell.
use super::{Ctx, Rect, TableCell, TableNode, lines_from};

const EDGE: f32 = 1.5;

/// In a modelled table, an independent sequence of background rectangles
/// can tile every data row (including white ones). Use that partition to
/// repair vertical drift only. No new columns, records or text.
pub(in crate::layout) fn realign(ctx: &Ctx, t: &mut TableNode) {
    if let Some((offset, body)) = from_background(ctx, t) {
        t.cells[offset..].clone_from_slice(&body);
    }
}

fn from_background(ctx: &Ctx, t: &TableNode) -> Option<(usize, Vec<TableCell>)> {
    let em = ctx.stats.body;
    if !t.modelled
        || t.ruled
        || !(3..=60).contains(&t.cols)
        || !t.bbox.finite()
        || !(5..=4000).contains(&ctx.page.fills.len())
        || t.cells.len() > 8000
        || !em.is_finite()
        || em <= 0.
    {
        return None;
    }
    let reach = 0.65 * em;
    let mut paint = ctx
        .page
        .fills
        .iter()
        .filter(|p| {
            p.finite()
                && p.h > em * 0.7
                && (p.x - t.bbox.x).abs() < reach
                && (p.right() - t.bbox.right()).abs() < reach
                && p.cy() > t.bbox.y
                && p.cy() < t.bbox.bottom()
        })
        .collect::<Vec<_>>();
    let size = paint.len();
    let cols = t.cols as usize;
    if !(5..=400).contains(&size) || t.rows as usize <= size {
        return None;
    }
    paint.sort_by(|a, b| a.y.total_cmp(&b.y));
    if (paint.last()?.bottom() - t.bbox.bottom()).abs() > reach
        || paint.windows(2).any(|p| {
            (p[0].bottom() - p[1].y).abs() > 0.25
                || (p[0].x - p[1].x).abs() > EDGE
                || (p[0].right() - p[1].right()).abs() > EDGE
        })
    {
        return None;
    }
    let offset = t.cells.len().checked_sub(size * cols)?;
    let (head, rows) = t.cells.split_at(offset);
    let skip = t.rows as usize - size;
    if head.is_empty()
        || head
            .iter()
            .any(|c| !c.header || c.row as usize + c.rowspan as usize > skip)
        || rows.iter().enumerate().any(|(i, c)| {
            c.header
                || c.rowspan != 1
                || c.colspan != 1
                || c.row as usize != skip + i / cols
                || c.col as usize != i % cols
        })
        || (paint[0].y - rows[0].rect.y).abs() > reach
    {
        return None;
    }
    let mut fields = vec![Vec::new(); rows.len()];
    let mut changed = vec![false; size];
    let mut stable = vec![0; size];
    let mut gained = vec![false; size];
    let mut seams = vec![false; size - 1];
    for (i, c) in rows.iter().enumerate() {
        let col = i % cols;
        let src = i / cols;
        for &id in &c.words {
            let w = ctx.word(id);
            let b = w.bbox;
            if !b.finite() || w.hidden || w.rotated || w.leftward || w.excluded.is_some() {
                return None;
            }
            let dst = paint.partition_point(|f| f.bottom() <= b.cy());
            let f = paint.get(dst)?;
            if dst.abs_diff(src) > 1 || b.y < f.y - EDGE || b.bottom() > f.bottom() + EDGE {
                return None;
            }
            if dst != src {
                let cell = &rows[dst * cols + col];
                if b.y < f.y - 0.1 * em
                    || b.bottom() > f.bottom() + 0.1 * em
                    || b.cx() < cell.rect.x
                    || b.cx() > cell.rect.right()
                {
                    return None;
                }
                changed[src] = true;
                changed[dst] = true;
                seams[src.min(dst)] = true;
                gained[dst] |= col == 0;
            } else if col > 0 && w.text.contains(char::is_numeric) {
                stable[src] += 1;
            }
            fields[dst * cols + col].push(id);
        }
    }
    // A single transfer touches two rows. Count separate boundaries.
    if !seams.windows(2).any(|pair| pair[0] && pair[1]) || ctx.page.rules.len() > 4000 {
        return None;
    }
    let mut result = rows.to_vec();
    for (i, row) in result.chunks_exact_mut(cols).enumerate() {
        let start = i * cols;
        let f = paint[i];
        let (top, bottom) = (
            if i == 0 { row[0].rect.y } else { f.y },
            if i + 1 == size {
                row[0].rect.bottom()
            } else {
                paint[i + 1].y
            },
        );
        if top >= bottom || fields[start].is_empty() || stable[i] == 0 {
            return None;
        }
        for (j, c) in row.iter_mut().enumerate() {
            c.words = std::mem::take(&mut fields[start + j]);
            c.rect = Rect::from_edges(c.rect.x, top, c.rect.right(), bottom);
        }
        if !changed[i] {
            continue;
        }
        if row[0].words.len() > 128
            || ctx.page.rules.iter().any(|r| {
                r.y > top + 0.1 * em
                    && r.y < bottom - 0.1 * em
                    && r.h < 0.2 * em
                    && r.w > em
                    && r.x < t.bbox.right()
                    && r.right() > t.bbox.x
            })
        {
            return None;
        }
        if gained[i] && !independent_stub(ctx, row, rows, &changed, em) {
            return None;
        }
        // Fragments might have arrived out of horizontal order.
        let ordered = lines_from(ctx, &row[0].words)
            .into_iter()
            .flat_map(|l| l.words)
            .collect::<Vec<_>>();
        if ordered.len() != row[0].words.len() {
            return None;
        }
        row[0].words = ordered;
        // Every affected record must have its own label and at least two
        // independently located figures, including one still in its old row.
        let last = row[0]
            .words
            .iter()
            .map(|&id| crate::layout::text::word_baseline(ctx.word(id)))
            .reduce(f32::max)?;
        let mut occupied = 0;
        for c in &row[1..] {
            if c.words.is_empty() {
                continue;
            }
            let [id] = c.words.as_slice() else {
                return None;
            };
            let w = ctx.word(*id);
            if !w.text.contains(char::is_numeric)
                || !super::numeric_field(&w.text)
                || (crate::layout::text::word_baseline(w) - last).abs() > 0.2 * em
            {
                return None;
            }
            occupied += 1;
        }
        if occupied < 2
            || !row[0]
                .words
                .iter()
                .any(|&id| ctx.word(id).text.contains(char::is_alphabetic))
        {
            return None;
        }
    }
    Some((offset, result))
}

// A background can run underneath more than one record. A line that
// fits inside a different band might still finish the preceding stub.
// Require the same complete stub and line geometry in an untouched row
// where the printed figures also land on its last line.
fn independent_stub(
    ctx: &Ctx,
    row: &[TableCell],
    src: &[TableCell],
    changed: &[bool],
    em: f32,
) -> bool {
    let lines = lines_from(ctx, &row[0].words);
    let Some(last) = lines.last() else {
        return false;
    };
    if lines.len() > 6 || lines.iter().map(|l| l.words.len()).sum::<usize>() != row[0].words.len() {
        return false;
    }
    src.chunks_exact(row.len()).enumerate().any(|(i, other)| {
        if changed[i] || other[0].words.len() != row[0].words.len() {
            return false;
        }
        let expected = lines_from(ctx, &other[0].words);
        let Some(end) = expected.last() else {
            return false;
        };
        if expected.len() != lines.len()
            || !lines.iter().zip(&expected).all(|(a, b)| {
                (a.bbox.x - b.bbox.x).abs() <= 0.25 * em
                    && (a.baseline - last.baseline - b.baseline + end.baseline).abs() <= 0.2 * em
                    && a.words
                        .iter()
                        .map(|&id| &ctx.word(id).text)
                        .eq(b.words.iter().map(|&id| &ctx.word(id).text))
            })
        {
            return false;
        }
        other[1..]
            .iter()
            .filter(|c| {
                let [id] = c.words.as_slice() else {
                    return false;
                };
                let w = ctx.word(*id);
                w.text.contains(char::is_numeric)
                    && super::numeric_field(&w.text)
                    && (crate::layout::text::word_baseline(w) - end.baseline).abs() <= 0.2 * em
            })
            .take(2)
            .count()
            == 2
    })
}

fn bands(ctx: &Ctx, table: &TableNode) -> Option<Vec<Rect>> {
    let bbox = table.bbox;
    if !table.ruled
        || table.modelled
        || !(2..=60).contains(&table.cols)
        || !(3..=4000).contains(&ctx.page.fills.len())
        || !bbox.finite()
    {
        return None;
    }
    let mut rows: Vec<_> = ctx
        .page
        .fills
        .iter()
        .copied()
        .filter(|r| {
            r.finite()
                && (r.x - bbox.x).abs() <= EDGE
                && (r.right() - bbox.right()).abs() <= EDGE
                && r.cy() > bbox.y
                && r.cy() < bbox.bottom()
        })
        .collect();
    if !(3..=400).contains(&rows.len()) {
        return None;
    }
    rows.sort_by(|a, b| a.y.total_cmp(&b.y));
    if rows[0].y <= bbox.y + EDGE
        || (rows.last()?.bottom() - bbox.bottom()).abs() > EDGE
        || rows.iter().any(|r| r.h <= 2.0 * EDGE)
        || rows
            .windows(2)
            .any(|pair| (pair[0].bottom() - pair[1].y).abs() > 0.25)
    {
        return None;
    }
    Some(rows)
}

/// Endpoints of an existing cell may lie on a stroke beside a fill.
/// The minimum band height makes the matching boundary unique.
fn edge(rows: &[Rect], y: f32) -> Option<usize> {
    let i = rows.partition_point(|r| r.y < y - EDGE);
    let edge = rows.get(i).map_or(rows.last()?.bottom(), |r| r.y);
    ((edge - y).abs() <= EDGE).then_some(i)
}

// A wide label can continue across the boundary between two fills.
// Only consider fragments from one original cell. A new heading followed
// by indented siblings is independent evidence for separate records.
fn wraps(ctx: &Ctx, first: &TableCell, second: &TableCell, after: Option<&TableCell>) -> bool {
    let left = lines_from(ctx, &first.words);
    let right = lines_from(ctx, &second.words);
    let (Some(a), Some(b)) = (left.last(), right.first()) else {
        return false;
    };
    let (Some(&u), Some(&v)) = (a.words.first(), b.words.first()) else {
        return false;
    };
    let x = ctx.word(u);
    let y = ctx.word(v);
    let em = a.size;
    if a.words.len() < 2
        || x.font != y.font
        || ctx.font(u).is_none()
        || !y.text.starts_with(char::is_lowercase)
        || b.baseline - a.baseline > 1.45 * em
        || a.bbox.w < 8.0 * em
        || a.bbox.w < 0.55 * (first.rect.right() - x.bbox.x)
        || !(-0.15 * em..=1.6 * em).contains(&(y.bbox.x - x.bbox.x))
    {
        return false;
    }
    let sibling = after.is_some_and(|c| {
        (c.words
            .iter()
            .map(|&w| ctx.word(w).bbox.x)
            .fold(f32::INFINITY, f32::min)
            - y.bbox.x)
            .abs()
            <= 0.25 * em
    });
    !sibling || (x.bbox.x - y.bbox.x).abs() < 0.3 * em
}

fn figure(ctx: &Ctx, cell: &TableCell) -> bool {
    cell.words
        .iter()
        .any(|&id| ctx.word(id).text.chars().any(char::is_numeric))
        && !cell
            .words
            .iter()
            .any(|&id| ctx.word(id).text.chars().any(char::is_alphabetic))
}

/// A split must separate at least two records with a label and an amount
/// in the same column. Never split a wrapped number, even inside one fill.
fn records(ctx: &Ctx, body: &[TableCell], cols: usize, spans: &[usize], measure: usize) -> bool {
    let mut previous = vec![None; cols];
    let mut supported = false;
    let mut populated = 0;
    for (r, row) in body.chunks_exact(cols).enumerate() {
        if row[0].words.is_empty() {
            return false;
        }
        let next = (r + 1) * cols;
        if next < body.len()
            && spans[r * cols] == spans[next]
            && (row[measure..].iter().all(|c| c.words.is_empty())
                || body[next + measure..next + cols]
                    .iter()
                    .all(|c| c.words.is_empty()))
            && wraps(ctx, &row[0], &body[next], body.get(next + cols))
        {
            return false;
        }
        for (i, c) in row.iter().enumerate().skip(measure) {
            if !figure(ctx, c) {
                continue;
            }
            let lines = lines_from(ctx, &c.words);
            if lines.len() != 1
                || (c.words.len() > 1
                    && super::split_line(ctx, &lines[0], 1.0)
                        .iter()
                        .filter(|part| {
                            part.words
                                .iter()
                                .any(|&id| ctx.word(id).text.chars().any(char::is_numeric))
                        })
                        .nth(1)
                        .is_some())
            {
                return false;
            }
            let first = spans[r * cols + i];
            supported |= previous[i] == Some(first);
            previous[i] = Some(first);
        }
        populated += usize::from(row.iter().skip(measure).any(|c| !c.words.is_empty()));
    }
    populated * 2 >= body.len() / cols && supported
}

fn year(ctx: &Ctx, cell: &TableCell) -> Option<u32> {
    let [id] = cell.words.as_slice() else {
        return None;
    };
    let text = &ctx.word(*id).text;
    if text.len() != 4 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<u32>()
        .ok()
        .filter(|n| (1000..=2999).contains(n))
}

fn years(ctx: &Ctx, cells: &[TableCell]) -> bool {
    let mut order = None;
    cells.len() >= 2
        && cells.windows(2).all(|w| {
            let (Some(x), Some(y)) = (year(ctx, &w[0]), year(ctx, &w[1])) else {
                return false;
            };
            let direction = x.cmp(&y);
            x != y && *order.get_or_insert(direction) == direction
        })
}

// Year labels can sit above or below a group. Retain asymmetric groups
// when their outer measure labels repeat and real rules define each span.
fn printed_years(ctx: &Ctx, groups: &[TableCell], labels: &[TableCell]) -> bool {
    let mut start = 0;
    let mut prior = None;
    let reverse = years(ctx, groups);
    for group in groups {
        if group.col as usize != start + 1 || group.colspan < 2 || group.words.is_empty() {
            return false;
        }
        let end = start + group.colspan as usize;
        let Some(fields) = labels.get(start..end) else {
            return false;
        };
        if fields.iter().any(|c| c.words.is_empty()) {
            return false;
        }
        if reverse {
            let name = |c: &TableCell| {
                c.words
                    .iter()
                    .map(|&id| ctx.word(id).text.as_str())
                    .collect::<Vec<_>>()
            };
            let pair = (name(&fields[0]), name(&fields[fields.len() - 1]));
            if pair.0 == pair.1 || prior.as_ref().is_some_and(|v| v != &pair) {
                return false;
            }
            prior = Some(pair);
        } else if !years(ctx, fields) {
            return false;
        }
        start = end;
    }
    start == labels.len()
}

// A single year cannot repeat its measure headings. Require two named
// columns that carry figures together down the page. Section labels are
// allowed only when both amount cells in their printed band are empty.
fn paired_measures(
    ctx: &Ctx,
    titles: &[TableCell],
    labels: &[TableCell],
    body: &[TableCell],
) -> bool {
    let ([_, period], [left, right]) = (titles, labels) else {
        return false;
    };
    if period.col != 1 || period.colspan != 2 || year(ctx, period).is_none() {
        return false;
    }
    let name = |cell: &TableCell| {
        cell.words
            .iter()
            .map(|&id| ctx.word(id).text.as_str())
            .collect::<String>()
            .to_lowercase()
    };
    let names = [name(left), name(right)];
    if names[0] == names[1]
        || names
            .iter()
            .any(|s| !s.chars().any(char::is_alphabetic) || s.chars().any(char::is_numeric))
    {
        return false;
    }
    let mut pairs = 0;
    for row in body.chunks_exact(3) {
        if row[1..].iter().all(|c| c.words.is_empty()) {
            continue;
        }
        if !row[1..].iter().all(|cell| figure(ctx, cell)) {
            return false;
        }
        pairs += 1;
    }
    pairs >= 2
}

// The columns over the first painted row must be explicit. A left
// label can span both heading rows, and adjacent years can each sit
// above a single identical measure or a repeating set of measures.
fn measure_start(
    ctx: &Ctx,
    head: &[TableCell],
    cols: usize,
    depth: u32,
    body: &[TableCell],
) -> Option<usize> {
    let row = depth - 2;
    let head = if row == 0 {
        head
    } else {
        let (title, rest) = head.split_first()?;
        if title.row != 0
            || title.col != 0
            || title.rowspan != 1
            || title.colspan as usize != cols
            || title.words.is_empty()
        {
            return None;
        }
        rest
    };
    let stub = usize::from(head.first().is_some_and(|c| {
        c.row == row && c.col == 0 && c.rowspan == 2 && c.colspan == 1 && !c.words.is_empty()
    }));
    let (titles, labels) = head.split_at(head.len().checked_sub(cols - stub)?);
    if labels.iter().enumerate().any(|(i, c)| {
        c.row != row + 1 || c.rowspan != 1 || c.colspan != 1 || c.col as usize != i + stub
    }) || titles
        .iter()
        .enumerate()
        .any(|(i, c)| c.row != row || c.rowspan != 1 + u32::from(i < stub))
        || titles.iter().map(|c| c.colspan as usize).sum::<usize>() != cols
    {
        return None;
    }

    if stub == 1
        && (printed_years(ctx, &titles[1..], labels) || paired_measures(ctx, titles, labels, body))
    {
        return Some(1);
    }
    if row != 0 {
        return None;
    }
    // A single title across the entire table can also precede a complete
    // line of named columns. This is distinct from an empty spacer band.
    if let [title] = titles
        && stub == 0
        && title.col == 0
        && cols >= 3
        && title
            .words
            .iter()
            .any(|&id| ctx.font(id).is_some_and(|f| f.bold))
        && labels.iter().all(|c| !c.words.is_empty())
    {
        return Some(1);
    }
    let mut groups = titles
        .iter()
        .skip(stub)
        .filter(|c| stub == 1 || c.colspan > 1);
    let first = groups.next()?;
    if first.col == 0 || first.col + first.colspan >= cols as u32 {
        return None;
    }
    let mut years = std::collections::HashSet::new();
    let mut next = first.col;
    let mut pattern = None;
    for c in std::iter::once(first).chain(groups) {
        if c.col != next || c.colspan != first.colspan {
            return None;
        }
        let mut dates = c
            .words
            .iter()
            .map(|&w| ctx.word(w).text.as_str())
            .filter(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()));
        let date = dates.next()?;
        if dates.next().is_some()
            || !years.insert(date)
            || !(1000..=2999).contains(&date.parse::<u32>().ok()?)
        {
            return None;
        }
        next += c.colspan;
        let fields = labels.get((c.col as usize).checked_sub(stub)?..next as usize - stub)?;
        if fields.iter().any(|leaf| leaf.words.is_empty()) {
            return None;
        }
        let names: Vec<Vec<_>> = fields
            .iter()
            .map(|leaf| {
                leaf.words
                    .iter()
                    .map(|&id| ctx.word(id).text.as_str())
                    .collect()
            })
            .collect();
        if (names.len() > 1 && names.windows(2).all(|w| w[0] == w[1]))
            || pattern.as_ref().is_some_and(|same| same != &names)
        {
            return None;
        }
        pattern = Some(names);
    }
    (years.len() >= 2 && next as usize == cols).then_some(first.col as usize)
}

fn contains(ctx: &Ctx, cell: &TableCell) -> bool {
    let area = cell.rect.grow(EDGE);
    cell.words.iter().all(|&w| {
        let word = ctx.word(w);
        let b = word.bbox;
        !word.rotated
            && b.finite()
            && b.w > 0.0
            && b.h > 0.0
            && b.x >= area.x
            && b.y >= area.y
            && b.right() <= area.right()
            && b.bottom() <= area.bottom()
    })
}

// Preserve both levels of the original header before generic column
// or row splitters can remove blank cells or divide period captions.
pub(super) fn headed(ctx: &Ctx, table: &TableNode) -> Option<TableNode> {
    if table.cols < 3
        || table.rows < 3
        || !table
            .cells
            .iter()
            .any(|c| c.row == 0 && (c.colspan > 1 || c.rowspan == 2))
    {
        return None;
    }
    let depth = if table
        .cells
        .iter()
        .any(|c| c.row == 0 && c.colspan == table.cols)
        && table
            .cells
            .iter()
            .any(|c| c.row == 1 && c.col == 0 && c.rowspan == 2)
    {
        3
    } else {
        2
    };
    let mut out = split(ctx, table, depth)?;
    let n = out.cells.partition_point(|c| c.row < depth);
    if !out.cells.iter().all(|c| contains(ctx, c)) {
        return None;
    }
    for c in &mut out.cells[..n] {
        c.header = true;
    }
    Some(out)
}

/// Preserve every original column and the leading, unpainted header.
/// Reject any ambiguous, missing or overlapping destination before making
/// a change. Numbers are only a check on the boundaries, never a sort key.
pub(super) fn read(ctx: &Ctx, table: &TableNode) -> Option<TableNode> {
    split(ctx, table, 1)
}

fn split(ctx: &Ctx, table: &TableNode, header: u32) -> Option<TableNode> {
    let rows = bands(ctx, table)?;
    let cols = table.cols as usize;
    let slots = rows.len() * cols;
    let count: usize = table.cells.iter().map(|cell| cell.words.len()).sum();
    if slots > 4 * (count + cols) {
        return None;
    }
    let mut body = vec![None; slots];
    let mut head = Vec::new();
    let mut spans = vec![0; slots];
    for c in &table.cells {
        let rect = c.rect;
        if !rect.finite() {
            return None;
        }
        if rect.bottom() <= rows[0].y + EDGE {
            if c.row >= header
                || c.rowspan == 0
                || c.rowspan > header - c.row
                || (c.row + c.rowspan == header && (rect.bottom() - rows[0].y).abs() > EDGE)
            {
                return None;
            }
            head.push(c.clone());
            continue;
        }
        if c.colspan != 1 || c.col >= table.cols || c.row < header {
            return None;
        }
        let start = edge(&rows, rect.y)?;
        let end = edge(&rows, rect.bottom())?;
        if end <= start {
            return None;
        }

        for (r, b) in rows.iter().enumerate().take(end).skip(start) {
            let pos = r * cols + c.col as usize;
            spans[pos] = start;
            let dest = &mut body[pos];
            if dest.is_some() {
                return None;
            }
            *dest = Some(TableCell {
                row: header + r as u32,
                col: c.col,
                rowspan: 1,
                colspan: 1,
                header: false,
                words: Vec::new(),
                rect: Rect::new(rect.x, b.y, rect.w, b.h),
            });
        }
        for &id in &c.words {
            let w = ctx.word(id);
            let r = rows.partition_point(|b| b.bottom() <= w.bbox.cy());
            if !(start..end).contains(&r)
                || w.rotated
                || !w.bbox.finite()
                || w.bbox.h <= 0.0
                || rows[r].overlap_y(&w.bbox) < 0.8 * w.bbox.h
            {
                return None;
            }
            body[r * cols + c.col as usize].as_mut()?.words.push(id);
        }
    }
    let body = body.into_iter().collect::<Option<Vec<_>>>()?;
    // A numeric stub or a level number cannot establish a dated measure.
    let measure = if header >= 2 {
        measure_start(ctx, &head, cols, header, &body)?
    } else {
        1
    };
    if head.is_empty() || !records(ctx, &body, cols, &spans, measure) {
        return None;
    }
    head.extend(body);
    Some(TableNode {
        rows: header + rows.len() as u32,
        cells: head,
        bbox: table.bbox,
        cols: table.cols,
        ruled: true,
        modelled: false,
        confidence: table.confidence,
    })
}
