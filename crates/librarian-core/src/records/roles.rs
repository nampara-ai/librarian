//! Row roles are suggestions. Keep every input row in the output, including
//! repeated headers, blank rows and lines that look like footnotes.
use super::{Cell, Row};
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Header,
    Section,
    Data,
    Total,
    Note,
    Blank,
    Unresolved,
}

fn written(row: &Row) -> impl Iterator<Item = &Cell> {
    row.cells.iter().filter(|c| !c.text.trim().is_empty())
}

fn number(s: &str) -> bool {
    s.bytes().any(|b| b.is_ascii_digit()) && !s.chars().any(char::is_alphabetic)
}

fn period(s: &str) -> bool {
    let s = s.trim();
    // Annotated years may carry a short footnote such as (a) or (2).
    // Keep the full printed string in the path.
    let s = s
        .strip_suffix(')')
        .and_then(|v| v.rsplit_once('('))
        .filter(|(year, note)| {
            year.trim_end().len() == 4
                && (1..=3).contains(&note.len())
                && note.bytes().all(|b| b.is_ascii_alphanumeric())
        })
        .map_or(s, |(year, _)| year.trim_end());
    s.len() <= 64
        && (s.len() == 4 || s.contains([' ', '/', '-']) || s.starts_with("FY"))
        && s.split(|c: char| !c.is_ascii_digit())
            .any(|part| part.len() == 4 && matches!(part.parse::<u16>(), Ok(1800..=2199)))
        && !s.contains(['$', '£', '€', '%', '(', ')'])
}

fn title(s: &str) -> bool {
    let word = s
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches([':', '.', '*']);
    ["total", "totals", "subtotal", "subtotals"]
        .iter()
        .any(|x| word.eq_ignore_ascii_case(x))
        || s.get(..11)
            .is_some_and(|p| p.eq_ignore_ascii_case("grand total"))
}

fn looks_like_body(row: &Row) -> bool {
    let mut values = written(row);
    let Some(first) = values.next() else {
        return false;
    };
    !first.header && values.any(|c| number(c.text.trim()))
}

// Some year spanners have a final row of measures below them. Require
// repeated, named leaves in the same relative positions. A first data
// row containing prices, dashes or an empty group is never enough.
fn repeated_measures(periods: &Row, lower: &Row) -> bool {
    let mut groups = 0;
    let mut reference = None;
    let mut leaves = written(lower).peekable();
    for p in written(periods).filter(|c| period(&c.text)) {
        if p.colspan < 2 || p.rowspan != 1 {
            return false;
        }
        while leaves.peek().is_some_and(|l| l.col < p.col) {
            if groups != 0 {
                return false;
            }
            leaves.next();
        }
        let end = p.col + p.colspan;
        let mut shape = vec![];
        while let Some(l) = leaves.next_if(|l| l.col < end) {
            let t = l.text.trim();
            if l.col + l.colspan > end
                || l.rowspan != 1
                || t.len() > 128
                || t.chars().any(char::is_numeric)
                || !t.chars().any(char::is_alphabetic)
            {
                return false;
            }
            shape.push((l.col - p.col, l.colspan, t));
        }
        if shape.len() < 2 || !shape.iter().any(|v| v.2 != shape[0].2) {
            return false;
        }
        if *reference.get_or_insert_with(|| shape.clone()) != shape {
            return false;
        }
        groups += 1;
    }
    groups >= 2 && leaves.next().is_none()
}

