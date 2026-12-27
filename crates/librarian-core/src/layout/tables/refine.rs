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
            || self.divided(ctx)
    }

    pub(crate) fn flaws(&self, ctx: &Ctx) -> usize {
        let mut merged = self.astray(ctx);
        let (mut first, mut last, mut neither) = (0, 0, 0);
        for row in 0..self.rows {
            let cells: Vec<Vec<_>> = self
                .cells
                .iter()
                .filter(|cell| cell.row == row && cell.rowspan == 1 && !cell.words.is_empty())
                .map(|cell| lines_from(ctx, &cell.words))
                .collect();
            merged += cells
                .iter()
                .filter(|lines| {
                    let figures = lines
                        .iter()
                        .filter(|line| value(&content(ctx, &line.words)))
                        .count();
                    figures >= 2
                        || lines.iter().any(|line| {
                            let parts = pieces(ctx, &line.words);
                            let figure = |piece: &Piece| value(&content(ctx, &piece.words));
                            parts.len() > 1 && parts.iter().all(figure)
                                || parts.windows(2).any(|pair| {
                                    pair[1].anchor.x - pair[0].anchor.right() > 1.5 * line.size
                                })
                        })
                })
                .count();
            let Some(tall) = cells
                .iter()
                .max_by_key(|lines| lines.len())
                .filter(|l| l.len() > 1)
            else {
                continue;
            };
            let Some(single) = cells.iter().find(|lines| lines.len() == 1) else {
                continue;
            };
            let at = single[0].bbox.cy();
            let near = |y: f32| (y - at).abs() < 0.3 * single[0].size.max(1.0);
            let middle = 0.5 * (tall[0].bbox.y + tall[tall.len() - 1].bbox.bottom());
            if near(tall[0].bbox.cy()) {
                first += 1;
            } else if near(tall[tall.len() - 1].bbox.cy()) {
                last += 1;
            } else if !near(middle) {
                neither += 1;
            }
        }
        merged + neither + first.min(last) + self.cut(ctx)
    }

    fn cut(&self, ctx: &Ctx) -> usize {
        let row = |at: u32| -> Vec<&TableCell> {
            let cells = self.cells.iter().filter(|cell| cell.row == at);
            cells.filter(|cell| !cell.words.is_empty()).collect()
        };
        let leading = self.cells.iter().filter(|c| c.col == 0 && c.colspan == 1);
        let mut rights: Vec<f32> = leading
            .flat_map(|cell| lines_from(ctx, &cell.words))
            .map(|line| line.bbox.right())
            .collect();
        rights.sort_by(f32::total_cmp);
        let Some(&edge) = rights.get(rights.len() * 9 / 10) else {
            return 0;
        };
        (1..self.rows)
            .filter(|&at| {
                let (upper, lower) = (row(at - 1), row(at));
                let ([above], [below, ..]) = (upper.as_slice(), lower.as_slice()) else {
                    return false;
                };
                let (Some(last), Some(next)) = (above.words.last(), below.words.first()) else {
                    return false;
                };
                let (last, next) = (ctx.word(*last), ctx.word(*next));
                above.col == 0
                    && above.colspan == 1
                    && below.col == 0
                    && above.words.len() >= 4
                    && last.font == next.font
                    && next.bbox.y - last.bbox.bottom() < 0.6 * last.size
                    && last.bbox.right() + next.bbox.w > edge
            })
            .count()
    }

    fn astray(&self, ctx: &Ctx) -> usize {
        let columns: Vec<Vec<Vec<Piece>>> = (0..self.cols)
            .map(|col| {
                self.cells
                    .iter()
                    .filter(|c| c.col == col && c.colspan == 1 && !c.words.is_empty())
                    .map(|cell| pieces(ctx, &cell.words))
                    .collect()
            })
            .collect();
        let extents: Vec<Option<(f32, f32)>> = columns
            .iter()
            .map(|cells| {
                let single = || cells.iter().filter(|c| c.len() == 1).map(|c| &c[0].anchor);
                let mut lefts: Vec<f32> = single().map(|r| r.x).collect();
                let mut rights: Vec<f32> = single().map(|r| r.right()).collect();
                (lefts.len() >= 3).then(|| (median(&mut lefts), median(&mut rights)))
            })
            .collect();
        let spans = |piece: &Piece, col: usize| {
            extents[col].is_some_and(|(x, right)| {
                let common = piece.anchor.right().min(right) - piece.anchor.x.max(x);
                common > 0.5 * (right - x)
            })
        };
        let over = |piece: &Piece, col: usize| {
            extents[col].is_none_or(|(x, right)| piece.anchor.x < right && piece.anchor.right() > x)
        };
        let mut count = 0;
        for (col, cells) in columns.iter().enumerate() {
            count += cells
                .iter()
                .flatten()
                .filter(|piece| {
                    let own = over(piece, col);
                    (0..columns.len())
                        .filter(|other| *other != col)
                        .any(|other| {
                            extents[other].is_some() && !own && over(piece, other)
                                || col > 0 && spans(piece, other)
                        })
                })
                .count();
            let marks = cells
                .iter()
                .filter(|parts| parts.iter().all(|part| marker(&content(ctx, &part.words))))
                .count();
            if marks >= 2 && 2 * marks >= cells.len() {
                count += marks;
            }
        }
        count
    }

    pub(crate) fn divided(&self, ctx: &Ctx) -> bool {
        self.cells.iter().any(|cell| divided(ctx, &cell.words))
    }
}

