//! Read one saved cell and its local context. Never infer an address from
//! its text or substitute a neighboring cell for a covered address.
use super::{Budget, Cell, Figure, Kind, LIMIT, Role, Tier, charge, table};
use crate::{
    layout::{Origin, Rect},
    studio::{Block, Layer, SourceMap},
};
use serde::Serialize;
use std::collections::BTreeSet;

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
    if e.cells.len() > 65_536 || e.rows > 65_536 || e.cols > 65_536 {
        return Err(LIMIT);
    }
    if !e.cells.iter().any(|c| (c.row, c.col) == (row, col)) {
        return Err(MISSING);
    }
    let mut content = 8 * 1024 * 1024;
    for c in &e.cells {
        charge(&mut content, c.text.len())?;
        charge(&mut content, c.words.len().saturating_mul(4))?;
        charge(
            &mut content,
            c.spans
                .len()
                .saturating_mul(std::mem::size_of::<crate::layout::Span>()),
        )?;
    }
    // Validate links before dropping any evidence for an edited cell.
    e.legend_owners()?;
    let mut current = e.clone();
    for cell in &mut current.cells {
        if block.cell_replaced(cell) {
            // Span offsets describe the extraction, even after a shorter edit.
            cell.spans.clear();
            cell.words.clear();
        }
    }
    let tier = map
        .routing
        .iter()
        .find(|r| r.page == page)
        .map_or(Tier::Review, |r| r.tier);
    let mut t = table(current, tier, &mut Budget::default())?;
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
        header_source: t.header_source,
        links,
        amount,
        printed_price: t
            .printed_prices
            .into_iter()
            .find(|p| !block.edited && p.row == row && p.col == col),
        review: t.review,
    })
}
