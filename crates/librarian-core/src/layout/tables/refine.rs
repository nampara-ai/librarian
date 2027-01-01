use super::{TableCell, TableNode};
use crate::layout::Rect;
use crate::layout::geom::{cluster, median, merge_intervals, union_all};
use crate::layout::guide::entitled;
use crate::layout::text::{Ctx, lines_from, list_marker, word_baseline};

fn numbering(text: &str) -> bool {
    list_marker(&format!("{text} x")).is_some_and(|end| end > text.len())
}

fn atom(text: &str) -> bool {
    !numbering(text) && (value(text) || (1..=3).contains(&text.chars().count()))
}

pub(super) fn figure(ctx: &Ctx, piece: &Piece) -> bool {
    let text = content(ctx, &piece.words);
    value(&text) && !numbering(&text)
}

impl TableNode {
    pub(crate) fn crowded(&self, ctx: &Ctx) -> bool {
        let filled: Vec<&TableCell> = self.cells.iter().filter(|c| !c.words.is_empty()).collect();
        let packed = filled
            .iter()
            .filter(|cell| {
                lines_from(ctx, &cell.words)
                    .iter()
                    .filter(|line| value(&content(ctx, &line.words)))
                    .count()
                    >= 3
            })
            .count();
        let abreast = filled.iter().filter(|c| separate(ctx, &c.words)).count();
        (packed >= 2 && packed * 3 >= filled.len())
            || (abreast >= 2 && abreast * 2 >= self.rows as usize)
    }
}

pub(super) struct Piece {
    pub words: Vec<u32>,
    pub anchor: Rect,
    pub size: f32,
}

fn currency(text: &str) -> bool {
    let bare = text.trim_start_matches("US").trim_start_matches(['(', '-']);
    !bare.is_empty() && bare.chars().all(|c| "$€£¥₹".contains(c))
}

fn trailing(text: &str) -> bool {
    text.chars().all(|c| "%)*†‡".contains(c))
}

fn value(text: &str) -> bool {
    let digits = text.chars().filter(char::is_ascii_digit).count();
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    if digits == 0 {
        return letters == 0 && text.contains(['-', '–', '—', '−']);
    }
    digits >= 2 * letters
}

pub(super) fn pieces(ctx: &Ctx, words: &[u32]) -> Vec<Piece> {
    let mut found: Vec<Piece> = Vec::new();
    for line in lines_from(ctx, words) {
        let size = line.size.max(1.0);
        let mut previous: Option<u32> = None;
        let mut sign = false;
        for id in line.words {
            let word = ctx.word(id);
            let joined = previous.is_some_and(|before| {
                let before = ctx.word(before);
                let gap = word.bbox.x - before.bbox.right();
                if sign {
                    gap < 15.0 * size && !currency(&word.text)
                } else if trailing(&word.text) {
                    gap < 1.5 * size
                } else {
                    gap < 0.45 * size
                        && !currency(&word.text)
                        && !(value(&before.text) && value(&word.text))
                }
            });
            match found.last_mut().filter(|_| joined) {
                Some(piece) => {
                    piece.anchor = if sign {
                        word.bbox
                    } else {
                        piece.anchor.union(&word.bbox)
                    };
                    piece.words.push(id);
                }
                None => found.push(Piece {
                    words: vec![id],
                    anchor: word.bbox,
                    size,
                }),
            }
            sign = currency(&word.text);
            previous = Some(id);
        }
    }
    found
}

fn content(ctx: &Ctx, words: &[u32]) -> String {
    words.iter().map(|id| ctx.word(*id).text.as_str()).collect()
}

fn level(ctx: &Ctx, id: u32) -> f32 {
    word_baseline(ctx.word(id))
}

fn nearest(marks: &[f32], at: f32) -> usize {
    (0..marks.len())
        .min_by(|a, b| {
            (marks[*a] - at)
                .abs()
                .total_cmp(&(marks[*b] - at).abs())
                .then(b.cmp(a))
        })
        .unwrap_or(0)
}

/// Two printed lines can each have a label and one amount in different
/// columns, leaving no column with two numbers to vote for a row break.
/// Require the labels to share a left edge and each number to match its
/// own label baseline. Never invent a balance on the empty side.
fn alternating(ctx: &Ctx, table: &TableNode, members: &[usize], lines: &[f32], em: f32) -> bool {
    let [upper, lower] = lines else {
        return false;
    };
    if members.len() != 3 || !table.modelled || lower - upper < 0.9 * em {
        return false;
    }
    let mut left = [f32::INFINITY; 2];
    let mut values = [false; 2];
    let mut labels = [false; 2];
    for &i in members {
        let c = &table.cells[i];
        if c.header || c.colspan != 1 {
            return false;
        }
        if c.col == 0 {
            for &id in &c.words {
                let w = ctx.word(id);
                let at = nearest(lines, level(ctx, id));
                left[at] = left[at].min(w.bbox.x);
                labels[at] |= w.text.contains(char::is_alphabetic);
            }
        } else {
            let text = content(ctx, &c.words);
            if !text.contains(|ch: char| ch.is_ascii_digit()) || !value(&text) {
                return false;
            }
            let at = nearest(lines, level(ctx, c.words[0]));
            if c.words
                .iter()
                .any(|id| (level(ctx, *id) - lines[at]).abs() > 0.25 * em)
            {
                return false;
            }
            values[at] = true;
        }
    }
    labels == [true; 2] && values == [true; 2] && (left[0] - left[1]).abs() < 0.5 * em
}

pub(crate) fn split_rows(ctx: &Ctx, table: &mut TableNode) {
    for row in (0..table.rows).rev() {
        let members: Vec<usize> = (0..table.cells.len())
            .filter(|i| {
                let cell = &table.cells[*i];
                cell.row == row && cell.rowspan == 1 && !cell.words.is_empty()
            })
            .collect();
        let words: Vec<u32> = members
            .iter()
            .flat_map(|i| table.cells[*i].words.iter().copied())
            .collect();
        let mut sizes: Vec<f32> = words.iter().map(|id| ctx.word(*id).size).collect();
        let size = median(&mut sizes).max(1.0);
        let lines: Vec<f32> = cluster(words.iter().map(|id| level(ctx, *id)).collect(), 0.4 * size)
            .into_iter()
            .map(|(mean, _)| mean)
            .collect();
        if lines.len() < 2 {
            continue;
        }
        let mut votes = vec![0usize; lines.len()];
        let mut stacked = 0;
        for index in &members {
            let mut stack = vec![Vec::new(); lines.len()];
            for id in &table.cells[*index].words {
                stack[nearest(&lines, level(ctx, *id))].push(*id);
            }
            let values: Vec<usize> = (0..lines.len())
                .filter(|i| !stack[*i].is_empty() && atom(&content(ctx, &stack[*i])))
                .collect();
            if values.len() >= 2 {
                stacked += 1;
                for line in values {
                    votes[line] += 1;
                }
            }
        }
        let marks: Vec<f32> = match stacked {
            0 if alternating(ctx, table, &members, &lines, size) => lines,
            0 => continue,
            1 if members.len() > 2 => continue,
            _ => lines
                .into_iter()
                .zip(votes)
                .filter(|(_, votes)| votes * 2 >= stacked)
                .map(|(line, _)| line)
                .collect(),
        };
        let extra = marks.len().saturating_sub(1) as u32;
        if extra == 0 {
            continue;
        }
        let mut fresh = Vec::new();
        for cell in &mut table.cells {
            if cell.row > row {
                cell.row += extra;
            } else if cell.row + cell.rowspan > row && (cell.row < row || cell.rowspan > 1) {
                cell.rowspan += extra;
            } else if cell.row == row {
                let mut parts = vec![Vec::new(); marks.len()];
                for id in std::mem::take(&mut cell.words) {
                    parts[nearest(&marks, level(ctx, id))].push(id);
                }
                let whole = cell.rect;
                let edge = |i: usize| match i {
                    0 => whole.y,
                    i if i == marks.len() => whole.bottom(),
                    i => (marks[i - 1] + (marks[i] - marks[i - 1]) * 0.2)
                        .clamp(whole.y, whole.bottom()),
                };
                for (i, words) in parts.into_iter().enumerate() {
                    let rect = Rect::from_edges(whole.x, edge(i), whole.right(), edge(i + 1));
                    if i == 0 {
                        cell.words = words;
                        cell.rect = rect;
                    } else {
                        fresh.push(TableCell {
                            row: row + i as u32,
                            words,
                            rect,
                            ..cell.clone()
                        });
                    }
                }
            }
        }
        table.cells.extend(fresh);
        table.rows += extra;
    }
    table.cells.sort_by_key(|c| (c.row, c.col));
}

