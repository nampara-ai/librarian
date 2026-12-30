//! A heading centered over repeated subcolumns can be cut into
//! separate cells by vertical rules. Reassemble only a single printed
//! phrase with a complete, identical sequence of labels below it.
//! Painted bands with an independent scale also mark grouped headings.
//! The existing columns determine the candidate widths.
use super::{Ctx, Element, Rect, lines_from, split_line};
use crate::layout::{Cell, Origin, blocks::cell_text};

fn clean(ctx: &Ctx, c: &Cell) -> bool {
    c.words.len() <= 48
        && c.words.iter().all(|&id| {
            let w = ctx.word(id);
            w.origin == Origin::Native && !w.hidden && !w.rotated && !w.reread && !w.leftward
        })
}

// Adjoining calendar fragments are one title only if the last
// token is its sole year. Never coalesce two annual columns.
fn calendar(title: &str) -> bool {
    let mut words = title.split_whitespace();
    let Some(month) = words.next() else {
        return false;
    };
    let month = month.trim_end_matches('.');
    if !(3..=9).contains(&month.len()) || !month.is_ascii() {
        return false;
    }
    let Some(index) = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ]
    .iter()
    .position(|m| m.eq_ignore_ascii_case(month) || m[..3].eq_ignore_ascii_case(month)) else {
        return false;
    };
    let Some(year) = words.next_back() else {
        return false;
    };
    if year.len() != 4 || !matches!(year.parse::<u16>(), Ok(1800..=2199)) {
        return false;
    }
    let Some(d) = words.next() else { return false };
    let bound = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][index];
    let d = d.strip_suffix(',').unwrap_or(d);
    !d.is_empty()
        && d.len() <= 2
        && d.bytes().all(|c| c.is_ascii_digit())
        && d.parse::<u8>().is_ok_and(|v| (1..=bound).contains(&v))
        && words.next().is_none()
}

fn centered(ctx: &Ctx, cells: &[Cell], width: u32, under: Rect) -> Option<Cell> {
    let anchor = cells.first()?;
    let bbox = cells
        .iter()
        .filter(|c| c.bbox.w > 0. && c.bbox.h > 0.)
        .map(|c| c.bbox)
        .reduce(|a, b| a.union(&b))?;
    let words = cells
        .iter()
        .flat_map(|c| c.words.iter().copied())
        .collect::<Vec<_>>();
    let lines = lines_from(ctx, &words);
    let [line] = lines.as_slice() else {
        return None;
    };
    if line.words != words
        || split_line(ctx, line, 0.78).len() != 1
        || (line.bbox.cx() - under.cx()).abs()
            > (0.24 * under.w / width as f32).min(1.45 * line.size.max(1.))
    {
        return None;
    }
    if cells.len() == 1 {
        return Some(anchor.clone());
    }
    if cells.iter().filter(|c| !c.words.is_empty()).count() < 2
        || words
            .iter()
            .filter(|&&id| matches!(ctx.word(id).text.parse::<u16>(), Ok(1800..=2199)))
            .count()
            > 1
    {
        return None;
    }
    let composed = cell_text(ctx, &words);
    // A gap at an outer rule is evidence only when both date parts
    // actually occur and the complete date is centered on the leaves.
    if cells.iter().any(|c| c.words.is_empty()) && !calendar(&composed.text) {
        return None;
    }
    Some(Cell {
        colspan: width,
        bbox,
        words,
        text: composed.text,
        spans: composed.spans,
        ..anchor.clone()
    })
}

// A model can put a divider between adjacent words of one heading.
// Only remove it when the page draws that divider through the repeated
// labels below, starting underneath the heading's printed text.
fn drawn_below(ctx: &Ctx, titles: &[Cell], labels: &[Cell]) -> bool {
    if titles.len() == 1 {
        return true;
    }
    let Some(ink) = titles
        .iter()
        .flat_map(|c| &c.words)
        .map(|&i| ctx.word(i).bbox)
        .reduce(|a, b| a.union(&b))
    else {
        return false;
    };
    if ink.h <= 0. || titles.len().saturating_mul(ctx.page.rules.len()) > 100_000 {
        return false;
    }
    titles[1..].iter().all(|c| {
        let Some(leaf) = labels.iter().find(|l| l.col == c.col) else {
            return false;
        };
        let x = leaf.bbox.x;
        let tolerance = (0.16 * leaf.bbox.w).min(ink.h);
        if tolerance <= 0. || x <= ink.x || x >= ink.right() {
            return false;
        }
        let mut found = false;
        for r in &ctx.page.rules {
            if r.w > 1.5 || r.h < 0.6 * ink.h || (r.cx() - x).abs() > tolerance {
                continue;
            }
            if r.y < ink.bottom() - 0.15 * ink.h && r.bottom() > ink.y + 0.15 * ink.h {
                return false;
            }
            found |= r.y >= ink.bottom() - 0.15 * ink.h
                && r.y <= leaf.bbox.cy()
                && r.bottom() >= leaf.bbox.cy();
        }
        found
    })
}

