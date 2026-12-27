//! Optional cross-footing diagnostics over printed decimal strings. Nothing
//! here changes a source token, imputes a zero, or chooses a correction.
use super::{Column, Kind, Row};
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Serialize, JsonSchema)]
pub struct Check {
    pub first_row: u32,
    pub total_row: u32,
    /// Leaf header anchors in left-to-right order.
    pub headers: Vec<[u32; 2]>,
    /// Sum of displayed terms minus the printed total, exact hundredths.
    pub residuals: Vec<String>,
    /// Location where exchanging two source values would balance both
    /// columns, only when unique within this block. Never an edit.
    pub possible_swap: Option<Swap>,
}

#[derive(Serialize, JsonSchema)]
pub struct Swap {
    pub row: u32,
    pub columns: [u32; 2],
}

#[derive(Serialize, JsonSchema)]
pub struct Figure {
    /// Signed displayed decimal, with two places. No unit scaling.
    #[serde(rename = "decimal", serialize_with = "decimal")]
    #[schemars(with = "String")]
    cents: i128,
    pub symbol: Option<char>,
    /// Column of the digit-bearing cell.
    pub col: u32,
    /// Every contributing source cell in this row, including sign fragments.
    pub parts: Vec<u32>,
    pub header: [u32; 2],
}

fn decimal<S: serde::Serializer>(value: &i128, s: S) -> Result<S::Ok, S::Error> {
    let v = value.unsigned_abs();
    let sign = if *value < 0 { "-" } else { "" };
    s.collect_str(&format_args!("{sign}{}.{:02}", v / 100, v % 100))
}

pub(super) fn amount(raw: &str) -> Option<(i128, Option<char>)> {
    let s = raw.trim();
    if s.len() > 40 {
        return None;
    }
    let currency = |s: &str| {
        s.chars()
            .next()
            .filter(|v| matches!(v, '$' | '€' | '£' | '¥'))
    };
    let outer = currency(s);
    let s = s[outer.map_or(0, char::len_utf8)..].trim_start();
    let parens = s.starts_with('(');
    let s = if parens {
        s.strip_prefix('(')?.strip_suffix(')')?.trim()
    } else {
        s
    };
    let neg = s.starts_with(['-', '−']);
    if neg && parens {
        return None;
    }
    let s = s.strip_prefix(['-', '−']).unwrap_or(s).trim_start();
    let inner = currency(s);
    if inner.is_some() && outer.is_some() {
        return None;
    }
    let symbol = outer.or(inner);
    let s = s[inner.map_or(0, char::len_utf8)..].trim_start();
    let (whole, fraction) = if let Some((a, b)) = s.split_once('.') {
        if b.len() != 2 || !b.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        (a, b.parse::<i128>().ok()?)
    } else {
        (s, 0)
    };
    let mut digits = 0;
    let mut value = 0i128;
    for (i, group) in whole.split(',').enumerate() {
        if group.is_empty()
            || (i > 0 && group.len() != 3)
            || (i == 0 && whole.contains(',') && group.len() > 3)
        {
            return None;
        }
        for b in group.bytes() {
            digits += 1;
            if !b.is_ascii_digit() || digits > 24 {
                return None;
            }
            value = value * 10 + i128::from(b - b'0');
        }
    }
    // 24 whole digits plus two decimal places and at most 500,000 rows
    // fit in i128 throughout all accumulation and difference operations.
    Some((
        (value * 100 + fraction) * if neg || parens { -1 } else { 1 },
        symbol,
    ))
}

// A printed symbol and parentheses may occupy separate cells in an SEC
// filing. Group fragments only within the very same physical leaf header.
fn values(row: &Row, columns: &[Column]) -> (Vec<Figure>, bool) {
    let mut out = Vec::new();
    let mut complete = true;
    let Some(label) = row
        .cells
        .first()
        .filter(|c| Some(c.col) == row.label_col && c.rowspan == 1)
    else {
        return (out, false);
    };
    let anchor = |col: u32| columns[col as usize].header_cells.last().copied();
    // A sign with no supporting header of its own may refer across a
    // boundary. In this case keep the entire row as source text.
    for group in row.cells[1..].chunk_by(|a, b| anchor(a.col) == anchor(b.col)) {
        let mut buffer = String::new();
        let mut parts = Vec::new();
        let mut number = None;
        let mut valid = true;
        let header = anchor(group[0].col);
        if header.is_some() && header == anchor(label.col) {
            complete = false;
            continue;
        }
        let mut last = None;
        for c in group.iter().filter(|c| !c.text.trim().is_empty()) {
            let text = c.text.trim();
            if c.rowspan != 1
                || c.spans.iter().any(|s| s.superscript || s.strikeout)
                || last.is_some_and(|k| k != c.col)
                || (c.col..c.col + c.colspan).any(|k| anchor(k) != header)
                || text.len() > 40
                || buffer.len() + text.len() > 40
            {
                valid = false;
                break;
            }
            if text.bytes().any(|b| b.is_ascii_digit()) && number.replace(c.col).is_some() {
                valid = false;
                break;
            }
            last = Some(c.col + c.colspan);
            parts.push(c.col);
            buffer.push_str(text);
        }
        if !valid {
            complete = false;
            continue;
        }
        if buffer.is_empty() {
            continue;
        }
        if matches!(
            buffer.as_str(),
            "(" | ")" | "-" | "−" | "$" | "£" | "€" | "¥" | "%" | "+"
        ) {
            return (vec![], false);
        }
        if let (Some(col), Some(header), Some((cents, symbol))) = (number, header, amount(&buffer))
        {
            out.push(Figure {
                cents,
                symbol,
                col,
                parts,
                header,
            });
        } else {
            // Includes printed placeholders and secondary labels. Independent
            // numeric siblings stay addressable. No arithmetic on this row.
            complete = false;
        }
    }
    complete &= !out.is_empty();
    (out, complete)
}