fn turning(ctx: &Ctx, table: &TableNode, row: u32) -> Option<f32> {
    let cells: Vec<&TableCell> = table
        .cells
        .iter()
        .filter(|c| c.row == row && c.rowspan == 1 && !c.words.is_empty())
        .collect();
    if cells.iter().filter(|c| c.header).count() * 2 < cells.len() {
        return None;
    }
    let mut turns: Vec<(f32, f32)> = Vec::new();
    for cell in &cells {
        let lines = lines_from(ctx, &cell.words);
        let texts: Vec<String> = lines.iter().map(|l| content(ctx, &l.words)).collect();
        if let Some(at) = (1..lines.len()).find(|i| {
            texts[*i..].iter().all(|t| amount(t)) && texts[..*i].iter().all(|t| !value(t))
        }) {
            turns.push((lines[at - 1].baseline, lines[at].baseline));
        }
    }
    let (above, below) = *turns.first()?;
    let agreed = turns
        .iter()
        .filter(|(a, b)| (a - above).abs() < 2.0 && (b - below).abs() < 2.0)
        .count();
    (agreed * 3 >= cells.len()).then_some(above + (below - above) * 0.2)
}

pub(super) fn part_heading(ctx: &Ctx, table: &mut TableNode) {
    let Some((row, at)) =
        (0..table.rows.min(4)).find_map(|row| Some((row, turning(ctx, table, row)?)))
    else {
        return;
    };
    let mut fresh = Vec::new();
    for cell in &mut table.cells {
        if cell.row > row {
            cell.row += 1;
        } else if cell.row + cell.rowspan > row && (cell.row < row || cell.rowspan > 1) {
            cell.rowspan += 1;
        } else if cell.row == row {
            let (above, below) = std::mem::take(&mut cell.words)
                .into_iter()
                .partition(|id| level(ctx, *id) <= at);
            let whole = cell.rect;
            let middle = at.clamp(whole.y, whole.bottom());
            fresh.push(TableCell {
                row: row + 1,
                header: false,
                words: below,
                rect: Rect::from_edges(whole.x, middle, whole.right(), whole.bottom()),
                ..cell.clone()
            });
            cell.words = above;
            cell.rect = Rect::from_edges(whole.x, whole.y, whole.right(), middle);
        }
    }
    table.cells.extend(fresh);
    table.rows += 1;
    table.cells.sort_by_key(|c| (c.row, c.col));
}

fn underlines(ctx: &Ctx, rule: &Rect) -> bool {
    let above = ctx.page.words.iter().filter(|w| {
        let drop = rule.cy() - word_baseline(w);
        !w.rotated && drop > -0.5 && drop < 0.25 * w.size && w.bbox.overlap_x(rule) > 0.0
    });
    let covered: f32 = merge_intervals(above.map(|w| (w.bbox.x, w.bbox.right())).collect(), 0.0)
        .iter()
        .map(|(from, to)| to.min(rule.right()) - from.max(rule.x))
        .sum();
    covered >= 0.6 * rule.w
}

pub(super) fn drawn_rows(ctx: &Ctx, area: &Rect) -> Vec<f32> {
    let lines: Vec<&Rect> = ctx
        .page
        .rules
        .iter()
        .filter(|r| r.h <= 1.5 && r.cy() > area.y && r.cy() < area.bottom())
        .filter(|r| r.overlap_x(area) > 0.0 && !underlines(ctx, r))
        .collect();
    cluster(lines.iter().map(|r| r.cy()).collect(), 1.0)
        .into_iter()
        .filter(|(at, _)| {
            let spans = lines
                .iter()
                .filter(|r| (r.cy() - at).abs() <= 1.0)
                .map(|r| (r.x.max(area.x), r.right().min(area.right())))
                .collect();
            let covered: f32 = merge_intervals(spans, 1.0).iter().map(|(a, b)| b - a).sum();
            covered >= 0.8 * area.w
        })
        .map(|(at, _)| at)
        .collect()
}

pub(super) fn snap_edges(edges: &mut [f32], drawn: &[f32]) {
    let given = edges.to_vec();
    for index in 1..edges.len().saturating_sub(1) {
        let at = given[index];
        let low = (given[index - 1] + at) / 2.0;
        let high = (at + given[index + 1]) / 2.0;
        if let Some(line) = drawn
            .iter()
            .filter(|y| **y > low && **y < high)
            .min_by(|a, b| (**a - at).abs().total_cmp(&(**b - at).abs()))
        {
            edges[index] = line.max(edges[index - 1]);
        }
    }
}

pub(super) fn columns_of(table: &TableNode) -> Vec<f32> {
    let mut edges = vec![f32::MAX; table.cols as usize + 1];
    edges[0] = table.bbox.x;
    edges[table.cols as usize] = table.bbox.right();
    for cell in table.cells.iter().filter(|c| c.col > 0) {
        let edge = &mut edges[cell.col as usize];
        *edge = edge.min(cell.rect.x);
    }
    for index in (1..edges.len()).rev() {
        if edges[index - 1] > edges[index] {
            edges[index - 1] = edges[index];
        }
    }
    edges
}

