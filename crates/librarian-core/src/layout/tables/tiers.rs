//! Group names on the first line of a heading that were cut or joined at the
//! wrong columns. The complete line of labels below them settles the spans.
use super::{Ctx, Line, Rect, TableCell, TableNode, split_line, union_all};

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
