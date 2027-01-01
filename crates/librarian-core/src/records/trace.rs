//! Read one saved cell and its local context. Never infer an address from
//! its text or substitute a neighboring cell for a covered address.
use super::{Budget, Cell, Figure, Kind, LIMIT, Role, Tier, charge, table};
use crate::{
    layout::{Origin, PageInput, Rect},
    studio::{Block, Layer, SourceMap},
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

const MISSING: &str = "Select a visible table and the exact upper-left address of a cell";
const LARGE: &str = "Cell context exceeds the inspection limit";

#[derive(Serialize)]
pub struct CellTrace {
    pub page: u32,
    pub block: String,
    pub origin: Origin,
    pub table_edited: bool,
    pub target: Anchor,
    pub row_role: Kind,
    pub header_source: String,
    pub links: Vec<Anchor>,
    pub amount: Option<Figure>,
    /// OCR conflicts for this physical cell, even if no amount was projected.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub amount_holds: Vec<super::AmountHold>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dot_leader: Option<super::DotLeader>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paired_dash: Option<super::PairedDash>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub printed_price: Option<super::PrintedPrice>,
    pub review: BTreeSet<String>,
}

/// Text belongs to the saved revision. Boxes describe source positions.
/// Edited text need not appear inside its box in the original PDF.
#[derive(Serialize)]
pub struct Anchor {
    pub kind: Relation,
    pub row: u32,
    pub col: u32,
    pub text: String,
    pub bbox: Rect,
    pub edited: bool,
    pub inferred: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    Target,
    Row,
    Section,
    Column,
    Amount,
}

fn anchor(
    block: &Block,
    cell: &Cell,
    kind: Relation,
    inferred: bool,
    left: &mut usize,
) -> Result<Anchor, &'static str> {
    charge(left, cell.text.len()).map_err(|_| LARGE)?;
    Ok(Anchor {
        kind,
        row: cell.row,
        col: cell.col,
        text: cell.text.clone(),
        bbox: cell.bbox,
        edited: block.cell_replaced(cell),
        inferred,
    })
}

fn project_table(
    block: &Block,
    tier: Tier,
    budget: &mut Budget,
    index: Option<&super::optical::Index>,
) -> Result<super::Table, &'static str> {
    let mut projected = table(trace_element(block), tier, budget, index)?;
    if let Some(index) = index {
        super::amounts::references::checked_ocr(&mut projected, index, Some(block));
    }
    if block.edited {
        projected.printed_prices.clear();
    }
    Ok(projected)
}

/// Visible content tables as they stand at one saved revision. The page
/// evidence is shared with cell inspection, including vetoes in other tables.
/// Never infer a continued heading or a printed unit from a different page.
pub fn page_tables(map: &SourceMap, page: u32) -> Result<Vec<super::Table>, &'static str> {
    let input = map
        .input
        .pages
        .iter()
        .find(|p| p.number == page && page != 0)
        .ok_or(MISSING)?;
    let tier = map
        .routing
        .iter()
        .find(|r| r.page == page)
        .map_or(Tier::Review, |r| r.tier);
    let blocks = map
        .blocks
        .iter()
        .filter(|b| b.element.page == page)
        .collect::<Vec<_>>();
    let index = evidence(input, &blocks)?;
    let mut remaining = 8 * 1024 * 1024;
    let mut budget = Budget::default();
    blocks
        .into_iter()
        .filter(|b| content_table(b))
        .map(|block| {
            check_size(&block.element, &mut remaining)?;
            project_table(block, tier, &mut budget, Some(&index))
        })
        .collect()
}