// A gap between an amount and its unit can line up in several centered
// labels. A divider through a printed heading needs independent tracks.
// Whole values and labels on the same center line are evidence against it.
fn one_axis(ctx: &Ctx, table: &TableNode, col: u32, at: f32) -> bool {
    let mut heading = false;
    let mut units = 0;
    let mut amounts = 0;
    for c in table
        .cells
        .iter()
        .filter(|c| c.col == col && c.colspan == 1 && !c.words.is_empty())
    {
        if c.words.len() > 128 {
            return false;
        }
        for line in lines_from(ctx, &c.words) {
            let size = line.size.max(1.);
            if (line.bbox.cx() - c.rect.cx()).abs() > 0.35 * size
                || super::split_line(ctx, &line, 0.75).len() != 1
            {
                return false;
            }
            if c.header {
                heading |= line.words.iter().any(|&id| {
                    let w = ctx.word(id);
                    w.bbox.x < at - 0.15 * size
                        && w.bbox.right() > at + 0.15 * size
                        && w.text.contains(char::is_alphabetic)
                });
            } else if line.bbox.x < at && line.bbox.right() > at {
                let mut left = line
                    .words
                    .iter()
                    .filter(|&&id| ctx.word(id).bbox.right() <= at);
                let mut right = line.words.iter().filter(|&&id| ctx.word(id).bbox.x >= at);
                if !left.any(|&id| ctx.word(id).text.contains(|c: char| c.is_ascii_digit()))
                    || !right.any(|&id| ctx.word(id).text.contains(char::is_alphabetic))
                {
                    return false;
                }
                units += 1;
            } else if value(&content(ctx, &line.words)) {
                amounts += 1;
            }
        }
    }
    heading && units >= 2 && amounts >= 2
}

fn corridor(ctx: &Ctx, table: &TableNode, col: u32, work: &mut usize) -> Option<f32> {
    let body: Vec<Vec<Piece>> = table
        .cells
        .iter()
        .filter(|c| c.col == col && c.colspan == 1 && !c.header && !c.words.is_empty())
        .map(|c| pieces(ctx, &c.words))
        .collect();
    if body.len() < 3 {
        return None;
    }
    let spans = |p: &Piece| {
        let whole = union_all(p.words.iter().map(|id| ctx.word(*id).bbox));
        (whole.x, whole.right())
    };
    let size = {
        let mut sizes: Vec<f32> = body.iter().flatten().map(|p| p.size).collect();
        median(&mut sizes).max(1.0)
    };
    let merged = merge_intervals(body.iter().flatten().map(spans).collect(), 0.0);
    if merged.len() < 2 {
        return None;
    }
    // For each divider we only ask whether at least one piece (or one
    // figure) is on either side of it in this row. Cache those four edges.
    let votes: Vec<_> = body
        .iter()
        .map(|row| {
            let (mut first, mut last) = (f32::INFINITY, f32::NEG_INFINITY);
            let (mut number, mut end) = (first, last);
            for p in row {
                let (x, r) = spans(p);
                first = first.min(r);
                last = last.max(x);
                if figure(ctx, p) {
                    number = number.min(r);
                    end = end.max(x);
                }
            }
            (first, last, number, end)
        })
        .collect();
    // Each possible divider checks every row. Sparse grids with many
    // distinct right edges must not expand into unbounded rescans.
    let cost = merged.len().saturating_mul(votes.len());
    *work = work.saturating_sub(cost);
    if *work == 0 {
        return None;
    }
    merged
        .windows(2)
        .filter(|pair| pair[1].0 - pair[0].1 >= 0.5 * size)
        .map(|pair| {
            let wide = pair[1].0 - pair[0].1 >= size;
            ((pair[0].1 + pair[1].0) / 2.0, wide)
        })
        .find(|(at, wide)| {
            let (mut left, mut right, mut values, mut before) = (0usize, 0usize, 0usize, 0usize);
            for &(first, last, number, end) in &votes {
                left += usize::from(first <= *at);
                right += usize::from(last >= *at);
                before += usize::from(number <= *at);
                values += usize::from(end >= *at);
            }
            let sparse = *wide && left >= 3 && before == left && right * 10 >= body.len() * 9;
            let paired = left * 2 >= body.len()
                && right * 2 >= body.len()
                && values * 2 >= right
                && (!table.ruled || before * 2 >= left);
            paired || sparse
        })
        .map(|found| found.0)
        .filter(|&at| !table.ruled || !one_axis(ctx, table, col, at))
}

// A row of distinct printed formula keys can label columns even when
// longer subheadings run into their neighbours. Require aligned keys and
// actual expressions beneath them, not just a pair of abbreviations.
pub(super) fn formula_row(ctx: &Ctx, table: &TableNode) -> Option<u32> {
    if !table.ruled || table.rows < 6 || !(4..128).contains(&table.cols) {
        return None;
    }
    (0..table.rows.min(8)).find(|&row| {
        let mut keys = 0u32;
        let mut baseline = None;
        let mut formulas = 0;
        for id in table
            .cells
            .iter()
            .filter(|c| c.row == row)
            .flat_map(|c| &c.words)
        {
            let w = ctx.word(*id);
            let [b'(', letter @ b'A'..=b'Z', b')'] = w.text.as_bytes() else {
                if baseline.is_some_and(|y| w.bbox.y >= y)
                    && w.text.contains(['+', '-', '*', '/', '^', '='])
                    && w.text.contains('(')
                    && w.text.contains(')')
                {
                    formulas += 1;
                }
                continue;
            };
            let bit = 1 << (letter - b'A');
            let y = *baseline.get_or_insert(w.bbox.cy());
            if keys & bit != 0 || (w.bbox.cy() - y).abs() > 0.25 * w.bbox.h {
                return false;
            }
            keys |= bit;
        }
        keys.count_ones() >= table.cols.clamp(4, 8) && formulas >= 2
    })
}

// Permit a printed expression to overhang its divider only when its
// center identifies one key. Multiple expressions joined into a piece
// must stay spanned for keys::restore to resolve against the body.
fn overhang(ctx: &Ctx, parts: &[Piece], crossing: &Piece, at: f32) -> bool {
    let [id] = crossing.words.as_slice() else {
        return false;
    };
    let expr = ctx.word(*id);
    if parts.len() > 32
        || expr.rotated
        || !expr.text.contains(['+', '-', '*', '/', '^', '='])
        || !expr.text.contains('(')
        || !expr.text.contains(')')
    {
        return false;
    }
    let (mut left, mut right, mut owners) = (false, false, 0);
    for p in parts {
        if let [id] = p.words.as_slice()
            && matches!(ctx.word(*id).text.as_bytes(), [b'(', b'A'..=b'Z', b')'])
        {
            let key = ctx.word(*id);
            left |= p.anchor.right() < at;
            right |= p.anchor.x > at;
            if !key.rotated
                && (key.bbox.cx() < at) == (expr.bbox.cx() < at)
                && (key.bbox.cx() - expr.bbox.cx()).abs() <= 0.3 * key.bbox.h
                && expr.bbox.y >= key.bbox.cy()
            {
                owners += 1;
            }
        }
    }
    left && right && owners == 1
}

