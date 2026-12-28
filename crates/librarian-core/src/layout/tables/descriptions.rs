//! A long description can run past a row of amounts into a label-only line.
//! Require agreement between the printed line, column and sentence boundaries.
use super::{Ctx, Line, TableCell, TableNode, lines_from};
use crate::layout::Origin;
use crate::layout::text::{terminal, word_baseline};

const CURRENCY: [char; 5] = ['$', '€', '£', '¥', '₹'];

// Require a priced line with aligned values, including the sign when detached.
fn priced(ctx: &Ctx, row: &[TableCell]) -> bool {
    let Some(&label) = row[0].words.first() else {
        return false;
    };
    let start = ctx.word(label);
    !row.iter().any(|c| c.header)
        && row[1..].iter().all(|c| {
            let mut currency = false;
            let mut digit = false;
            for &i in &c.words {
                let w = ctx.word(i);
                if (word_baseline(start) - word_baseline(w)).abs() > 0.3 * start.size
                    || w.text.contains(char::is_alphabetic)
                {
                    return false;
                }
                currency |= w.text.contains(CURRENCY);
                digit |= w.text.contains(|c: char| c.is_ascii_digit());
            }
            currency && digit
        })
}

fn description(ctx: &Ctx, words: &[u32]) -> bool {
    let mut letters = 0;
    for &i in words {
        let w = ctx.word(i);
        let text = w.text.as_str();
        if w.origin != Origin::Native
            || w.rotated
            || w.hidden
            || text.contains(CURRENCY)
            || matches!(text, "+" | "-" | "−" | "%" | "(" | ")")
        {
            return false;
        }
        // A year closing a parenthetical citation may follow prose.
        // Keep bare numbers and accounting amounts out of continuations.
        if text.contains(char::is_numeric)
            && !(letters >= 2
                && Some(&i) == words.last()
                && text.strip_suffix(')').is_some_and(|year| {
                    year.len() == 4
                        && year.bytes().all(|b| b.is_ascii_digit())
                        && year.starts_with(['1', '2'])
                }))
        {
            return false;
        }
        letters += usize::from(text.contains(char::is_alphabetic));
    }
    letters >= 2
}

fn unbroken(ctx: &Ctx, a: &Line, b: &Line, edge: f32) -> bool {
    let em = a.size;
    (0.9 * em..=1.4 * em).contains(&(b.baseline - a.baseline))
        && (b.size - em).abs() < 0.1 * em
        && (b.bbox.x - a.bbox.x).abs() < 0.35 * em
        && a.bbox.right().max(b.bbox.right()) + em <= edge
        && !ctx.page.rules.iter().any(|r| {
            r.h <= 1.5
                && r.cy() > a.baseline
                && r.cy() < b.baseline
                && r.right() > a.bbox.x
                && !(r.cy() < a.baseline + 0.25 * em
                    && a.words.iter().any(|&i| ctx.word(i).marks.underline)
                    && r.right() <= a.bbox.right() + 0.25 * em)
        })
}

fn full(a: &Line, edge: f32) -> bool {
    a.bbox.w >= 0.85 * (edge - a.bbox.x)
}

fn continues(ctx: &Ctx, a: &Line, b: &Line, next: &TableCell, edge: f32) -> bool {
    if !full(a, edge) || !unbroken(ctx, a, b, edge) || b.words.len() < 2 {
        return false;
    }
    let left = ctx.word(*a.words.last().unwrap());
    let right = ctx.word(b.words[0]);
    if left.font != right.font
        || terminal(&left.text)
        || right.marks.underline
        || b.bold
        || !description(ctx, &b.words)
    {
        return false;
    }
    let balance = |line: &Line| {
        line.words
            .iter()
            .flat_map(|&i| ctx.word(i).text.chars())
            .map(|c| match c {
                '(' => 1,
                ')' => -1,
                _ => 0,
            })
            .sum::<i32>()
    };
    let opens = balance(a);
    if opens > 0 {
        return balance(b) == -opens;
    }
    // A lower-case line may itself be a section label. Look for an
    // unfinished clause and a larger gap to the next capitalized entry.
    let unfinished =
        "a an the by for from of on to with and or if when where which who that they you we";
    opens == 0
        && balance(b) == 0
        && right.text.starts_with(char::is_lowercase)
        && ctx.word(a.words[0]).text.starts_with(char::is_uppercase)
        && ctx.word(next.words[0]).text.starts_with(char::is_uppercase)
        && word_baseline(ctx.word(next.words[0])) - b.baseline >= 1.5 * (b.baseline - a.baseline)
        && unfinished.split_ascii_whitespace().any(|s| s == left.text)
        && !matches!(
            right.text.trim_end_matches(':'),
            "total" | "totals" | "subtotal" | "subtotals" | "grand" | "section" | "note" | "notes"
        )
        && !ctx.word(*b.words.last().unwrap()).text.ends_with(':')
}