pub fn trace_cell(
    map: &SourceMap,
    page: u32,
    id: &str,
    row: u32,
    col: u32,
) -> Result<CellTrace, &'static str> {
    let mut matches = map.blocks.iter().filter(|b| b.element.id == id);
    let block = matches.next().ok_or(MISSING)?;
    let e = &block.element;
    if page == 0
        || e.page != page
        || id.is_empty()
        || matches.next().is_some()
        || block.removed
        || e.role != Role::Table
        || block.layer != Layer::Content
    {
        return Err(MISSING);
    }
    check_size(e, &mut (8 * 1024 * 1024))?;
    if !e.cells.iter().any(|c| (c.row, c.col) == (row, col)) {
        return Err(MISSING);
    }
    let tier = map
        .routing
        .iter()
        .find(|r| r.page == page)
        .map_or(Tier::Review, |r| r.tier);
    let evidence = page_evidence(map, page)?;
    let mut t = project_table(block, tier, &mut Budget::default(), evidence.as_ref())?;
    let record = &mut t.records[row as usize];
    let mut figures = std::mem::take(&mut record.figures)
        .into_iter()
        .filter(|f| f.parts.contains(&col));
    let amount = figures.next().filter(|_| figures.next().is_none());
    let record = &t.records[row as usize];
    let cell = |r: u32, c: u32| {
        let cells = &t.records.get(r as usize).ok_or(MISSING)?.cells;
        let i = cells
            .binary_search_by_key(&c, |v| v.col)
            .map_err(|_| MISSING)?;
        Ok::<_, &'static str>(&cells[i])
    };
    let selected = cell(row, col)?;
    let mut left = 128 * 1024;
    let target = anchor(block, selected, Relation::Target, false, &mut left)?;
    let mut links = Vec::new();
    let mut add = |c: &Cell, kind, inferred| {
        if (c.row, c.col) != (row, col) {
            if links.len() >= 128 {
                return Err(LARGE);
            }
            links.push(anchor(block, c, kind, inferred, &mut left)?);
        }
        Ok(())
    };
    if let Some(owner) = selected.legend_col {
        add(cell(row, owner)?, Relation::Column, true)?;
    }
    if let Some(c) = record.label_col {
        add(cell(row, c)?, Relation::Row, true)?;
    }
    for &r in &record.section_rows {
        for c in &t.records[r as usize].cells {
            if !c.text.trim().is_empty() {
                add(c, Relation::Section, true)?;
            }
        }
    }
    // A separated sign or currency symbol shares the digit cell's heading.
    // A span across several columns alone cannot select one leaf column.
    let column = amount
        .as_ref()
        .map(|a| a.col)
        .or_else(|| (selected.colspan == 1).then_some(col));
    if row >= t.header_rows
        && let Some(column) = column
    {
        let header = &t.columns[column as usize];
        for &[r, c] in &header.header_cells {
            add(
                cell(r, c)?,
                Relation::Column,
                header.inferred_cells.contains(&[r, c]),
            )?;
        }
    }
    if let Some(a) = &amount {
        for &part in &a.parts {
            add(cell(row, part)?, Relation::Amount, true)?;
        }
    }
    Ok(CellTrace {
        page,
        block: t.element,
        origin: t.origin,
        table_edited: block.edited,
        target,
        row_role: record.role,
        paired_dash: t
            .paired_dashes
            .into_iter()
            .find(|l| (l.row, l.col) == (row, col)),
        dot_leader: t
            .dot_leaders
            .into_iter()
            .find(|l| (l.row, l.col) == (row, col)),
        amount_holds: t
            .amount_holds
            .into_iter()
            .filter(|h| (h.row, h.col) == (row, col))
            .collect(),
        header_source: t.header_source,
        links,
        amount,
        printed_price: t
            .printed_prices
            .into_iter()
            .find(|p| p.row == row && p.col == col),
        review: t.review,
    })
}

// Keep cell inspection and number plans on the same journal projection.
// An old edit without a per-cell history loses every cell's source claim.
fn trace_element(block: &Block) -> crate::layout::Element {
    let mut current = block.element.clone();
    for cell in &mut current.cells {
        if block.cell_replaced(cell) {
            // Span offsets describe the extraction, even after a shorter edit.
            cell.spans.clear();
            if !block.uses_cell_reading(cell) {
                cell.words.clear();
            }
        }
    }
    current
}

fn check_size(e: &crate::layout::Element, content: &mut usize) -> Result<(), &'static str> {
    if e.cells.len() > 65_536 || e.rows > 65_536 || e.cols > 65_536 {
        return Err(LIMIT);
    }
    for c in &e.cells {
        charge(content, c.text.len())?;
        charge(content, c.words.len().saturating_mul(4))?;
        charge(
            content,
            c.spans
                .len()
                .saturating_mul(std::mem::size_of::<crate::layout::Span>()),
        )?;
    }
    e.legend_owners()?;
    Ok(())
}

fn page_evidence(
    map: &SourceMap,
    page: u32,
) -> Result<Option<super::optical::Index>, &'static str> {
    map.input
        .pages
        .iter()
        .find(|p| p.number == page)
        .map(|p| {
            let blocks: Vec<_> = map
                .blocks
                .iter()
                .filter(|b| b.element.page == page)
                .collect();
            evidence(p, &blocks)
        })
        .transpose()
}

fn evidence(p: &PageInput, blocks: &[&Block]) -> Result<super::optical::Index, &'static str> {
    let mut remaining = super::optical::MAX_PAIRS;
    if !p
        .words
        .iter()
        .all(|w| w.valid_native_measurements(p.width, p.height))
    {
        return Err(MISSING);
    }
    // The other side of a conflict can be in a different table.
    // Use the original comma joins, including those since edited.
    // Discarded observations cannot support a positive result.
    let originals = blocks
        .iter()
        .copied()
        .filter(|b| b.element.role == Role::Table)
        .flat_map(|b| {
            b.element
                .cells
                .iter()
                .filter(|c| c.words.len() == 2)
                .map(move |c| (c, b.source_reading(c)))
        });
    let mut discarded = BTreeSet::new();
    for b in blocks {
        if b.removed || (b.edited && b.element.role != Role::Table) {
            discarded.extend(b.element.words.iter().copied());
        }
        for c in b
            .element
            .cells
            .iter()
            .filter(|c| b.removed || b.cell_replaced(c))
        {
            discarded.extend(c.words.iter().copied());
        }
    }
    let mut index = super::optical::examine(&p.words, originals, &discarded, &mut remaining)?;
    index.leaders = super::leaders::current(p, blocks.iter().copied());
    Ok(index)
}

