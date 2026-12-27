//! Treat vision placement as provisional until exported cell ownership agrees.
use super::placing;
use crate::parse::reconstruct;
use anyhow::{Result, ensure};
use librarian_core::layout::{Document, DocumentInput, PageInput, Rect, TableShape, Tier};
use std::collections::BTreeMap;

type Address = (u32, u32, u32, u32);
type Map = BTreeMap<u32, Address>;

fn owners<'a>(cells: impl Iterator<Item = (Address, &'a [u32])>) -> Option<Map> {
    let mut result = Map::new();
    for (slot, words) in cells {
        for &id in words {
            if result.insert(id, slot).is_some() {
                return None;
            }
        }
    }
    Some(result)
}

fn exported(doc: &Document, number: u32, table: &TableShape) -> bool {
    let Some(wanted) = owners(
        table
            .cells
            .iter()
            .map(|c| ((c.row, c.col, c.rowspan, c.colspan), c.words.as_slice())),
    ) else {
        return false;
    };
    !wanted.is_empty()
        && doc.elements.iter().any(|e| {
            e.page == number
                && e.rows == table.rows
                && e.cols == table.cols
                && owners(
                    e.cells
                        .iter()
                        .map(|c| ((c.row, c.col, c.rowspan, c.colspan), c.words.as_slice())),
                )
                .is_some_and(|actual| actual == wanted)
        })
}

fn changed(page: &PageInput, doc: &Document) -> bool {
    page.regions
        .iter()
        .flatten()
        .filter(|r| r.spelled())
        .filter_map(|r| r.table.as_ref())
        .any(|shape| !exported(doc, page.number, shape))
}

/// Roll back the regions on a page if reconstruction changed any assignment.
/// Recheck the rebuilt document because page changes can affect its neighbours.
pub(crate) fn checked_readings(
    input: &mut DocumentInput,
    read: impl FnOnce(&mut DocumentInput) -> Result<()>,
) -> Result<Document> {
    let mut saved: Vec<_> = input.pages.iter().map(|p| p.regions.clone()).collect();
    let eligible: Vec<bool> = input
        .pages
        .iter()
        .map(|p| {
            p.regions
                .iter()
                .flatten()
                .any(|r| r.tabular() && r.table.is_some())
        })
        .collect();
    read(input)?;
    let mut doc = reconstruct(input)?;
    let mut retry = false;
    for (page, original) in input.pages.iter_mut().zip(&mut saved) {
        if changed(page, &doc) {
            page.regions = original.take();
            retry = true;
        }
    }
    if retry {
        doc = reconstruct(input)?;
        if input.pages.iter().any(|p| changed(p, &doc)) {
            for (page, original) in input.pages.iter_mut().zip(saved) {
                if page.regions.iter().flatten().any(|r| r.spelled()) {
                    page.regions = original;
                }
            }
            doc = reconstruct(input)?;
        }
    }
    doc.stats.tiers.clear();
    for (((page, summary), route), candidate) in input
        .pages
        .iter()
        .zip(&mut doc.pages)
        .zip(&mut doc.routing)
        .zip(eligible)
    {
        let adopted = page.regions.iter().flatten().any(|r| r.spelled());
        if adopted || candidate {
            route.reasons.push(if adopted {
                "careful reading used a proposed table layout on this page, verify all cells against the source"
            } else {
                "careful reading retained earlier table layouts on this page, verify all cells against the source"
            }.to_owned());
            route.tier = route.tier.max(Tier::Review);
            summary.tier = route.tier;
        }
        *doc.stats
            .tiers
            .entry(route.tier.name().to_owned())
            .or_default() += 1;
    }
    Ok(doc)
}

/// Check one captured table reading offline against a known crop. None means
/// the earlier extraction should be used. Input must be a fresh one-page parse.
pub fn replay_table_reading(
    input: &mut DocumentInput,
    crop: Rect,
    text: &str,
) -> Result<Option<Document>> {
    ensure!(
        input.pages.len() == 1 && !input.pages[0].regions.iter().flatten().any(|r| r.spelled()),
        "expected one fresh page"
    );
    let doc = checked_readings(input, |source| {
        placing::adopt(&mut source.pages[0], crop, text);
        Ok(())
    })?;
    let n = input.pages[0]
        .regions
        .iter()
        .flatten()
        .filter(|r| r.spelled())
        .count();
    Ok((n == 1).then_some(doc))
}
