//! Supplemental page furniture proposals. Compare physical neighbours, not
//! printed numbers against scan indices. Never split or rewrite an element.
use crate::layout::{
    Document, DocumentInput, Element, Evidence, MarginRow, Origin, PageInput, Rect, Role,
};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

static IDENTIFIER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:isbn|issn|doi|https?|www|ftp)|[@/\\]|\p{L}\.[a-z]{2,}\b|\d(?:[\s‐‑–-]*\d){7}|\.{2,}|…").unwrap()
});

struct Row {
    margin: MarginRow,
    orders: Vec<(u32, Role)>,
}

fn eligible(e: &Element, page: &PageInput) -> bool {
    let b = e.bbox;
    if !matches!(
        e.role,
        Role::Paragraph
            | Role::Heading
            | Role::Hidden
            | Role::Header
            | Role::Footer
            | Role::PageNumber
            | Role::Footnote
    ) || e.evidence == Evidence::Declared
        || e.origin == Origin::Model
        || e.continues
        || !e.cells.is_empty()
        || e.image_asset.is_some()
        || e.text.len() > 512
        || e.text.trim().contains(['\n', '\r'])
        || e.spans.iter().any(|s| s.link.is_some())
        || b.h > page.height * 0.032
        || b.w > page.width * 0.88
        || b.x < -0.01 * page.width
        || b.right() > 1.01 * page.width
    {
        return false;
    }
    // A short string can still belong to a multi-line OCR block. Check the
    // actual source centres when present, including invisible text layers.
    let mut low = b.cy();
    let mut high = low;
    for &id in &e.words {
        let Some(w) = page.words.get(id as usize) else {
            return false;
        };
        if w.rotated || !w.bbox.finite() || w.origin == Origin::Model {
            return false;
        }
        low = low.min(w.bbox.cy());
        high = high.max(w.bbox.cy());
    }
    high - low <= b.h * 0.48
}

fn edge(page: &PageInput, elements: &[&Element], top: bool) -> Option<Row> {
    let depth = |b: Rect| if top { b.cy() } else { page.height - b.cy() };
    let text = elements.iter().copied().filter(|e| {
        let b = e.bbox;
        b.finite()
            && b.w > 0.0
            && b.h > 0.0
            && !e.text.trim().is_empty()
            && !matches!(e.role, Role::Table | Role::Picture)
            && depth(b) >= 0.0
            && depth(b) <= page.height * 0.078
    });
    let first = text
        .clone()
        .min_by(|a, b| depth(a.bbox).total_cmp(&depth(b.bbox)))?;
    let mut parts = Vec::new();
    let mut bounds = first.bbox;
    for e in text {
        if (e.bbox.cy() - first.bbox.cy()).abs() <= 0.55 * first.bbox.h.max(e.bbox.h) {
            if !eligible(e, page) || parts.len() >= 8 {
                return None;
            }
            parts.push(e);
            bounds = bounds.union(&e.bbox);
        }
    }
    if bounds.h > page.height * 0.034 || depth(bounds) > page.height * 0.075 {
        return None;
    }
    // Reject lines still attached to body copy. A scan-sized picture is a
    // backing surface, not evidence that all its text is illustration text.
    let guard = bounds.grow(0.65 * bounds.h);
    for e in elements {
        let b = e.bbox;
        if !b.finite() || parts.iter().any(|p| p.order == e.order) {
            continue;
        }
        if e.role == Role::Picture && b.h >= 0.92 * page.height && b.w >= 0.85 * page.width {
            continue;
        }
        if guard.intersection_area(&b) > 0.0 {
            return None;
        }
    }
    parts.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
    let line = parts
        .iter()
        .map(|e| e.text.trim())
        .collect::<Vec<_>>()
        .join(" ");
    let line = line.trim_matches([' ', '-', '–', '—', '|']);
    if line.is_empty()
        || line.chars().count() > 110
        || IDENTIFIER.is_match(line)
        || line.ends_with(['.', '!', '?', ';', ',', ':'])
        || line.starts_with(['•', '▪', '◦', '*'])
    {
        return None;
    }
    if line.split_whitespace().count() > 15 {
        return None;
    }
    let margin = MarginRow::new(line, bounds, page)?;
    let orders = parts
        .iter()
        .map(|e| (e.order, margin.role(&e.text)))
        .collect();
    Some(Row { margin, orders })
}

/// Additional role assignments keyed by document-wide element order. Missing
/// keys leave the parser's role intact. Input page order defines proximity.
pub(super) fn detect(input: &DocumentInput, doc: &Document) -> BTreeMap<u32, Role> {
    let mut protected = BTreeSet::new();
    for figure in &doc.reading_figures {
        protected.insert(figure.caption_order);
        protected.extend(figure.source_orders.iter().copied());
        protected.extend(figure.parts.iter().map(|e| e.order));
    }
    let mut pages: BTreeMap<u32, Vec<&Element>> = BTreeMap::new();
    for e in &doc.elements {
        if !protected.contains(&e.order) {
            pages.entry(e.page).or_default().push(e);
        }
    }
    let mut result = BTreeMap::new();
    for top in [true, false] {
        let rows: Vec<_> = input
            .pages
            .iter()
            .map(|page| {
                if !page.width.is_finite()
                    || !page.height.is_finite()
                    || page.width <= 0.0
                    || page.height <= 0.0
                {
                    return None;
                }
                edge(page, pages.get(&page.number)?, top)
            })
            .collect();
        for (i, row) in rows.iter().enumerate() {
            let Some(row) = row else { continue };
            if row.margin.supported(i, rows.len(), |j| {
                rows[j].as_ref().map(|other| &other.margin)
            }) {
                result.extend(row.orders.iter().copied());
            }
        }
    }
    result
}
