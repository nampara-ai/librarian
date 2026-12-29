//! Optional cross-footing diagnostics over printed decimal strings. Nothing
//! here changes a source token, imputes a zero, or chooses a correction.
use super::{Cell, Column, Kind, Row};
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Debug, Serialize, JsonSchema)]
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

#[derive(Debug, Serialize, JsonSchema)]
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
    /// Printed currency or percent sign. Percentages are never rescaled.
    pub symbol: Option<char>,
    /// Column of the digit-bearing cell.
    pub col: u32,
    /// Every contributing source cell in this row, including sign fragments.
    pub parts: Vec<u32>,
    /// The physical heading that identifies this field. A units row may
    /// be shared by several fields below their individual headings.
    /// See columns[col] for the complete path, including units.
    pub header: [u32; 2],
}

fn decimal<S: serde::Serializer>(value: &i128, s: S) -> Result<S::Ok, S::Error> {
    let v = value.unsigned_abs();
    let sign = if *value < 0 { "-" } else { "" };
    s.collect_str(&format_args!("{sign}{}.{:02}", v / 100, v % 100))
}

impl Figure {
    pub(super) fn matches_amount(&self, text: &str) -> bool {
        amount(text) == Some((self.cents, self.symbol))
    }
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
    if parens && (neg || s.starts_with('+')) {
        return None;
    }
    let s = s.strip_prefix(['-', '−', '+']).unwrap_or(s).trim_start();
    let inner = currency(s);
    if inner.is_some() && outer.is_some() {
        return None;
    }
    let symbol = outer.or(inner);
    let s = s[inner.map_or(0, char::len_utf8)..].trim_start();
    let (whole, fraction) = if let Some((a, b)) = s.split_once('.') {
        // Public tables often print a single decimal place, even for
        // negative changes smaller than one. Keep the printed precision
        // in Cell.text and convert exactly for comparisons. Never round.
        let fraction = match b.as_bytes() {
            [t @ b'0'..=b'9'] => i128::from(*t - b'0') * 10,
            [t @ b'0'..=b'9', u @ b'0'..=b'9'] => {
                i128::from(*t - b'0') * 10 + i128::from(*u - b'0')
            }
            _ => return None,
        };
        (if a.is_empty() { "0" } else { a }, fraction)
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

// A shared lower label is not necessarily a unit. Accept a short,
// complete unit expression before keeping different upper anchors. Never
// convert, scale, annualize or change the sign of a printed amount.
pub(super) fn unit(text: &str) -> bool {
    use std::sync::LazyLock;
    static UNIT: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(concat!(
        r"(?i)^(?:changes? in |amounts? in |in )?(?:",
        r"[%‰]|(?:%|percent|percentage) (?:change|points?)|percent|basis points?|",
        r"(?:(?:current|constant|us|canadian) )?(?:dollars?|euros?|pounds?|yen|usd|eur|gbp|cad|[$€£¥])",
        r"(?: in (?:hundreds|thousands|millions|billions|trillions))?|",
        r"(?:hundreds|thousands|millions|billions|trillions)(?: of (?:dollars|euros|pounds|yen|units|shares))?",
        r")(?: \(except (?:rates|percentages|per share amounts)\))?$"
    )).expect("units pattern")
    });
    if text.len() > 128 {
        return false;
    }
    let name = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = name
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .unwrap_or(&name);
    UNIT.is_match(trimmed.trim())
}

// Recovery across a previously ambiguous caption or a currency
// placeholder is valid only when the row has one printed stub. A
// secondary textual column can own a later number (or its sign).
fn one_stub(cells: &[Cell]) -> bool {
    cells
        .iter()
        .skip(1)
        .all(|c| !c.text.chars().any(char::is_alphabetic))
}

// Below a mixed caption that several headings share, only a printed period
// names a field of amounts. In particular a Note (7) or an ID is not a
// negative amount, even when that column has its own heading.
fn aside(column: &Column, columns: &[Column]) -> bool {
    let leaf = column.header_cells.last();
    let above = column.path.iter().rev().nth(1);
    mixed(column)
        && above.is_some_and(|heading| !super::roles::period(heading))
        && columns
            .iter()
            .filter(|c| c.header_cells.last() == leaf)
            .count()
            > 1
}

