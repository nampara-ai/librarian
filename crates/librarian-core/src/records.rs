//! Lossless table projections over a completed parse. Interpretations never
//! replace a cell. A cell address is scoped to the exact layout artifact.
mod amounts;
mod bands;
mod continuation;
pub(crate) mod leaders;
pub use leaders::{DotLeader, PairedDash};
mod optical;
mod prices;
pub use optical::{
    AmountHold, AmountReason, CommaEvidence, OpticalCheck, Witness, corroborated_numbers,
};
mod units;
pub use units::PrintedUnit;
mod roles;
mod schedules;
pub use schedules::{PrintedColumn, PrintedRow, PrintedSlot, PrintedText, Schedule, ScheduleCheck};
mod trace;
pub use trace::{
    AmountReview, Anchor, CellTrace, DisputedNumber, Relation, amount_review, disputed_numbers,
    page_tables, trace_cell,
};

use crate::layout::{self, Cell, Document, Element, Role, Tier};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub use amounts::{Check, Figure, PrintedPrice, Swap};
pub use bands::{Band, Link};
pub use continuation::UnitSource;
pub use roles::Kind;

pub const MAX_BYTES: usize = 128 * 1024 * 1024;
const LIMIT: &str = "Table dimensions or expanded header paths exceed the records limit";
const INVALID: &str = "Invalid table coordinates or overlapping cells";
const SOURCE: &str = "Invalid or repeated source reference in parse layout";

#[derive(Deserialize)]
struct Input {
    source_blake3: String,
    document: Document,
    // Compact layouts omit these. Digital readers can write an empty list
    // even when the document summaries count many words.
    pages: Option<Vec<WordPage>>,
}

#[derive(Deserialize)]
struct WordPage {
    number: u32,
    width: Option<f32>,
    height: Option<f32>,
    words: Vec<WordSlot>,
}

// Validate the saved word shape without retaining a second transcript.
#[derive(Deserialize)]
struct SavedWord {
    text: String,
    origin: Option<layout::Origin>,
    confidence: Option<serde::de::IgnoredAny>,
    native_measurements: Option<serde::de::IgnoredAny>,
    excluded: Option<layout::Exclusion>,
    bbox: layout::Rect,
}

#[derive(Deserialize)]
#[serde(from = "SavedWord")]
struct WordSlot {
    valid_box: bool,
    explicit_origin: bool,
    scored: bool,
    damaged: bool,
    optical: bool,
    claimed: bool,
}

impl From<SavedWord> for WordSlot {
    fn from(word: SavedWord) -> Self {
        Self {
            valid_box: valid_box(word.bbox),
            explicit_origin: word.origin.is_some(),
            scored: word.confidence.is_some(),
            damaged: word.native_measurements.is_some()
                || word.excluded == Some(layout::Exclusion::Undecodable)
                || (word.origin == Some(layout::Origin::Native)
                    && word.text.chars().any(layout::decoding::lost)),
            optical: word.origin == Some(layout::Origin::Ocr),
            claimed: false,
        }
    }
}

#[derive(Serialize, JsonSchema)]
pub struct Report {
    pub schema: String,
    pub layout_blake3: String,
    /// Digest declared by the layout.
    pub source_blake3: String,
    /// True only when an explicitly supplied file matched source_blake3.
    /// The match establishes no claim about the accuracy or authorship of the layout.
    pub source_verified: bool,
    pub format: String,
    pub tables: Vec<Table>,
    /// Optional, independent review of printed financial schedules.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule_checks: Option<Vec<ScheduleCheck>>,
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
    pub columns: Vec<Column>,
    /// Separate reference to omitted unit labels. Physical header coordinates
    /// always point into this table, even on a continuation page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit_source: Option<UnitSource>,
    /// Exact note between this table and its title. No amount is rescaled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub printed_unit: Option<PrintedUnit>,
    /// Measured dot runs on the original page. Cell text and ownership are unchanged.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dot_leaders: Vec<DotLeader>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub paired_dashes: Vec<PairedDash>,
    pub records: Vec<Row>,
    pub checks: Vec<Check>,
    /// Source disagreements retained for review and excluded from arithmetic.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub amount_holds: Vec<AmountHold>,
    /// Same-row observations with no inferred heading or arithmetic role.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub printed_prices: Vec<PrintedPrice>,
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

impl Default for Budget {
    fn default() -> Self {
        Self {
            axes: 500_000,
            spans: 4_000_000,
            headers: 8 * 1024 * 1024,
        }
    }
}

fn charge(remaining: &mut usize, n: usize) -> Result<(), &'static str> {
    *remaining = remaining.checked_sub(n).ok_or(LIMIT)?;
    Ok(())
}