fn divided(ctx: &Ctx, words: &[u32]) -> bool {
    let lines = lines_from(ctx, words);
    if lines.len() < 4 {
        return false;
    }
    let mut sizes: Vec<f32> = words.iter().map(|id| ctx.word(*id).size).collect();
    let size = median(&mut sizes).max(1.0);
    let extents = words.iter().map(|id| ctx.word(*id).bbox);
    let ink = merge_intervals(extents.map(|r| (r.x, r.right())).collect(), 1.5 * size);
    ink.windows(2)
        .map(|pair| (pair[0].1, pair[1].0))
        .any(|gap| {
            let both = lines.iter().filter(|line| {
                let written = |left: bool| {
                    line.words
                        .iter()
                        .map(|id| ctx.word(*id))
                        .filter(|word| (word.bbox.cx() < gap.0) == left)
                        .map(|word| word.text.chars().filter(|c| c.is_alphanumeric()).count())
                        .sum::<usize>()
                };
                written(true) >= 2 && written(false) >= 2
            });
            both.count() >= 4
        })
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

fn marker(text: &str) -> bool {
    matches!(text, "•" | "·" | "▪" | "◦" | "–" | "-" | "■" | "●" | "○")
        || text.len() <= 5
            && text.ends_with(['.', ')'])
            && text
                .trim_end_matches(['.', ')'])
                .trim_start_matches('(')
                .chars()
                .all(char::is_alphanumeric)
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
        if stacked == 0 || (stacked == 1 && members.len() > 2) {
            continue;
        }
        let marks: Vec<f32> = lines
            .iter()
            .zip(&votes)
            .filter(|(_, votes)| **votes * 2 >= stacked)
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
        if homes.len() < parts.len()
            || distinct.len() < 2
            || 2 * distinct.len() < cell.colspan as usize
        {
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

fn figures(ctx: &Ctx, table: &TableNode) -> Vec<(usize, usize, usize)> {
    let mut rows = vec![(0, 0, 0); table.rows as usize];
    for cell in table.cells.iter().filter(|c| !c.words.is_empty()) {
        let text = content(ctx, &cell.words);
        let year = text.len() == 4 && (text.starts_with("19") || text.starts_with("20"));
        let figure = usize::from(value(&text) && !year);
        let row = &mut rows[cell.row as usize];
        row.0 += figure;
        row.1 += usize::from(cell.col > 0) * figure;
        row.2 += usize::from(cell.col > 0);
    }
    rows
}

fn worded(ctx: &Ctx, table: &TableNode, heading: u32) -> Option<u32> {
    let rows = figures(ctx, table);
    let valued = |row: &(usize, usize, usize)| row.1 >= 2 && 2 * row.1 >= row.2;
    let start = (heading as usize..rows.len()).find(|&at| {
        let next = &rows[at..rows.len().min(at + 4)];
        valued(&next[0]) && next.iter().filter(|row| valued(row)).count() * 4 >= 3 * next.len()
    })?;
    let between = &rows[heading as usize..start];
    let last = table
        .cells
        .iter()
        .filter(|c| c.row as usize + 1 == start && !c.words.is_empty());
    let filled: u32 = last.clone().map(|c| c.colspan).sum();
    let mut texts: Vec<String> = last
        .filter(|c| c.col > 0)
        .map(|c| content(ctx, &c.words))
        .collect();
    let count = texts.len();
    let lettered = texts.iter().all(|text| {
        let letters = text.chars().filter(|c| c.is_alphabetic());
        letters.count() >= 2
    });
    texts.sort_unstable();
    texts.dedup();
    (!between.is_empty()
        && between.len() <= 6
        && between.iter().all(|row| row.0 == 0)
        && lettered
        && texts.len() >= 2
        && 2 * texts.len() >= count
        && 2 * filled >= table.cols)
        .then_some(start as u32)
}

pub(super) fn layered(ctx: &Ctx, table: &TableNode, heading: u32) -> u32 {
    let heading = spanned(ctx, table, heading);
    worded(ctx, table, heading).unwrap_or(heading)
}

fn spanned(ctx: &Ctx, table: &TableNode, heading: u32) -> u32 {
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
