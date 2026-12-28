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
        || (word.eq_ignore_ascii_case("grand")
            && s.split_whitespace().nth(1).is_some_and(|v| {
                v.trim_end_matches([':', '.', '*'])
                    .eq_ignore_ascii_case("total")
            }))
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
                || period(t)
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

// A rectangular export can repeat each parent in every physical column.
// Admit the next row only with an explicit period stub and a complete,
// repeated sequence. Preserve every independent printed parent address.
fn tiled_periods(top: &Row, lower: &Row) -> bool {
    let ([_, parents @ ..], [stub, leaves @ ..]) = (&top.cells[..], &lower.cells[..]) else {
        return false;
    };
    if parents.len() != leaves.len()
        || parents.len() < 4
        || !descriptor(stub.text.trim())
        || top
            .cells
            .iter()
            .chain(&lower.cells)
            .enumerate()
            .any(|(i, c)| c.rowspan != 1 || c.colspan != 1 || c.col as usize != i % top.cells.len())
    {
        return false;
    }
    let name = parents[0].text.trim();
    let Some(n) = parents.iter().position(|p| p.text.trim() != name) else {
        return false;
    };
    if n < 2 || !parents.len().is_multiple_of(n) {
        return false;
    }
    let cycle = &leaves[..n];
    let mut periods = BTreeSet::new();
    if !cycle.iter().all(|c| {
        let s = c.text.trim();
        period(s) && periods.insert(s)
    }) {
        return false;
    }
    let mut titles = BTreeSet::new();
    parents
        .chunks_exact(n)
        .zip(leaves.chunks_exact(n))
        .all(|(block, dates)| {
            let title = block[0].text.trim();
            title.chars().any(char::is_alphabetic)
                && titles.insert(title)
                && block.iter().all(|c| c.text.trim() == title)
                && dates
                    .iter()
                    .zip(cycle)
                    .all(|(c, expected)| c.text.trim() == expected.text.trim())
        })
}

