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

/// Does a heading line leave columns without a name while one of its names
/// stands over several columns, or not over the name of its own column?
pub(super) fn unclear_span(headers: &[Row]) -> bool {
    let upper = headers.len().saturating_sub(1);
    headers[..upper].iter().enumerate().any(|(at, row)| {
        let blank = |c: &Cell| c.col > 0 && c.text.trim().is_empty();
        let mut names = written(row)
            .filter(|c| c.col > 0 && c.bbox.w > 0. && !c.text.trim_start().starts_with('('));
        let off = |c: &Cell| {
            let below = headers[at + 1..].iter().flat_map(written);
            let own = below.filter(|b| b.col == c.col && b.colspan == 1).last();
            own.is_some_and(|b| {
                let room = 0.25 * b.bbox.h;
                let x = c.bbox.cx();
                x < b.bbox.x - room || x > b.bbox.right() + room
            })
        };
        row.cells.iter().any(blank) && names.any(|c| c.colspan > 1 || off(c))
    })
}

fn number(s: &str) -> bool {
    s.bytes().any(|b| b.is_ascii_digit()) && !s.chars().any(char::is_alphabetic)
}

fn year_note(s: &str) -> Option<(&str, &str)> {
    s.strip_suffix(')')
        .and_then(|v| v.rsplit_once('('))
        .filter(|(year, note)| {
            year.trim_end().len() == 4
                && (1..=3).contains(&note.len())
                && note.bytes().all(|b| b.is_ascii_alphanumeric())
        })
        .map(|(year, note)| (year.trim_end(), note))
}

fn has_year(s: &str) -> bool {
    s.split(|c: char| !c.is_ascii_digit())
        .any(|part| part.len() == 4 && matches!(part.parse::<u16>(), Ok(1800..=2199)))
}