// A heading can span a real gap between two columns. In a ruled schedule,
// require independent labels and repeated right-aligned amounts below them.
// Never create a divider through an amount or between a sign and its value.
fn amount_lane(ctx: &Ctx, table: &TableNode, col: u32, formula: Option<u32>) -> Option<(f32, u32)> {
    if !table.ruled || table.rows < 6 || table.cols < 3 || table.cols >= 128 {
        return None;
    }
    let cells = || {
        table
            .cells
            .iter()
            .filter(|c| c.col == col && c.colspan == 1 && !c.words.is_empty())
    };
    let amount = |part: &Piece| {
        let s = content(ctx, &part.words);
        s.contains([',', '.'])
            && s.chars().filter(char::is_ascii_digit).count() >= 3
            && s.chars()
                .all(|v| v.is_ascii_digit() || ".,-−()+%$€£¥".contains(v))
    };
    // Parameters above the formula key may be centred while the amounts
    // underneath it align at the decimal edge. Two independent reference
    // letters above separate expressions establish the start of the data.
    let key = cells()
        .filter(|c| c.row < 8 && (2..=64).contains(&c.words.len()))
        .find_map(|c| {
            let [l, r, rest @ ..] = c.words.as_slice() else {
                return None;
            };
            let (x, y) = (ctx.word(*l), ctx.word(*r));
            let letter = |s: &str| matches!(s.as_bytes(), [b'(', b'A'..=b'Z', b')']);
            if !letter(&x.text)
                || !letter(&y.text)
                || x.text == y.text
                || (x.bbox.cy() - y.bbox.cy()).abs() > 0.25 * x.bbox.h
                || x.bbox.right() >= y.bbox.x
            {
                return None;
            }
            let expression = |id: &u32| {
                let w = ctx.word(*id);
                w.bbox.y >= x.bbox.bottom() && w.text.contains(['+', '-', '*', '/', '^', '='])
            };
            (formula == Some(c.row) || rest.iter().filter(|id| expression(id)).take(2).count() == 2)
                .then_some((c.row, x.bbox.right(), y.bbox.x))
        });
    let mut first = table.rows;
    let mut count = 0;
    let mut ends = None;
    let mut left = f32::NEG_INFINITY;
    let mut right = f32::INFINITY;
    let mut scale = 1.0f32;
    for cell in cells() {
        if cell.words.len() > 64 {
            return None;
        }
        let parts = pieces(ctx, &cell.words);
        let [a, b, ..] = parts.as_slice() else {
            continue;
        };
        if cell.header
            || cell.rowspan != 1
            || !parts.iter().all(amount)
            || key.is_some_and(|(row, _, _)| cell.row <= row)
        {
            continue;
        }
        let size = a.size.max(b.size);
        let (x, y) = (a.anchor.right(), b.anchor.right());
        if (a.anchor.cy() - b.anchor.cy()).abs() > 0.35 * size || b.anchor.x - x < 0.6 * size {
            return None;
        }
        let (u, v) = *ends.get_or_insert((x, y));
        if (x - u).abs() > 0.35 * size || (y - v).abs() > 0.35 * size {
            return None;
        }
        first = first.min(cell.row);
        left = left.max(x);
        right = right.min(b.anchor.x);
        scale = scale.max(size);
        count += 1;
    }
    if count < 5 || right - left < 0.6 * scale {
        return None;
    }
    let at = (left + right) / 2.;
    if key.is_some_and(|(_, end, start)| end >= at || start <= at) {
        return None;
    }
    let mut labeled = key.is_some_and(|(row, _, _)| Some(row) == formula);
    for cell in cells() {
        let parts = pieces(ctx, &cell.words);
        if cell.row < first {
            labeled |= parts.windows(2).any(|p| {
                let (a, b) = (&p[0], &p[1]);
                a.anchor.right() <= at
                    && b.anchor.x >= at
                    && (a.anchor.cy() - b.anchor.cy()).abs() < 0.4 * scale
                    && b.anchor.x - a.anchor.right() >= 0.6 * scale
                    && [a, b].iter().all(|p| {
                        let label = content(ctx, &p.words);
                        label
                            .split(|c: char| !c.is_alphabetic())
                            .any(|word| word.chars().count() >= 2)
                            && !matches!(
                                label.trim().to_ascii_lowercase().as_str(),
                                "na" | "none" | "nil" | "null"
                            )
                    })
            });
        } else if parts.iter().any(|p| {
            let area = union_all(p.words.iter().map(|&i| ctx.word(i).bbox));
            area.x < at && area.right() > at
        }) {
            return None;
        }
    }
    labeled.then_some((at, first))
}

// Neither a repeated alignment nor a white corridor licenses splitting a
// signed number, a short range or a trailing unit. Look at the original
// words on each line: piece anchors intentionally omit currency prefixes.
fn cuts_value(ctx: &Ctx, ids: &[u32], home: impl Fn(f32) -> usize) -> bool {
    if ids.len() < 2 {
        return false;
    }
    let number = |s: &str| s.contains(|c: char| c.is_ascii_digit());
    let dash = |s: &str| matches!(s, "-" | "−" | "–" | "—");
    lines_from(ctx, ids).into_iter().any(|line| {
        line.words.windows(2).any(|pair| {
            let (a, b) = (ctx.word(pair[0]), ctx.word(pair[1]));
            if home(a.bbox.cx()) == home(b.bbox.cx())
                || b.bbox.x - a.bbox.right() > 1.5 * line.size.max(1.)
            {
                return false;
            }
            let (x, y) = (a.text.trim(), b.text.trim());
            (number(y) && (dash(x) || matches!(x, "+" | "±" | "(") || currency(x)))
                || (number(x) && (dash(y) || matches!(y, "%" | "‰" | ")" | "°") || currency(y)))
        })
    })
}

// Limit each optional refinement pass independently. Retain the last
// complete grid if the next operation would exceed either limit.
const MAX_CELLS: usize = 16_384;
const SPLIT_WORK: usize = 4 * 1024 * 1024;

pub(crate) fn split_columns(ctx: &Ctx, table: &mut TableNode) {
    if table.cells.len() >= MAX_CELLS {
        return;
    }
    let words = table.cells.iter().map(|c| c.words.len()).sum::<usize>();
    let mut work = SPLIT_WORK;
    let formula = formula_row(ctx, table);
    let mut col = 0;
    while col < table.cols && table.cols < 128 {
        work = work.saturating_sub(table.cells.len() + words);
        if work == 0 {
            break;
        }
        let Some((at, body)) = corridor(ctx, table, col, &mut work)
            .map(|at| (at, 0))
            .or_else(|| amount_lane(ctx, table, col, formula))
            .filter(|(at, _)| at.is_finite() && work > 0)
        else {
            col += 1;
            continue;
        };
        let affected = || {
            table
                .cells
                .iter()
                .filter(|c| c.col == col && c.colspan == 1)
        };
        if table.cells.len() + affected().count() > MAX_CELLS {
            break;
        }
        if affected().any(|c| cuts_value(ctx, &c.words, |x| usize::from(x >= at))) {
            col += 1;
            continue;
        }
        let mut fresh = Vec::new();
        for cell in &mut table.cells {
            if cell.col > col {
                cell.col += 1;
            } else if cell.col + cell.colspan > col && (cell.col < col || cell.colspan > 1) {
                cell.colspan += 1;
            } else if cell.col == col {
                let parts = pieces(ctx, &cell.words);
                let whole = cell.rect;
                if !whole.finite()
                    || whole.h <= 0.
                    || at <= whole.x
                    || at >= whole.right()
                    || parts.iter().any(|p| {
                        if p.words
                            .iter()
                            .any(|&id| (ctx.word(id).bbox.cx() < at) != (p.anchor.cx() < at))
                        {
                            return true;
                        }
                        if !cell.header && cell.row >= body {
                            return false;
                        }
                        let area = union_all(p.words.iter().map(|&i| ctx.word(i).bbox));
                        area.x < at
                            && area.right() > at
                            && !(formula == Some(cell.row) && overhang(ctx, &parts, p, at))
                    })
                {
                    cell.colspan += 1;
                    continue;
                }
                let (mut left, mut right) = (Vec::new(), Vec::new());
                for piece in parts {
                    if piece.anchor.cx() < at {
                        left.extend(piece.words);
                    } else {
                        right.extend(piece.words);
                    }
                }

                fresh.push(TableCell {
                    col: col + 1,
                    words: right,
                    rect: Rect::from_edges(at, whole.y, whole.right(), whole.bottom()),
                    ..*cell
                });
                cell.words = left;
                cell.rect = Rect::from_edges(whole.x, whole.y, at, whole.bottom());
            }
        }
        table.cells.extend(fresh);
        table.cols += 1;
    }
    table.cells.sort_by_key(|c| (c.row, c.col));
}