// A final qualifier can fall outside a detected table. Require a conjunction,
// repetition of a phrase from the emphasized label and another full line under
// the same description column. The entire next flow must fit.
fn qualifier(ctx: &Ctx, label: &TableCell, words: &[u32], edge: f32) -> bool {
    if !(4..=96).contains(&words.len())
        || !description(ctx, words)
        || !label.words.iter().all(|&i| ctx.word(i).marks.underline)
    {
        return false;
    }
    let head = lines_from(ctx, &label.words);
    let rest = lines_from(ctx, words);
    let ([a], [b, c]) = (&head[..], &rest[..]) else {
        return false;
    };
    matches!(ctx.word(b.words[0]).text.as_str(), "and" | "or")
        && !terminal(&ctx.word(*a.words.last().unwrap()).text)
        && unbroken(ctx, a, b, edge)
        && unbroken(ctx, b, c, edge)
        && full(b, edge)
        && a.words.windows(2).any(|pair| {
            pair.iter().all(|&i| ctx.word(i).text.len() > 3)
                && b.words.windows(2).any(|other| {
                    pair.iter()
                        .zip(other)
                        .all(|(&i, &j)| ctx.word(i).text.eq_ignore_ascii_case(&ctx.word(j).text))
                })
        })
}

/// Return true if the next flow now belongs to the final label.
pub(in crate::layout) fn join(ctx: &Ctx, table: &mut TableNode, tail: Option<&[u32]>) -> bool {
    let cols = table.cols as usize;
    if table.ruled
        || table.modelled
        || cols < 2
        || table.rows < 4
        || cols.checked_mul(table.rows as usize) != Some(table.cells.len())
        || !table
            .cells
            .chunks_exact(cols)
            .any(|row| row[1..].iter().all(|c| c.words.is_empty()))
        || table.cells.iter().enumerate().any(|(i, c)| {
            c.row as usize != i / cols
                || c.col as usize != i % cols
                || c.rowspan != 1
                || c.colspan != 1
        })
        || table.words().any(|i| {
            let w = ctx.word(i);
            w.origin != Origin::Native || w.rotated || w.hidden
        })
    {
        return false;
    }
    let rows: Vec<_> = table.cells.chunks_exact(cols).collect();
    let money: Vec<_> = rows.iter().map(|r| priced(ctx, r)).collect();
    if money.iter().filter(|&&m| m).count() < 2 {
        return false;
    }
    let edge = rows
        .iter()
        .zip(&money)
        .filter(|(_, m)| **m)
        .flat_map(|(r, _)| &r[1].words)
        .map(|&i| ctx.word(i).bbox.x)
        .fold(f32::INFINITY, f32::min);
    let mut merge = vec![false; rows.len()];
    for i in 1..rows.len() - 1 {
        let row = rows[i];
        if !money[i - 1]
            || !money[i + 1]
            || row.iter().any(|c| c.header)
            || row[1..].iter().any(|c| !c.words.is_empty())
            || row[0].words.len() < 2
        {
            continue;
        }
        let a = lines_from(ctx, &rows[i - 1][0].words);
        let b = lines_from(ctx, &row[0].words);
        if let ([a], [b]) = (&a[..], &b[..]) {
            merge[i] = continues(ctx, a, b, &rows[i + 1][0], edge);
        }
    }
    if !merge.contains(&true) {
        return false;
    }
    let last = rows.len() - 1;
    let mut consumed = false;
    if money[last]
        && let Some(words) = tail
        && qualifier(ctx, &rows[last][0], words, edge)
    {
        let label = &mut table.cells[last * cols];
        label.words.extend(words);
        for &i in words {
            label.rect = label.rect.union(&ctx.word(i).bbox);
        }
        table.bbox = table.bbox.union(&label.rect);
        consumed = true;
    }
    let mut removed = 0;
    for (i, &wrap) in merge.iter().enumerate() {
        if wrap {
            let (above, below) = table.cells.split_at_mut(i * cols);
            let label = &mut above[(i - 1) * cols];
            label.words.append(&mut below[0].words);
            label.rect = label.rect.union(&below[0].rect);
            removed += 1;
        }
    }
    table.rows -= removed;
    table.cells.retain(|c| !merge[c.row as usize]);
    for (i, c) in table.cells.iter_mut().enumerate() {
        c.row = (i / cols) as u32;
    }
    consumed
}