fn mixed(column: &Column) -> bool {
    column.path.last().is_some_and(|text| qualified_unit(text))
}

// A mixed-units note can identify the fields above it without assigning
// a scale to any particular row. Restrict this to complete captions with
// an explicit exception. The printed numbers of a list still add up to its
// total, but no unit can be inherited from the note.
fn qualified_unit(text: &str) -> bool {
    if text.len() > 128 {
        return false;
    }
    let s = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    let s = s
        .strip_prefix('(')
        .and_then(|v| v.strip_suffix(')'))
        .unwrap_or(&s)
        .trim();
    let Some((base, exception)) = s.split_once(" except ") else {
        return false;
    };
    let exception = exception.strip_prefix("for ").unwrap_or(exception);
    matches!(
        exception,
        "%" | "percentages"
            | "rates"
            | "per share amounts"
            | "per share data"
            | "share amounts"
            | "share data"
            | "per unit amounts"
            | "per unit data"
            | "share and per share data"
            | "share and per share amounts"
    ) && unit(base.strip_suffix(',').unwrap_or(base))
}

// A spanner exposed by a blank subheading is still a parent. A leaf must
// have one physical parent chain across its entire width, even if different
// parents happen to print the same text. Resolve this outside the row scan.
fn leaf_owners(columns: &[Column]) -> Vec<Option<[u32; 2]>> {
    let mut leaves: BTreeSet<_> = columns
        .iter()
        .filter_map(|c| c.header_cells.last().copied())
        .collect();
    for c in columns {
        if let Some((_, parents)) = c.header_cells.split_last() {
            for parent in parents {
                leaves.remove(parent);
            }
        }
    }
    let mut result = Vec::with_capacity(columns.len());
    for group in columns.chunk_by(|a, b| a.header_cells.last() == b.header_cells.last()) {
        let path = &group[0].header_cells;
        let owner = path.last().copied().filter(|h| {
            leaves.contains(h)
                && group[0].path.last().is_some_and(|s| !s.trim().is_empty())
                && group.iter().all(|c| &c.header_cells == path)
        });
        // A single cell below several distinct headings, such as a line of
        // units, qualifies each of them. Require a printed heading above
        // every column of this cell. A column owns the heading that covers it
        // alone; the columns under a shared one stay unowned. In particular do
        // not infer a divider across a gap or join numbers across it.
        if owner.is_none()
            && group.len() > 1
            && group[0]
                .path
                .last()
                .is_some_and(|text| !text.trim().is_empty())
            && let Some((&bottom, above)) = path.split_last()
            && leaves.contains(&bottom)
            && let Some(&[row, _]) = above.last()
            && row + 1 == bottom[0]
            && group.iter().all(|c| c.inferred_cells.is_empty())
        {
            // The heading printed over a column in the row above the cell.
            let over = |c: &Column| {
                let (_, parents) = c.header_cells.split_last()?;
                parents.last().copied().filter(|h| h[0] == row)
            };
            let complete = group.iter().all(|c| over(c).is_some());
            let owns = |c: &Column| {
                over(c).filter(|h| {
                    h[1] == c.col
                        && columns
                            .get(c.col as usize + 1)
                            .is_none_or(|next| !next.header_cells.contains(h))
                })
            };
            if complete {
                result.extend(group.iter().map(owns));
                continue;
            }
        }
        result.resize(result.len() + group.len(), owner);
    }
    result
}

fn plain(c: &Cell) -> bool {
    c.rowspan == 1 && !c.spans.iter().any(|s| s.superscript || s.strikeout)
}

fn label_end(cells: &[Cell], label_col: Option<u32>) -> Option<u32> {
    cells
        .first()
        .filter(|c| Some(c.col) == label_col && c.rowspan == 1 && !c.text.trim().is_empty())
        .map(|c| c.col + c.colspan - 1)
}

fn crosses_heading(c: &Cell, owners: &[Option<[u32; 2]>]) -> bool {
    let start = c.col as usize;
    owners[start + 1..start + c.colspan as usize]
        .iter()
        .any(|h| *h != owners[start])
}