// A right-aligned block above the periods may be the first line of a
// stacked heading. Require a separately supported sequence of printed
// periods below it and numeric body rows below those. Do not interpret
// a title over the stub as part of such a stack.
fn stacked_periods(rows: &[Row]) -> Option<usize> {
    let first = written(rows.first()?).next()?;
    if first.col == 0 {
        return None;
    }
    let mut prior_text = false;
    for (i, row) in rows.iter().take(8).enumerate() {
        let cells = written(row).collect::<Vec<_>>();
        if cells.is_empty() {
            continue;
        }
        if cells
            .iter()
            .any(|c| number(c.text.trim()) && !period(&c.text))
        {
            return None;
        }
        let periods = cells
            .iter()
            .filter(|c| period(&c.text))
            .map(|c| c.text.trim())
            .collect::<BTreeSet<_>>();
        if periods.len() >= 2 && prior_text {
            return Some(i + 1);
        }
        if cells[0].col == 0
            || cells.iter().any(|c| {
                !c.text.chars().any(char::is_alphabetic) || c.text.trim_end().ends_with(':')
            })
        {
            return None;
        }
        prior_text = true;
    }
    None
}

// The ordinary financial case has dates or measures above repeated numeric
// rows. A lone label above a group of blank columns can also be a section.
// Leave it in the body unless a lower header supplies the missing evidence.
fn header(rows: &[Row]) -> (usize, &'static str) {
    let mut marked = 0;
    for (i, row) in rows.iter().enumerate() {
        if written(row).any(|c| !c.header) {
            break;
        }
        if written(row).next().is_some() {
            marked = i + 1;
        }
    }
    let mut candidate = marked;
    for (i, row) in rows.iter().enumerate().skip(marked).take(8) {
        let values: Vec<_> = written(row).collect();
        let Some(first) = values.first() else {
            continue;
        };
        let dates = values.iter().filter(|c| period(c.text.trim())).count();
        let labelled = values
            .iter()
            .any(|c| c.text.chars().any(char::is_alphabetic));
        if values.iter().any(|c| number(&c.text) && !period(&c.text))
            || title(first.text.trim())
            || first.text.trim_end().ends_with(':')
        {
            break;
        }
        if values.len() == 1 {
            if candidate > 0 || first.col == 0 || first.colspan < 2 {
                break;
            }
            continue;
        }
        // Permit an extra level below a grouped heading. An arbitrary series
        // of all-text rows provides too little evidence to name columns.
        let more = dates >= 2 || (dates == 1 && first.col > 0);
        // A data row can coincidentally contain year-sized amounts
        // immediately after an explicit header. A below-header extension
        // needs a parent span or a repeated geometric group in that case.
        if candidate > 0
            && (!more
                || (candidate == marked
                    && first.col == 0
                    && repeated_groups(&rows[candidate - 1..], row.cells.len() as u32).is_none()))
            && !rows[candidate - 1]
                .cells
                .iter()
                .any(|c| c.colspan > 1 && !c.text.trim().is_empty())
        {
            break;
        }
        if !more && (!labelled || candidate > 0 && i > 2) {
            break;
        }
        if !more
            && values
                .iter()
                .any(|c| c.text.chars().any(|v| v.is_ascii_digit()) && !c.header)
            && !values
                .iter()
                .any(|c| c.text.chars().all(char::is_alphabetic))
        {
            break;
        }
        candidate = i + 1;
        if more {
            if let Some(next) = rows.get(candidate)
                && repeated_measures(row, next)
            {
                candidate += 1;
            }
            break;
        }
    }
    if marked == 0
        && candidate == 0
        && let Some(end) = stacked_periods(rows)
    {
        candidate = end;
    }
    if candidate > marked
        && rows[candidate..]
            .iter()
            .take(16)
            .filter(|r| looks_like_body(r))
            .take(2)
            .count()
            == 2
    {
        (candidate, "inferred")
    } else if marked > 0 {
        (marked, "layout")
    } else {
        (0, "unknown")
    }
}