fn repeated(
    ctx: &Ctx,
    upper: &[Cell],
    lower: &[Cell],
    cols: u32,
    modelled: bool,
) -> Option<Vec<Cell>> {
    let base = if modelled { lower.first()?.col } else { 1 };
    if base == 0
        || base >= cols
        || lower.len() != (cols - base) as usize
        || lower.iter().enumerate().any(|(i, c)| {
            c.col as usize != i + base as usize
                || c.rowspan != 1
                || c.colspan != 1
                || !c.header
                || c.words.is_empty()
                || !clean(ctx, c)
        })
    {
        return None;
    }
    let width = (2..=lower.len() / 2).find(|&n| {
        lower.len().is_multiple_of(n)
            && lower[n..].iter().zip(lower).all(|(a, b)| a.text == b.text)
            && lower[..n].iter().any(|c| c.text != lower[0].text)
    })?;
    let count = lower.len() / width;
    if upper.len() <= count {
        return None;
    }
    let mut rest = upper;
    let mut output: Vec<Cell> = Vec::with_capacity(count);
    let mut anchored = false;
    for i in 0..count {
        let start = base + (i * width) as u32;
        let end = start + width as u32;
        let mut at = start;
        let mut n = 0;
        while at < end {
            let c = rest.get(n)?;
            if c.col != at || c.colspan == 0 || c.rowspan != 1 || !c.header || !clean(ctx, c) {
                return None;
            }
            n += 1;
            at = at.checked_add(c.colspan)?;
        }
        if at != end {
            return None;
        }
        let below = &lower[i * width..(i + 1) * width];
        let under = below.iter().map(|c| c.bbox).reduce(|a, b| a.union(&b))?;
        let title = centered(ctx, &rest[..n], width as u32, under)?;
        if modelled && !drawn_below(ctx, &rest[..n], below) {
            return None;
        }
        if output.iter().any(|prev| prev.text == title.text) {
            return None;
        }
        anchored |= n == 1;
        output.push(title);
        rest = &rest[n..];
    }
    if !rest.is_empty() || (!anchored && !output.iter().all(|c| calendar(&c.text))) {
        return None;
    }
    Some(output)
}

