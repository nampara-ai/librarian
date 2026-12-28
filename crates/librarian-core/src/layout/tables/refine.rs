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
        // Every column holds an entry on every line.
        let even = lines.len() >= 3
            && members.len() >= 2
            && members.len() as u32 == table.cols
            && members.iter().all(|index| {
                let words = &table.cells[*index].words;
                let mut held: Vec<usize> = words
                    .iter()
                    .map(|id| nearest(&lines, level(ctx, *id)))
                    .collect();
                held.sort_unstable();
                held.dedup();
                held.len() == lines.len()
            });
        if !even && (stacked == 0 || (stacked == 1 && members.len() > 2)) {
            continue;
        }
        let marks: Vec<f32> = lines
            .iter()
            .zip(&votes)
            .filter(|(_, votes)| even || **votes * 2 >= stacked)
            .map(|(line, _)| *line)
            .collect();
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

fn corridor(ctx: &Ctx, table: &TableNode, col: u32) -> Option<f32> {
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
    merged
        .windows(2)
        .filter(|pair| pair[1].0 - pair[0].1 >= 0.5 * size)
        .map(|pair| {
            let wide = pair[1].0 - pair[0].1 >= size;
            ((pair[0].1 + pair[1].0) / 2.0, wide)
        })
        .find(|(at, wide)| {
            let (mut left, mut right, mut values, mut before) = (0, 0, 0, 0);
            for row in &body {
                let ahead: Vec<&Piece> = row.iter().filter(|p| spans(p).1 <= *at).collect();
                left += usize::from(!ahead.is_empty());
                before += usize::from(ahead.iter().any(|p| figure(ctx, p)));
                let after: Vec<&Piece> = row.iter().filter(|p| spans(p).0 >= *at).collect();
                right += usize::from(!after.is_empty());
                values += usize::from(after.iter().any(|p| figure(ctx, p)));
            }
            let sparse = *wide && left >= 3 && before == left && right * 10 >= body.len() * 9;
            let paired = left * 2 >= body.len()
                && right * 2 >= body.len()
                && values * 2 >= right
                && (!table.ruled || before * 2 >= left);
            paired || sparse
        })
        .map(|found| found.0)
}

