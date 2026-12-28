//! Lossless table projections over a completed parse. Interpretations never
//! replace a cell. A cell address is scoped to the exact layout artifact.
mod amounts;
mod bands;
mod calendar;
mod roles;

use crate::layout::{self, Cell, Document, Element, Role, Tier};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub use amounts::{Check, Figure, Swap};
pub use bands::{Band, Link, Relation};
pub use roles::Kind;

pub const MAX_BYTES: usize = 128 * 1024 * 1024;
const LIMIT: &str = "Table dimensions or expanded header paths exceed the records limit";
const INVALID: &str = "Invalid table coordinates or overlapping cells";
const SOURCE: &str = "Invalid or repeated source reference in parse layout";

#[derive(Deserialize)]
struct Input {
    source_blake3: String,
    document: Document,
}

#[derive(Serialize, JsonSchema)]
pub struct Report {
    pub schema: String,
    pub layout_blake3: String,
    pub source_blake3: String,
    pub format: String,
    pub tables: Vec<Table>,
    pub cells: usize,
    pub pages: Vec<layout::PageSummary>,
}

#[derive(Serialize, JsonSchema)]
pub struct Table {
    pub element: String,
    pub page: u32,
    pub origin: layout::Origin,
    pub rows: u32,
    pub cols: u32,
    pub header_rows: u32,
    pub header_source: String,
    /// Stand-alone title or unit rows above a supported period block.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub caption_rows: Vec<u32>,
    pub columns: Vec<Column>,
    pub records: Vec<Row>,
    pub checks: Vec<Check>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub band: Option<Band>,
    /// Reasons to inspect. An empty list gives no assurance of accuracy.
    pub review: BTreeSet<String>,
}

#[derive(Serialize, JsonSchema)]
pub struct Column {
    pub col: u32,
    pub path: Vec<String>,
    /// One zero-based [row, column] anchor for every entry in path.
    pub header_cells: Vec<[u32; 2]>,
    /// Subset of header_cells associated by geometry outside the original span.
    pub inferred_cells: Vec<[u32; 2]>,
}

#[derive(Serialize, JsonSchema)]
pub struct Row {
    pub row: u32,
    pub role: Kind,
    pub section_rows: Vec<u32>,
    /// Candidate first-column row name, when supported.
    pub label_col: Option<u32>,
    pub figures: Vec<Figure>,
    #[serde(skip)]
    complete_figures: bool,
    pub cells: Vec<Cell>,
}

struct Budget {
    axes: usize,
    spans: usize,
    headers: usize,
}

fn charge(remaining: &mut usize, n: usize) -> Result<(), &'static str> {
    *remaining = remaining.checked_sub(n).ok_or(LIMIT)?;
    Ok(())
}

/// Read the exact bytes of a parse artifact, including any newline. The
/// source digest is a declaration from that artifact. Pin the layout digest
/// to the successful parse receipt when a caller needs an integrity check.
pub fn project(bytes: &[u8], expected: Option<&str>) -> Result<Report, &'static str> {
    if bytes.len() > MAX_BYTES {
        return Err("Parse layout exceeds 128 MiB");
    }
    let digest = blake3::hash(bytes).to_hex().to_string();
    if expected.is_some_and(|expected| expected != digest) {
        return Err("Layout digest differs from the expected parse receipt");
    }
    let Input {
        source_blake3,
        document: doc,
    } = serde_json::from_slice(bytes).map_err(|_| "Expected a parse layout JSON file")?;
    let stats = &doc.stats;
    if doc.schema != layout::SCHEMA
        || blake3::Hash::from_hex(&source_blake3).is_err()
        || stats.elements as usize != doc.elements.len()
        || stats.pages as usize != doc.pages.len()
        || stats.unassigned_words != 0
        || stats.duplicated_words != 0
        || stats.chars_out.checked_add(stats.hyphens_removed as u64) != Some(stats.chars_in)
    {
        return Err("Unsupported layout or inconsistent parse accounting");
    }
    let pages: BTreeMap<_, _> = doc.pages.iter().map(|p| (p.number, p)).collect();
    if pages.len() != doc.pages.len() || pages.contains_key(&0) {
        return Err(SOURCE);
    }
    let mut result = Vec::new();
    let mut ids = BTreeSet::new();
    let mut words = BTreeSet::new();
    let mut budget = Budget {
        axes: 500_000,
        spans: 4_000_000,
        headers: 8 * 1024 * 1024,
    };
    let mut cells = 0;
    for e in doc.elements {
        if e.role != Role::Table && e.cells.is_empty() {
            continue;
        }
        if e.id.is_empty() || !ids.insert(e.id.clone()) || e.role != Role::Table {
            return Err(SOURCE);
        }
        let page = pages.get(&e.page).ok_or(SOURCE)?;
        for c in &e.cells {
            for &word in &c.words {
                if word >= page.words || !words.insert((e.page, word)) {
                    return Err(SOURCE);
                }
            }
        }
        cells += e.cells.len();
        result.push(table(e, page.tier, &mut budget)?);
    }
    Ok(Report {
        schema: "librarian-records-v1".into(),
        layout_blake3: digest,
        source_blake3,
        format: doc.format,
        tables: result,
        cells,
        pages: doc.pages,
    })
}

/// One table of a parse that is already in memory, or none when its
/// coordinates are not usable.
pub(crate) fn of(element: &Element) -> Option<Table> {
    let mut budget = Budget {
        axes: 500_000,
        spans: 4_000_000,
        headers: 8 * 1024 * 1024,
    };
    table(element.clone(), Tier::Deterministic, &mut budget).ok()
}

