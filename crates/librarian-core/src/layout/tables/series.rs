//! Right-aligned observations between long horizontal rules. On these pages
//! the outside frame can include a caption above and notes below the table.
//! Only the band of records votes on columns. All other words stay available
//! to the normal page reconstruction unless they belong to a ruled heading.
use super::{Ctx, Grid, Line, Rect, TableCell, TableNode, union_all};

pub(super) fn field(s: &str) -> bool {
    let s = s.trim();
    matches!(s, "..." | "…" | "-" | "−" | "–" | "—")
        || (s.chars().any(char::is_numeric)
            && s.chars().all(|c| {
                c.is_numeric() || matches!(c, '.' | ',' | '-' | '−' | '+' | '%' | '(' | ')' | '$')
            }))
}

// Some publishers put a literal x in place of a withheld number. It
// can keep its position in a measured series, but cannot prove a column.
fn entry(text: &str) -> bool {
    // A run of catalogue identifiers can be right aligned, too.
    // An internal sequence of dashes is not a signed measurement.
    text == "x" || (field(text) && text.matches(['-', '−']).count() < 2)
}

fn width(ctx: &Ctx, line: &Line) -> usize {
    // Reserve at least one word for a label, which can itself be a year.
    line.words
        .iter()
        .skip(1)
        .rev()
        .take_while(|&&id| entry(&ctx.word(id).text))
        .count()
}

pub(super) fn cell(
    ctx: &Ctx,
    row: u32,
    col: usize,
    span: usize,
    header: bool,
    words: Vec<u32>,
) -> TableCell {
    TableCell {
        row,
        col: col as u32,
        rowspan: 1,
        colspan: span as u32,
        header,
        rect: if words.is_empty() {
            Rect::default()
        } else {
            union_all(words.iter().map(|&id| ctx.word(id).bbox))
        },
        words,
    }
}

// The short rules under a tier must tile the inferred value columns exactly.
// A rule may cover several leaves, including a unit shared by several fields.
fn tier(
    ctx: &Ctx,
    cells: &mut Vec<TableCell>,
    row: u32,
    edges: &[f32],
    rules: &[Rect],
    lines: &[Line],
    slack: f32,
) -> Option<()> {
    let mut groups = Vec::new();
    if rules.is_empty() {
        for (j, &right) in edges.iter().enumerate() {
            groups.push((
                j,
                1,
                if j == 0 {
                    f32::NEG_INFINITY
                } else {
                    edges[j - 1]
                },
                right,
            ));
        }
    } else {
        let mut col = 0;
        for r in rules {
            let end = edges.partition_point(|x| *x <= r.right() + slack);
            if end <= col || edges[col] < r.x || (edges[end - 1] - r.right()).abs() > slack {
                return None;
            }
            groups.push((col, end - col, r.x, r.right()));
            col = end;
        }
        if col != edges.len() {
            return None;
        }
    }
    let mut words = vec![Vec::new(); groups.len()];
    for line in lines {
        let mut prior = None;
        for &id in &line.words {
            let b = ctx.word(id).bbox;
            let j = groups.partition_point(|g| g.3 < b.cx());
            let &(_, _, left, right) = groups.get(j)?;
            // A phrase straddling a proposed cut may instead name several
            // columns, even if the years on the next line line up perfectly.
            if b.x < left - slack
                || b.right() > right + slack
                || prior.is_some_and(|(k, x)| j != k && b.x - x < 0.9 * line.size)
            {
                return None;
            }
            words[j].push(id);
            prior = Some((j, b.right()));
        }
    }
    if lines.is_empty() {
        return None;
    }
    cells.push(cell(ctx, row, 0, 1, true, vec![]));
    for ((j, span, _, right), ids) in groups.into_iter().zip(words) {
        let item = cell(ctx, row, j + 1, span, true, ids);
        if rules.is_empty() && (item.words.is_empty() || (item.rect.right() - right).abs() > slack)
        {
            return None;
        }
        cells.push(item);
    }
    Some(())
}

// A group name above a row is independent. Join only a same-face, tightly
// wrapped label with a hanging indent and a lower-case continuation.
fn wraps(ctx: &Ctx, prior: &Line, next: &Line, start: f32, em: f32) -> bool {
    let (Some(&tail), Some(&head)) = (prior.words.last(), next.words.first()) else {
        return false;
    };
    let indent = ctx.word(head).bbox.x - prior.bbox.x;
    !prior.bold
        && start - prior.bbox.right() <= 6. * em
        && next.baseline - prior.baseline <= 1.45 * em
        && (0.5 * em..=2. * em).contains(&indent)
        && ctx.font(head).is_some()
        && ctx.word(tail).font == ctx.word(head).font
        && ctx.word(head).text.starts_with(char::is_lowercase)
}