fn classify(row: &Row, width: u32) -> Kind {
    let mut items = written(row);
    let Some(first) = items.next() else {
        return Kind::Blank;
    };
    let label = first.text.trim();
    if items.next().is_none() {
        if ["note:", "notes:", "source:", "sources:"].iter().any(|p| {
            label
                .get(..p.len())
                .is_some_and(|s| s.eq_ignore_ascii_case(p))
        }) {
            return Kind::Note;
        }
        if first.col == 0
            && width > 1
            && label.chars().any(char::is_alphabetic)
            && (label.ends_with(':')
                || first.colspan == width
                || first
                    .spans
                    .iter()
                    .any(|s| s.bold && s.start == 0 && s.end as usize == first.text.len()))
        {
            return Kind::Section;
        }
        return Kind::Unresolved;
    }
    if first.col == 0 && title(label) {
        return Kind::Total;
    }
    if written(row).all(|c| c.header) {
        return Kind::Unresolved;
    }
    Kind::Data
}

pub(super) fn interpret(
    rows: &mut [Row],
    width: u32,
    review: &mut BTreeSet<String>,
) -> (u32, &'static str) {
    let (depth, source) = header(rows);
    match source {
        "inferred" => {
            review.insert("inferred_headers".into());
        }
        "unknown" => {
            review.insert("unknown_headers".into());
        }
        _ => {}
    }
    let mut section = None;
    for (i, r) in rows.iter_mut().enumerate() {
        r.role = if i < depth {
            Kind::Header
        } else {
            classify(r, width)
        };
        match r.role {
            Kind::Section => section = Some(r.row),
            Kind::Note | Kind::Blank => section = None,
            Kind::Unresolved => {
                section = None;
                review.insert("unresolved_row".into());
            }
            Kind::Data | Kind::Total => {
                r.label_col = r
                    .cells
                    .iter()
                    .find(|c| !c.text.trim().is_empty())
                    .filter(|c| c.col == 0 && c.text.chars().any(char::is_alphabetic))
                    .map(|c| c.col);
                r.section_rows.extend(section);
                if r.role == Kind::Total {
                    section = None;
                }
            }
            Kind::Header => {}
        }
    }
    (depth as u32, source)
}

/// Recover a missing spanner when independent groups repeat exactly the
/// same ordered, distinct leaves. Each group needs one spatially supported
/// parent, including the last group. Leave the actual spans unchanged.
pub(super) fn repeated_groups(rows: &[Row], width: u32) -> Option<Vec<(u32, u32)>> {
    let [upper, lower, ..] = rows else {
        return None;
    };
    let parents: Vec<_> = written(upper).collect();
    let leaves = &lower.cells;
    if parents.len() < 2
        || leaves.len() != width as usize
        || parents
            .iter()
            .any(|c| c.colspan != 1 || c.rowspan != 1 || c.bbox.w <= 0.)
        || upper.cells.iter().any(|c| c.rowspan != 1 || c.colspan != 1)
        || leaves.iter().any(|c| c.colspan != 1 || c.rowspan != 1)
    {
        return None;
    }
    let end = leaves.last()?.text.trim();
    let prev = leaves[..leaves.len() - 1]
        .iter()
        .rposition(|c| c.text.trim() == end)?;
    let step = leaves.len() - 1 - prev;
    if step < 2 {
        return None;
    }
    let skip = leaves.len().checked_sub(step.checked_mul(parents.len())?)?;
    let sample = &leaves[skip..skip + step];
    let names: BTreeSet<_> = sample.iter().map(|c| c.text.trim()).collect();
    if names.len() != step || names.contains("") {
        return None;
    }
    let mut ranges = Vec::new();
    for (p, group) in parents.iter().zip(leaves[skip..].chunks_exact(step)) {
        let left = group.first()?;
        let right = group.last()?;
        if p.col < left.col
            || p.col > right.col
            || p.bbox.cx() <= left.bbox.cx()
            || p.bbox.cx() >= right.bbox.cx()
            || !group
                .iter()
                .zip(sample)
                .all(|(c, s)| c.bbox.w > 0. && c.text.trim() == s.text.trim())
            || group
                .windows(2)
                .any(|cs| cs[0].bbox.cx() >= cs[1].bbox.cx())
        {
            return None;
        }
        ranges.push((left.col, right.col + 1));
    }
    Some(ranges)
}