// The ordinary financial case has dates or measures above repeated numeric
// rows. A lone label above a group of blank columns can also be a section.
// Leave it in the body unless a lower header supplies the missing evidence.
fn initial_header(rows: &[Row]) -> (usize, &'static str) {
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
                    && !tiled_periods(&rows[candidate - 1], row)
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

// Some publishers put the scale above the dateline in the stub, or below
// several subcolumns in a single spanning cell. Preserve it in printed order.
pub(super) fn scale(text: &str) -> bool {
    text.len() <= 180
        && text.split(|c: char| !c.is_alphabetic()).any(|w| {
            [
                "thousand",
                "thousands",
                "million",
                "millions",
                "billion",
                "billions",
                "trillion",
                "trillions",
            ]
            .iter()
            .any(|u| w.eq_ignore_ascii_case(u))
        })
}

fn descriptor(text: &str) -> bool {
    text.len() <= 160
        && (scale(text)
            || text.split(|c: char| !c.is_alphabetic()).any(|w| {
                [
                    "year", "years", "ended", "ending", "fiscal", "quarter", "months", "period",
                ]
                .iter()
                .any(|u| w.eq_ignore_ascii_case(u))
                    || super::calendar::english_month(w)
            }))
}

fn annotation(c: &Cell) -> bool {
    let s = c.text.trim();
    c.col > 0
        && c.rowspan == 1
        && s.len() <= 180
        && s.starts_with('(')
        && s.ends_with(')')
        && (scale(s) || s.eq_ignore_ascii_case("(unaudited)"))
}

// Locate a date row directly over the values. Intervening captions in the
// label column may have prevented a top-down header scan from starting.
fn period_block(rows: &[Row]) -> Option<(usize, Vec<u32>)> {
    let mut captions = Vec::new();
    for (i, row) in rows.iter().take(8).enumerate() {
        let cells = written(row).collect::<Vec<_>>();
        if cells.is_empty() {
            continue;
        }
        let first = cells[0];
        let payload = &cells[usize::from(first.col == 0)..];
        let dates = payload
            .iter()
            .copied()
            .filter(|c| period(&c.text))
            .collect::<Vec<_>>();
        let dated = dates.len() >= 2 && dates.iter().any(|c| c.text != dates[0].text);
        if dated {
            if cells.iter().any(|c| c.rowspan != 1)
                || (first.col == 0
                    && (number(&first.text)
                        || title(&first.text)
                        || (!descriptor(&first.text) && i == 0)))
            {
                return None;
            }
            // A notes/measure column beside the periods has to be a
            // separate text field. A dollar value on this line vetoes it.
            let mixed = payload.len() != dates.len();
            if mixed
                && (i == 0
                    || payload.iter().any(|c| {
                        !period(&c.text)
                            && (c.text.len() > 128
                                || !c.text.chars().any(char::is_alphabetic)
                                || c.text.chars().any(char::is_numeric))
                    }))
            {
                return None;
            }
            let mut period_cue = false;
            let mut scale_cue = first.col == 0 && scale(&first.text);
            let mut span_cue = false;
            let mut caution = mixed;
            let mut unaligned_title = false;
            for line in &rows[..i] {
                let fields = written(line).collect::<Vec<_>>();
                if fields.is_empty() {
                    continue;
                }
                let stub = fields[0].col == 0;
                if stub && fields.len() == 1 {
                    captions.push(line.row);
                    caution |= fields[0].text.trim_end().ends_with(':');
                }
                if stub && fields.len() > 1 && !descriptor(&fields[0].text) {
                    // An unmarked title beside the column tree needs
                    // complete coverage or a separate dated scale block.
                    let mut parents = fields[1..].iter().peekable();
                    for date in &dates {
                        while parents
                            .peek()
                            .is_some_and(|p| p.col + p.colspan <= date.col)
                        {
                            parents.next();
                        }
                        if parents.peek().is_none_or(|p| {
                            p.col > date.col || p.col + p.colspan < date.col + date.colspan
                        }) {
                            unaligned_title = true;
                            break;
                        }
                    }
                    caution = true;
                }
                for field in fields {
                    scale_cue |= scale(&field.text);
                    period_cue |= descriptor(&field.text) && !scale(&field.text);
                    span_cue |= field.col > 0
                        && field.col <= dates[0].col
                        && field.col + field.colspan
                            >= dates[dates.len() - 1].col + dates[dates.len() - 1].colspan;
                }
            }
            if unaligned_title
                && !(scale_cue
                    && rows[..i].iter().any(|r| {
                        let mut c = written(r);
                        c.next()
                            .is_some_and(|v| v.col == 0 && descriptor(&v.text) && !scale(&v.text))
                            && c.next().is_none()
                    }))
            {
                return None;
            }
            let mut end = i + 1;
            if rows.get(end).is_some_and(|r| repeated_measures(row, r)) {
                end += 1;
            }
            let mut hits = 0;
            let mut financial = false;
            for r in rows[end..].iter().take(16) {
                let mut body = written(r);
                let Some(label) = body.next() else { continue };
                if label.col != 0 || !label.text.chars().any(char::is_alphabetic) {
                    continue;
                }
                let mut used = None;
                for c in body {
                    financial |= c.text.contains(['$', '£', '€', '¥']);
                    if !number(&c.text) {
                        continue;
                    }
                    let j = dates.partition_point(|d| d.col <= c.col);
                    if j > 0 && c.col + c.colspan <= dates[j - 1].col + dates[j - 1].colspan {
                        if used.is_some_and(|v| v != j) {
                            hits += 1;
                            break;
                        }
                        used = Some(j);
                    }
                }
            }
            if caution && !(scale_cue || (period_cue && span_cue)) {
                return None;
            }
            if !(captions.is_empty()
                || financial
                || descriptor(&first.text)
                || scale_cue
                || (span_cue && period_cue))
            {
                return None;
            }
            return (hits >= 2
                || (hits == 1
                    && rows.len() == end + 1
                    && dates.len() >= 3
                    && dates.iter().all(|c| c.colspan > 1)
                    && financial))
                .then_some((end, captions));
        }
        if cells
            .iter()
            .any(|c| number(&c.text) || !c.text.chars().any(char::is_alphabetic) || c.rowspan != 1)
        {
            return None;
        }
        if first.col == 0 && (first.text.len() > 256 || title(&first.text)) {
            return None;
        }
    }
    None
}

// A vertically merged stub can sit beside a horizontal duration heading.
// Require an uninterrupted strip of calendar leaves. Year-sized balances
// and a two-line description next to a single amount are insufficient.
fn calendar_corner(rows: &[Row], width: u32) -> bool {
    if rows.len() < 4 {
        return false;
    }
    let mut top = written(&rows[0]);
    let Some(stub) = top.next() else {
        return false;
    };
    if stub.col != 0 || stub.rowspan != 2 || !stub.text.chars().any(char::is_alphabetic) {
        return false;
    }
    let mut has_parent = false;
    for cell in top {
        if cell.rowspan != 1 || !cell.text.chars().any(char::is_alphabetic) || period(&cell.text) {
            return false;
        }
        has_parent |= cell.colspan > 1 || descriptor(&cell.text);
    }
    if !has_parent {
        return false;
    }
    let mut edge = stub.colspan;
    for c in written(&rows[1]) {
        if c.col != edge || c.colspan != 1 || c.rowspan != 1 {
            return false;
        }
        edge += 1;
    }
    edge == width
        && super::calendar::distinct(written(&rows[1]).map(|c| c.text.trim()))
        && rows[2..]
            .iter()
            .take(16)
            .filter(|row| {
                let mut cells = written(row);
                cells.next().is_some_and(|c| {
                    c.col < stub.colspan && c.text.chars().any(char::is_alphabetic)
                }) && cells.any(|c| c.col >= stub.colspan && number(&c.text) && !period(&c.text))
            })
            .take(2)
            .count()
            == 2
}

fn header(rows: &[Row], width: u32, captions: &mut Vec<u32>) -> (usize, &'static str) {
    let (mut depth, mut source) = initial_header(rows);
    if source != "layout"
        && let Some((end, context)) = period_block(rows)
        && end > depth
    {
        depth = end;
        source = "inferred";
        *captions = context;
    }
    if depth == 0 && calendar_corner(rows, width) {
        return (2, "inferred");
    }
    // A table of year-valued facts can look like a temporal heading.
    // Repeated year-shaped rows with named stubs warrant abstention.
    if depth == 1
        && source == "inferred"
        && written(&rows[0])
            .next()
            .is_some_and(|c| c.col == 0 && !descriptor(&c.text))
    {
        let year_row = |r: &Row| {
            let mut c = written(r);
            c.next()
                .is_some_and(|c| c.col == 0 && c.text.chars().any(char::is_alphabetic))
                && written(r).count() >= 3
                && c.all(|x| period(&x.text))
        };
        if year_row(&rows[0]) && rows[1..].iter().take(4).filter(|r| year_row(r)).count() >= 2 {
            return (0, "unknown");
        }
    }
    if depth > 0
        && let Some(next) = rows.get(depth)
        && written(next).next().is_some()
        && written(next).all(annotation)
        && rows[..depth]
            .iter()
            .any(|r| written(r).filter(|c| period(&c.text)).count() >= 2)
        && rows[depth + 1..]
            .iter()
            .take(16)
            .filter(|r| looks_like_body(r))
            .take(2)
            .count()
            == 2
    {
        depth += 1;
        source = "inferred";
    }
    (depth, source)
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

// Repeated labels under distinct stand-alone names are evidence for
// unstyled sections. A row missing its figures alone cannot start one.
fn recover_sections(rows: &mut [Row], review: &mut BTreeSet<String>) -> BTreeSet<usize> {
    use std::collections::BTreeMap;
    let mut current = None;
    let mut names = BTreeMap::<&str, usize>::new();
    let mut parent_ids = BTreeMap::new();
    let mut children = BTreeMap::<&str, Vec<usize>>::new();
    let mut counts = BTreeMap::<usize, usize>::new();
    for (i, r) in rows.iter().enumerate() {
        let label = written(r)
            .next()
            .filter(|c| c.col == 0 && c.rowspan == 1 && c.text.chars().any(char::is_alphabetic));
        match (r.role, label) {
            (Kind::Unresolved | Kind::Section, Some(c))
                if written(r).count() == 1 && !title(c.text.trim()) =>
            {
                let next = names.len();
                parent_ids.insert(i, *names.entry(c.text.trim()).or_insert(next));
                current = Some(i);
            }
            (Kind::Data, Some(c)) => {
                if let Some(parent) = current {
                    let owners = children.entry(c.text.trim()).or_default();
                    if owners.last() != Some(&parent) {
                        owners.push(parent);
                        *counts.entry(parent).or_default() += 1;
                    }
                }
            }
            (Kind::Data, _) => {}
            _ => current = None,
        }
    }
    let mut inferred = BTreeSet::new();
    for parents in children.into_values() {
        if parents.len() < 2 {
            continue;
        }
        if parents
            .iter()
            .all(|i| parent_ids[i] == parent_ids[&parents[0]])
        {
            continue;
        }
        for p in parents {
            if counts[&p] >= 2 && rows[p].role == Kind::Unresolved {
                inferred.insert(p);
            }
        }
    }
    for &p in &inferred {
        rows[p].role = Kind::Section;
        review.insert("inferred_section".into());
    }
    inferred
}

// A partial section assignment can make an ambiguous key look unique.
// If the same printed data label also occurs without a parent, decline
// that inference. Leave the original rows, columns and figures intact.
fn guard_sections(
    rows: &mut [Row],
    offset: usize,
    inferred: &BTreeSet<usize>,
    review: &mut BTreeSet<String>,
) {
    if inferred.is_empty() {
        return;
    }
    let key = |r: &Row| {
        r.cells[0]
            .text
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '\u{200b}')
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    let loose = rows
        .iter()
        .filter(|r| r.role == Kind::Data && r.label_col == Some(0) && r.section_rows.is_empty())
        .map(key)
        .collect::<BTreeSet<_>>();
    if loose.is_empty() {
        return;
    }
    for r in rows {
        if r.role == Kind::Data
            && r.label_col == Some(0)
            && r.section_rows
                .last()
                .is_some_and(|&p| inferred.contains(&(p as usize - offset)))
            && loose.contains(&key(r))
        {
            r.section_rows.clear();
            review.insert("ambiguous_section".into());
        }
    }
}

// Some parallel schedules contain intermediate totals. A matching
// pair before a total and an identical run of two or more labels
// after it can tie the run to the same parent. Require repetition under
// distinct, named parents. Total names may include the parent's name.
// Neither the summation pass nor its block boundaries change.
fn repeated_schedules(rows: &mut [Row], review: &mut BTreeSet<String>) {
    use std::collections::BTreeMap;
    let mut witnesses = BTreeMap::<Vec<&str>, Vec<(usize, usize)>>::new();
    let mut names = BTreeMap::new();
    let mut owner = None;
    for (i, r) in rows.iter().enumerate() {
        match r.role {
            Kind::Section => {
                let next = names.len();
                owner = written(r)
                    .next()
                    .map(|c| (i, *names.entry(c.text.trim()).or_insert(next)));
            }
            Kind::Data => (),
            Kind::Total => {
                if let Some((parent, name)) = owner
                    && i >= parent + 3
                    && i + 2 < rows.len()
                {
                    let labelled = |r: &&Row| r.role == Kind::Data && r.label_col == Some(0);
                    let prior = &rows[i - 2..i];
                    if prior.iter().all(|r| labelled(&r)) {
                        let labels = prior
                            .iter()
                            .chain(rows[i + 1..].iter().take_while(labelled))
                            .map(|r| r.cells[0].text.trim())
                            .collect::<Vec<_>>();
                        if labels.len() >= 4 && labels[0] != labels[1] && labels[2] != labels[3] {
                            witnesses.entry(labels).or_default().push((name, i));
                        }
                    }
                }
                owner = None;
            }
            _ => owner = None,
        }
    }
    let mut supported = Vec::new();
    for (pattern, matches) in witnesses {
        if matches.iter().any(|&(id, _)| id != matches[0].0) {
            supported.extend(matches.into_iter().map(|(_, i)| (i, pattern.len() - 2)));
        }
    }
    for (i, len) in supported {
        if let Some(&parent) = rows[i].section_rows.last() {
            for child in &mut rows[i + 1..=i + len] {
                child.section_rows.push(parent);
            }
            review.insert("repeated_schedule".into());
        }
    }
}

pub(super) fn interpret(
    rows: &mut [Row],
    width: u32,
    captions: &mut Vec<u32>,
    review: &mut BTreeSet<String>,
) -> (u32, &'static str) {
    let (depth, source) = header(rows, width, captions);
    if !captions.is_empty() {
        review.insert("inferred_caption".into());
    }
    match source {
        "inferred" => {
            review.insert("inferred_headers".into());
        }
        "unknown" => {
            review.insert("unknown_headers".into());
        }
        _ => {}
    }
    let entity_stub = rows[..depth].iter().flat_map(written).any(|c| {
        c.col == 0
            && c.text.split_whitespace().any(|w| {
                [
                    "name",
                    "supplier",
                    "organization",
                    "firm",
                    "agency",
                    "merchant",
                    "store",
                    "insurer",
                    "provider",
                    "contractor",
                    "employer",
                    "employee",
                    "brand",
                    "carrier",
                    "recipient",
                    "partner",
                    "tenant",
                    "fund",
                    "borrower",
                    "counterparty",
                    "entity",
                    "client",
                    "vendor",
                    "company",
                    "customer",
                    "product",
                    "beneficiary",
                    "payee",
                    "manufacturer",
                ]
                .iter()
                .any(|name| w.trim_end_matches(':').eq_ignore_ascii_case(name))
            })
    });
    let body = &mut rows[depth..];
    for r in body.iter_mut() {
        r.role = classify(r, width);
        // A person's or product's name may begin with the word Total.
        if r.role == Kind::Total
            && let Some(label) = r.cells.first()
            && (entity_stub
                || label.text.split_whitespace().last().is_some_and(|s| {
                    [
                        "inc",
                        "corp",
                        "llc",
                        "llp",
                        "plc",
                        "ltd",
                        "co",
                        "gmbh",
                        "limited",
                        "corporation",
                        "incorporated",
                    ]
                    .iter()
                    .any(|x| s.trim_end_matches(['.', ',']).eq_ignore_ascii_case(x))
                }))
            && label
                .text
                .split_whitespace()
                .next()
                .is_some_and(|v| v.eq_ignore_ascii_case("total"))
            && label
                .text
                .split_whitespace()
                .nth(1)
                .is_some_and(|v| v.starts_with(char::is_uppercase))
        {
            r.role = Kind::Data;
            review.insert("ambiguous_total".into());
        }
    }
    for r in &mut rows[..depth] {
        r.role = Kind::Header;
    }
    let body = &mut rows[depth..];
    let inferred = recover_sections(body, review);
    let mut section = None;
    for r in body {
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
    repeated_schedules(&mut rows[depth..], review);
    guard_sections(&mut rows[depth..], depth, &inferred, review);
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