pub(super) fn read(ctx: &Ctx, grid: &Grid, bands: &[Vec<Line>]) -> Option<TableNode> {
    // An isolated year in the stub is not a measurement. Require numeric
    // ink on the value side even for a table with only one measure.
    let observation = |line: &Line| {
        line.bbox.right() > grid.bbox.x + 0.75 * grid.bbox.w
            && width(ctx, line) > 0
            && line
                .words
                .iter()
                .skip(1)
                .rev()
                .take_while(|&&id| entry(&ctx.word(id).text))
                .any(|&id| ctx.word(id).text.chars().any(char::is_numeric))
    };
    // A short final band has little vertical evidence. Require several
    // separate figures per row and independently aligned leaf headings.
    // A pair of well populated lines above a long body can be a
    // numeric heading. Never let a short band displace a long one.
    let mut long = None;
    let mut brief = None;
    let mut ambiguous = false;
    for (i, lines) in bands.iter().enumerate() {
        let mut count = 0;
        let mut wide = 0;
        for line in lines {
            if observation(line) {
                count += 1;
                wide += usize::from(width(ctx, line) >= 6);
            }
        }
        if count >= 6 {
            if long.replace(i).is_some() {
                return None;
            }
        } else if count >= 2 && count == wide && lines.len() <= count + 2 {
            ambiguous |= brief.replace(i).is_some();
        }
    }
    let i = long.or(if ambiguous { None } else { brief })?;
    let body = &bands[i];
    let header = bands.get(i.checked_sub(1)?)?;
    if !(1..=6).contains(&header.len()) || body.len() > 400 {
        return None;
    }
    let first = body.iter().position(observation)?;
    let sample = &body[first];
    let em = sample.size.max(1.);
    let slack = 0.28 * em;
    let mut n = body
        .iter()
        .filter(|l| observation(l))
        .map(|l| width(ctx, l))
        .min()?;
    if !(1..=59).contains(&n) || first > 6 {
        return None;
    }
    // A numeric suffix can be part of the row label ("July 2025").
    // Keep it only when every record puts it close to the preceding word
    // and well to the left of all headings and measurements.
    let left = header
        .iter()
        .map(|line| line.bbox.x)
        .fold(f32::INFINITY, f32::min);
    if n > 1
        && body.iter().filter(|line| observation(line)).all(|line| {
            let i = line.words.len() - n;
            if i == 0 {
                return false;
            }
            let current = ctx.word(line.words[i]);
            current.text.chars().all(|c| c.is_ascii_digit())
                && current.bbox.x - ctx.word(line.words[i - 1]).bbox.right() < em
                && current.bbox.right() + 2. * em < left
                && ctx.word(line.words[i + 1]).bbox.x - current.bbox.right() >= 2. * em
        })
    {
        n -= 1;
    }
    let mut edges = vec![f32::NEG_INFINITY; n];
    let mut witnesses = vec![0usize; n];
    let mut start = f32::INFINITY;
    let mut records = 0;
    for line in body.iter().filter(|l| observation(l)) {
        let fields = &line.words[line.words.len() - n..];
        start = start.min(ctx.word(fields[0]).bbox.x);
        for (k, (&id, x)) in fields.iter().zip(&mut edges).enumerate() {
            let token = &ctx.word(id).text;
            witnesses[k] += usize::from(token.chars().any(char::is_numeric));
            *x = x.max(ctx.word(id).bbox.right());
        }
        records += 1;
    }
    let short = records < 6;
    if (short && n < 6)
        || 2 * records < body.len()
        || (n < 3 && records < 10)
        || edges.windows(2).any(|pair| pair[1] - pair[0] < 2. * em)
    {
        return None;
    }
    let top = grid.row_edges[i - 1];
    let split = grid.row_edges[i];
    let bottom = grid.row_edges[i + 1];
    let mut above = Vec::new();
    let mut below = Vec::new();
    for &r in &ctx.page.rules {
        if r.finite()
            && r.h <= 1.5
            && r.w > em
            && r.x > grid.bbox.x + em
            && r.right() <= grid.bbox.right() + slack
            && r.cy() > top + slack
            && r.cy() < sample.bbox.y
            && (r.cy() - split).abs() > slack
        {
            let tier = if r.cy() < split {
                &mut above
            } else {
                &mut below
            };
            tier.push(r);
            if tier.len() > n {
                return None;
            }
        }
    }
    for rules in [&mut above, &mut below] {
        rules.sort_by(|a, b| a.x.total_cmp(&b.x));
        if rules
            .windows(2)
            .any(|r| r[0].right() > r[1].x || (r[0].cy() - r[1].cy()).abs() > 0.5)
        {
            return None;
        }
    }
    let mut row = 0;
    let mut cells = Vec::new();
    let mut leaves = header.as_slice();
    if let Some(rule) = above.first() {
        let (group, rest) = header.split_at(header.partition_point(|l| l.baseline < rule.cy()));
        tier(ctx, &mut cells, row, &edges, &above, group, slack)?;
        leaves = rest;
        row += 1;
    }
    // A missing amount must not move an otherwise aligned value into
    // the stub. Require a clear gutter under the first column heading.
    for line in leaves {
        start = start.min(line.bbox.x);
    }
    // A short band can be a second panel, a totals line or another
    // header tier. Do not crop the table across a possible column break.
    // A second frame inside the outside border may enclose a list
    // unrelated to this table. Stop only after a band of prose and
    // another full rule. Check the prose itself for competing columns.
    let notes_end = short
        .then(|| {
            ctx.page
                .rules
                .iter()
                .filter(|r| {
                    r.h <= 1.5
                        && r.overlap_x(&grid.bbox) >= 0.97 * grid.bbox.w
                        && r.cy() > bottom + slack
                })
                .map(|r| r.cy())
                .min_by(f32::total_cmp)
        })
        .flatten()
        .filter(|&y| {
            bands.get(i + 1).is_some_and(|notes| {
                notes
                    .iter()
                    .filter(|line| {
                        line.bbox.bottom() < y
                            && line.bbox.x < start - slack
                            && line.bbox.right() > start + grid.bbox.w * 0.25
                            && line
                                .words
                                .iter()
                                .filter(|&&id| ctx.word(id).text.chars().any(char::is_alphabetic))
                                .take(6)
                                .count()
                                >= 6
                    })
                    .take(2)
                    .count()
                    == 2
            })
        });
    for line in bands[..i - 1].iter().chain(&bands[i + 1..]).flatten() {
        if notes_end.is_some_and(|y| line.bbox.y > y) {
            // Prose above a rule can also introduce a second panel.
            // Rows of figures below it still veto a partial table.
            // Two isolated numbers joined by prose do not make a row.
            if line.words.windows(2).any(|pair| {
                let a = ctx.word(pair[0]);
                let b = ctx.word(pair[1]);
                a.bbox.right() >= start - slack && entry(&a.text) && entry(&b.text)
            }) {
                return None;
            }
            continue;
        }
        if line.bbox.x >= start - slack
            || line.words.windows(2).any(|pair| {
                let left = ctx.word(pair[0]).bbox;
                let right = ctx.word(pair[1]).bbox;
                right.x >= start - slack && right.x - left.right() >= 0.9 * em
            })
        {
            return None;
        }
    }
    tier(ctx, &mut cells, row, &edges, &[], leaves, slack)?;
    row += 1;
    let mut lines = body.as_slice();
    if let Some(rule) = below.first() {
        let (units, rest) = body.split_at(body.partition_point(|l| l.baseline < rule.cy()));
        tier(ctx, &mut cells, row, &edges, &below, units, slack)?;
        lines = rest;
        row += 1;
    }

    let mut label = Vec::new();
    for (j, line) in lines.iter().enumerate() {
        let stub = line.bbox.right() < start - slack;
        if stub
            && let Some(next) = lines.get(j + 1)
            && observation(next)
            && width(ctx, next) >= n
            && wraps(ctx, line, next, start, em)
            // Consecutive siblings at the same indent suggest a group label.
            && !lines.get(j+2).is_some_and(|other| observation(other) &&
                (other.bbox.x-next.bbox.x).abs()<0.45*em)
        {
            label.extend_from_slice(&line.words);
            continue;
        }
        let fields = if stub { 0 } else { n };
        let cut = line.words.len().checked_sub(fields)?;
        let (prefix, values) = line.words.split_at(cut);
        if prefix.is_empty()
            || prefix
                .iter()
                .any(|&id| ctx.word(id).bbox.right() >= start - if n < 3 { 2. * em } else { slack })
        {
            return None;
        }
        label.extend_from_slice(prefix);
        cells.push(cell(ctx, row, 0, 1, false, std::mem::take(&mut label)));
        for (k, &right) in edges.iter().enumerate() {
            let mut words = vec![];
            if let Some(&id) = values.get(k) {
                let w = ctx.word(id);
                // Check every row here. An all-x row doesn't vote for
                // the column edges and still needs numeric support.
                if !entry(&w.text)
                    || (w.text == "x" && witnesses[k] < 3)
                    || (right - w.bbox.right()).abs() > slack
                    || (k > 0 && w.bbox.x < edges[k - 1] + slack)
                {
                    return None;
                }
                words.push(id);
            }
            cells.push(cell(ctx, row, k + 1, 1, false, words));
        }
        row += 1;
    }
    if cells.iter().map(|c| c.words.len()).sum::<usize>()
        != header
            .iter()
            .chain(body)
            .map(|l| l.words.len())
            .sum::<usize>()
    {
        return None;
    }
    Some(TableNode {
        bbox: Rect::from_edges(grid.bbox.x, top, grid.bbox.right(), bottom),
        rows: row,
        cols: (n + 1) as u32,
        cells,
        ruled: true,
        modelled: false,
        confidence: 0.9,
    })
}
