//! Treat vision placement as provisional until exported cell ownership agrees.
use super::placing;
use crate::parse::reconstruct;
use anyhow::{Result, ensure};
use librarian_core::layout::{Document, DocumentInput, PageInput, Rect, Route, TableShape, Tier};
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

fn request_review(route: &mut Route, agreement: Option<bool>) {
    // Existing regions might point only to an unrelated figure. An empty
    // list requests whole-page review and keeps stronger tiers intact.
    route.regions.clear();
    if route.tier == Tier::Deterministic {
        route.reasons.clear();
    }
    let reason = match agreement {
        Some(true) => {
            "careful reading matched the earlier table layout, verify all cells against the source"
        }
        Some(false) => {
            "careful reading disagreed with the earlier table layout, retained the earlier reading and requested source review"
        }
        None => {
            "careful reading could not confirm the tables, retained the earlier reading and requested source review"
        }
    };
    route.reasons.push(reason.to_owned());
    route.tier = route.tier.max(Tier::Review);
}

fn same_tables(before: &Document, after: &Document, page: u32) -> bool {
    fn tables(
        doc: &Document,
        number: u32,
    ) -> impl Iterator<Item = (u32, u32, &[librarian_core::layout::Cell])> {
        doc.elements
            .iter()
            .filter(move |e| e.page == number && !e.cells.is_empty())
            .map(|e| (e.rows, e.cols, e.cells.as_slice()))
    }
    let mut other = tables(after, page);
    let mut compared = false;
    for (rows, cols, left) in tables(before, page) {
        let Some((height, width, right)) = other.next() else {
            return false;
        };
        if (rows, cols, left.len()) != (height, width, right.len())
            || left.iter().zip(right).any(|(a, b)| {
                a.row != b.row
                    || a.col != b.col
                    || a.rowspan != b.rowspan
                    || a.colspan != b.colspan
                    || a.header != b.header
                    || a.words != b.words
                    || a.text != b.text
            })
        {
            return false;
        }
        compared = true;
    }
    compared && other.next().is_none()
}

/// Review is advisory. Return the original reconstruction, including its
/// table associations and surrounding text. Only routing metadata can change.
pub(crate) fn checked_readings(
    input: &mut DocumentInput,
    read: impl FnOnce(&mut DocumentInput) -> Result<()>,
) -> Result<Document> {
    Ok(review(input, read)?.0)
}

fn review(
    input: &mut DocumentInput,
    read: impl FnOnce(&mut DocumentInput) -> Result<()>,
) -> Result<(Document, bool)> {
    let mut baseline = reconstruct(input)?;
    let saved: Vec<_> = input.pages.iter().map(|p| p.regions.clone()).collect();
    let trial = read(input).and_then(|_| reconstruct(input));
    let mut agreed = false;
    baseline.stats.tiers.clear();
    for (i, (page, original)) in input.pages.iter_mut().zip(saved).enumerate() {
        let eligible = original
            .iter()
            .flatten()
            .any(|r| r.tabular() && r.table.is_some());
        let proposed = page.regions.iter().flatten().any(|r| r.spelled());
        let agreement = proposed.then(|| {
            trial.as_ref().is_ok_and(|reading| {
                !changed(page, reading) && same_tables(&baseline, reading, page.number)
            })
        });
        page.regions = original;
        let route = &mut baseline.routing[i];
        if eligible || proposed {
            agreed |= agreement == Some(true);
            request_review(route, agreement);
            baseline.pages[i].tier = route.tier;
        }
        *baseline
            .stats
            .tiers
            .entry(route.tier.name().to_owned())
            .or_default() += 1;
    }
    trial?;
    Ok((baseline, agreed))
}

/// Check one captured reading on a known crop. Some means the proposed
/// reading agreed with the original tables. Only the original is returned.
pub fn replay_table_reading(
    input: &mut DocumentInput,
    crop: Rect,
    text: &str,
) -> Result<Option<Document>> {
    ensure!(
        input.pages.len() == 1 && !input.pages[0].regions.iter().flatten().any(|r| r.spelled()),
        "expected one fresh page"
    );
    let (doc, agreed) = review(input, |source| {
        placing::adopt(&mut source.pages[0], crop, text);
        Ok(())
    })?;
    Ok(agreed.then_some(doc))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_covers_the_table_and_preserves_other_warnings() {
        let mut route = Route {
            page: 1,
            tier: Tier::Vision,
            reasons: vec!["figure".into()],
            regions: vec![Rect::new(5., 7., 10., 12.)],
        };
        request_review(&mut route, Some(true));
        assert_eq!(route.tier, Tier::Vision);
        assert!(route.regions.is_empty());
        assert_eq!(route.reasons[0], "figure");
        assert!(route.reasons[1].contains("matched"));
        route.tier = Tier::Deterministic;
        route.reasons = vec!["deterministic".into()];
        request_review(&mut route, None);
        assert_eq!(route.tier, Tier::Review);
        assert_eq!(route.reasons.len(), 1);
        assert!(route.reasons[0].contains("retained"));
    }
}