pub(crate) fn split_columns(ctx: &Ctx, table: &mut TableNode) {
    let mut col = 0;
    while col < table.cols {
        let Some(at) = corridor(ctx, table, col) else {
            col += 1;
            continue;
        };
        let mut fresh = Vec::new();
        for cell in &mut table.cells {
            if cell.col > col {
                cell.col += 1;
            } else if cell.col + cell.colspan > col && (cell.col < col || cell.colspan > 1) {
                cell.colspan += 1;
            } else if cell.col == col {
                let (mut left, mut right) = (Vec::new(), Vec::new());
                for piece in pieces(ctx, &std::mem::take(&mut cell.words)) {
                    if piece.anchor.cx() < at {
                        left.extend(piece.words);
                    } else {
                        right.extend(piece.words);
                    }
                }
                let whole = cell.rect;
                let middle = at.clamp(whole.x, whole.right());
                fresh.push(TableCell {
                    col: col + 1,
                    words: right,
                    rect: Rect::from_edges(middle, whole.y, whole.right(), whole.bottom()),
                    ..cell.clone()
                });
                cell.words = left;
                cell.rect = Rect::from_edges(whole.x, whole.y, middle, whole.bottom());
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
    if line(row)
        .chain(line(row + 1))
        .any(|c| c.colspan > 1 || c.rowspan > 1)
        || table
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
    let mut fresh = Vec::new();
    for cell in &mut table.cells {
        if cell.colspan < 2 || cell.words.len() < 2 {
            continue;
        }
        let parts = pieces(ctx, &cell.words);
        let mut homes: Vec<usize> = Vec::with_capacity(parts.len());
        for part in &parts {
            let home = columns
                .windows(2)
                .position(|pair| part.anchor.cx() >= pair[0] && part.anchor.cx() < pair[1]);
            let Some(home) = home.filter(|h| {
                let within =
                    part.anchor.right().min(columns[h + 1]) - part.anchor.x.max(columns[*h]);
                within >= 0.8 * part.anchor.w
                    && (cell.col..cell.col + cell.colspan).contains(&(*h as u32))
            }) else {
                break;
            };
            homes.push(home);
        }
        let mut distinct = homes.clone();
        distinct.sort_unstable();
        distinct.dedup();
        // A cell drawn as one holds a running sentence more often than the
        // entries of several columns. Entries stand clearly apart.
        // "1 100,00" with a space between the groups of digits is one amount.
        let sentence = parts.windows(2).zip(homes.windows(2)).any(|(pair, home)| {
            let (a, b) = (&pair[0], &pair[1]);
            let gap = b.anchor.x - a.anchor.right();
            home[0] != home[1]
                && a.anchor.overlap_y(&b.anchor) > 0.5 * a.anchor.h.min(b.anchor.h)
                && gap < 1.2 * a.size
                && (gap < 0.4 * a.size
                    || !(value(&content(ctx, &a.words)) && value(&content(ctx, &b.words))))
        });
        if homes.len() < parts.len() || distinct.len() < 2 || sentence {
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
                ..whole.clone()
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

/// Values stacked in a cell without lines, one beside each row of the other
/// columns, are the entries of those rows.
pub(super) fn unstack(ctx: &Ctx, table: &mut TableNode) {
    let mut edges = vec![f32::MAX; table.rows as usize + 1];
    for cell in &table.cells {
        let edge = &mut edges[cell.row as usize];
        *edge = edge.min(cell.rect.y);
    }
    edges[table.rows as usize] = table.bbox.bottom();
    let mut fresh = Vec::new();
    for cell in &mut table.cells {
        if cell.rowspan < 2 || cell.words.len() < 2 {
            continue;
        }
        let lines = lines_from(ctx, &cell.words);
        let homes: Vec<u32> = lines
            .iter()
            .map(|line| {
                let y = line.bbox.cy();
                let row = edges[1..table.rows as usize].partition_point(|&edge| edge <= y);
                row as u32
            })
            .collect();
        let own = cell.row..cell.row + cell.rowspan;
        let each = homes.windows(2).all(|pair| pair[0] < pair[1])
            && homes.iter().all(|row| own.contains(row));
        // Amounts and dates, or the same entry in every row. A label that
        // wraps is one entry of several rows.
        let texts: Vec<String> = lines.iter().map(|l| content(ctx, &l.words)).collect();
        let entries = texts.iter().all(|t| {
            value(t)
                && !numbering(t)
                && !t.starts_with('(')
                && t.contains(|c: char| c.is_ascii_digit())
        }) || texts.iter().all(|t| *t == texts[0]);
        if lines.len() < 2 || 2 * lines.len() <= cell.rowspan as usize || !each || !entries {
            continue;
        }
        let whole = cell.clone();
        for row in own {
            let part = TableCell {
                row,
                rowspan: 1,
                rect: Rect::from_edges(
                    whole.rect.x,
                    edges[row as usize],
                    whole.rect.right(),
                    edges[row as usize + 1],
                ),
                words: homes
                    .iter()
                    .position(|home| *home == row)
                    .map(|at| lines[at].words.clone())
                    .unwrap_or_default(),
                ..whole.clone()
            };
            if row == whole.row {
                *cell = part;
            } else {
                fresh.push(part);
            }
        }
    }
    table.cells.extend(fresh);
    table.cells.sort_by_key(|c| (c.row, c.col));
}

/// A column that holds nothing but currency signs belongs to the amounts on
/// its right, and one of closing brackets and percent signs to those on its
/// left.
pub(super) fn join_signs(ctx: &Ctx, table: &mut TableNode) {
    let mut col = 0;
    while col < table.cols && table.cols > 2 {
        let of = |col: u32| {
            let cells = table.cells.iter();
            cells.filter(move |c| c.col == col && c.colspan == 1 && !c.words.is_empty())
        };
        let all = |col: u32, test: fn(&str) -> bool| {
            of(col).count() > 0 && of(col).all(|c| test(&content(ctx, &c.words)))
        };
        let plain = |a: u32, b: u32| {
            table.cells.iter().all(|c| {
                c.rowspan == 1 && c.colspan == 1
                    || c.col + c.colspan <= a
                    || c.col > b
                    || c.col <= a && c.col + c.colspan > b
            })
        };
        let (from, to) = if col + 1 < table.cols && all(col, currency) && plain(col, col + 1) {
            (col, col + 1)
        } else if col > 0 && all(col, trailing) && plain(col - 1, col) {
            (col - 1, col)
        } else {
            col += 1;
            continue;
        };
        let mut moved: Vec<TableCell> = Vec::new();
        table.cells.retain(|c| {
            let single = c.col == to && c.colspan == 1;
            if single {
                moved.push(c.clone());
            }
            !single
        });
        for cell in &mut table.cells {
            if cell.col == from && cell.colspan == 1 {
                if let Some(at) = moved.iter().position(|m| m.row == cell.row) {
                    let other = moved.swap_remove(at);
                    cell.words.extend(other.words);
                    cell.rect = cell.rect.union(&other.rect);
                }
            } else if cell.col <= from && cell.col + cell.colspan > to {
                cell.colspan -= 1;
            } else if cell.col > to {
                cell.col -= 1;
            }
        }
        for mut cell in moved {
            cell.col = from;
            table.cells.push(cell);
        }
        table.cols -= 1;
        table.cells.sort_by_key(|c| (c.row, c.col));
    }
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
    if reach < table.rows && reach <= limit {
        reach
    } else {
        heading
    }
}

pub(super) fn settle_headers(ctx: &Ctx, table: &mut TableNode) {
    let mut heading = heading_rows(table);
    if let Some(row) = first_amounts(ctx, table).filter(|row| *row > 0) {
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