fn heading_rows(table: &TableNode) -> u32 {
    (0..table.rows)
        .find(|row| {
            let (mut marked, mut all) = (0, 0);
            for cell in table
                .cells
                .iter()
                .filter(|c| c.row == *row && !c.words.is_empty())
            {
                all += 1;
                marked += usize::from(cell.header);
            }
            marked == 0 || marked * 2 < all
        })
        .unwrap_or(table.rows)
}

fn wrapped(ctx: &Ctx, table: &TableNode, row: u32) -> bool {
    let line = |at: u32| table.cells.iter().filter(move |c| c.row == at);
    // A measurement marked unavailable still occupies its own row.
    if line(row).chain(line(row + 1)).any(|c| {
        c.colspan > 1
            || c.rowspan > 1
            || c.words
                .iter()
                .any(|&id| super::missing_measurement(&ctx.word(id).text))
    }) || table
        .cells
        .iter()
        .any(|c| c.row < row && c.row + c.rowspan > row)
    {
        return false;
    }
    let boxes = |at: u32| -> Vec<Rect> {
        line(at)
            .flat_map(|c| c.words.iter().map(|id| ctx.word(*id).bbox))
            .collect()
    };
    let (above, below) = (boxes(row), boxes(row + 1));
    if above.is_empty() || below.is_empty() {
        return false;
    }
    let (above, below) = (union_all(above), union_all(below));
    let mut sizes: Vec<f32> = line(row)
        .chain(line(row + 1))
        .flat_map(|c| c.words.iter().map(|id| ctx.word(*id).size))
        .collect();
    let size = median(&mut sizes).max(1.0);
    let ruled = ctx.page.rules.iter().any(|r| {
        r.h <= 1.5
            && r.cy() > above.bottom() - 1.0
            && r.cy() < below.y + 1.0
            && r.overlap_x(&above.union(&below)) > 0.0
    });
    !ruled && below.y - above.bottom() <= 0.6 * size
}

fn amount(text: &str) -> bool {
    value(text)
        && !text.contains(char::is_alphabetic)
        && text.contains(|c: char| c.is_ascii_digit())
        && (text.contains(|c| "$€£¥₹%,.".contains(c)) || text.starts_with('('))
}

fn first_amounts(ctx: &Ctx, table: &TableNode) -> Option<u32> {
    (0..table.rows).find(|row| {
        let texts: Vec<String> = table
            .cells
            .iter()
            .filter(|c| c.row == *row && c.col > 0 && !c.words.is_empty())
            .map(|c| content(ctx, &c.words))
            .collect();
        let amounts = texts.iter().filter(|t| amount(t)).count();
        amounts >= 1 && amounts * 2 > texts.len()
    })
}

pub(super) fn release_title(ctx: &Ctx, table: &mut TableNode) {
    let mut top = table
        .cells
        .iter_mut()
        .filter(|c| c.row == 0 && !c.words.is_empty());
    let (Some(cell), None) = (top.next(), top.next()) else {
        return;
    };
    let bbox = union_all(cell.words.iter().map(|id| ctx.word(*id).bbox));
    if cell.rowspan == 1 && table.rows > 2 && table.cols > 1 && entitled(ctx.page, &bbox) {
        cell.words.clear();
    }
}

fn separate(ctx: &Ctx, words: &[u32]) -> bool {
    let parts = pieces(ctx, words);
    let values: Vec<&Piece> = parts
        .iter()
        .filter(|p| value(&content(ctx, &p.words)))
        .collect();
    values
        .windows(2)
        .any(|w| w[1].anchor.x - w[0].anchor.right() > w[0].size)
}

pub(super) fn unspan(ctx: &Ctx, table: &mut TableNode, columns: &[f32]) {
    let existing = table.cells.len();
    if existing >= MAX_CELLS
        || columns.len() != table.cols as usize + 1
        || !columns.iter().all(|v| v.is_finite())
        || columns.windows(2).any(|p| p[0] >= p[1])
    {
        return;
    }
    let track = |x: f32| columns.partition_point(|&edge| edge <= x);
    let mut fresh = Vec::new();
    for cell in &mut table.cells {
        if cell.colspan < 2
            || cell.words.len() < 2
            || !cell.rect.finite()
            || cell.rect.h <= 0.
            || existing + fresh.len() + (cell.colspan - 1) as usize > MAX_CELLS
        {
            continue;
        }
        let parts = pieces(ctx, &cell.words);
        let mut homes: Vec<usize> = Vec::with_capacity(parts.len());
        for part in &parts {
            let home = track(part.anchor.cx()).checked_sub(1);
            let Some(home) = home.filter(|&h| {
                if !(cell.col..cell.col + cell.colspan).contains(&(h as u32))
                    || h >= table.cols as usize
                {
                    return false;
                }
                let within =
                    part.anchor.right().min(columns[h + 1]) - part.anchor.x.max(columns[h]);
                within >= 0.8 * part.anchor.w
                    && part
                        .words
                        .iter()
                        .all(|&id| track(ctx.word(id).bbox.cx()) == h + 1)
            }) else {
                break;
            };
            homes.push(home);
        }
        let mut distinct = homes.clone();
        distinct.sort_unstable();
        distinct.dedup();
        if homes.len() < parts.len() || distinct.len() < 2 || cuts_value(ctx, &cell.words, track) {
            continue;
        }
        let whole = cell.clone();
        cell.words.clear();
        cell.colspan = 1;
        cell.rect = Rect::from_edges(
            columns[whole.col as usize],
            whole.rect.y,
            columns[whole.col as usize + 1],
            whole.rect.bottom(),
        );
        let mut split: Vec<TableCell> = (whole.col + 1..whole.col + whole.colspan)
            .map(|col| TableCell {
                col,
                colspan: 1,
                words: Vec::new(),
                rect: Rect::from_edges(
                    columns[col as usize],
                    whole.rect.y,
                    columns[col as usize + 1],
                    whole.rect.bottom(),
                ),
                ..whole
            })
            .collect();
        for (part, home) in parts.into_iter().zip(homes) {
            let home = home as u32;
            if home == whole.col {
                cell.words.extend(part.words);
            } else {
                split[(home - whole.col - 1) as usize]
                    .words
                    .extend(part.words);
            }
        }
        fresh.extend(split);
    }
    table.cells.extend(fresh);
    table.cells.sort_by_key(|c| (c.row, c.col));
}