fn valid_box(r: layout::Rect) -> bool {
    // Zero boxes are normal for digital tables. Rotated or cropped text
    // need not lie wholly inside the page or the cell's drawn rectangle.
    r.finite() && r.w >= 0. && r.h >= 0. && r.right().is_finite() && r.bottom().is_finite()
}

fn check_references(
    doc: &Document,
    pages: &BTreeMap<u32, &layout::PageSummary>,
    positioned: Vec<WordPage>,
) -> Result<(), &'static str> {
    // Allocate ownership only for actual word slots, never a declared count.
    if !positioned.is_empty() && positioned.len() != pages.len() {
        return Err(SOURCE);
    }
    let mut slots = BTreeMap::new();
    for p in positioned {
        let summary = pages.get(&p.number).ok_or(SOURCE)?;
        if p.words.len() != summary.words as usize
            || p.width.is_some_and(|w| w != summary.width)
            || p.height.is_some_and(|h| h != summary.height)
            || slots.insert(p.number, p.words).is_some()
        {
            return Err(SOURCE);
        }
    }
    let mut ids = BTreeSet::new();
    for e in &doc.elements {
        if e.id.trim().is_empty()
            || !ids.insert(e.id.as_str())
            || !pages.contains_key(&e.page)
            || (e.role != Role::Table && (!e.cells.is_empty() || e.rows != 0 || e.cols != 0))
        {
            return Err(SOURCE);
        }
        // Reconstruction counts cell words once. Check the table's
        // aggregate, when present, before projection sorts the cells.
        let cells = e.cells.iter().flat_map(|c| &c.words);
        let direct = if e.cells.is_empty() {
            e.words.as_slice()
        } else {
            if !e.words.is_empty() && e.words.iter().ne(cells.clone()) {
                return Err(SOURCE);
            }
            &[]
        };
        let page = slots
            .get_mut(&e.page)
            .map(Vec::as_mut_slice)
            .unwrap_or_default();
        for &id in direct.iter().chain(cells) {
            let word = page.get_mut(id as usize).ok_or(SOURCE)?;
            if word.claimed || (e.role == Role::Table && !word.valid_box) {
                return Err(SOURCE);
            }
            word.claimed = true;
        }
    }
    if slots.values().flatten().any(|word| !word.claimed) {
        return Err(SOURCE);
    }
    Ok(())
}

// The Office builder can save a character discrepancy as a page-one
// finding. Only that specific recorded discrepancy is a review result.
fn reported_character_mismatch(doc: &Document) -> bool {
    let s = &doc.stats;
    let reason = format!(
        "{} characters in the file and {} in the result; compare with the original",
        s.chars_in, s.chars_out
    );
    doc.format != "pdf"
        && s.hyphens_removed == 0
        && s.hyphens_kept == 0
        && doc.pages.iter().all(|p| p.width == 0. && p.height == 0.)
        && doc
            .pages
            .first()
            .is_some_and(|p| p.number == 1 && p.tier == Tier::Review)
        && doc
            .routing
            .first()
            .is_some_and(|r| r.page == 1 && r.tier == Tier::Review && r.reasons.contains(&reason))
}

/// Read the exact bytes of a parse artifact, including any newline. The
/// source digest is a declaration from that artifact. Pin the layout digest
/// to the successful parse receipt when a caller needs an integrity check.
pub fn project(bytes: &[u8], expected: Option<&str>) -> Result<Report, &'static str> {
    read_layout(bytes, expected, false)
}

pub(crate) fn layout_digest(bytes: &[u8], expected: Option<&str>) -> Result<String, &'static str> {
    if bytes.len() > MAX_BYTES {
        return Err("Parse layout exceeds 128 MiB");
    }
    let digest = blake3::hash(bytes).to_hex().to_string();
    if expected.is_some_and(|expected| expected != digest) {
        return Err("Layout digest differs from the expected parse receipt");
    }
    Ok(digest)
}

