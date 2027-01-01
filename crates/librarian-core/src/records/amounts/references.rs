//! Recover a separate raised reference only after row classification,
//! continuations and arithmetic have finished. Never rerun a total with
//! a shorter reading. The reported cell stays byte-for-byte intact.
use super::{Figure, Kind, amount, leaf_owners, one_stub, parenthesized_marker, values};
use crate::layout::{Cell, Origin};
use crate::records::{Table, bands::Page, prices::positioned};
use std::collections::BTreeMap;

fn candidate(cell: &Cell) -> bool {
    !cell.header
        && cell.rowspan == 1
        && cell.colspan == 1
        && cell.words.len() == 2
        && matches!(cell.spans.as_slice(), [s] if s.superscript && s.start == 0
            && (1..=2).contains(&s.end) && !s.strikeout && !s.overprint && !s.subscript)
}

pub(in crate::records) fn needed(t: &Table) -> bool {
    t.origin == Origin::Native && t.amount_holds.is_empty()
        && t.header_source == "layout"
        && !t.review.contains("duplicate_header_path")
        // A later raised-note recovery must respect the table's encoding hold.
        && !t.review.contains("unreadable_table_encoding")
        && t.records
            .iter()
            .any(|r| !r.complete_figures && r.cells.iter().skip(1).any(candidate))
}

fn read<'a>(cell: &Cell, page: &'a Page, remaining: &mut usize) -> Option<&'a str> {
    let slots = positioned(cell, page, false)?;
    let [a, b] = slots.as_slice() else {
        return None;
    };
    if a.text.len() != cell.spans[0].end as usize
        || b.text.len() > 40
        || b.text.chars().any(char::is_whitespace)
        || !crate::layout::raised_digits(
            &a.text,
            a.size,
            b.size,
            b.bbox.x - a.bbox.right(),
            b.baseline - a.baseline,
        )
        || cell.text != format!("{} {}", a.text, b.text)
        || !(amount(&b.text).is_some() || parenthesized_marker(&b.text))
    {
        return None;
    }
    *remaining = remaining.checked_sub(page.words.len())?;
    if page
        .words
        .iter()
        .enumerate()
        .any(|(i, w)| cell.bbox.contains_center(&w.bbox) && !cell.words.contains(&(i as u32)))
    {
        return None;
    }
    Some(&b.text)
}

fn keeps(old: &[Figure], new: &[Figure]) -> bool {
    let mut it = new.iter();
    old.iter().all(|a| {
        it.any(|b| {
            a.col == b.col
                && a.parts == b.parts
                && a.header == b.header
                && a.cents == b.cents
                && a.symbol == b.symbol
        })
    })
}

pub(in crate::records) fn recover(t: &mut Table, page: &Page, remaining: &mut usize) {
    let owners = leaf_owners(&t.columns, false);
    let (headers, body) = t.records.split_at_mut(t.header_rows as usize);
    for r in body {
        if r.complete_figures
            || !matches!(r.role, Kind::Data | Kind::Total)
            || r.label_col != Some(0)
            || !r.cells.iter().skip(1).any(candidate)
            || !one_stub(&r.cells)
            || !r.cells[0].text.chars().any(char::is_alphabetic)
            || positioned(&r.cells[0], page, true).is_none()
        {
            continue;
        }
        let mut readings = BTreeMap::new();
        for cell in r.cells.iter().skip(1).filter(|c| candidate(c)) {
            let k = cell.col as usize;
            let Some(header) = owners[k] else { continue };
            let col = &t.columns[k];
            if header[1] != cell.col
                || !col.inferred_cells.is_empty()
                || header[0] >= t.header_rows
                || owners[k - 1] == Some(header)
                || owners.get(k + 1) == Some(&Some(header))
            {
                continue;
            }
            let Some(h) = headers[header[0] as usize]
                .cells
                .iter()
                .find(|c| c.col == cell.col && c.colspan == 1)
            else {
                continue;
            };
            if positioned(h, page, false).is_none() {
                continue;
            }
            if let Some(text) = read(cell, page, remaining) {
                readings.insert(cell.col, (text, [cell.words[0], cell.words[1]]));
            }
        }
        if readings.is_empty() {
            continue;
        }
        // The standard sign, field and delimiter vetoes still apply.
        let mut view = r.cells.clone();
        for cell in &mut view {
            if let Some(&(text, _)) = readings.get(&cell.col) {
                cell.text = text.to_owned();
                cell.spans.clear();
            }
        }
        let mut ambiguous = false;
        let (mut next, _) = values(&view, r.label_col, &owners, &mut ambiguous);
        if next.len() <= r.figures.len() || !keeps(&r.figures, &next) {
            continue;
        }
        for f in &mut next {
            f.reference_words = readings.get(&f.col).map(|&(_, ids)| ids);
        }
        r.figures = next;
        t.review.insert("raised_reference".into());
        t.review.insert("ambiguous_amount".into());
    }
}