pub(super) fn settle_edges(edges: &mut [f32], extents: &[(f32, f32)]) {
    let given = edges.to_vec();
    for index in 1..edges.len().saturating_sub(1) {
        let at = given[index];
        let low = (given[index - 1] + at) / 2.0;
        let high = (at + given[index + 1]) / 2.0;
        let cuts = |x: f32| {
            extents
                .iter()
                .filter(|(from, to)| *from < x - 0.5 && *to > x + 0.5)
                .count()
        };
        let best = extents
            .iter()
            .flat_map(|(from, to)| [*from - 0.5, *to + 0.5])
            .filter(|x| *x > low && *x < high)
            .chain([at])
            .min_by(|a, b| {
                cuts(*a)
                    .cmp(&cuts(*b))
                    .then((a - at).abs().total_cmp(&(b - at).abs()))
            })
            .unwrap_or(at);
        edges[index] = best.max(edges[index - 1]);
    }
}

/// In narrow ruled columns the last header tier can be much taller
/// than a record. Require printed group labels above it, a full track
/// of individual cells, and several columns of stacked short labels.
fn stacked_labels(ctx: &Ctx, table: &TableNode, row: u32) -> bool {
    if !table.ruled
        || row + 2 >= table.rows
        || !table
            .cells
            .iter()
            .any(|c| c.row + c.rowspan == row && c.colspan > 1 && !c.words.is_empty())
    {
        return false;
    }
    let band = table.cells.iter().filter(|c| c.row == row);
    if band.clone().count() != table.cols as usize
        || !band.clone().all(|c| c.rowspan == 1 && c.colspan == 1)
    {
        return false;
    }
    let mut heights: Vec<_> = table
        .cells
        .iter()
        .filter(|c| c.row > row && c.colspan == 1 && c.rowspan == 1 && !c.words.is_empty())
        .map(|c| c.rect.h)
        .collect();
    if heights.len() < table.cols as usize {
        return false;
    }
    let body = median(&mut heights).max(1.);
    let stacked = band
        .filter(|c| {
            if c.rect.h < 3. * body || c.rect.h < 2. * c.rect.w || c.words.len() < 3 {
                return false;
            }
            let mut words = c.words.iter().map(|&id| ctx.word(id));
            words
                .clone()
                .any(|w| w.text.chars().any(char::is_alphabetic))
                && words.all(|w| w.text.chars().count() <= 3)
                && c.words
                    .windows(2)
                    .filter(|ids| {
                        level(ctx, ids[1]) - level(ctx, ids[0]) > 0.6 * ctx.word(ids[0]).size
                    })
                    .count()
                    >= 2
        })
        .count();
    stacked >= 3 && 4 * stacked >= table.cols as usize
}

pub(super) fn layered(ctx: &Ctx, table: &TableNode, heading: u32) -> u32 {
    let top = || {
        table
            .cells
            .iter()
            .filter(|c| c.row < heading && !c.words.is_empty())
    };
    if !top().any(|c| c.colspan > 1) {
        return heading;
    }
    let reach = top()
        .map(|c| c.row + c.rowspan)
        .max()
        .unwrap_or(heading)
        .max(heading);
    let limit = first_amounts(ctx, table).unwrap_or(table.rows);
    if reach < limit && stacked_labels(ctx, table, reach) {
        reach + 1
    } else if reach < table.rows && reach <= limit {
        reach
    } else {
        heading
    }
}

// Some model grids end the header after the first line of every
// column name. A row of short labels can also be real data. Require
// the same registration across both lines, a larger gap below them
// and consecutive numerical records. The existing wrap pass still
// checks the ink gap and vetoes a horizontal divider.
fn continued_labels(ctx: &Ctx, table: &TableNode) -> bool {
    if !(3..=24).contains(&table.cols) || table.rows < 4 || table.ruled {
        return false;
    }
    let n = table.cols as usize;
    let Some(head) = table.cells.get(..2 * n) else {
        return false;
    };
    if head.iter().enumerate().any(|(i, c)| {
        c.row as usize != i / n
            || c.col as usize != i % n
            || c.header != (i < n)
            || c.rowspan != 1
            || c.colspan != 1
            || c.words.len() != 1
    }) {
        return false;
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut first = f32::INFINITY;
    let mut last = f32::NEG_INFINITY;
    for (up, down) in head[..n].iter().zip(&head[n..]) {
        let a = ctx.word(up.words[0]);
        let b = ctx.word(down.words[0]);
        let size = a.size.min(b.size);
        // OCR may infer a different weight for adjacent text. For
        // native type a weight change argues against a wrapped label.
        if a.origin == crate::layout::Origin::Native
            && b.origin == crate::layout::Origin::Native
            && let Some((top, bottom)) = ctx.font(up.words[0]).zip(ctx.font(down.words[0]))
            && top.bold != bottom.bold
        {
            return false;
        }
        if [a, b].iter().any(|w| {
            w.hidden
                || w.reread
                || w.rotated
                || w.leftward
                || w.excluded.is_some()
                || w.confidence < 0.90
                || w.text.chars().count() < 2
                || !w.text.chars().all(char::is_alphabetic)
                || !seen.insert(&w.text)
        }) || b.bbox.cy() - a.bbox.cy() < 0.6 * size
            || (a.bbox.right() - b.bbox.right())
                .abs()
                .min((a.bbox.cx() - b.bbox.cx()).abs())
                > 0.35 * size
        {
            return false;
        }
        first = first.min(a.bbox.y);
        last = last.max(b.bbox.bottom());
    }
    let mut body_y = f32::INFINITY;
    for row in 2..4 {
        let count = table
            .cells
            .iter()
            .filter(|c| c.row == row && !c.words.is_empty())
            .filter(|c| {
                // Wrapped stubs can begin a record above its amounts.
                for id in &c.words {
                    body_y = body_y.min(ctx.word(*id).bbox.y);
                }
                c.col > 0 && amount(&content(ctx, &c.words))
            })
            .count();
        if count * 2 < n {
            return false;
        }
    }
    body_y - last > 0.45 * (last - first)
}

// Under parallel column titles, matching list markers on both sides
// identify the first item as a record even when the grid model gives
// it header styling. Only correct a complete run of unmerged pairs.
pub(in crate::layout) fn numbered_pairs(ctx: &Ctx, table: &mut TableNode) {
    if !table.modelled
        || !(4..=8192).contains(&table.rows)
        || !(4..=32).contains(&table.cols)
        || !table.cols.is_multiple_of(2)
        || table.cells.len() > 8192
    {
        return;
    }
    let n = table.cols as usize;
    if table.cells.len() != n / 2 + (table.rows as usize - 1) * n {
        return;
    }
    let (titles, body) = table.cells.split_at(n / 2);
    if titles.iter().enumerate().any(|(j, c)| {
        c.row != 0
            || c.col as usize != 2 * j
            || c.colspan != 2
            || c.rowspan != 1
            || !c.header
            || c.words.is_empty()
    }) {
        return;
    }
    let marker = |c: &TableCell| {
        let [id] = c.words.as_slice() else {
            return None;
        };
        Some(ctx.word(*id))
    };
    let Some(first) = marker(&body[0]) else {
        return;
    };
    // Bare 1 2 or A B can be legitimate subheadings. Demand one
    // explicit list style and consecutive aligned markers across every pair.
    let (left, right) = match first.text.as_bytes() {
        [b'(', _, b')'] => ("(", ")"),
        [_, b')'] => ("", ")"),
        [_, b'.'] => ("", "."),
        _ => return,
    };
    let seed = first.text.as_bytes()[left.len()];
    let upper = seed.is_ascii_uppercase();
    for (index, row) in body.chunks_exact(n).enumerate() {
        let number = index + 1;
        if row.iter().enumerate().any(|(col, c)| {
            c.row as usize != number
                || c.col as usize != col
                || c.rowspan != 1
                || c.colspan != 1
                || c.header != (index == 0)
                || c.words.is_empty()
        }) {
            return;
        }
        let Some(label) = marker(&row[0]) else { return };
        let Some(token) = label
            .text
            .strip_prefix(left)
            .and_then(|s| s.strip_suffix(right))
        else {
            return;
        };
        if !token
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() && c.is_ascii_uppercase() == upper)
        {
            return;
        }
        let confirmed = match seed.to_ascii_lowercase() {
            b'a' => {
                number <= 26
                    && token.len() == 1
                    && token.as_bytes()[0].to_ascii_lowercase() == b'a' + index as u8
            }
            b'1' | b'i' => {
                !token.starts_with('0')
                    && crate::layout::reconstruct::numeral(token)
                        == Some((seed != b'1', number as i64))
            }
            _ => false,
        };
        if !confirmed {
            return;
        }
        for (col, pair) in row.chunks_exact(2).enumerate() {
            let (Some(w), Some(top)) = (marker(&pair[0]), marker(&body[2 * col])) else {
                return;
            };
            if w.text != label.text
                || (w.bbox.x - top.bbox.x).abs() > 0.5 * top.size
                || !pair[1]
                    .words
                    .iter()
                    .any(|id| ctx.word(*id).text.contains(char::is_alphabetic))
            {
                return;
            }
        }
    }
    for cell in &mut table.cells[n / 2..n + n / 2] {
        cell.header = false
    }
}