pub(crate) fn validate_document(
    doc: &Document,
    source_blake3: &str,
    positioned: bool,
) -> Result<bool, &'static str> {
    let stats = &doc.stats;
    let character_mismatch = stats
        .chars_out
        .checked_add(u64::from(stats.hyphens_removed))
        != Some(stats.chars_in);
    if doc.schema != layout::SCHEMA
        || blake3::Hash::from_hex(source_blake3).is_err()
        || stats.elements as usize != doc.elements.len()
        || stats.pages as usize != doc.pages.len()
        || u64::from(stats.words) != doc.pages.iter().map(|p| u64::from(p.words)).sum::<u64>()
        || stats.unassigned_words != 0
        || stats.duplicated_words != 0
        || (character_mismatch && (positioned || !reported_character_mismatch(doc)))
    {
        return Err("Unsupported layout or inconsistent parse accounting");
    }
    Element::check_legend_sources(doc.elements.iter()).map_err(|_| SOURCE)?;
    Ok(character_mismatch)
}

// Borrow the page summaries alone so the records path can consume each table in place.
pub(crate) fn index_pages(
    summaries: &[layout::PageSummary],
) -> Result<BTreeMap<u32, &layout::PageSummary>, &'static str> {
    let pages: BTreeMap<_, _> = summaries.iter().map(|p| (p.number, p)).collect();
    if pages.len() != summaries.len()
        || pages.contains_key(&0)
        || summaries
            .iter()
            .any(|p| !p.width.is_finite() || !p.height.is_finite() || p.width < 0. || p.height < 0.)
    {
        return Err(SOURCE);
    }
    Ok(pages)
}

fn read_layout(
    bytes: &[u8],
    expected: Option<&str>,
    require_origin: bool,
) -> Result<Report, &'static str> {
    let digest = layout_digest(bytes, expected)?;
    let Input {
        source_blake3,
        document: doc,
        pages: positioned,
    } = serde_json::from_slice(bytes).map_err(|_| "Expected a parse layout JSON file")?;
    let positioned = positioned.unwrap_or_default();
    if require_origin
        && (positioned.is_empty()
            || positioned
                .iter()
                .flat_map(|p| &p.words)
                .any(|word| !word.explicit_origin))
    {
        return Err(
            "Schedule checks require a positioned PDF layout with explicit word origins from parse --words",
        );
    }
    let character_mismatch = validate_document(&doc, &source_blake3, !positioned.is_empty())?;
    let pages = index_pages(&doc.pages)?;
    let priced = doc.format == "pdf"
        && !positioned.is_empty()
        && positioned
            .iter()
            .all(|p| p.words.iter().all(|w| w.explicit_origin));
    let inspect = doc.format == "pdf"
        && doc.elements.iter().any(|e| e.role == Role::Table)
        && positioned.iter().any(|p| p.words.iter().any(|w| w.damaged));
    // Require an explicit score in the original layout before a
    // disputed observation can contribute to a numeric value.
    let scored: BTreeSet<_> = positioned
        .iter()
        .filter(|p| inspect && p.words.iter().all(|w| !w.optical || w.scored))
        .map(|p| p.number)
        .collect();
    check_references(&doc, &pages, positioned)?;
    let evidence = if inspect {
        Some(serde_json::from_slice::<bands::Pages>(bytes).map_err(|_| SOURCE)?)
    } else {
        None
    };
    let mut remaining = optical::MAX_PAIRS;
    let mut risks = BTreeMap::new();
    let mut tables: BTreeMap<_, Vec<_>> = BTreeMap::new();
    let mut joins: BTreeMap<_, Vec<_>> = BTreeMap::new();
    if evidence.is_some() {
        for element in doc.elements.iter().filter(|e| e.role == Role::Table) {
            tables.entry(element.page).or_default().push(element);
            joins.entry(element.page).or_default().extend(
                element
                    .cells
                    .iter()
                    .filter(|c| c.words.len() == 2)
                    .map(|c| (c, c.text.as_str())),
            );
        }
    }
    for page in evidence.iter().flat_map(|v| &v.pages) {
        let info = pages.get(&page.number).ok_or(SOURCE)?;
        if !page
            .words
            .iter()
            .all(|w| w.valid_native_measurements(info.width, info.height))
        {
            return Err(SOURCE);
        }
        let mut index = optical::examine(
            &page.words,
            joins.remove(&page.number).unwrap_or_default(),
            &BTreeSet::new(),
            &mut remaining,
        )?;
        index.leaders = leaders::locate(
            &page.words,
            info.width,
            info.height,
            tables
                .remove(&page.number)
                .into_iter()
                .flatten()
                .flat_map(|e| e.cells.iter().map(move |c| (e.id.as_str(), c, true))),
        );
        if !index.is_empty() || !index.leaders.is_empty() {
            risks.insert(page.number, index);
        }
    }
    let mut result = Vec::new();
    let mut budget = Budget::default();
    let mut cells = 0;
    let captions = continuation::captions(&doc.elements);
    let mut notes = if priced && !character_mismatch {
        units::candidates(&doc.elements)
    } else {
        BTreeMap::new()
    };
    for e in doc.elements {
        if e.role != Role::Table {
            continue;
        }
        let page = pages.get(&e.page).ok_or(SOURCE)?;
        cells += e.cells.len();
        let mut projected = table(e, page.tier, &mut budget, risks.get(&page.number))?;
        if projected.header_rows > 0 && projected.header_source == "layout" {
            projected.printed_unit = notes.remove(&projected.element);
        }
        if character_mismatch {
            projected.review.insert("character_count_mismatch".into());
        }
        result.push(projected);
    }
    continuation::link(&mut result, captions);
    if priced && !character_mismatch {
        for table in &mut result {
            if scored.contains(&table.page)
                && let Some(index) = risks.get(&table.page)
            {
                amounts::references::checked_ocr(table, index, None);
            }
        }
    }
    if priced {
        prices::verify(&mut result, bytes, evidence.as_ref())
    } else {
        for table in &mut result {
            table.printed_prices.clear()
        }
    }
    Ok(Report {
        schema: "librarian-records-v1".into(),
        layout_blake3: digest,
        source_blake3,
        source_verified: false,
        format: doc.format,
        tables: result,
        schedule_checks: None,
        cells,
        pages: doc.pages,
    })
}

