//! An independent check for native ledgers. Ignore the parser's column
//! assignments after collecting the table's word IDs. Require drawn
//! boundaries for columns. Match amounts to a common baseline or to
//! the center of a wrapped label inside a fully ruled row.
mod frame;
use super::{Kind, Report, Table, amounts::amount, charge};
use crate::layout::{Origin, Rect, Word};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize, JsonSchema)]
pub struct Band {
    /// Spatial observations. These do not replace any source cells.
    pub links: Vec<Link>,
    /// Amount word indices without a unique supported assignment.
    pub unresolved: Vec<u32>,
    /// Groups of label words without a supported amount.
    pub unpaired_labels: Vec<Vec<u32>>,
}

/// Compare the spatial proposal to the ordinary row label and printed
/// header. Agreement concerns word addresses. It does not validate a value.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    Same,
    Different,
    Incomplete,
}

#[derive(Serialize, JsonSchema)]
pub struct Link {
    /// Page-local word indices in line order and then horizontal order.
    pub label: Vec<u32>,
    pub header: Vec<u32>,
    pub amount: u32,
    /// Original cell containing the amount word, as [row, column].
    pub amount_cell: [u32; 2],
    pub relation: Relation,
}

#[derive(Deserialize)]
struct Page {
    number: u32,
    words: Vec<Word>,
    rules: Vec<Rect>,
}

#[derive(Deserialize)]
struct Pages {
    pages: Vec<Page>,
}

pub(super) fn attach(report: &mut Report, bytes: &[u8]) -> Result<(), &'static str> {
    const NEED: &str = "Band checks require a PDF layout from parse --words";
    if report.format != "pdf" {
        return Err(NEED);
    }
    let mut pages = serde_json::from_slice::<Pages>(bytes).map_err(|_| NEED)?;
    let count = pages.pages.len();
    let mut by_id: BTreeMap<_, _> = pages
        .pages
        .iter_mut()
        .map(|p| (p.number, (p, 0usize)))
        .collect();
    if by_id.len() != count
        || by_id.len() != report.pages.len()
        || report.pages.iter().any(|s| {
            by_id
                .get(&s.number)
                .is_none_or(|(p, _)| p.words.len() != s.words as usize)
        })
    {
        return Err(NEED);
    }
    // Bound repeated page scans on documents with many tiny tables.
    let mut remaining = 8_000_000;
    for table in &report.tables {
        let (page, visits) = by_id.get_mut(&table.page).ok_or(NEED)?;
        charge(&mut remaining, page.rules.len() + page.words.len())
            .map_err(|_| "Band checks exceed the page scan budget")?;
        if table.origin == Origin::Native && table.rows > 1 {
            *visits += 1;
        }
    }
    // Preorder the private copy once on shared pages. Per-table filters
    // then yield ordered horizontal and vertical runs for the local sorts.
    let position = |r: &Rect| if r.h.abs() <= 1. { r.cy() } else { r.cx() };
    for (page, visits) in by_id.values_mut() {
        if *visits > 1 {
            page.rules
                .sort_unstable_by(|a, b| position(a).total_cmp(&position(b)));
        }
    }
    for table in &mut report.tables {
        let page = &*by_id[&table.page].0;
        table.band = observe(table, page).map(|reading| {
            if reading.extended {
                table.review.insert("band_extended_rules".into());
            }
            if reading.open {
                table.review.insert("band_open_frame".into());
            }
            if reading.wrapped {
                table.review.insert("band_wrapped".into());
            }
            reading.band
        });
        if let Some(band) = &table.band {
            if !band.unresolved.is_empty() || !band.unpaired_labels.is_empty() {
                table.review.insert("band_unpaired".into());
            }
            if band.links.iter().any(|l| l.relation != Relation::Same) {
                table.review.insert("band_disagrees".into());
            }
            if band.links.iter().any(|l| l.relation == Relation::Different) {
                table.review.insert("band_conflict".into());
            }
        } else {
            table.review.insert("band_unavailable".into());
        }
    }
    Ok(())
}

// Resolve existing anchors by coordinates, never by printed label text.
// Binary search is bounded by the row width. Compare the full word lists.
pub(super) fn relation(
    table: &Table,
    amount: &crate::layout::Cell,
    label: &[u32],
    header: &[u32],
) -> Relation {
    let at = |r: u32, c: u32| {
        let row = &table.records.get(r as usize)?.cells;
        let cell = &row[row.binary_search_by_key(&c, |v| v.col).ok()?];
        (!cell.words.is_empty()).then_some(cell.words.as_slice())
    };
    let row = &table.records[amount.row as usize];
    if amount.words.len() != 1
        || !matches!(row.role, Kind::Data | Kind::Total)
        || row.label_col == Some(amount.col)
    {
        return Relation::Incomplete;
    }
    let name = row.label_col.and_then(|c| at(amount.row, c));
    let path = &table.columns[amount.col as usize].header_cells;
    let leaf = path.last().and_then(|&[r, c]| at(r, c));
    let (Some(name), Some(leaf)) = (name, leaf) else {
        return Relation::Incomplete;
    };
    if name != label {
        return Relation::Different;
    }
    if leaf == header {
        return Relation::Same;
    }
    // A stacked heading may occupy several source cells but be read as
    // one band. Consume all ordered word IDs without copying the path.
    let mut rest = header;
    for &[r, c] in path {
        let Some(part) = at(r, c) else {
            return Relation::Incomplete;
        };
        let Some(tail) = rest.strip_prefix(part) else {
            return Relation::Different;
        };
        rest = tail;
    }
    if rest.is_empty() {
        Relation::Same
    } else {
        Relation::Different
    }
}