// A separated sign at the right edge of a stub may belong to the first
// figure. The cell boundary alone cannot settle its meaning.
pub(super) fn sign_at_edge(label: &str) -> bool {
    matches!(
        label.split_whitespace().next_back(),
        Some("-" | "−" | "+" | "–" | "—" | "(")
    )
}

// "$ —" or "— %" is how a statement prints that there is no amount.
fn nothing(text: &str) -> bool {
    let rest = text
        .strip_prefix(['$', '€', '£', '¥'])
        .or_else(|| text.strip_suffix('%'))
        .map(str::trim);
    matches!(rest, Some("-" | "−" | "–" | "—"))
}

// Currency and balanced accounting parentheses can occupy adjacent cells.
// A detached minus can equally be a placeholder for a different field.
fn values(
    cells: &[Cell],
    label_col: Option<u32>,
    owners: &[Option<[u32; 2]>],
    ambiguous: &mut bool,
) -> (Vec<Figure>, bool) {
    let mut out = Vec::new();
    let Some(end) = label_end(cells, label_col) else {
        return (out, false);
    };
    if sign_at_edge(&cells[0].text) {
        *ambiguous = true;
        return (out, false);
    }
    let mut complete = !crosses_heading(&cells[0], owners);
    let single_label = one_stub(cells);
    let anchor = |col: u32| owners[col as usize];
    let stub = anchor(end);
    for group in cells[1..].chunk_by(|a, b| anchor(a.col) == anchor(b.col)) {
        let header = anchor(group[0].col);
        let mut buffer = String::new();
        let mut parts = Vec::new();
        let mut number = None;
        let owned = header.is_some() && header != stub;
        // A percent sign has to be part of the same single, headed
        // value. Record the displayed rate and its symbol without
        // letting it enter a sum, an exchange hint or a continuation.
        if single_label
            && owned
            && let [cell] = group
            && !cell.header
            && cell.colspan == 1
            && plain(cell)
            && let Some(header) = header
            && let Some(printed) = cell.text.trim().strip_suffix('%')
            && let Some((cents, None)) = amount(printed)
        {
            complete = false;
            out.push(Figure {
                cents,
                symbol: Some('%'),
                col: cell.col,
                parts: vec![cell.col],
                header,
            });
            continue;
        }
        let mut valid = true;
        let mut sign = false;
        let mut fragment = false;
        let mut last = None;
        let mut nil = false;
        // A complete percentage beside a complete amount under one heading is
        // a field of its own. It has no sum and takes nothing from the amount.
        let share = |c: &Cell| {
            let text = c.text.trim().strip_suffix('%');
            text.is_some_and(|t| amount(t).is_some())
        };
        let mut full = group.iter().filter(|c| amount(&c.text).is_some());
        let beside = full.next().is_some() && full.next().is_none();
        for c in group {
            if beside && share(c) && plain(c) && !crosses_heading(c, owners) {
                complete = false;
                continue;
            }
            let text = c.text.trim();
            if text.is_empty() {
                complete &= !crosses_heading(c, owners);
                continue;
            }
            // This cell also occupies part of the next group. Discarding
            // only the group where it starts would leave a partial field.
            if crosses_heading(c, owners) {
                *ambiguous = true;
                return (vec![], false);
            }
            if nothing(text) {
                complete = false;
                nil = true;
                valid &= number.is_none() && buffer.is_empty();
                continue;
            }
            let no_letters = !text.chars().any(char::is_alphabetic);
            let digits = no_letters && text.bytes().any(|b| b.is_ascii_digit());
            // An amount that is complete in its cell has nothing to give to
            // a neighbor, whatever its heading.
            let whole = digits && amount(text.strip_suffix('%').unwrap_or(text)).is_some();
            let minus = text.contains(['-', '−']);
            sign |= no_letters && !whole && (minus || text.contains(['(', ')']));
            fragment |=
                no_letters && !digits && text.contains(['(', ')', '$', '£', '€', '¥', '%', '+']);
            if (digits && number.replace(c.col).is_some())
                // A detached decimal point could change the magnitude. Only
                // currency, percent and balanced accounting punctuation
                // can be separate. amount() still checks their placement.
                || (!digits && !text.chars().all(|c| matches!(c,'(' | ')' | '$' | '€' | '£' | '¥' | '%')))
                || !valid
                || nil
                || !plain(c)
                || last.is_some_and(|k| k != c.col)
                || text.len() > 40
                || buffer.len() + text.len() > 40
            {
                valid = false;
                continue;
            }
            last = Some(c.col + c.colspan);
            parts.push(c.col);
            buffer.push_str(text);
        }
        if valid && buffer.is_empty() {
            complete &= !owned;
            continue;
        }
        if valid
            && owned
            && let (Some(col), Some(header), Some((cents, symbol))) =
                (number, header, amount(&buffer))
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
            *ambiguous |= sign || fragment || (number.is_some() && (!valid || !owned));
            // A dash under its own leaf can stand alone. An unowned sign
            // or unmatched delimiter can qualify a neighboring figure.
            if (fragment && number.is_none()) || (!owned && (sign || fragment)) {
                return (vec![], false);
            }
        }
    }
    complete &= !out.is_empty();
    (out, complete)
}