// Some borderless tables have two independently typeset leaf names
// inside a single box under a date. Insist on two numeric tracks and
// a printed percentage marker on just one side at several baselines.
fn measured_pair(
    ctx: &Ctx,
    upper: &[Cell],
    lower: &[Cell],
    body: &[Cell],
) -> Option<(Cell, Vec<Cell>)> {
    let [leaf] = lower else { return None };
    if leaf.col != 1
        || leaf.colspan != 2
        || leaf.rowspan != 1
        || !leaf.header
        || leaf.words.len() != 2
        || !clean(ctx, leaf)
    {
        return None;
    }
    let lines = lines_from(ctx, &leaf.words);
    let [line] = lines.as_slice() else {
        return None;
    };
    let parts = split_line(ctx, line, 2.0);
    let [left, right] = parts.as_slice() else {
        return None;
    };
    if line.words != leaf.words
        || !line
            .words
            .iter()
            .all(|&i| ctx.word(i).text.chars().all(char::is_alphabetic))
    {
        return None;
    }
    let mut side = None;
    let mut count = 0;
    let mut gap = (left.bbox.right(), right.bbox.x);
    for row in body.chunk_by(|a, b| a.row == b.row).take(12) {
        let [_, a, b] = row else { return None };
        if a.col != 1
            || b.col != 2
            || a.colspan != 1
            || b.colspan != 1
            || a.rowspan != 1
            || b.rowspan != 1
            || !clean(ctx, a)
            || !clean(ctx, b)
        {
            return None;
        }
        if a.words.is_empty() || b.words.is_empty() {
            continue;
        }
        let digit = |c: &Cell| c.text.chars().any(|v| v.is_ascii_digit());
        if !digit(a) || !digit(b) {
            continue;
        }
        let percent = |c: &Cell| c.text.trim_end().ends_with('%');
        if percent(a) == percent(b) || *side.get_or_insert(percent(b)) != percent(b) {
            return None;
        }
        let av = lines_from(ctx, &a.words);
        let bv = lines_from(ctx, &b.words);
        let ([x], [y]) = (av.as_slice(), bv.as_slice()) else {
            return None;
        };
        if !super::paired_rows::entry(ctx, x)?
            || !super::paired_rows::entry(ctx, y)?
            || (x.baseline - y.baseline).abs() > 0.36 * x.size.min(y.size).max(1.)
        {
            return None;
        }
        gap.0 = gap.0.max(x.bbox.right());
        gap.1 = gap.1.min(y.bbox.x);
        if gap.0 >= gap.1 {
            return None;
        }
        count += 1;
    }
    if count < 2 {
        return None;
    }
    if upper.is_empty()
        || upper[0].col != 1
        || upper
            .iter()
            .any(|c| !c.header || c.rowspan != 1 || !clean(ctx, c))
        || !matches!(upper,[one] if one.colspan==2)
            && !matches!(upper,[a,b] if a.colspan==1&&b.col==2&&b.colspan==1)
    {
        return None;
    }
    let date = centered(ctx, upper, 2, leaf.bbox)?;
    if !calendar(&date.text) {
        return None;
    }
    let pair = parts
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let field = cell_text(ctx, &p.words);
            Cell {
                col: i as u32 + 1,
                colspan: 1,
                text: field.text,
                spans: field.spans,
                words: p.words,
                bbox: p.bbox,
                ..leaf.clone()
            }
        })
        .collect();
    Some((date, pair))
}

// Compare printed integers or the varying part of a slash-separated
// label. Never guess a locale, a rollover, or a missing intermediate value.
fn ordered_range(leaves: &[Cell]) -> bool {
    fn ordinal(label: &str) -> Option<(Option<&str>, u32)> {
        let (prefix, number) = match label.split_once('/') {
            Some((left, right)) if !left.is_empty() && left.bytes().all(|b| b.is_ascii_digit()) => {
                (Some(left), right)
            }
            Some(_) => return None,
            None => (None, label),
        };
        if !number.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        Some((prefix, number.parse().ok()?))
    }

    let mut direction = None;
    leaves.windows(2).all(|pair| {
        let (Some((left, a)), Some((right, b))) = (ordinal(&pair[0].text), ordinal(&pair[1].text))
        else {
            return false;
        };
        let step = a.cmp(&b);
        left == right && a != b && *direction.get_or_insert(step) == step
    })
}

// A schedule can center a printed range over a run of smaller fields.
// Keep a trailing, unlabelled slot in the span. The two endpoints, a
// closed frame and the row-spanning neighbors all have to agree.
fn range_heading(
    ctx: &Ctx,
    head: &[Cell],
    leaves: &[Cell],
) -> Option<(std::ops::Range<usize>, Cell)> {
    let base = leaves.first()?.col as usize;
    let end = base.checked_add(leaves.len())?;
    if base == 0
        || end >= head.len()
        || leaves.len() < 3
        || !head.iter().enumerate().all(|(i, c)| {
            c.header
                && c.col as usize == i
                && c.colspan == 1
                && c.rowspan == if (base..end).contains(&i) { 1 } else { 2 }
        })
        || leaves.iter().enumerate().any(|(i, c)| {
            c.col as usize != base + i || c.rowspan != 1 || c.colspan != 1 || !clean(ctx, c)
        })
    {
        return None;
    }
    let cells = &head[base..end];
    if !cells.iter().all(|c| clean(ctx, c)) {
        return None;
    }
    let ids: Vec<_> = cells.iter().flat_map(|c| c.words.iter().copied()).collect();
    let [first, dash, last] = ids.as_slice() else {
        return None;
    };
    let a = ctx.word(*first);
    let b = ctx.word(*last);
    let n = leaves.iter().take_while(|c| !c.words.is_empty()).count();
    if n < 3
        || leaves[n..].iter().any(|c| !c.words.is_empty())
        || !matches!(ctx.word(*dash).text.as_str(), "-" | "–" | "—")
        || a.text == b.text
        || a.text != leaves[0].text
        || b.text != leaves[n - 1].text
        || leaves.len() - n > 1
        || leaves[..n].iter().any(|c| c.words.len() != 1)
        || !ordered_range(&leaves[..n])
    {
        return None;
    }
    let lines = lines_from(ctx, &ids);
    let [line] = lines.as_slice() else {
        return None;
    };
    let mut xs: Vec<_> = leaves.iter().map(|c| c.bbox.x).collect();
    xs.push(leaves.last()?.bbox.right());
    let ys = [cells[0].bbox.y, leaves[0].bbox.y];
    let frames = crate::layout::lattice::closed_cells(ctx.page, &xs, &ys);
    let [frame] = frames.as_slice() else {
        return None;
    };
    if frame.colspan as usize != leaves.len()
        || line.words != ids
        || split_line(ctx, line, 0.75).len() != 1
        || (line.bbox.cx() - frame.rect.cx()).abs() > line.size.max(1.)
        || !frame.rect.contains_center(&line.bbox)
    {
        return None;
    }
    let title = cell_text(ctx, &ids);
    Some((
        base..end,
        Cell {
            words: ids,
            text: title.text,
            spans: title.spans,
            bbox: frame.rect,
            colspan: frame.colspan,
            ..cells[0].clone()
        },
    ))
}