/// Supplement the ordinary records with PDF word and rule evidence.
pub fn check_bands(bytes: &[u8], expected: Option<&str>) -> Result<Report, &'static str> {
    let mut report = project(bytes, expected)?;
    bands::attach(&mut report, bytes)?;
    Ok(report)
}

/// Match the exact file associated with a layout. A matching digest says
/// nothing about the accuracy or authorship of the projected cells.
pub fn verify_source(
    report: &mut Report,
    source: impl std::io::Read,
    len: u64,
) -> Result<(), &'static str> {
    report.source_verified = false;
    match_source(&report.source_blake3, source, len)?;
    report.source_verified = true;
    Ok(())
}

pub(crate) fn match_source(
    declared: &str,
    source: impl std::io::Read,
    len: u64,
) -> Result<(), &'static str> {
    let mut hash = blake3::Hasher::new();
    let size = std::io::copy(&mut source.take(len.saturating_add(1)), &mut hash)
        .map_err(|_| "Cannot read original source")?;
    if size != len {
        return Err("Source size changed while reading");
    }
    if !hash.finalize().to_hex().eq_ignore_ascii_case(declared) {
        return Err("Source digest differs from the declaration in the parse layout");
    }
    Ok(())
}

/// Reconstruct the ordinary report from a pinned layout, compare the
/// original bytes and then attach separate candidates. Never trust an
/// externally supplied report or a caller's source_verified flag.
pub fn check_schedules(
    bytes: &[u8],
    receipt: &str,
    source: impl std::io::Read,
    len: u64,
    bands: bool,
) -> Result<Report, &'static str> {
    let mut report = read_layout(bytes, Some(receipt), true)?;
    verify_source(&mut report, source, len)?;
    if bands {
        bands::attach(&mut report, bytes)?;
    }
    schedules::attach(&mut report, bytes)?;
    Ok(report)
}