/// Supplement the ordinary records with PDF word and rule evidence.
pub fn check_bands(bytes: &[u8], expected: Option<&str>) -> Result<Report, &'static str> {
    let mut report = project(bytes, expected)?;
    bands::attach(&mut report, bytes)?;
    Ok(report)
}

fn table(e: Element, tier: Tier, budget: &mut Budget) -> Result<Table, &'static str> {
    charge(&mut budget.axes, e.cols as usize)?;
    charge(&mut budget.axes, e.rows as usize)?;
    let mut records: Vec<_> = (0..e.rows)
        .map(|row| Row {
            row,
            role: Kind::Blank,
            section_rows: vec![],
            label_col: None,
            figures: vec![],
            complete_figures: false,
            cells: vec![],
        })
        .collect();
    let mut review = BTreeSet::new();
    if tier != Tier::Deterministic {
        review.insert("page_routed".into());
    }
    if e.cells.is_empty() {
        review.insert("no_cells".into());
    }
    for c in e.cells {
        if c.rowspan == 0
            || c.colspan == 0
            || c.row >= e.rows
            || c.col >= e.cols
            || c.rowspan > e.rows - c.row
            || c.colspan > e.cols - c.col
            || !c.bbox.finite()
            || c.bbox.w < 0.
            || c.bbox.h < 0.
        {
            return Err(INVALID);
        }
        charge(&mut budget.spans, c.colspan as usize)?;
        records[c.row as usize].cells.push(c);
    }
    // Expire rectangles per column. Gaps have no implied amount. Never
    // expand a vertical span into copies of the printed value.
    let mut occupied = vec![0; e.cols as usize];
    for record in &mut records {
        record.cells.sort_unstable_by_key(|c| c.col);
        for c in &record.cells {
            for until in &mut occupied[c.col as usize..(c.col + c.colspan) as usize] {
                if *until > c.row {
                    return Err(INVALID);
                }
                *until = c.row + c.rowspan;
            }
        }
    }

    let mut caption_rows = Vec::new();
    let (header_rows, header_source) =
        roles::interpret(&mut records, e.cols, &mut caption_rows, &mut review);
    let mut columns: Vec<_> = (0..e.cols)
        .map(|col| Column {
            col,
            path: vec![],
            header_cells: vec![],
            inferred_cells: vec![],
        })
        .collect();
    let headers = &records[..header_rows as usize];
    for (index, row) in headers.iter().enumerate() {
        if caption_rows.contains(&row.row) {
            continue;
        }
        let mut groups = roles::repeated_groups(&headers[index..], e.cols)
            .unwrap_or_default()
            .into_iter();
        for c in &row.cells {
            if c.row + c.rowspan > header_rows {
                review.insert("header_crosses_body".into());
            }
            let name = c.text.trim();
            if name.is_empty() {
                continue;
            }
            let (lo, hi) = groups.next().unwrap_or((c.col, c.col + c.colspan));
            for dest in &mut columns[lo as usize..hi as usize] {
                if dest.col < c.col || dest.col >= c.col + c.colspan {
                    review.insert("inferred_group".into());
                    dest.inferred_cells.push([c.row, c.col]);
                }
                charge(&mut budget.headers, name.len() + 32)?;
                dest.path.push(name.to_owned());
                dest.header_cells.push([c.row, c.col]);
            }
        }
    }
    for k in amounts::suffixes(&records[header_rows as usize..], &columns) {
        let (before, after) = columns.split_at_mut(k);
        let source = &before[k - 1];
        let dest = &mut after[0];
        for (name, &anchor) in source
            .path
            .iter()
            .zip(&source.header_cells)
            .skip(dest.path.len())
        {
            charge(&mut budget.headers, name.len() + 32)?;
            dest.path.push(name.clone());
            dest.header_cells.push(anchor);
            dest.inferred_cells.push(anchor);
            review.insert("inferred_suffix".into());
            review.insert("inferred_group".into());
        }
    }
    review_paths(&columns, &mut review);
    let checks = amounts::check(&mut records, &columns, &mut review);
    Ok(Table {
        element: e.id,
        page: e.page,
        origin: e.origin,
        rows: e.rows,
        cols: e.cols,
        header_rows,
        header_source: header_source.into(),
        caption_rows,
        columns,
        records,
        checks,
        band: None,
        review,
    })
}

// Keep literal paths and cell references even if two displayed dates
// could mean the same day. Match under a common date order and parent.
// A spanning header repeated by expansion is still one printed cell.
fn review_paths(columns: &[Column], review: &mut BTreeSet<String>) {
    let mut dates = BTreeMap::new();
    let mut seen = BTreeMap::new();
    for col in columns {
        if !col.path.is_empty()
            && seen
                .insert(&col.path, &col.header_cells)
                .is_some_and(|previous| previous != &col.header_cells)
        {
            review.insert("duplicate_header_path".into());
        }

        let Some((leaf, parents)) = col.path.split_last() else {
            continue;
        };
        match calendar::readings(leaf) {
            Ok(None) => (),
            Err(()) => {
                review.insert("invalid_header_date".into());
            }
            Ok(Some(pair)) => {
                for (order, day) in pair.into_iter().enumerate() {
                    if let Some(previous) = dates.insert((parents, order, day), leaf)
                        && previous != leaf
                    {
                        review.insert("possible_date_alias".into());
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