struct Reading {
    band: Band,
    extended: bool,
    wrapped: bool,
    open: bool,
}

fn observe(table: &Table, p: &Page) -> Option<Reading> {
    if table.origin != Origin::Native || table.rows < 2 {
        return None;
    }
    let mut owners = BTreeMap::new();
    for c in table.records.iter().flat_map(|r| &r.cells) {
        for &w in &c.words {
            if owners.len() >= 65_536 {
                return None;
            }
            owners.insert(w, c);
        }
    }
    if owners.len() < 8 {
        return None;
    }
    let word = |i: u32| &p.words[i as usize];
    let mut bounds = word(*owners.keys().next()?).bbox;
    let mut em = word(*owners.keys().next()?).size;
    for &i in owners.keys() {
        let w = word(i);
        if w.origin != Origin::Native
            || w.hidden
            || w.rotated
            || w.leftward
            || w.quarter_turns != 0
            || w.excluded.is_some()
            || w.superscript_start.is_some()
            || !w.scripts.is_empty()
            || w.marks.strikeout
            || !w.bbox.finite()
            || w.bbox.w <= 0.
            || w.bbox.h <= 0.
            || !(1.0..=256.).contains(&w.size)
            || !w.baseline.is_finite()
            || w.baseline <= 0.
            || (w.baseline - w.bbox.bottom()).abs() > w.size * 0.5
            || w.text.trim().is_empty()
        {
            return None;
        }
        em = em.min(w.size);
        bounds = bounds.union(&w.bbox);
    }
    if !bounds.finite() || !bounds.right().is_finite() || !bounds.bottom().is_finite() {
        return None;
    }
    let frame = frame::Frame::find(p, bounds, em)?;
    let edges = &frame.edges;
    let rect = frame.checked_rect(bounds);
    // Reject a claimed table fragment if someone else's words or a missing
    // sign share its physical space.
    if p.words
        .iter()
        .enumerate()
        .any(|(id, w)| rect.contains_center(&w.bbox) && !owners.contains_key(&(id as u32)))
    {
        return None;
    }
    let mut columns = vec![Vec::new(); edges.len() - 1];
    let mut crossing = None;
    for &id in owners.keys() {
        let w = word(id);
        let col = edges.partition_point(|&x| x <= w.bbox.x).checked_sub(1)?;
        if w.bbox.right() > *edges.get(col + 1)? {
            // One isolated value may straddle two amount strips below a
            // broken divider. Its side is unknown. Keep it unresolved.
            if col == 0
                || !frame.extended
                || w.bbox.right() > *edges.get(col + 2)?
                || crossing.replace(id).is_some()
            {
                return None;
            }
            amount(&w.text)?;
            continue;
        }
        columns[col].push(id);
    }
    for column in &mut columns {
        column.sort_unstable_by(|&a, &b| {
            word(a)
                .baseline
                .total_cmp(&word(b).baseline)
                .then_with(|| word(a).bbox.x.total_cmp(&word(b).bbox.x))
                .then_with(|| a.cmp(&b))
        });
    }
    let top = word(*columns.first()?.first()?);
    let mut headers = Vec::new();
    for column in &mut columns {
        let n = column
            .iter()
            .take_while(|&&id| {
                frame
                    .header_cut()
                    .map_or_else(|| same(word(id), top), |cut| word(id).baseline < cut)
            })
            .count();
        if !(1..=12).contains(&n) {
            return None;
        }
        headers.push(column.drain(..n).collect::<Vec<_>>());
    }
    // A first line of amounts is insufficient evidence of a header.
    // Require a named stub and a named or period heading in every strip.
    if headers.iter().enumerate().any(|(col, group)| {
        !group.iter().any(|&id| {
            let s = word(id).text.trim();
            s.chars().any(char::is_alphabetic)
                || (col > 0 && s.len() == 4 && matches!(s.parse::<u16>(), Ok(1800..=2199)))
        })
    }) {
        return None;
    }
    if frame.extended || frame.open {
        frame.validate(p, &headers, &columns, crossing)?;
    }
    let mut labels: Vec<Vec<u32>> = Vec::new();
    for &id in &columns[0] {
        if labels.last().is_none_or(|v| !same(word(v[0]), word(id))) {
            labels.push(vec![id]);
        } else {
            labels.last_mut()?.push(id);
        }
    }
    if labels.len() < 4
        || labels.iter().any(|v| {
            v.len() > 12
                || !v
                    .iter()
                    .any(|&i| word(i).text.chars().any(char::is_alphabetic))
        })
    {
        return None;
    }
    order_words(p, &mut headers, &mut labels, frame.open)?;
    let wrapped = frame.combine(p, &mut labels)?;
    let y = |v: &Vec<u32>| {
        let first = word(v[0]).baseline;
        if wrapped {
            (first + word(v[v.len() - 1]).baseline) / 2.
        } else {
            first
        }
    };
    let mut min = f32::INFINITY;
    let mut max = 0f32;
    for pair in labels.windows(2) {
        let gap = y(&pair[1]) - y(&pair[0]);
        if gap < 1.1 * word(pair[0][0]).size.max(word(pair[1][0]).size) {
            return None;
        }
        min = min.min(gap);
        max = max.max(gap);
    }
    if !wrapped && max > 1.2 * min {
        return None;
    }
    let footer = frame.footer(p, bounds, em);
    let mut unresolved: Vec<_> = crossing.into_iter().collect();
    let mut slots = BTreeMap::<(usize, usize), Vec<u32>>::new();
    for (col, values) in columns.iter().enumerate().skip(1) {
        for &id in values {
            let w = word(id);
            // Refuse split signs, ditto marks, units and footnotes.
            amount(&w.text)?;
            if footer.is_some_and(|cut| w.bbox.bottom() >= cut) {
                unresolved.push(id);
                continue;
            }
            let k = labels.partition_point(|v| y(v) < w.baseline);
            let matches = k.saturating_sub(1)..(k + 1).min(labels.len());
            let mut aligned = matches.filter(|&i| {
                (y(&labels[i]) - w.baseline).abs() <= 0.15 * word(labels[i][0]).size.min(w.size)
            });
            if let Some(i) = aligned.next()
                && aligned.next().is_none()
                && (!wrapped || frame.inside_row(i, w.bbox))
            {
                slots.entry((i, col)).or_default().push(id);
            } else {
                unresolved.push(id);
            }
        }
    }
    let mut paired = BTreeSet::new();
    let mut links = vec![];
    for ((i, col), ids) in slots {
        if ids.len() != 1 {
            unresolved.extend(ids);
            continue;
        }
        paired.insert(i);
        let cell = *owners.get(&ids[0])?;
        links.push(Link {
            amount_cell: [cell.row, cell.col],
            relation: relation(table, cell, &labels[i], &headers[col]),
            label: labels[i].clone(),
            header: headers[col].clone(),
            amount: ids[0],
        });
    }
    if paired.len() < 3 || paired.len() * 3 < labels.len() * 2 {
        return None;
    }
    let unpaired_labels = labels
        .into_iter()
        .enumerate()
        .filter_map(|(i, v)| (!paired.contains(&i)).then_some(v))
        .collect();
    unresolved.sort_unstable();
    Some(Reading {
        band: Band {
            links,
            unresolved,
            unpaired_labels,
        },
        extended: frame.extended,
        open: frame.open,
        wrapped,
    })
}

