//! A heading centered over repeated subcolumns can be cut into
//! separate cells by vertical rules. Reassemble only a single printed
//! phrase with a complete, identical sequence of labels below it.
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

fn repeated(ctx: &Ctx, upper: &[Cell], lower: &[Cell], cols: u32) -> Option<Vec<Cell>> {
    if lower.len() != cols as usize - 1
        || lower.iter().enumerate().any(|(i, c)| {
            c.col as usize != i + 1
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
        let start = 1 + (i * width) as u32;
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

pub(in crate::layout) fn restore(ctx: &Ctx, t: &mut Element) {
    if !(3..=32).contains(&t.cols) || t.rows < 4 || t.cells.len() > 50_000 {
        return;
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
    if head[left].col == 0 {
        left += 1
    }
    let right = mid + usize::from(head[mid].col == 0);
    let (upper, lower) = (&head[left..mid], &head[right..]);
    if t.cols == 3 && t.evidence == crate::layout::Evidence::Layout {
        if let Some((date, pair)) = measured_pair(ctx, upper, lower, &t.cells[count..]) {
            t.cells.splice(right..count, pair);
            t.cells.splice(left..mid, [date]);
        }
    } else if let Some(titles) = repeated(ctx, upper, lower, t.cols) {
        t.cells.splice(left..mid, titles);
    }
}