// In some ruled schedules two painted bands specify the header. The top
// one stops at the stub. The next one covers the stub and an entire
// sequence of numbers or adjacent intervals. Neither is a data row.
fn scale_heading(
    ctx: &Ctx,
    head: &[Cell],
    lower: &[Cell],
) -> Option<(std::ops::Range<usize>, Cell)> {
    let n = lower.len();
    let valid = |cell: &Cell| {
        cell.rowspan == 1
            && cell.legend_col.is_none()
            && clean(ctx, cell)
            && cell.bbox.finite()
            && cell.bbox.w > 0.
            && cell.bbox.h > 0.
    };
    if n < 5
        || head.len() < 2
        || head[0].colspan != 1
        || head[0].words.is_empty()
        || !head[0].text.chars().any(char::is_alphabetic)
        || !lower[0].text.chars().any(char::is_alphabetic)
        || lower
            .iter()
            .enumerate()
            .any(|(i, c)| c.col as usize != i || c.colspan != 1 || c.words.is_empty() || !valid(c))
    {
        return None;
    }
    // Column refinement can stop at the first divider crossing the title.
    // Match the edges of that partial span to the complete lower scale.
    let mut start = 0usize;
    for cell in head {
        let end = start.checked_add(cell.colspan as usize)?;
        if !cell.header
            || !valid(cell)
            || cell.col as usize != start
            || end <= start
            || end > n
            || (cell.colspan > 1 && cell.words.is_empty())
            || (cell.bbox.x - lower[start].bbox.x).abs() > 0.6
            || (cell.bbox.right() - lower[end - 1].bbox.right()).abs() > 0.6
        {
            return None;
        }
        start = end;
    }
    if start != n {
        return None;
    }
    let mut headings = head[1..].iter().filter(|c| !c.words.is_empty());
    let title = headings.next()?;
    if headings.next().is_some()
        || !title.text.chars().any(char::is_alphabetic)
        || title.text.chars().any(char::is_numeric)
    {
        return None;
    }
    let left = head[1].bbox;
    let top = left.union(&head.last()?.bbox);
    let bottom = lower[0].bbox.union(&lower.last()?.bbox);
    let painted = |r: Rect| {
        ctx.page.fills.iter().any(|f| {
            f.finite()
                && (f.x - r.x).abs() <= 0.6
                && (f.right() - r.right()).abs() <= 0.6
                && (f.y - r.y).abs() <= 0.6
                && (f.bottom() - r.bottom()).abs() <= 0.6
        })
    };
    if (top.bottom() - bottom.y).abs() > 0.6
        || !painted(top)
        || !painted(bottom)
        || ctx.page.rules.iter().any(|r| {
            r.h > 0.6 * top.h
                && r.w < 1.
                && r.cx() > top.x + 0.6
                && r.cx() < top.right() - 0.6
                && r.y < top.cy()
                && r.bottom() > top.cy()
        })
    {
        return None;
    }
    let lines = lines_from(ctx, &title.words);
    let [line] = lines.as_slice() else {
        return None;
    };
    if line.words != title.words
        || !top.contains_center(&line.bbox)
        || split_line(ctx, line, 0.78).len() != 1
        || (line.bbox.cx() - top.cx()).abs() > line.size.max(1.)
    {
        return None;
    }
    let number = |t: &str| {
        if t.bytes().all(|b| b.is_ascii_digit()) {
            t.parse::<u32>().ok()
        } else {
            None
        }
    };
    let mut last = None;
    let mut intervals = None;
    for c in &lower[1..] {
        let mut s = c.text.as_str();
        if c.col as usize == n - 1 {
            s = s.strip_suffix('+').unwrap_or(s);
        }
        let (first, end) = match s.split_once(['-', '–']) {
            Some((a, b)) => (a.trim_end(), Some(b.trim_start())),
            None => (s, None),
        };
        let value = number(first)?;
        if *intervals.get_or_insert(end.is_some()) != end.is_some() {
            return None;
        }
        last = Some(if let Some(stop) = end {
            let stop = number(stop)?;
            if stop <= value || last.is_some_and(|v| v != value) {
                return None;
            }
            stop
        } else {
            if last.is_some_and(|v| v >= value) {
                return None;
            }
            value
        });
    }
    Some((
        1..head.len(),
        Cell {
            col: 1,
            colspan: (n - 1) as u32,
            bbox: top,
            ..title.clone()
        },
    ))
}