// Try a verified single-column year stub without committing a label. Require
// one independently owned figure per remaining column, including its sign.
pub(super) fn period_figures(row: &Row, columns: &[Column]) -> Option<Vec<Figure>> {
    let mut ambiguous = false;
    let (figures, complete) = values(&row.cells, Some(0), &leaf_owners(columns), &mut ambiguous);
    (complete
        && !ambiguous
        && figures.len() + 1 == columns.len()
        && figures
            .iter()
            .all(|f| f.header[1] == f.col && f.parts == [f.col]))
    .then_some(figures)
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
        && let (Some((_, ap)), Some((_, bp))) =
            (a.header_cells.split_last(), b.header_cells.split_last())
        && ap == bp
        && let (Some((l, u, r)), Some((m, v, s))) = (period(x), period(y))
    {
        return l == m && u != v && r == s;
    }
    false
}

// A residual describes one uninterrupted list. Resolve the printed
// scope without ever looking for a combination of numbers that balances.
fn stub(row: &Row) -> &str {
    let Some(cell) = row.cells.first() else {
        return "";
    };
    let mut text = cell.text.as_str();
    // A baseline number can name a class or a level. Only strip
    // an actual superscript reference when comparing category names.
    if let Some(span) = cell
        .spans
        .last()
        .filter(|s| s.superscript && s.end as usize == text.len())
        && let Some((base, reference)) = text.split_at_checked(span.start as usize)
        && !reference.is_empty()
        && reference.bytes().all(|b| b.is_ascii_digit())
    {
        text = base;
    }
    text.trim()
}

// A rate in the name of an expense does not turn the expense into
// a rate. Test explicit units and the measure at the end of the name.
fn non_additive(label: &str) -> bool {
    let s = label.trim_end_matches(|c: char| !c.is_alphabetic());
    label.contains(['%', '‰'])
        || s.to_ascii_lowercase().ends_with("basis points")
        || s.split(|c: char| !c.is_alphabetic())
            .next_back()
            .is_some_and(|word| {
                [
                    "rate",
                    "rates",
                    "percentage",
                    "percentages",
                    "percent",
                    "ratio",
                    "ratios",
                    "yield",
                    "yields",
                ]
                .iter()
                .any(|s| word.eq_ignore_ascii_case(s))
            })
}

fn family(label: &str) -> Option<&str> {
    let s = label.trim_end_matches(':').trim().strip_prefix("total")?;
    if !s.is_empty() && !s.starts_with(char::is_whitespace) {
        return None;
    }
    Some(s.trim())
}

fn after_total(parent: &Row, terms: &[Row], target: &str, columns: &[Column]) -> bool {
    // A transition to a separate named family must be supported by
    // each term, or by a title explicitly naming the two siblings.
    let prev = stub(parent).to_ascii_lowercase();
    let Some(peer) = family(&prev) else {
        return false;
    };
    let has_name = |s: &str| {
        s.to_ascii_lowercase()
            .strip_suffix(target)
            .is_some_and(|p| p.is_empty() || p.ends_with(char::is_whitespace))
    };
    if target.is_empty() || peer.is_empty() || has_name(peer) || !has_name(stub(&terms[0])) {
        return false;
    }
    if terms.iter().all(|r| has_name(stub(r))) {
        return true;
    }
    if peer.len() > 100 || target.len() > 100 {
        return false;
    }
    let pair = format!("{peer} and {target}");
    columns.first().is_some_and(|c| {
        c.path.iter().any(|p| {
            p.len() <= 512
                && p.to_ascii_lowercase()
                    .strip_prefix(&pair)
                    .is_some_and(|s| s.is_empty() || s.starts_with(char::is_whitespace))
        })
    })
}