/// Text-free evidence for the local number checker. All indices are on
/// the selected page, even when the other reading is in a different table.
#[derive(Serialize)]
pub struct DisputedNumber {
    pub hold: super::AmountHold,
    pub source_bbox: Rect,
    /// Second OCR owner of this single amount, never a comparison word.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub continuation: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_bbox: Option<Rect>,
}

/// Unresolved table amounts, in page-local word order. An incomplete
/// assessment does not mean the page has no disputes.
#[derive(Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AmountReview {
    pub page: u32,
    pub words: Vec<u32>,
    pub incomplete: bool,
}

fn candidate(p: &PageInput) -> bool {
    p.words.iter().any(|w| {
        w.excluded == Some(crate::layout::Exclusion::Undecodable)
            || (w.origin == Origin::Native && w.text.chars().any(crate::layout::decoding::lost))
    })
}

fn content_table(b: &Block) -> bool {
    b.visible() && b.element.role == Role::Table && b.layer == Layer::Content
}

/// Group once by physical page. Keep witnesses in other tables on the
/// same page, including removed blocks. Never reopen the PDF or run OCR.
pub fn amount_review(map: &SourceMap, only: Option<u32>) -> Vec<AmountReview> {
    let mut pages: BTreeMap<_, _> = map
        .input
        .pages
        .iter()
        .filter(|p| only.is_none_or(|n| n == p.number) && candidate(p))
        .map(|p| (p.number, (p, Tier::Review, Vec::new())))
        .collect();
    if pages.is_empty() {
        return Vec::new();
    }
    for route in &map.routing {
        if let Some((_, tier, _)) = pages.get_mut(&route.page) {
            *tier = route.tier;
        }
    }
    for b in &map.blocks {
        if let Some((_, _, blocks)) = pages.get_mut(&b.element.page) {
            blocks.push(b);
        }
    }
    pages
        .into_iter()
        .filter_map(|(page, (p, tier, blocks))| {
            if !blocks.iter().any(|b| content_table(b)) {
                return None;
            }
            match page_disputes(p, tier, &blocks) {
                Ok(d) if d.is_empty() => None,
                Ok(d) => Some(AmountReview {
                    page,
                    words: d.into_keys().collect(),
                    incomplete: false,
                }),
                Err(_) => Some(AmountReview {
                    page,
                    words: Vec::new(),
                    incomplete: true,
                }),
            }
        })
        .collect()
}

/// A high OCR score cannot resolve an internal numeric contradiction.
pub fn disputed_numbers(
    map: &SourceMap,
    page: u32,
) -> Result<BTreeMap<u32, DisputedNumber>, &'static str> {
    let Some(input) = map
        .input
        .pages
        .iter()
        .find(|p| p.number == page && candidate(p))
    else {
        return Ok(BTreeMap::new());
    };
    let tier = map
        .routing
        .iter()
        .find(|r| r.page == page)
        .map_or(Tier::Review, |r| r.tier);
    let blocks: Vec<_> = map
        .blocks
        .iter()
        .filter(|b| b.element.page == page)
        .collect();
    page_disputes(input, tier, &blocks)
}

fn page_disputes(
    input: &PageInput,
    tier: Tier,
    blocks: &[&Block],
) -> Result<BTreeMap<u32, DisputedNumber>, &'static str> {
    let mut out = BTreeMap::new();
    let index = evidence(input, blocks)?;
    if index.is_empty() {
        return Ok(out);
    }
    let mut remaining = 8 * 1024 * 1024;
    let mut budget = Budget::default();
    for block in blocks.iter().copied().filter(|b| content_table(b)) {
        let e = &block.element;
        check_size(e, &mut remaining)?;
        let t = project_table(block, tier, &mut budget, Some(&index))?;
        for hold in t.amount_holds {
            let rect = |i: u32| {
                input
                    .words
                    .get(i as usize)
                    .map(|w| w.scan_bounds())
                    .ok_or(MISSING)
            };
            let continuation = |word: u32| {
                index
                    .joins
                    .contains(&word)
                    .then_some(word.saturating_add(1))
            };
            let span = |word: u32| -> Result<Rect, &'static str> {
                let first = rect(word)?;
                Ok(if let Some(next) = continuation(word) {
                    first.union(&rect(next)?)
                } else {
                    first
                })
            };
            let other_bbox = match hold.reason {
                super::AmountReason::SignConflict { other_word, .. } => Some(span(other_word)?),
                _ => None,
            };
            let entry = DisputedNumber {
                source_bbox: rect(hold.source_word)?,
                continuation: continuation(hold.word),
                hold,
                other_bbox,
            };
            if out.insert(entry.hold.word, entry).is_some() {
                return Err(MISSING);
            }
        }
    }
    Ok(out)
}