// A supported comma also needs three unedited examples in this very
// field and no other numeral containing a dot. Record the physical rows.
#[derive(Default)]
struct ColumnMarks {
    grouped: Vec<u32>,
    dots: usize,
}
fn column_marks(
    t: &Table,
    targets: &std::collections::BTreeSet<u32>,
    source: Option<&crate::studio::Block>,
) -> BTreeMap<u32, ColumnMarks> {
    let mut result = BTreeMap::new();
    if targets.is_empty() {
        return result;
    }
    for r in t.records.iter().skip(t.header_rows as usize) {
        for c in &r.cells {
            if !targets.contains(&c.col) {
                continue;
            }
            let value = c.text.trim();
            let marks = result.entry(c.col).or_insert_with(ColumnMarks::default);
            // A corrected neighbour cannot erase the original decimal
            // convention. A newly entered decimal also requires review.
            let decimal = |s: &str| s.contains('.') && s.bytes().any(|b| b.is_ascii_digit());
            if decimal(value) || source.is_some_and(|b| decimal(b.source_reading(c))) {
                marks.dots += 1
            }
            if marks.grouped.len() < 3
                && r.role == Kind::Data
                && !c.header
                && c.rowspan == 1
                && c.colspan == 1
                && c.words.len() == 1
                && c.spans.is_empty()
                && value.contains(',')
                && value.bytes().all(|b| b.is_ascii_digit() || b == b',')
                && amount(value).is_some()
                && r.figures
                    .iter()
                    .any(|f| f.parts == [c.col] && f.matches_amount(value))
            {
                marks.grouped.push(r.row);
            }
        }
    }
    result
}

// Revisit only the held cell after ordinary arithmetic and continuation
// decisions. A supported reading supplies a separately evidenced figure,
// never another term or a way to make a total balance.
pub(in crate::records) fn checked_ocr(
    t: &mut Table,
    index: &crate::records::optical::Index,
    source: Option<&crate::studio::Block>,
) {
    if t.origin != Origin::Ocr
        || t.amount_holds.is_empty()
        || index.checks.is_empty()
        || t.header_source != "layout"
        || t.header_rows == 0
        || t.review.contains("duplicate_header_path")
    {
        return;
    }
    let owners = leaf_owners(&t.columns, false);
    let mut by_cell = BTreeMap::new();
    for hold in &t.amount_holds {
        if let Some(check) = index.checks.get(&hold.word) {
            by_cell.insert((hold.row, hold.col), check);
        }
    }
    let targets = by_cell
        .iter()
        .filter_map(|(&(_, col), check)| check.grouped().then_some(col))
        .collect();
    let marks = column_marks(t, &targets, source);
    let mut recovered = std::collections::BTreeSet::new();
    for r in t.records.iter_mut().skip(t.header_rows as usize) {
        if r.complete_figures
            || !matches!(r.role, Kind::Data | Kind::Total)
            || r.label_col != Some(0)
            || !one_stub(&r.cells)
            || !r.cells[0].text.chars().any(char::is_alphabetic)
        {
            continue;
        }
        let mut readings = BTreeMap::new();
        for c in &r.cells {
            let Some(&proof) = by_cell.get(&(r.row, c.col)) else {
                continue;
            };
            if proof.grouped()
                && !marks.get(&c.col).is_some_and(|m| {
                    m.dots == usize::from(proof.observed.contains('.')) && m.grouped.len() == 3
                })
            {
                continue;
            }
            let k = c.col as usize;
            if k == 0
                || c.header
                || c.colspan != 1
                || c.rowspan != 1
                || c.words != [proof.reading.word]
                || !c.spans.is_empty()
                || c.text != proof.observed
                || !t.columns[k].inferred_cells.is_empty()
            {
                continue;
            }
            let Some(header) = owners[k] else { continue };
            if header[1] != c.col
                || header[0] >= t.header_rows
                || owners[k - 1] == Some(header)
                || owners.get(k + 1) == Some(&Some(header))
            {
                continue;
            }
            readings.insert(c.col, proof);
        }
        if readings.is_empty() {
            continue;
        }
        let mut view = r.cells.clone();
        for c in &mut view {
            if let Some(proof) = readings.get(&c.col) {
                c.text.clone_from(&proof.numeric_text);
            }
        }
        let (next, _) = values(&view, r.label_col, &owners, &mut false);
        if !keeps(&r.figures, &next) {
            continue;
        }
        for mut figure in next {
            let Some(&proof) = readings.get(&figure.col) else {
                continue;
            };
            if figure.parts != [figure.col] || !figure.matches_amount(&proof.numeric_text) {
                continue;
            }
            // A nameless subset can collide with a different font of
            // the same size. Suggest an inspection without projecting a
            // value or clearing the original dispute.
            if proof.anonymous {
                if let Some(hold) = t
                    .amount_holds
                    .iter_mut()
                    .find(|h| (h.row, h.col, h.word) == (r.row, figure.col, proof.reading.word))
                {
                    hold.comma_evidence = Some(Box::new(crate::records::CommaEvidence {
                        witnesses: proof.witnesses.clone(),
                        grouped_rows: marks[&figure.col].grouped.clone(),
                    }));
                }
                continue;
            }
            let mut proof = proof.clone();
            if proof.grouped() {
                proof.grouped_rows.clone_from(&marks[&figure.col].grouped);
            }
            figure.optical_check = Some(Box::new(proof));
            recovered.insert((r.row, figure.col));
            r.figures.push(figure);
        }
        r.figures.sort_unstable_by_key(|f| f.col);
    }
    if !recovered.is_empty() {
        t.amount_holds
            .retain(|h| !recovered.contains(&(h.row, h.col)));
        t.review.insert("source_checked_amount".into());
    }
}