fn per_share(label: &str) -> bool {
    let label = label.to_ascii_lowercase();
    let mut words = label.split(|c: char| !c.is_alphabetic());
    words.any(|word| word == "per") && words.any(|word| matches!(word, "share" | "unit"))
}

/// Whether the label of a row or of its section has a property.
fn named(row: &Row, rows: &[Row], has: impl Fn(&str) -> bool) -> bool {
    let section = |stamp: &u32| rows.iter().find(|r| r.row == *stamp);
    let mut above = row.section_rows.iter().filter_map(section);
    has(stub(row)) || above.any(|r| has(stub(r)))
}

/// Whether the label of a row or of its section names the exception of its unit.
fn excepted(row: &Row, rows: &[Row]) -> bool {
    named(row, rows, |label| per_share(label) || non_additive(label))
}

/// Whether the rows down to a total can add up to it at all.
fn addable(rows: &[Row], first: usize, end: usize, columns: &[Column]) -> bool {
    let block = &rows[first..=end];
    if block.len() < 3 || !block.iter().all(|r| r.complete_figures) {
        return false;
    }
    let final_row = &rows[end];
    // Amounts and amounts per share do not add up.
    let apart = |r: &Row| named(r, rows, per_share);
    if block.iter().any(apart) && !block.iter().all(apart) {
        return false;
    }
    // A printed rate, including units in the shared title, or a change
    // of units in a row makes the full-width check unsafe.
    !(final_row
        .figures
        .iter()
        .any(|v| columns[v.col as usize].path.iter().any(|s| non_additive(s)))
        || block.iter().map(stub).any(|s| {
            non_additive(s)
                || s.split('(')
                    .skip(1)
                    .filter_map(|part| part.split_once(')'))
                    .any(|(part, _)| unit(part))
        }))
}

/// Whether the labels show that the rows after the last heading or total are all
/// that the total sums up.
fn checkable_scope(rows: &[Row], first: usize, end: usize, columns: &[Column]) -> bool {
    let final_row = &rows[end];
    let Some(parent) = first.checked_sub(1).map(|i| &rows[i]) else {
        return true;
    };
    if parent.role == Kind::Header {
        return true;
    }
    let total = stub(final_row).to_ascii_lowercase();
    let Some(target) = family(&total) else {
        return false;
    };
    if parent.role == Kind::Total {
        return after_total(parent, &rows[first..end], target, columns);
    }
    if parent.role != Kind::Section {
        return false;
    }
    let group = stub(parent)
        .trim_end_matches(':')
        .trim()
        .to_ascii_lowercase();
    if group.is_empty() || non_additive(&group) {
        return false;
    }
    if target.is_empty() {
        return first < 2
            || matches!(rows[first - 2].role, Kind::Header | Kind::Total)
            || (rows[first - 2].role == Kind::Section
                && (first == 2 || rows[first - 3].role == Kind::Header))
            || group.rsplit_once('(').is_some_and(|(name, scale)| {
                !name.trim().is_empty() && scale.strip_suffix(')').is_some_and(unit)
            });
    }
    // Preserve simple time panels. Names such as “Total other costs”
    // and “Costs” still identify the same local group.
    if group.len() == 4 && matches!(group.parse::<u16>(), Ok(1800..=2199)) {
        return true;
    }
    let group = group.strip_prefix("components of ").unwrap_or(&group);
    let agrees = |a: &str, b: &str| a == b || b.strip_suffix('s') == Some(a);
    let mut terms = target.split_whitespace();
    group
        .split_whitespace()
        .all(|part| terms.any(|term| agrees(part, term)))
}