// Units can occupy a separate strip of the same colored heading. The
// value columns must agree on the strip, the type and the right edge.
// A short label in the stub column makes this a potential data record.
fn column_units(ctx: &Ctx, table: &TableNode) -> bool {
    if table.cols < 3 || table.rows < 4 || table.ruled {
        return false;
    }
    let n = table.cols as usize;
    let Some(rows) = table.cells.get(..3 * n) else {
        return false;
    };
    if rows.iter().enumerate().any(|(i, c)| {
        c.row as usize != i / n || c.col as usize != i % n || c.colspan != 1 || c.rowspan != 1
    }) || !rows[n].words.is_empty()
        || rows[2 * n].words.is_empty()
    {
        return false;
    }
    let mut baseline = None::<f32>;
    (1..n).all(|j| {
        let [id] = rows[n + j].words.as_slice() else {
            return false;
        };
        let w = ctx.word(*id);
        if w.origin != crate::layout::Origin::Native
            || w.hidden
            || w.rotated
            || w.text.len() != 3
            || !w.text.bytes().all(|b| b.is_ascii_uppercase())
        {
            return false;
        }
        let size = w.size.max(1.);
        let y = level(ctx, *id);
        if (y - *baseline.get_or_insert(y)).abs() > 0.25 * size {
            return false;
        }
        let title = &rows[j].words;
        let data = &rows[2 * n + j].words;
        if !title
            .iter()
            .any(|&k| ctx.word(k).font == w.font && ctx.word(k).text.contains(char::is_alphabetic))
            || !amount(&content(ctx, data))
        {
            return false;
        }
        [title, data].iter().all(|v| {
            let edges = v.iter().map(|&k| ctx.word(k).bbox.right());
            edges
                .max_by(f32::total_cmp)
                .is_some_and(|edge| (edge - w.bbox.right()).abs() <= size)
        })
    })
}

pub(super) fn settle_headers(ctx: &Ctx, table: &mut TableNode) {
    let mut heading = heading_rows(table);
    if let Some(row) = first_amounts(ctx, table).filter(|row| *row > 0) {
        if heading == 1
            && row == 2
            && (column_units(ctx, table) || continued_labels(ctx, table) && wrapped(ctx, table, 0))
        {
            heading = 2;
        }
        heading = heading.min(row);
    }
    if heading == table.rows {
        heading = heading.min(1);
    }
    let mut row = 0;
    while row + 1 < heading {
        if !wrapped(ctx, table, row) {
            row += 1;
            continue;
        }
        let mut kept: Vec<TableCell> = Vec::with_capacity(table.cells.len());
        let mut moved: Vec<TableCell> = Vec::new();
        for mut cell in std::mem::take(&mut table.cells) {
            if cell.row == row + 1 {
                moved.push(cell);
                continue;
            }
            if cell.row > row {
                cell.row -= 1;
            }
            kept.push(cell);
        }
        for mut cell in moved {
            match kept.iter_mut().find(|c| c.row == row && c.col == cell.col) {
                Some(above) => {
                    above.words.append(&mut cell.words);
                    above.rect = above.rect.union(&cell.rect);
                }
                None => {
                    cell.row = row;
                    kept.push(cell);
                }
            }
        }
        table.cells = kept;
        table.rows -= 1;
        heading -= 1;
    }
    let heading = layered(ctx, table, heading.max(1));
    for cell in &mut table.cells {
        cell.header = cell.row < heading;
    }
    table.cells.sort_by_key(|c| (c.row, c.col));
}

/// A scan may return a single grid covering the full-width titles above
/// a schedule and explanatory text below it. Only release both margins
/// together, where a separated heading leads into an aligned block of
/// amounts. The released words stay available to the page's normal flow.
pub(super) fn isolate_schedule(ctx: &Ctx, table: &mut TableNode) {
    if table.cols < 3 || table.rows < 4 || table.cells.iter().any(|c| c.rowspan != 1) {
        return;
    }
    let mut rows = vec![Vec::new(); table.rows as usize];
    for cell in table.cells.iter().filter(|c| !c.words.is_empty()) {
        rows[cell.row as usize].push(cell);
    }
    rows.retain(|r| !r.is_empty());
    let Some(start) = rows
        .iter()
        .position(|r| r.iter().any(|c| c.colspan < table.cols))
    else {
        return;
    };
    if start == 0 || rows[start].len() < 2 {
        return;
    }
    let amount_row = |row: &[&TableCell]| {
        let mut amounts = 0;
        for cell in row.iter().filter(|c| c.col > 0 && c.colspan == 1) {
            if amount(&content(ctx, &cell.words)) {
                amounts += 1;
            }
        }
        amounts >= 2 && amounts * 2 >= row.len()
    };
    let Some(first) = rows.iter().position(|r| amount_row(r)) else {
        return;
    };
    let last = rows.iter().rposition(|r| amount_row(r)).unwrap_or(first);
    if first <= start || first - start > 3 || last + 1 == rows.len() {
        return;
    }
    let body_width = rows[first].len();
    if rows[last + 1..].iter().any(|row| {
        row.len() >= body_width
            && row
                .iter()
                .filter(|c| c.col > 0)
                .all(|c| value(&content(ctx, &c.words)))
    }) {
        return;
    }
    let ink = |row: usize| {
        union_all(
            rows[row]
                .iter()
                .flat_map(|c| &c.words)
                .map(|id| ctx.word(*id).bbox),
        )
    };
    let pitch = median(
        &mut rows[first]
            .iter()
            .flat_map(|cell| &cell.words)
            .map(|id| ctx.word(*id).bbox.h)
            .collect::<Vec<_>>(),
    );
    if pitch <= 0.
        || ink(start).y - ink(start - 1).bottom() < pitch
        || ink(last + 1).y - ink(last).bottom() < pitch * 1.4
    {
        return;
    }
    let (start, first, last) = (rows[start][0].row, rows[first][0].row, rows[last][0].row);
    table.cells.retain(|c| (start..=last).contains(&c.row));
    table.bbox = union_all(table.cells.iter().map(|c| c.rect));
    for cell in &mut table.cells {
        cell.header = cell.row < first;
    }
}

