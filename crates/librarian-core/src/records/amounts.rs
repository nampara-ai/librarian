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
    parse(raw, false)
}

fn parse(raw: &str, tenths: bool) -> Option<(i128, Option<char>)> {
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
        if !(b.len() == 2 || (tenths && b.len() == 1)) || !b.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        (
            a,
            b.parse::<i128>().ok()? * if b.len() == 1 { 10 } else { 1 },
        )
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

// Avoid converting reference numbers and dates to ordinary amounts.
fn identifier(s: &str) -> bool {
    let mut previous = "";
    for w in s
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        let any = |choices: &[&str]| choices.iter().any(|t| w.eq_ignore_ascii_case(t));
        if any(&[
            "id",
            "identifier",
            "code",
            "sku",
            "isbn",
            "zip",
            "postcode",
            "ssn",
            "vin",
            "routing",
            "iban",
            "ein",
            "tin",
            "upc",
            "gtin",
            "cik",
            "cusip",
            "phone",
            "telephone",
            "fax",
            "mobile",
            "serial",
            "ref",
            "reference",
            "dob",
        ]) || (any(&["number", "no", "num", "nbr"])
            && [
                "account",
                "acct",
                "invoice",
                "case",
                "matter",
                "file",
                "docket",
                "tracking",
                "check",
                "order",
                "receipt",
                "claim",
                "license",
                "policy",
                "part",
                "item",
                "customer",
                "patient",
                "employee",
                "badge",
                "permit",
                "member",
                "tax",
                "registration",
                "document",
                "contract",
                "parcel",
                "batch",
                "lot",
                "model",
            ]
            .iter()
            .any(|t| previous.eq_ignore_ascii_case(t)))
        {
            return true;
        }
        previous = w;
    }
    s.trim_end().ends_with('#') || s.eq_ignore_ascii_case("year") || s.eq_ignore_ascii_case("date")
}

// A number printed as 2024 can be a count or a year. Require a calendar
// heading and uniform four-digit data to infer a year-valued column.
fn calendar(s: &str) -> bool {
    let t = s.trim().trim_end_matches(':');
    if t.len() > 80 || t.contains(['$', '£', '€', '¥', '%']) || t.chars().any(char::is_numeric)
    {
        return false;
    }
    let mut last = "";
    for w in t
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty())
    {
        if last.eq_ignore_ascii_case("to") && w.eq_ignore_ascii_case("date") {
            return false;
        }
        if [
            "per", "each", "every", "prior", "current", "previous", "next", "full", "ending",
            "ended", "over", "same", "this",
        ]
        .iter()
        .any(|t| w.eq_ignore_ascii_case(t))
        {
            return false;
        }
        last = w;
    }
    [
        "year",
        "date",
        "founded",
        "opened",
        "closed",
        "established",
        "born",
        "hired",
        "joined",
        "retired",
        "graduated",
        "started",
        "built",
        "issued",
        "expires",
        "acquired",
        "admitted",
        "incorporated",
    ]
    .iter()
    .any(|t| last.eq_ignore_ascii_case(t))
}

// Shape check for a possible compact date. No claim of a valid date.
fn calendar_number(s: &str) -> bool {
    if !matches!(s.len(), 4 | 8) || !s.bytes().all(|v| v.is_ascii_digit()) {
        return false;
    }
    matches!(s[..4].parse::<u16>(), Ok(1800..=2199))
        && (s.len() == 4
            || (matches!(s[4..6].parse::<u8>(), Ok(1..=12))
                && matches!(s[6..].parse::<u8>(), Ok(1..=31))))
}

fn guarded_columns(rows: &[Row], columns: &[Column]) -> (Vec<bool>, Vec<bool>) {
    let mut protected: Vec<_> = columns
        .iter()
        .map(|c| c.path.iter().any(|s| identifier(s)))
        .collect();
    let mut years = vec![0_u32; columns.len()];
    let mut number_columns = vec![false; columns.len()];
    for c in rows
        .iter()
        .filter(|r| matches!(r.role, Kind::Data | Kind::Total))
        .flat_map(|r| &r.cells)
    {
        let text = c.text.trim();
        if c.rowspan != 1 || c.colspan != 1 || text.is_empty() {
            continue;
        }
        let k = c.col as usize;
        if text.bytes().any(|v| v.is_ascii_digit()) {
            number_columns[k] = true;
        }
        if calendar_number(text) {
            years[k] = years[k].saturating_add(1);
        } else if !matches!(text, "–" | "—" | "-") {
            years[k] = u32::MAX;
        }
    }
    for (i, c) in columns.iter().enumerate() {
        if (2..u32::MAX).contains(&years[i]) && c.path.last().is_some_and(|s| calendar(s)) {
            protected[i] = true;
        }
    }
    (protected, number_columns)
}

fn marker(s: &str) -> bool {
    let s = s.trim();
    // A hyphen inside a word is not a free-standing sign.
    if let Some((a, b)) = s.split_once('-')
        && a.chars().next_back().is_some_and(char::is_alphabetic)
        && b.starts_with(char::is_alphabetic)
        && a.chars().chain(b.chars()).all(char::is_alphabetic)
    {
        return false;
    }
    !s.is_empty()
        && !s.chars().any(char::is_numeric)
        && s.chars().any(|c| {
            matches!(
                c,
                '(' | ')'
                    | '-'
                    | '−'
                    | '–'
                    | '—'
                    | '$'
                    | '£'
                    | '€'
                    | '¥'
                    | '%'
                    | '+'
                    | '±'
                    | '﹣'
                    | '－'
                    | '\u{20a0}'..='\u{20cf}'
            )
        })
        && s.chars().filter(|c| c.is_alphabetic()).take(5).count() <= 4
}