/// Whether the numbers alone show that a total belongs to its rows: they add up in
/// two or more columns, and in each of them two rows or more are not zero.
fn proved(check: &Check, rows: &[Row]) -> bool {
    let Some((total, terms)) = rows.split_last() else {
        return false;
    };
    let summed = |i: usize| terms.iter().filter(|r| r.figures[i].cents != 0).count() >= 2;
    total.figures.len() >= 2
        && check.residuals.iter().all(|s| s == "0")
        && (0..total.figures.len()).all(summed)
}

fn check_block(rows: &[Row], columns: &[Column]) -> Option<Check> {
    let (total, terms) = rows.split_last()?;
    if terms.len() < 2 || rows.iter().any(|r| !r.complete_figures) {
        return None;
    }
    let result = &total.figures;
    // A shared units label is a reason to withhold arithmetic advice.
    if result.is_empty()
        || result
            .iter()
            .any(|v| columns[v.col as usize].header_cells.last() != Some(&v.header))
    {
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
    let owners = leaf_owners(columns);
    let aside: Vec<bool> = columns.iter().map(|c| aside(c, columns)).collect();
    let mut ambiguous = false;
    for r in rows
        .iter_mut()
        .filter(|r| matches!(r.role, Kind::Data | Kind::Total))
    {
        (r.figures, r.complete_figures) = values(&r.cells, r.label_col, &owners, &mut ambiguous);
        r.figures.retain(|f| !aside[f.col as usize]);
        // Project a period as a candidate row name without treating a
        // time series as evidence for a cross-footing suggestion.
        if r.label_col == Some(0) && r.cells[0].text.trim().bytes().all(|b| b.is_ascii_digit()) {
            r.complete_figures = false;
        }
    }
    if ambiguous {
        review.insert("ambiguous_amount".into());
    }
    // A total has the unit of its table, and so have the rows that add up to it.
    let mut open: Vec<bool> = rows
        .iter()
        .map(|r| {
            let printed = |f: &Figure| mixed(&columns[f.col as usize]);
            !excepted(r, rows) && r.figures.iter().any(printed)
        })
        .collect();
    let mut first = 0;
    for (i, row) in rows.iter().enumerate() {
        match row.role {
            Kind::Data => continue,
            Kind::Total => {
                let block = &rows[first..=i];
                // Without a name that ties the total to its rows, only a sum
                // that is right says that it is one.
                if addable(rows, first, i, columns)
                    && let Some(check) = check_block(block, columns)
                    && (checkable_scope(rows, first, i, columns) || proved(&check, block))
                {
                    if check.residuals.iter().any(|s| s != "0") {
                        review.insert("total_disagrees".into());
                    } else {
                        open[first..=i].fill(false);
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
    if open.contains(&true) {
        review.insert("mixed_units".into());
    }
    out
}

/// A narrow spacer after a numeric column sometimes carries only the
/// closing accounting parenthesis. Extend a leaf to this column solely
/// when every occupied slot completes an adjacent signed decimal and
/// all headings over the suffix also cover the number. Never move the punctuation.
pub(super) fn suffixes(rows: &[Row], columns: &[Column]) -> Vec<usize> {
    let owners = leaf_owners(columns);
    let mut eligible = vec![None; columns.len()];
    for row in rows {
        let label = label_end(&row.cells, row.label_col);
        let mut previous: Option<&Cell> = None;
        for c in &row.cells {
            if c.text.trim().is_empty() {
                continue;
            }
            let k = c.col as usize;
            // A spanning header covers both the suffix and its left neighbor.
            // The physical prefix check below verifies those shared headings.
            // A heading starting in the suffix slot still disqualifies it.
            if row.role != Kind::Header {
                for v in &mut eligible[k + 1..k + c.colspan as usize] {
                    *v = Some(false);
                }
            }
            let valid = c.text.trim() == ")"
                && plain(c)
                && c.colspan == 1
                && matches!(row.role, Kind::Data | Kind::Total)
                && previous.is_some_and(|a| {
                    let left = a.text.trim();
                    let owner = owners[a.col as usize];
                    owner.is_some()
                        && label.is_some_and(|end| end < a.col && owners[end as usize] != owner)
                        && a.col + a.colspan == c.col
                        && !crosses_heading(a, &owners)
                        && plain(a)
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