fn same(a: &Word, b: &Word) -> bool {
    (a.baseline - b.baseline).abs() <= 0.15 * a.size.min(b.size)
}

// Preserve top-to-bottom order across stacked headings. Reject gaps
// consistent with a missing divider between two separate names.
fn order_words(
    p: &Page,
    headers: &mut [Vec<u32>],
    labels: &mut [Vec<u32>],
    open: bool,
) -> Option<()> {
    let word = |i: u32| &p.words[i as usize];
    let order = |line: &mut [u32]| {
        line.sort_unstable_by(|&a, &b| word(a).bbox.x.total_cmp(&word(b).bbox.x));
        line.windows(2)
            .all(|pair| word(pair[0]).bbox.cx() < word(pair[1]).bbox.cx())
    };
    let mut depth = None;
    for (k, group) in headers.iter_mut().enumerate() {
        let mut lines = 0;
        for line in group.chunk_by_mut(|&a, &b| same(word(a), word(b))) {
            lines += 1;
            if !order(line)
                || lines > 3
                || line.windows(2).any(|ids| {
                    let (a, b) = (word(ids[0]), word(ids[1]));
                    b.bbox.x - a.bbox.right() > 1.5 * a.size.max(b.size)
                })
            {
                return None;
            }
            if open
                && line
                    .iter()
                    .all(|&id| !word(id).text.chars().any(char::is_alphabetic))
            {
                return None;
            }
        }
        if open && k > 0 && depth.replace(lines).is_some_and(|n| n != lines) {
            return None;
        }
    }
    if !labels.iter_mut().all(|v| order(v)) {
        return None;
    }
    Some(())
}
