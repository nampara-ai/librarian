//! Export careful table readings and request review of every table they cover.
use super::placing;
use crate::parse::reconstruct;
use anyhow::{Result, ensure};
use librarian_core::layout::{Cell, Document, DocumentInput, Rect, Role, Route, Tier};

/// The tables of a page as the document exports them.
pub(crate) fn tables(doc: &Document, page: u32) -> impl Iterator<Item = Rect> {
    doc.elements
        .iter()
        .filter(move |e| e.page == page && e.role == Role::Table && e.rows * e.cols > 1)
        .map(|e| e.bbox)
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
            "careful reading replaced the earlier table layout, verify all cells against the source"
        }
        None => {
            "careful reading could not confirm the tables, retained the earlier reading and requested source review"
        }
    };
    route.reasons.push(reason.to_owned());
    route.tier = route.tier.max(Tier::Review);
}

fn same_tables(before: &Document, after: &Document, page: u32) -> bool {
    fn tables(doc: &Document, number: u32) -> impl Iterator<Item = (u32, u32, &[Cell])> {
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

/// Read the tables of a document again and export the result. The words come
/// from the page in either case. A second reading decides which cell holds a
/// word, and that is not proof, so each page with a table goes to review.
pub(crate) fn checked_readings(
    input: &mut DocumentInput,
    read: impl FnOnce(&mut DocumentInput, &Document) -> Result<()>,
) -> Result<Document> {
    let before = reconstruct(input)?;
    read(input, &before)?;
    let mut after = reconstruct(input)?;
    after.stats.tiers.clear();
    for (i, page) in input.pages.iter().enumerate() {
        let proposed = page.regions.iter().flatten().any(|r| r.spelled());
        if proposed || tables(&before, page.number).next().is_some() {
            let agreement = proposed.then(|| same_tables(&before, &after, page.number));
            let route = &mut after.routing[i];
            request_review(route, agreement);
            after.pages[i].tier = route.tier;
        }
    }
    for route in &after.routing {
        let name = route.tier.name().to_owned();
        *after.stats.tiers.entry(name).or_default() += 1;
    }
    Ok(after)
}

/// Place one captured reading on a known crop. None means that the page does
/// not support the reading and keeps its earlier tables.
pub fn replay_table_reading(
    input: &mut DocumentInput,
    crop: Rect,
    text: &str,
) -> Result<Option<Document>> {
    ensure!(
        input.pages.len() == 1 && !input.pages[0].regions.iter().flatten().any(|r| r.spelled()),
        "expected one fresh page"
    );
    let document = checked_readings(input, |source, before| {
        let page = &mut source.pages[0];
        let found: Vec<Rect> = tables(before, page.number).collect();
        placing::adopt(page, &found, crop, text);
        Ok(())
    })?;
    let placed = input.pages[0].regions.iter().flatten().any(|r| r.spelled());
    Ok(placed.then_some(document))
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