pub(in crate::layout) fn restore(ctx: &Ctx, t: &mut Element) {
    if !(3..=32).contains(&t.cols) || t.rows < 4 || t.cells.len() > 50_000 {
        return;
    }
    if t.evidence == crate::layout::Evidence::Ruling {
        let mid = t.cells.iter().take_while(|c| c.row == 0).count();
        let end = mid + t.cells[mid..].iter().take_while(|c| c.row == 1).count();
        let cols = t.cols as usize;
        let heading = || {
            let head = &t.cells[..mid];
            let next = &t.cells[mid..end];
            if mid == cols
                && let Some(found) = range_heading(ctx, head, next)
            {
                return Some(found);
            }
            if next.len() == cols {
                return scale_heading(ctx, head, next);
            }
            None
        };
        if mid <= cols
            && end > mid
            && end - mid <= cols
            && !t.cells[end..].iter().any(|c| c.row < 2 || c.header)
            && let Some((span, title)) = heading()
        {
            for c in &mut t.cells[mid..end] {
                c.header = true;
            }
            t.cells.splice(span, [title]);
            return;
        }
    }
    let count = t.cells.iter().take_while(|c| c.header).count();
    if !(3..=192).contains(&count) || count == t.cells.len() {
        return;
    }
    let leaf = t.cells[count - 1].row;
    if !(1..=5).contains(&leaf) || t.cells[count].row != leaf + 1 {
        return;
    }
    let head = &t.cells[..count];
    if !head
        .windows(2)
        .all(|p| (p[0].row, p[0].col) < (p[1].row, p[1].col))
    {
        return;
    }
    let mut left = head.partition_point(|c| c.row < leaf - 1);
    let mid = head.partition_point(|c| c.row < leaf);
    if left == mid {
        return;
    }
    let modelled = t.evidence == crate::layout::Evidence::Model;
    if modelled {
        let (a, b) = (&head[left], &head[mid]);
        if a.col != 0
            || b.col != 0
            || a.colspan != b.colspan
            || a.rowspan != 1
            || b.rowspan != 1
            || !a.words.is_empty()
            || b.words.is_empty()
            || !clean(ctx, b)
        {
            return;
        }
    }
    if head[left].col == 0 {
        left += 1
    }
    let right = mid + usize::from(head[mid].col == 0);
    let (upper, lower) = (&head[left..mid], &head[right..]);
    if modelled && lower.first().is_none_or(|c| c.col != head[mid].colspan) {
        return;
    }
    if t.cols == 3 && t.evidence == crate::layout::Evidence::Layout {
        if let Some((date, pair)) = measured_pair(ctx, upper, lower, &t.cells[count..]) {
            t.cells.splice(right..count, pair);
            t.cells.splice(left..mid, [date]);
        }
    } else if let Some(titles) = repeated(ctx, upper, lower, t.cols, modelled) {
        t.cells.splice(left..mid, titles);
    }
}