fn table(
    e: Element,
    tier: Tier,
    budget: &mut Budget,
    evidence: Option<&optical::Index>,
) -> Result<Table, &'static str> {
    if !valid_box(e.bbox) || (e.rows == 0) != (e.cols == 0) {
        return Err(INVALID);
    }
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
    e.legend_owners().map_err(|_| INVALID)?;
    let adjacent = layout::tables::parallel::headings(&e).is_some();
    if adjacent {
        review.insert("check_parallel_schedules".into());
    }
    for c in e.cells {
        if c.rowspan == 0
            || (c.legend_col.is_some() && e.source_figure.is_none())
            || c.colspan == 0
            || c.row >= e.rows
            || c.col >= e.cols
            || c.rowspan > e.rows - c.row
            || c.colspan > e.cols - c.col
            || !valid_box(c.bbox)
            || c.spans.iter().any(|s| {
                s.start >= s.end
                    || !c.text.is_char_boundary(s.start as usize)
                    || !c.text.is_char_boundary(s.end as usize)
            })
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

    let (header_rows, header_source) = roles::interpret(&mut records, e.cols, &mut review);
    if records
        .iter()
        .any(|r| r.row >= header_rows && r.cells.iter().any(|c| c.legend_col.is_some()))
    {
        return Err(INVALID);
    }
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
        let mut groups = roles::repeated_groups(&headers[index..], e.cols)
            .unwrap_or_default()
            .into_iter();
        for c in &row.cells {
            if c.row + c.rowspan > header_rows {
                review.insert("header_crosses_body".into());
            }
            if let Some(owner) = c.legend_col {
                let key = &row.cells[row
                    .cells
                    .binary_search_by_key(&owner, |k| k.col)
                    .map_err(|_| INVALID)?];
                let name = key.text.trim();
                if !name.is_empty() {
                    charge(&mut budget.headers, name.len() + 32)?;
                    let dest = &mut columns[c.col as usize];
                    dest.path.push(name.to_owned());
                    dest.header_cells.push([key.row, key.col]);
                    dest.inferred_cells.push([key.row, key.col]);
                }
                continue;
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
    let mut seen = BTreeMap::new();
    for col in &columns {
        if !col.path.is_empty()
            && seen
                .insert(&col.path, &col.header_cells)
                .is_some_and(|previous| previous != &col.header_cells)
        {
            review.insert("duplicate_header_path".into());
        }
    }
    // Digits in a broken native mapping can be coincidental ASCII. A
    // routed page alone is insufficient evidence: require substantial
    // character loss in this table or in its own headings. Retain every
    // printed cell and source address for a subsequent optical read.
    let damaged = |rows: &[Row]| {
        layout::decoding::severe_glyph_loss(
            rows.iter()
                .flat_map(|r| r.cells.iter().map(|c| c.text.as_str())),
        )
    };
    let unreadable = e.origin == layout::Origin::Native
        && tier != Tier::Deterministic
        && (damaged(headers) || damaged(&records));
    let amount_holds = optical::holds(&records, evidence);
    if !amount_holds.is_empty() {
        review.insert("ambiguous_amount".into());
        for hold in &amount_holds {
            review.insert(
                match hold.reason {
                    AmountReason::DamagedEncoding => "damaged_native_number",
                    AmountReason::DigitMapping => "ocr_digit_mapping",
                    AmountReason::ConflictingDigits => "ocr_conflicting_digits",
                    AmountReason::GroupSeparator => "ocr_group_separator",
                    AmountReason::RaisedPrefix => "ocr_raised_prefix",
                    AmountReason::SignConflict { .. } => "ocr_sign_conflict",
                }
                .into(),
            );
        }
    }
    let checks = if unreadable {
        review.insert("unreadable_table_encoding".into());
        Vec::new()
    } else if adjacent {
        Vec::new()
    } else {
        amounts::check(&mut records, &columns, &mut review, &amount_holds)
    };
    let printed_prices = if !unreadable
        && amount_holds.is_empty()
        && header_rows == 0
        && e.cols == 2
        && e.origin == layout::Origin::Native
        && !records.iter().flat_map(|r| &r.cells).any(|c| c.header)
    {
        amounts::printed_prices(&records)
    } else {
        Vec::new()
    };
    Ok(Table {
        paired_dashes: evidence
            .and_then(|index| index.leaders.get(&e.id))
            .into_iter()
            .flat_map(|cs| cs.dashes.values().copied())
            .collect(),
        dot_leaders: evidence
            .and_then(|index| index.leaders.get(&e.id))
            .into_iter()
            .flat_map(|cs| cs.dots.values().copied())
            .collect(),
        amount_holds,
        printed_prices,
        element: e.id,
        page: e.page,
        origin: e.origin,
        rows: e.rows,
        cols: e.cols,
        header_rows,
        header_source: header_source.into(),
        columns,
        records,
        checks,
        unit_source: None,
        printed_unit: None,
        band: None,
        review,
    })
}

#[cfg(test)]
mod tests;
