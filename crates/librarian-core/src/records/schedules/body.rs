//! Find one repeated row shape from independent native amounts. Never
//! infer a zero for a blank, combine adjacent tokens or move a sign.
use super::{MAX_COLS, Mark, PrintedRow, PrintedSlot, amounts, quote};
use crate::layout::PageInput;

fn marker(text: &str) -> bool {
    matches!(text, "…" | "N/A" | "n/a" | "n.a." | "-" | "−" | "–" | "—")
        || (2..=12).contains(&text.len()) && text.bytes().all(|c| c == b'.')
        || matches!(text, "*" | "**" | "***")
        || amounts::parenthesized_marker(text)
}
fn year(text: &str) -> bool {
    text.len() == 4
        && (text.starts_with("19") || text.starts_with("20"))
        && text.bytes().all(|c| c.is_ascii_digit())
}

pub(super) struct Row {
    pub index: usize,
    pub y: f32,
    pub em: f32,
    start: usize,
    width: usize,
    starts: Vec<usize>,
}

fn median(mut xs: Vec<f32>) -> f32 {
    xs.sort_by(f32::total_cmp);
    (xs[xs.len() / 2] + xs[(xs.len() - 1) / 2]) * 0.5
}

// Preserve a small, raised reference in front of a figure or printed placeholder. Keep it in
// the same ruled cell. Do not append it to the signed digit string.
fn raised(a: Mark<'_>, b: Mark<'_>) -> bool {
    let gap = b.left - a.right;
    let shift = b.baseline - a.baseline;
    crate::layout::raised_digits(a.text, a.em, b.em, gap, shift)
        && (amounts::amount(b.text).is_some() || marker(b.text))
}