// Some PDFs use one continuous set of column tracks for two schedules.
// A new header needs two printed full-width boundaries, a partial rule
// below a spanner, and a complete label row between dense numeric rows.
fn ruled_panel(ctx: &Ctx, table: &TableNode) -> Option<(u32, u32)> {
    if table.modelled
        || table.ruled
        || table.cols < 4
        || table.rows < 8
        || table.cells.iter().any(|c| c.rowspan != 1)
    {
        return None;
    }
    let width = table.cols as usize;
    let mut rows = vec![Vec::new(); table.rows as usize];
    for c in table.cells.iter().filter(|c| !c.words.is_empty()) {
        rows[c.row as usize].push(c);
    }
    let ink: Vec<_> = rows
        .iter()
        .map(|row| {
            union_all(
                row.iter()
                    .flat_map(|c| &c.words)
                    .map(|&id| ctx.word(id).bbox),
            )
        })
        .collect();
    if ink.iter().any(|r| r.h <= 0.) || ink.windows(2).any(|w| w[0].cy() >= w[1].cy()) {
        return None;
    }
    let mut full = vec![false; rows.len()];
    let mut tier = vec![false; rows.len()];
    for line in &ctx.page.rules {
        if line.h > 1.5 || line.w < table.bbox.w * 0.25 {
            continue;
        }
        let i = ink.partition_point(|r| r.cy() < line.cy());
        if i == 0
            || i == rows.len()
            || ink[i - 1].bottom() > line.cy() + 0.5
            || ink[i].y < line.cy() - 0.5
        {
            continue;
        }
        if line.overlap_x(&table.bbox) > 0.92 * table.bbox.w {
            full[i] = true;
        } else if line.x > table.bbox.x
            && line.overlap_x(&table.bbox) >= 0.95 * line.w
            && rows[i - 1]
                .iter()
                .any(|c| c.col > 0 && c.colspan > 1 && line.overlap_x(&c.rect) >= c.rect.w * 0.9)
        {
            tier[i] = true;
        }
    }
    let record = |row: &[&TableCell]| {
        row.first().is_some_and(|c| {
            c.col == 0 && !c.header && content(ctx, &c.words).contains(char::is_alphabetic)
        }) && row
            .iter()
            .skip(1)
            .filter(|c| value(&content(ctx, &c.words)))
            .count()
            * 3
            >= 2 * (width - 1)
    };
    let mut edges = full.iter().enumerate().filter_map(|(i, &f)| f.then_some(i));
    let mut prior = edges.next()?;
    for end in edges {
        let start = std::mem::replace(&mut prior, end);
        if start < 3
            || !(2..=6).contains(&(end - start))
            || rows.len() - end < 2
            || !tier[start + 1]
            || rows[start].iter().any(|c| c.col == 0 || c.header)
            || !record(&rows[start - 1])
            || !record(&rows[end])
        {
            continue;
        }
        let labels = &rows[end - 1];
        if labels.len() == width
            && labels
                .iter()
                .enumerate()
                .all(|(i, c)| c.col == i as u32 && c.colspan == 1)
            && content(ctx, &labels[0].words).contains(char::is_alphabetic)
            && labels[1..]
                .iter()
                .filter(|c| content(ctx, &c.words).contains(char::is_alphabetic))
                .count()
                * 2
                >= width - 1
        {
            return Some((start as u32, (end - start) as u32));
        }
    }
    None
}

pub(crate) fn separate_statement(ctx: &Ctx, table: &mut TableNode) -> Option<TableNode> {
    let (split, depth) = if table.modelled {
        (model_boundary(ctx, table)?, 1)
    } else {
        ruled_panel(ctx, table)?
    };
    Some(split_statement(table, split, depth))
}

/// A model may draw one rectangle around consecutive statements. A second
/// period header with a changed stub and the same distinct column labels
/// starts a new statement only when separated from the preceding amounts.
fn model_boundary(ctx: &Ctx, table: &TableNode) -> Option<u32> {
    if table.ruled || table.cols < 3 || table.rows < 6 || table.cells.iter().any(|c| c.rowspan != 1)
    {
        return None;
    }
    let mut rows = vec![Vec::new(); table.rows as usize];
    for cell in table.cells.iter().filter(|cell| !cell.words.is_empty()) {
        rows[cell.row as usize].push(cell);
    }
    let header = &rows[0];
    let complete = |row: &[&TableCell]| {
        row.len() == table.cols as usize
            && row
                .iter()
                .enumerate()
                .all(|(i, c)| c.col == i as u32 && c.colspan == 1)
    };
    let bold = |c: &&TableCell| {
        c.words
            .iter()
            .all(|&id| ctx.font(id).is_some_and(|f| f.bold))
    };
    if !complete(header) || !header.iter().all(|c| c.header) || !header[1..].iter().all(bold) {
        return None;
    }
    let stub = content(ctx, &header[0].words);
    let periods: Vec<_> = header[1..].iter().map(|c| content(ctx, &c.words)).collect();
    if !stub.contains(char::is_alphabetic)
        || !periods
            .iter()
            .all(|s| s.chars().all(|c| c.is_ascii_digit()))
        || periods.iter().all(|s| *s == periods[0])
    {
        return None;
    }
    let ink = |i: usize| {
        union_all(
            rows[i]
                .iter()
                .flat_map(|c| &c.words)
                .map(|&id| ctx.word(id).bbox),
        )
    };
    let split = (3..rows.len() - 2).find(|&i| {
        let row = &rows[i];
        if !complete(row)
            || !row.iter().all(bold)
            || !row[1..]
                .iter()
                .zip(&periods)
                .all(|(c, p)| content(ctx, &c.words) == *p)
            || rows[i - 1].len() < 2
            || rows[i + 1].len() < 2
        {
            return false;
        }
        let label = content(ctx, &row[0].words);
        let (last, here, next) = (ink(i - 1), ink(i), ink(i + 1));
        let gap = here.y - last.bottom();
        label != stub
            && label.contains(char::is_alphabetic)
            && gap > 1.5 * here.h.max(last.h)
            && gap > 2.0 * (next.y - here.bottom()).max(0.)
    })? as u32;
    Some(split)
}

fn split_statement(table: &mut TableNode, split: u32, depth: u32) -> TableNode {
    let bounds = |cells: &[TableCell]| {
        union_all(
            cells
                .iter()
                .filter(|c| c.rect.w > 0. && c.rect.h > 0.)
                .map(|c| c.rect),
        )
    };
    let (head, mut tail): (Vec<_>, Vec<_>) = std::mem::take(&mut table.cells)
        .into_iter()
        .partition(|cell| cell.row < split);
    for c in &mut tail {
        c.row -= split;
        c.header = c.row < depth;
    }
    let second = TableNode {
        bbox: bounds(&tail),
        rows: table.rows - split,
        cells: tail,
        ..*table
    };
    table.rows = split;
    table.bbox = bounds(&head);
    table.cells = head;
    second
}