pub(super) fn period(s: &str) -> bool {
    let s = s.trim();
    // Annotated years may carry a short footnote such as (a) or (2).
    // Keep the full printed string in the path.
    let s = year_note(s).map_or(s, |(year, _)| year);
    s.len() <= 64
        && !s.starts_with(['-', '−', '+'])
        && (s.len() == 4 || s.contains([' ', '/', '-']) || s.starts_with("FY"))
        && has_year(s)
        && !s.contains(['$', '£', '€', '¥', '%', '(', ')'])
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

fn is_label(c: &Cell) -> bool {
    c.col == 0 && c.text.chars().any(char::is_alphabetic)
}

fn looks_like_body(row: &Row) -> bool {
    let mut values = written(row);
    let Some(first) = values.next() else {
        return false;
    };
    !first.header && is_label(first) && values.any(|c| number(c.text.trim()))
}

// Some year spanners have a final row of measures below them. Require
// repeated, named leaves in the same relative positions. A first data
// row containing prices, dashes or an empty group is never enough.
fn repeated_measures(periods: &Row, lower: &Row) -> bool {
    let named = |c: &Cell| {
        let t = c.text.trim();
        c.rowspan == 1
            && t.len() <= 128
            && !t.chars().any(char::is_numeric)
            && t.chars().any(char::is_alphabetic)
    };
    let mut groups = 0;
    let mut reference = None;
    let mut leaves = written(lower).peekable();
    for p in written(periods).filter(|c| period(&c.text)) {
        if p.colspan < 2 || p.rowspan != 1 {
            return false;
        }
        while let Some(l) = leaves.next_if(|l| l.col < p.col) {
            if groups != 0 || l.col != 0 || l.col + l.colspan > p.col || !named(l) {
                return false;
            }
        }
        let end = p.col + p.colspan;
        let mut shape = vec![];
        while let Some(l) = leaves.next_if(|l| l.col < end) {
            if l.col + l.colspan > end || !named(l) {
                return false;
            }
            shape.push((l.col - p.col, l.colspan, l.text.trim()));
        }
        if shape.len() < 2 || !shape.iter().any(|v| v.2 != shape[0].2) {
            return false;
        }
        let group = (p.colspan, shape);
        if *reference.get_or_insert_with(|| group.clone()) != group {
            return false;
        }
        groups += 1;
    }
    groups >= 2 && leaves.next().is_none()
}

// Two distinct years with printed letter notes are independent evidence
// under a sparse, right-aligned heading. Bare figures, numeric parentheses
// and a second note on the same year do not establish a period row.
fn annotated_period_row(cells: &[&Cell]) -> bool {
    let Some((stub, values)) = cells.split_first() else {
        return false;
    };
    if !is_label(stub) || stub.text.chars().any(char::is_numeric) || values.len() < 2 {
        return false;
    }
    let mut first = None;
    let mut distinct = false;
    for cell in values {
        let Some((year, note)) = year_note(cell.text.trim()) else {
            return false;
        };
        if note.len() != 1 || !note.as_bytes()[0].is_ascii_alphabetic() || !period(year) {
            return false;
        }
        distinct |= year != *first.get_or_insert(year);
    }
    distinct
}

// A right-aligned block above the periods may be the first line of a
// stacked heading. Require a separately supported sequence of printed
// periods below it and numeric body rows below those. Do not interpret
// a title over the stub as part of such a stack.
fn stacked_periods(rows: &[Row], width: u32) -> Option<usize> {
    let mut prior_text = false;
    for (i, row) in rows.iter().take(8).enumerate() {
        let cells = written(row).collect::<Vec<_>>();
        if cells.is_empty() {
            continue;
        }
        if title(cells[0].text.trim())
            || cells[0].text.trim_end().ends_with(':')
            || cells
                .iter()
                .any(|c| !period(&c.text) && !c.text.chars().any(char::is_alphabetic))
        {
            return None;
        }
        let mut periods = cells
            .iter()
            .filter(|c| period(&c.text))
            .map(|c| c.text.trim());
        if prior_text
            && let Some(first) = periods.next()
            && periods.any(|p| p != first)
            && (supported_periods(rows, i, width) || annotated_period_row(&cells))
        {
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

// A merged stub elsewhere in the preceding row is no evidence that
// year-sized amounts are dates. For a body-shaped row, require either
// an intact repeated group or an actual parent over each proposed period.
fn supported_periods(rows: &[Row], i: usize, width: u32) -> bool {
    if i == 0 || written(&rows[i]).next().is_none_or(|c| c.col > 0) {
        return true;
    }
    let above = &rows[i - 1..];
    if repeated_groups(above, width).is_some() {
        return true;
    }
    let parents = &above[0].cells;
    written(&rows[i])
        .filter(|c| c.col > 0 && period(&c.text))
        .all(|c| {
            let end = parents.partition_point(|p| p.col <= c.col);
            parents[..end].last().is_some_and(|p| {
                p.colspan > 1 && !p.text.trim().is_empty() && p.col + p.colspan >= c.col + c.colspan
            })
        })
}

// The ordinary financial case has dates or measures above repeated numeric
// rows. A lone label above a group of blank columns can also be a section.
// Leave it in the body unless a lower header supplies the missing evidence.
fn header(rows: &[Row], width: u32) -> (usize, &'static str) {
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
        // Below explicit periods, only a supported row of repeated measures
        // may extend the header. A label followed by placeholders is data.
        if candidate == marked
            && marked > 0
            && written(&rows[marked - 1])
                .filter(|c| period(&c.text))
                .nth(1)
                .is_some()
        {
            break;
        }
        let values: Vec<_> = written(row).collect();
        let Some(first) = values.first() else {
            continue;
        };
        let dates = values.iter().filter(|c| period(c.text.trim())).count();
        let labelled = values
            .iter()
            .any(|c| c.text.chars().any(char::is_alphabetic));
        if values.iter().any(|c| {
            (number(&c.text) && !period(&c.text))
                || matches!(c.text.trim(), "-" | "−" | "–" | "—" | "(" | ")")
        }) || title(first.text.trim())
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
        // below an explicit or inferred header. A below-header extension
        // needs a parent span or a repeated geometric group in that case.
        if candidate > 0
            && ((!more && !written(&rows[candidate - 1]).any(|c| c.colspan > 1))
                || (more && !supported_periods(rows, i, width)))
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
            break;
        }
    }
    // A stack can outlast the ordinary scan. Extend a partial header only
    // when the same named leaves repeat below the printed periods.
    let end = candidate.max(stacked_periods(rows, width).unwrap_or(0));
    if end > 0
        && let Some(next) = rows.get(end)
        && repeated_measures(&rows[end - 1], next)
    {
        candidate = end + 1;
    } else if candidate == 0 {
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

pub(super) fn calendar_year(row: &Row) -> Option<u16> {
    let cell = row.cells.first()?;
    let value = cell.text.trim();
    if cell.col != 0
        || cell.colspan != 1
        || cell.rowspan != 1
        || value.len() != 4
        || !value.bytes().all(|b| b.is_ascii_digit())
        || cell.spans.iter().any(|v| v.superscript || v.strikeout)
        || row
            .cells
            .iter()
            .skip(1)
            .filter(|v| number(&v.text))
            .take(2)
            .count()
            < 2
    {
        return None;
    }
    value.parse().ok().filter(|v| (1800..=2199).contains(v))
}

// A numeric first field may be a measured quantity. Only promote a
// calendar series under an explicit year heading or a recurring sequence
// that restarts under separate labels. Continuations are checked after linking.
fn calendar_labels(rows: &[Row], depth: usize, width: u32) -> Vec<bool> {
    let mut labels = vec![false; rows.len()];
    if depth == 0 {
        return labels;
    }
    let stub = rows[..depth]
        .iter()
        .rev()
        .filter_map(|row| row.cells.first())
        .find(|c| c.col == 0 && !c.text.trim().is_empty())
        .map(|c| c.text.trim());
    let explicit = stub.is_some_and(|s| s.eq_ignore_ascii_case("year"));
    if !explicit
        && stub
            .is_some_and(|s| !s.eq_ignore_ascii_case("item") && !s.eq_ignore_ascii_case("period"))
    {
        return labels;
    }
    let years = rows[depth..].iter().map(calendar_year).collect::<Vec<_>>();
    let pairs = years.windows(2).enumerate().filter_map(|(i, p)| {
        let (a, b) = (p[0]?, p[1]?);
        (a.abs_diff(b) == 1).then_some((i + depth, a, b))
    });
    if explicit {
        for (i, _, _) in pairs {
            labels[i] = true;
            labels[i + 1] = true
        }
    } else {
        let mut candidates = std::collections::BTreeMap::new();
        for (i, a, b) in pairs {
            if i <= depth {
                continue;
            }
            let caption = &rows[i - 1];
            if written(caption).count() != 1
                || !written(caption).any(is_label)
                || matches!(classify(caption, width), Kind::Note)
            {
                continue;
            }
            // Starts after a caption are disjoint. Count the complete
            // monotone run and require its endpoints to repeat together.
            let step = i32::from(b) - i32::from(a);
            let mut last = b;
            let mut end = i + 2;
            while let Some(&Some(next)) = years.get(end - depth) {
                if i32::from(next) - i32::from(last) != step {
                    break;
                }
                last = next;
                end += 1;
            }
            if let Some(first) = candidates.insert((a, last), i..end) {
                labels[first].fill(true);
                labels[i..end].fill(true);
            }
        }
    }
    labels
}

// A section label may occupy several physical rows of the stub, e.g.
// a bold series name followed by an italic parenthesized measurement.
// Keep each row and any printed footnote. No text is copied into a cell.
fn measurement_label(rows: &[Row]) -> bool {
    let mut label = String::new();
    let mut unit = String::new();
    let mut ended = false;
    for (idx, r) in rows.iter().enumerate() {
        let mut cells = written(r);
        let Some(c) = cells.next() else { return false };
        if c.col != 0
            || c.rowspan != 1
            || c.colspan != 1
            || c.header
            || cells.next().is_some()
            || c.text.len() > 256
            || c.spans.len() > 32
        {
            return false;
        }
        let mut consumed = 0;
        for s in &c.spans {
            let (a, b) = (s.start as usize, s.end as usize);
            if s.strikeout || a < consumed || !c.text[consumed..a].trim().is_empty() {
                return false;
            }
            let piece = &c.text[a..b];
            consumed = b;
            if s.superscript {
                if ended
                    || !unit.ends_with(')')
                    || piece.len() > 3
                    || !piece.bytes().all(|b| b.is_ascii_digit())
                {
                    return false;
                }
                ended = true;
            } else if ended {
                return false;
            } else if s.bold && !s.italic && unit.is_empty() && idx == 0 {
                label.push_str(piece.trim());
            } else if s.italic && !s.bold && !label.is_empty() {
                unit.push_str(piece.trim());
            } else {
                return false;
            }
        }
        if consumed == 0 || !c.text[consumed..].trim().is_empty() {
            return false;
        }
    }
    label.chars().any(char::is_alphabetic)
        && !label.contains(['(', ')', ':'])
        && unit
            .strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .is_some_and(|s| !s.contains(['(', ')']) && s.chars().any(char::is_alphanumeric))
}

fn measurement_sections(rows: &mut [Row], depth: usize, periods: &[bool]) -> bool {
    if !rows[..depth]
        .iter()
        .rev()
        .filter_map(|r| r.cells.first())
        .find(|c| c.col == 0 && !c.text.trim().is_empty())
        .is_some_and(|c| c.text.trim().eq_ignore_ascii_case("year"))
    {
        return false;
    }
    let mut changed = false;
    let mut i = depth;
    while i < rows.len() {
        if !periods[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i < rows.len() && periods[i] {
            i += 1;
        }
        let mut title = start;
        while title > depth
            && start - title < 4
            && matches!(rows[title - 1].role, Kind::Section | Kind::Unresolved)
        {
            title -= 1;
        }
        if title == start
            || i - start < 2
            || (title > depth && !periods[title - 1])
            || !rows[start..i].iter().all(|r| {
                r.role == Kind::Data && r.label_col == Some(0) && r.section_rows.is_empty()
            })
            || !measurement_label(&rows[title..start])
        {
            continue;
        }
        let mut years = rows[start..i].iter().map(calendar_year);
        let Some(Some(first)) = years.next() else {
            continue;
        };
        let Some(Some(second)) = years.next() else {
            continue;
        };
        let step = i32::from(second) - i32::from(first);
        let mut prev = i32::from(second);
        if step.abs() != 1
            || !years.all(|y| {
                prev += step;
                y.map(i32::from) == Some(prev)
            })
        {
            continue;
        }
        for row in &mut rows[title..start] {
            row.role = Kind::Section;
        }
        for row in &mut rows[start..i] {
            row.section_rows.extend(title as u32..start as u32);
        }
        changed = true;
    }
    changed
}

// A label alone on its row without bold type or a colon. It heads a section
// when the next printed row is a row of data with a name of its own. A name
// that begins in lower case, or a label that stops in the middle, is one
// label printed on two lines.
fn plain_sections(rows: &[Row], width: u32) -> BTreeSet<usize> {
    let mut found = BTreeSet::new();
    let mut above: Option<usize> = None;
    for (i, row) in rows.iter().enumerate() {
        match classify(row, width) {
            Kind::Blank => continue,
            Kind::Unresolved if written(row).count() == 1 => {
                above = written(row)
                    .next()
                    .filter(|c| is_label(c) && ends(c))
                    .map(|_| i);
                continue;
            }
            Kind::Data
                if written(row).next().is_some_and(|c| {
                    is_label(c) && !c.text.trim().starts_with(char::is_lowercase)
                }) && written(row).any(|c| c.col > 0 && number(&c.text)) =>
            {
                found.extend(above);
            }
            _ => {}
        }
        above = None;
    }
    found
}

fn ends(label: &Cell) -> bool {
    let text = label.text.trim();
    let open = |a, b| text.matches(a).count() > text.matches(b).count();
    !title(text)
        && !text.ends_with([',', ';', '-', '–', '—', '&', '/'])
        && !open('(', ')')
        && !open('[', ']')
}

// A repeated date in the stub can name an entire panel, including
// subgroups with their own subtotal. Require the same kind of date,
// successive years and independent repeated measures in each panel.
// Never infer a date from an amount or cross a gap in the table.
fn panel_date(row: &Row) -> Option<(&str, i32)> {
    if !matches!(row.role, Kind::Section | Kind::Unresolved) {
        return None;
    }
    let mut items = written(row);
    let c = items.next()?;
    if items.next().is_some()
        || c.col != 0
        || c.rowspan != 1
        || c.spans.iter().any(|s| s.strikeout || s.superscript)
        || !c
            .spans
            .iter()
            .any(|s| (s.bold || s.italic) && s.start == 0 && s.end as usize == c.text.len())
    {
        return None;
    }
    let text = c.text.trim();
    let (prefix, year) = text.rsplit_once(' ').unwrap_or(("", text));
    if year.len() != 4 || !year.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let y = year
        .parse::<i32>()
        .ok()
        .filter(|y| (1800..=2199).contains(y))?;
    if !prefix.is_empty() {
        let (month, day) = prefix.strip_suffix(',')?.split_once(' ')?;
        let days = match month {
            "January" | "March" | "May" | "July" | "August" | "October" | "December" => 31,
            "April" | "June" | "September" | "November" => 30,
            // February 29 cannot recur in consecutive years.
            "February" => 28,
            _ => return None,
        };
        if day.len() > 2
            || !day.bytes().all(|b| b.is_ascii_digit())
            || !matches!(day.parse::<usize>(),Ok(d) if d>0 && d<=days)
        {
            return None;
        }
    }
    Some((prefix, y))
}

// A later panel sometimes prints only the first item again. Accept it
// only when every date repeats a standalone caption and every data row
// is an exact prefix of the first list. No note, subtotal or trailing
// series can be absorbed by this exception.
fn captioned_panels(rows: &[Row], starts: &[usize]) -> bool {
    let [first, next, ..] = starts else {
        return false;
    };
    let Some((heading, reference)) = rows[first + 1..*next].split_first() else {
        return false;
    };
    if heading.role != Kind::Section || written(heading).count() != 1 || reference.len() < 2 {
        return false;
    }
    let Some(name) = written(heading).next().map(|c| c.text.trim()) else {
        return false;
    };
    if !name.ends_with(':') || name.len() < 3 {
        return false;
    }
    starts.windows(2).all(|w| {
        let Some((h, part)) = rows[w[0] + 1..w[1]].split_first() else {
            return false;
        };
        h.role == Kind::Section
            && written(h).count() == 1
            && written(h)
                .next()
                .is_some_and(|c| c.col == 0 && c.text.trim() == name)
            && !part.is_empty()
            && part.len() <= reference.len()
            && part.iter().zip(reference).all(|(r, other)| {
                r.role == Kind::Data
                    && r.label_col == Some(0)
                    && r.cells
                        .first()
                        .is_some_and(|c| other.cells.first().is_some_and(|x| x.text == c.text))
                    && written(r).skip(1).any(|c| number(&c.text))
            })
    })
}

fn date_panels(rows: &[Row], depth: usize) -> Option<Vec<usize>> {
    if depth == 0
        || depth >= rows.len()
        || rows[..depth]
            .iter()
            .flat_map(written)
            .any(|c| has_year(&c.text))
    {
        return None;
    }
    let (kind, mut year) = panel_date(&rows[depth])?;
    let mut step = None;
    let mut starts = vec![depth];
    for (i, r) in rows.iter().enumerate().skip(depth + 1) {
        if let Some((other, y)) = panel_date(r) {
            let diff = y - year;
            if kind != other || diff.abs() != 1 || *step.get_or_insert(diff) != diff {
                return None;
            }
            year = y;
            starts.push(i);
        } else {
            let unstable = match r.role {
                // A qualified or restated year also ends the previous panel,
                // even when it is ineligible to begin a new one.
                Kind::Section => written(r).any(|c| has_year(&c.text)),
                Kind::Data | Kind::Total => r.label_col != Some(0),
                _ => true,
            };
            if unstable {
                return None;
            }
        }
    }
    if starts.len() < 2 {
        return None;
    }
    starts.push(rows.len());
    if captioned_panels(rows, &starts) {
        return Some(starts);
    }

    // A terminal row in common prevents the last year absorbing a
    // trailing series. Subtotals still close their own inner section.
    let mut common: Option<BTreeSet<&str>> = None;
    let mut last = None;
    for p in starts.windows(2) {
        let part = &rows[p[0] + 1..p[1]];
        let end = part.last()?;
        if !matches!(end.role, Kind::Data | Kind::Total) {
            return None;
        }
        let key = (end.role, end.cells.first()?.text.trim());
        if *last.get_or_insert(key) != key {
            return None;
        }
        let labels = part
            .iter()
            .filter(|r| r.role == Kind::Data && written(r).skip(1).any(|c| number(&c.text)))
            .filter_map(|r| r.cells.first().map(|c| c.text.trim()))
            .collect::<BTreeSet<_>>();
        let shared = match common {
            None => labels,
            Some(previous) => labels
                .into_iter()
                .filter(|s| previous.contains(s))
                .collect(),
        };
        if shared.len() < 2 {
            return None;
        }
        common = Some(shared);
    }
    Some(starts)
}

fn panel_sections(rows: &mut [Row], depth: usize) -> bool {
    let Some(starts) = date_panels(rows, depth) else {
        return false;
    };
    let mut changed = false;
    for p in starts.windows(2) {
        let stamp = rows[p[0]].row;
        for r in &mut rows[p[0] + 1..p[1]] {
            if matches!(r.role, Kind::Data | Kind::Total) && !r.section_rows.contains(&stamp) {
                r.section_rows.insert(0, stamp);
                changed = true;
            }
        }
        changed |= rows[p[0]].role != Kind::Section;
        rows[p[0]].role = Kind::Section;
    }
    changed
}

pub(super) fn interpret(
    rows: &mut [Row],
    width: u32,
    review: &mut BTreeSet<String>,
) -> (u32, &'static str) {
    let (depth, source) = header(rows, width);
    match source {
        "inferred" => {
            review.insert("inferred_headers".into());
        }
        "unknown" => {
            review.insert("unknown_headers".into());
        }
        _ => {}
    }
    let periods = calendar_labels(rows, depth, width);
    let sections = plain_sections(&rows[depth..], width);
    if !sections.is_empty() {
        review.insert("inferred_section".into());
    }
    let mut section = None;
    for (i, r) in rows.iter_mut().enumerate() {
        r.role = if i < depth {
            Kind::Header
        } else if sections.contains(&(i - depth)) {
            Kind::Section
        } else {
            classify(r, width)
        };
        match r.role {
            Kind::Section => section = Some(r.row),
            Kind::Note | Kind::Blank => section = None,
            Kind::Unresolved => section = None,
            Kind::Data | Kind::Total => {
                r.label_col = r.cells.first().filter(|c| is_label(c)).map(|c| c.col);
                if periods[i] {
                    r.label_col = Some(0);
                    review.insert("inferred_period_label".into());
                }
                if r.label_col.is_none() && written(r).any(|c| number(&c.text)) {
                    review.insert("unresolved_row".into());
                }
                r.section_rows.extend(section);
                if r.role == Kind::Total {
                    section = None;
                }
            }
            Kind::Header => {}
        }
    }
    let measured = measurement_sections(rows, depth, &periods);
    if panel_sections(rows, depth) || measured {
        review.insert("inferred_period_section".into());
    }
    if rows.iter().any(|r| r.role == Kind::Unresolved) {
        review.insert("unresolved_row".into());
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
            // A name over one leaf is the first line of that leaf's name.
            || (p.bbox.cx() - (left.bbox.cx() + right.bbox.cx()) / 2.0).abs()
                > 0.25 * (right.bbox.cx() - left.bbox.cx()) / (step - 1) as f32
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