// A matching residual alone cannot justify a hint across units, distinct
// parent measures or independent sections. Require distinct four-digit
// years at the same place within otherwise identical leaf labels.
fn comparable(a: &Column, b: &Column) -> bool {
    fn period(s: &str) -> Option<(&str, &str, &str)> {
        let start = s.find(|c: char| c.is_ascii_digit())?;
        let y = s.get(start..start + 4)?;
        let tail = &s[start + 4..];
        if !matches!(y.parse::<u16>(), Ok(1800..=2199)) || tail.bytes().any(|b| b.is_ascii_digit())
        {
            return None;
        }
        Some((&s[..start], y, tail))
    }
    if let (Some((x, xp)), Some((y, yp))) = (a.path.split_last(), b.path.split_last())
        && xp == yp
        && let (Some((l, u, r)), Some((m, v, s))) = (period(x), period(y))
    {
        return l == m && u != v && r == s;
    }
    false
}

fn check_block(rows: &[Row], columns: &[Column]) -> Option<Check> {
    let (total, terms) = rows.split_last()?;
    if terms.len() < 2 || rows.iter().any(|r| !r.complete_figures) {
        return None;
    }
    let result = &total.figures;
    if result.is_empty() {
        return None;
    }
    let mut diff: Vec<_> = result.iter().map(|v| -v.cents).collect();
    let mut symbols: Vec<_> = result.iter().map(|v| v.symbol).collect();
    let mut lines = Vec::new();
    for row in terms {
        let fields = &row.figures;
        if fields.len() != result.len() {
            return None;
        }
        for (i, v) in fields.iter().enumerate() {
            // A running balance or intervening subtotal can make the
            // flat sum uninformative. Do not drop those terms to force a fit.
            if v.header != result[i].header {
                return None;
            }
            if let Some(s) = v.symbol
                && symbols[i].replace(s).is_some_and(|old| old != s)
            {
                return None;
            }
            diff[i] += v.cents;
        }
        if lines.len() >= 2
            && fields
                .iter()
                .enumerate()
                .all(|(i, v)| diff[i] + result[i].cents == 2 * v.cents)
        {
            return None;
        }
        lines.push((row.row, fields));
    }
    let failures: Vec<_> = (0..diff.len()).filter(|&i| diff[i] != 0).collect();
    let mut possible_swap = None;
    if let [a, b] = failures[..]
        && diff[a] == -diff[b]
        && symbols[a] == symbols[b]
        && comparable(
            &columns[result[a].col as usize],
            &columns[result[b].col as usize],
        )
    {
        let mut candidates = lines
            .iter()
            .filter(|(_, v)| v[a].cents - v[b].cents == diff[a]);
        if let Some((row, v)) = candidates.next()
            && candidates.next().is_none()
        {
            possible_swap = Some(Swap {
                row: *row,
                columns: [v[a].col, v[b].col],
            });
        }
    }
    Some(Check {
        first_row: terms[0].row,
        total_row: total.row,
        headers: result.iter().map(|v| v.header).collect(),
        residuals: diff.iter().map(ToString::to_string).collect(),
        possible_swap,
    })
}

pub(super) fn check(
    rows: &mut [Row],
    columns: &[Column],
    review: &mut BTreeSet<String>,
) -> Vec<Check> {
    let mut out = Vec::new();
    for r in rows
        .iter_mut()
        .filter(|r| matches!(r.role, Kind::Data | Kind::Total))
    {
        (r.figures, r.complete_figures) = values(r, columns);
    }
    let mut first = 0;
    for (i, row) in rows.iter().enumerate() {
        match row.role {
            Kind::Data => continue,
            Kind::Total => {
                if let Some(check) = check_block(&rows[first..=i], columns) {
                    if check.residuals.iter().any(|s| s != "0") {
                        review.insert("total_disagrees".into());
                    }
                    out.push(check);
                } else {
                    review.insert("total_unchecked".into());
                }
            }
            _ => {}
        }
        first = i + 1;
    }
    out
}

/// A narrow spacer after a numeric column sometimes carries only the
/// closing accounting parenthesis. Extend a leaf to this column solely
/// when every occupied slot completes an adjacent signed decimal and
/// all headings over the suffix also cover the number. Never move the punctuation.
pub(super) fn suffixes(rows: &[Row], columns: &[Column]) -> Vec<usize> {
    let mut eligible = vec![None; columns.len()];
    for row in rows {
        let mut previous: Option<&crate::layout::Cell> = None;
        for c in &row.cells {
            if c.text.trim().is_empty() {
                continue;
            }
            let k = c.col as usize;
            for v in &mut eligible[k + 1..k + c.colspan as usize] {
                *v = Some(false);
            }
            let valid = c.text.trim() == ")"
                && c.rowspan == 1
                && c.colspan == 1
                && matches!(row.role, Kind::Data | Kind::Total)
                && previous.is_some_and(|a| {
                    let left = a.text.trim();
                    a.col + a.colspan == c.col
                        && a.rowspan == 1
                        && left.len() <= 39
                        && left.contains('(')
                        && amount(&format!("{left})")).is_some()
                });
            eligible[k] = Some(eligible[k].unwrap_or(true) && valid);
            previous = Some(c);
        }
    }
    (1..columns.len())
        .filter(|&k| {
            let left = &columns[k - 1].header_cells;
            let right = &columns[k].header_cells;
            eligible[k] == Some(true) && left.len() > right.len() && left.starts_with(right)
        })
        .collect()
}