// When a detached sign precedes a currency designator it can affect the
// following number. A dash by itself may also be a trailing minus.
fn forward_only(s: &str) -> bool {
    let s = s.trim();
    s.starts_with(['−', '-', '–', '—', '('])
        && s.chars().skip(1).any(|c| {
            c.is_alphabetic() || matches!(c, '$' | '£' | '€' | '¥' | '\u{20a0}'..='\u{20cf}')
        })
}

// Compare complete paths. A note spanning all values can give different
// periods the same terminal anchor. Grouping by that anchor would join them.
fn values(
    row: &Row,
    columns: &[Column],
    protected: &[bool],
    number_columns: &[bool],
    tenths: bool,
    review: &mut BTreeSet<String>,
) -> (Vec<Figure>, bool) {
    let mut out = Vec::new();
    let mut complete = true;
    let mut blocked = std::collections::BTreeMap::new();
    let Some(label) = row
        .cells
        .first()
        .filter(|c| Some(c.col) == row.label_col && c.rowspan == 1)
    else {
        return (out, false);
    };
    // Some layouts place the detached currency designator in the stub.
    // "USD−" may look alphabetic enough to be treated as a row name.
    let stub = label.text.trim();
    if marker(stub)
        && (stub.starts_with(['-', '−', '–', '—', '﹣', '－', '('])
            || stub.ends_with(['-', '−', '–', '—', '﹣', '－']))
    {
        review.insert("unbound_marker".into());
        return (out, false);
    }
    let anchor = |col: u32| columns[col as usize].header_cells.as_slice();
    for group in row.cells[1..].chunk_by(|a, b| anchor(a.col) == anchor(b.col)) {
        let mut buffer = String::new();
        let mut parts = Vec::new();
        let mut number = None;
        let mut valid = true;
        let header = anchor(group[0].col);
        if !header.is_empty() && header == anchor(label.col) {
            valid = false;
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
        // An orphan marker can negate a neighboring figure or change
        // its unit. Quarantine both sides including gaps, retain only
        // independently headed numeric siblings, and skip the total.
        let parsed = valid.then(|| parse(&buffer, tenths)).flatten();
        if parsed.is_none() && group.iter().any(|c| marker(&c.text)) {
            // A dash in a separately headed column which holds numbers
            // in other rows can stand for a missing value. A free-standing
            // sign in a gutter or underneath a stub lacks that evidence.
            let currency_tail = buffer.strip_prefix(['$', '£', '€', '¥']).map(str::trim);
            let placeholder = valid
                && !header.is_empty()
                && (matches!(buffer.as_str(), "–" | "—")
                    || matches!(currency_tail, Some("–" | "—" | "-" | "−")))
                && group.iter().any(|c| {
                    c.text.trim_end().ends_with(['-', '−', '–', '—'])
                        && (c.col..c.col + c.colspan).any(|k| number_columns[k as usize])
                });
            // A supported numeric rate and its percent glyph already
            // share an address. It is not an amount and neither of its
            // neighbours depends on the glyph.
            let percentage = valid
                && !header.is_empty()
                && buffer
                    .strip_suffix('%')
                    .and_then(|v| parse(v, true))
                    .is_some_and(|(_, symbol)| symbol.is_none());
            if !(placeholder || percentage) {
                review.insert("unbound_marker".into());
                let prefix = valid
                    && number.is_none()
                    && (forward_only(&buffer)
                        || matches!(currency_tail, Some("–" | "—" | "-" | "−")));
                blocked.insert(group[0].col, !prefix);
            }
            complete = false;
            continue;
        }
        if !valid {
            complete = false;
            continue;
        }
        if buffer.is_empty() {
            continue;
        }
        if let (Some(col), Some(&header), Some((cents, symbol))) = (number, header.last(), parsed) {
            if protected[col as usize]
                || (buffer.len() > 1
                    && buffer.starts_with('0')
                    && buffer.bytes().all(|b| b.is_ascii_digit()))
            {
                complete = false;
                review.insert("possible_identifier".into());
                continue;
            }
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
    if !blocked.is_empty() {
        let mut unsafe_cols = BTreeSet::new();
        let mut last = None;
        let mut pending = false;
        for group in row.cells[1..].chunk_by(|a, b| anchor(a.col) == anchor(b.col)) {
            let col = group[0].col;
            if let Some(&backward) = blocked.get(&col) {
                if backward && let Some(c) = last {
                    unsafe_cols.insert(c);
                }
                pending = true;
            } else if let Some(c) = group
                .iter()
                .find(|c| c.text.bytes().any(|b| b.is_ascii_digit()))
            {
                if pending {
                    unsafe_cols.insert(c.col);
                }
                pending = false;
                last = Some(c.col);
            }
        }
        out.retain(|f| !unsafe_cols.contains(&f.col));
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
            if v.header != result[i].header
                || columns[v.col as usize].header_cells
                    != columns[result[i].col as usize].header_cells
            {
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
    let (protected, number_columns) = guarded_columns(rows, columns);
    let tenths = rows
        .iter()
        .flat_map(|r| &r.cells)
        .any(|c| c.text.contains(['$', '£', '€', '¥']) || super::roles::scale(&c.text));
    for r in rows
        .iter_mut()
        .filter(|r| matches!(r.role, Kind::Data | Kind::Total))
    {
        (r.figures, r.complete_figures) =
            values(r, columns, &protected, &number_columns, tenths, review);
        if review.contains("ambiguous_total")
            && r.cells.first().is_some_and(|c| {
                c.text
                    .split_whitespace()
                    .next()
                    .is_some_and(|s| s.eq_ignore_ascii_case("total"))
            })
            && r.role == Kind::Data
        {
            r.complete_figures = false;
        }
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
                        && parse(&format!("{left})"), true).is_some()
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