pub(super) fn row(line: &[Mark<'_>], index: usize) -> Option<Row> {
    if !(2..=256).contains(&line.len()) {
        return None;
    }
    let mut start = line.len();
    for w in line.iter().rev() {
        if !marker(w.text) && amounts::amount(w.text).is_none() {
            break;
        }
        start -= 1;
        if line.len() - start > MAX_COLS * 2 {
            return None;
        }
    }
    if start == 0
        || !line[..start]
            .iter()
            .any(|w| w.text.chars().any(char::is_alphabetic))
    {
        return None;
    }
    let last = line[start - 1].text;
    if matches!(last, "+" | "(" | ")" | "$" | "€" | "£" | "¥" | "₹" | "%")
        || amounts::sign_at_edge(last)
    {
        return None;
    }
    let starts: Vec<_> = (start..line.len())
        .filter(|&i| line.get(i + 1).is_none_or(|&next| !raised(line[i], next)))
        .collect();
    // A reference above a placeholder cannot establish a row of amounts.
    if starts.len() > MAX_COLS
        || !starts
            .iter()
            .any(|&i| !marker(line[i].text) && !year(line[i].text))
    {
        return None;
    }
    let em = median(starts.iter().map(|&i| line[i].em).collect());
    let width = starts.len();
    Some(Row {
        index,
        y: median(line.iter().map(|w| w.y).collect()),
        em,
        start,
        width,
        starts,
    })
}

pub(super) struct Grid {
    pub xs: Vec<f32>,
    pub em: f32,
    pub start: usize,
    pub y: f32,
}

// Rank widths by the number of tokens in complete rows. Every column
// must independently repeat a digit position or edge across multiple rows.
pub(super) fn find(rows: &[Row], lines: &[Vec<Mark<'_>>]) -> Option<Grid> {
    let mut sizes = [0usize; MAX_COLS + 1];
    for r in rows {
        sizes[r.width] += 1;
    }
    let n = (2..=MAX_COLS)
        .filter(|&i| sizes[i] >= 3)
        .max_by_key(|&i| sizes[i] * i)?;
    let full = rows.iter().filter(|r| r.width == n).collect::<Vec<_>>();
    let em = median(full.iter().map(|r| r.em).collect());
    let mut xs = Vec::new();
    for j in 0..n {
        let values = full
            .iter()
            .map(|r| lines[r.index][r.starts[j]])
            .filter(|v| !marker(v.text))
            .collect::<Vec<_>>();
        if values.len() < 2 {
            return None;
        }
        let x = median(values.iter().map(|w| w.x()).collect());
        let left = median(values.iter().map(|w| w.left).collect());
        let right = median(values.iter().map(|w| w.right).collect());
        let support = |f: fn(&Mark<'_>) -> f32, base: f32| {
            values
                .iter()
                .filter(|w| (f(w) - base).abs() <= em * 0.8)
                .count()
        };
        if support(|w| w.x(), x)
            .max(support(|w| w.right, right))
            .max(support(|w| w.left, left))
            * 3
            < values.len() * 2
        {
            return None;
        }
        xs.push(x);
    }
    if xs.windows(2).any(|pair| pair[1] - pair[0] < em * 1.2) {
        return None;
    }
    let first = rows.iter().find(|r| {
        let line = &lines[r.index];
        r.width >= 2
            && r.width <= n
            && line[r.start - 1].x() < xs[0]
            && r.starts
                .iter()
                .all(|&i| xs.iter().any(|x| (line[i].x() - x).abs() <= em * 2.5))
    })?;
    Some(Grid {
        xs,
        em,
        start: first.index,
        y: first.y,
    })
}

pub(super) fn project(
    row: &Row,
    page: &PageInput,
    line: &[Mark<'_>],
    edges: &[f32],
    em: f32,
) -> Option<PrintedRow> {
    if row.width >= edges.len()
        || line[..row.start]
            .iter()
            .any(|w| w.right > edges[0] + 0.15 * em || amounts::amount(w.text).is_some())
    {
        return None;
    }
    let mut slots = Vec::new();
    let mut next = row.start;
    let baseline = median(row.starts.iter().map(|&k| line[k].baseline).collect());
    // A dash in the previous column could also be a detached minus.
    // Preserve the underlying words and decline the association.
    if row
        .starts
        .windows(2)
        .any(|p| matches!(line[p[0]].text, "-" | "−" | "–" | "—") && !marker(line[p[1]].text))
    {
        return None;
    }
    for &k in &row.starts {
        let w = &line[k];
        let j = edges.partition_point(|&x| x <= w.x()).checked_sub(1)?;
        // A token on the divider could belong to either side.
        if j < slots.len()
            || w.x() == edges[j]
            || j + 1 >= edges.len()
            || w.left < edges[j] - 0.15 * em
            || w.right > edges[j + 1] + 0.15 * em
        {
            return None;
        }
        let src = &page.words[w.id as usize];
        if src.superscript_start.is_some()
            || !src.scripts.is_empty()
            || w.em < em * 0.80
            || w.baseline <= 0.
            || (baseline - w.baseline).abs() > 0.24 * em
            || w.em > em * 1.55
        {
            return None;
        }
        let raised_prefix = match k - next {
            0 => None,
            1 if raised(line[next], *w)
                && line[next].left >= edges[j]
                && line[next].right <= edges[j + 1] =>
            {
                let prefix = &page.words[line[next].id as usize];
                if prefix.superscript_start.is_some() || !prefix.scripts.is_empty() {
                    return None;
                }
                Some(quote(page, vec![line[next].id]))
            }
            _ => return None,
        };
        next = k + 1;
        slots.resize_with(j, || None);
        slots.push(Some(PrintedSlot {
            word: w.id,
            text: w.text.to_owned(),
            marker: marker(w.text),
            raised_prefix,
        }));
    }
    slots.resize_with(edges.len() - 1, || None);
    let label = quote(page, line[..row.start].iter().map(|w| w.id).collect());
    Some(PrintedRow {
        label,
        slots,
        lead_in: Vec::new(),
    })
}
// A ruled row can have its amounts vertically centered between two lines
// of one label. Join only a complete, isolated band, with both horizontal
// edges spanning the label and all amounts. Keep the word order within
// each label line. Never join across a rule or a second set of numbers.
pub(super) fn wrapped<'a>(
    lines: &mut [Vec<Mark<'a>>],
    page: &PageInput,
    edges: &[f32],
    em: f32,
) -> bool {
    let mut bars: Vec<_> = page
        .rules
        .iter()
        .filter(|r| {
            r.h < 0.35 * em && r.x < edges[0] && r.right() >= edges[edges.len() - 1] - 0.15 * em
        })
        .collect();
    if bars.len() < 2 {
        return false;
    }
    bars.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut changed = false;
    let mut i = 0;
    while i + 2 < lines.len() {
        let Some(a) = lines[i].first() else {
            i += 1;
            continue;
        };
        let Some([upper, amounts, lower]) = lines[i..].first_chunk::<3>() else {
            break;
        };
        let next = i + 3;
        let prev = i.checked_sub(1);
        i += 1;
        if amounts.is_empty()
            || !amounts.iter().all(|w| w.left >= edges[0])
            || ![upper, lower].iter().all(|l| {
                !l.is_empty()
                    && l.iter().all(|w| w.right < edges[0])
                    && l.iter().any(|w| w.text.chars().any(char::is_alphabetic))
            })
        {
            continue;
        }
        let combined: Vec<_> = upper.iter().chain(lower).chain(amounts).copied().collect();
        let Some(shape) = row(&combined, i) else {
            continue;
        };
        if shape.start != upper.len() + lower.len() || shape.width + 1 != edges.len() {
            continue;
        }
        let y = median(shape.starts.iter().map(|&k| combined[k].y).collect());
        let cut = bars.partition_point(|r| r.y < y);
        if cut == 0 || cut == bars.len() {
            continue;
        }
        let top = bars[cut - 1];
        let bottom = bars[cut];
        let h = bottom.y - top.y;
        let mid = (top.y + bottom.y) * 0.5;
        let margin = em * 0.15;
        if !(1.7 * em..=3.6 * em).contains(&h)
            || (y - mid).abs() > 0.22 * em
            || (a.left - lower[0].left).abs() > 0.50 * em
            || prev.is_some_and(|p| lines[p].iter().any(|w| w.y > top.y))
            || lines
                .get(next)
                .is_some_and(|l| l.iter().any(|w| w.y < bottom.y))
            || !amounts
                .iter()
                .all(|w| w.y > top.y + margin && w.y < bottom.y - margin)
            || !shape
                .starts
                .iter()
                .all(|&k| (combined[k].y - y).abs() < em * 0.25)
            || !upper.iter().all(|w| {
                w.y > top.y + margin && w.y < mid - margin && w.left >= top.x.max(bottom.x) - margin
            })
            || !lower.iter().all(|w| {
                w.y < bottom.y - margin
                    && w.y > mid + margin
                    && w.left >= top.x.max(bottom.x) - margin
            })
        {
            continue;
        }
        if !project(&shape, page, &combined, edges, em)
            .is_some_and(|r| r.slots.iter().all(Option::is_some))
        {
            continue;
        }
        lines[i - 1].clear();
        lines[i] = combined;
        lines[i + 1].clear();
        changed = true;
        i = next;
    }
    changed
}
