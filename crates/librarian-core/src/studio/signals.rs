//! Specific, addressable extraction findings. Origin and verification status
//! belong on evidence, never as a repeated task for every OCR block.
use super::{Block, Coverage, DocumentInput, PageKind};
use crate::layout::{Exclusion, Origin, Role};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    NoTextLayer,
    UnreadRaster,
    UnplacedOcr,
    /// Located source words absent from content, figures or running matter.
    UnplacedText,
    DuplicatePlacement,
    VectorPage,
    FormFields,
    SignatureFields,
    Annotations,
    RedactionAnnotations,
    RedactionOverlap,
    RedactionCheckIncomplete,
    OverlaySurveyIncomplete,
    CoveredText,
    NoTextRecognized,
    UnmappedGlyphs,
    TabularDigits,
    ConflictingReadings,
    LowConfidence,
    AmbiguousTable,
    RaisedMark,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct Finding {
    pub page: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<String>,
    pub reason: Reason,
    /// Number of relevant characters, words or cells.
    pub count: usize,
    /// Word indexes within the original page, including displaced readings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<u32>,
}

/// A current destination for an original extraction finding. The count
/// covers only the part of that finding routed to this destination.
/// No block means the operator must inspect the page before selecting text.
#[derive(Debug, Clone, Copy)]
pub struct FindingTarget<'a> {
    pub page: u32,
    pub block: Option<&'a str>,
    pub count: usize,
}

impl super::SourceMap {
    /// Resolve the original evidence against this revision. Splits, joins
    /// and removals change ownership while the findings stay immutable.
    /// A unique destination is a navigation hint, never edit permission.
    pub fn finding_targets<'a>(&'a self, entries: &[&'a Finding]) -> Vec<FindingTarget<'a>> {
        use std::collections::{BTreeMap, BTreeSet};
        enum Owner<'a> {
            Unseen,
            Unique(&'a str),
            Shared,
        }
        let supported = |f: &Finding| {
            matches!(
                f.reason,
                Reason::LowConfidence | Reason::RaisedMark | Reason::ConflictingReadings
            ) && !f.words.is_empty()
                && f.words.len() == f.count
        };
        let host = |f: &Finding, slot: u32| {
            let words = &self.input.pages.get(f.page.checked_sub(1)? as usize)?.words;
            let exclusion = words.get(slot as usize)?.excluded;
            match (f.reason, exclusion) {
                (Reason::ConflictingReadings, Some(Exclusion::OcrConflict(other))) => words
                    .get(other as usize)?
                    .excluded
                    .is_none()
                    .then_some(other),
                (Reason::LowConfidence | Reason::RaisedMark, None) => Some(slot),
                _ => None,
            }
        };

        // Limit the index to requested slots and tables, even for a book.
        let mut owners = BTreeMap::new();
        let mut tables = BTreeSet::new();
        for &f in entries {
            if supported(f) {
                for &slot in &f.words {
                    if let Some(word) = host(f, slot) {
                        owners.insert((f.page, word), Owner::Unseen);
                    }
                }
            }
        }
        let needs_tables = entries.iter().any(|f| f.reason == Reason::AmbiguousTable);
        if needs_tables || !owners.is_empty() {
            for b in self.blocks.iter().filter(|b| b.visible()) {
                let e = &b.element;
                let id = e.id.as_str();
                if needs_tables && e.role == Role::Table {
                    tables.insert((e.page, id));
                }
                if !owners.is_empty() {
                    for word in b.source_slots() {
                        if let Some(owner) = owners.get_mut(&(e.page, word)) {
                            match owner {
                                Owner::Unseen => *owner = Owner::Unique(id),
                                Owner::Unique(first) if *first != id => *owner = Owner::Shared,
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        let mut targets = Vec::with_capacity(entries.len());
        for &f in entries {
            let page = f.page;
            if !supported(f) {
                let block = f.block.as_deref().filter(|&id| {
                    f.reason == Reason::AmbiguousTable
                        && f.words.is_empty()
                        && tables.contains(&(page, id))
                });
                targets.push(FindingTarget {
                    page,
                    block,
                    count: f.count,
                });
                continue;
            }
            let mut counts = BTreeMap::new();
            for &slot in &f.words {
                let target = host(f, slot).and_then(|word| match owners.get(&(page, word)) {
                    Some(Owner::Unique(id)) => Some(*id),
                    _ => None,
                });
                *counts.entry(target).or_insert(0) += 1;
            }
            targets.extend(counts.into_iter().map(|(block, count)| FindingTarget {
                page,
                block,
                count,
            }));
        }
        targets
    }
}

pub(super) fn assess(
    input: &DocumentInput,
    blocks: &[Block],
    coverage: &[Coverage],
) -> Vec<Finding> {
    let mut issues = Vec::new();
    let mut by_page = blocks.iter().peekable();
    for (p, c) in input.pages.iter().zip(coverage) {
        let mut add = |reason, count, words| {
            issues.push(Finding {
                page: p.number,
                block: None,
                reason,
                count,
                words,
            })
        };
        if let Some(survey) = &c.overlays {
            for (reason, count) in [
                (
                    Reason::FormFields,
                    survey.fields.saturating_sub(survey.signatures),
                ),
                (Reason::SignatureFields, survey.signatures),
                (
                    Reason::Annotations,
                    survey.annotations.saturating_sub(survey.redactions),
                ),
                (Reason::RedactionAnnotations, survey.redactions),
                (
                    Reason::OverlaySurveyIncomplete,
                    usize::from(!survey.complete),
                ),
            ] {
                if count > 0 {
                    add(reason, count, Vec::new());
                }
            }
        }
        // A source map can be intact while its readable projection silently
        // drops a whole paragraph. Account for slots after all projections.
        // An annotation can contain lettering, be transparent or be pending.
        // Flag possible exposure independently of the pixel exclusion rule.
        if let Some(survey) = &p.overlays {
            let areas: Vec<_> = survey
                .items
                .iter()
                .filter(|a| a.kind == crate::layout::OverlayKind::Redaction)
                .filter_map(|a| a.bbox)
                .collect();
            if !areas.is_empty() {
                let mut hit = Vec::new();
                let mut budget = 4_000_000usize;
                'scan: for (i, word) in p.words.iter().enumerate() {
                    for area in &areas {
                        if budget == 0 {
                            add(Reason::RedactionCheckIncomplete, 1, vec![]);
                            break 'scan;
                        }
                        budget -= 1;
                        if area.intersection_area(&word.bbox) > 0. {
                            hit.push(i as u32);
                            break;
                        }
                    }
                }
                if !hit.is_empty() {
                    add(Reason::RedactionOverlap, hit.len(), hit);
                }
            }
        }
        let mut owners = vec![0_u8; p.words.len()];
        while let Some(b) = by_page.next_if(|b| b.element.page == p.number) {
            if b.visible() || b.layer == super::Layer::Running {
                for &i in &b.element.words {
                    if let Some(n) = owners.get_mut(i as usize) {
                        *n = n.saturating_add(1);
                    }
                }
            }
        }
        let mut missing = Vec::new();
        let mut repeated = Vec::new();
        for (i, (word, owners)) in p.words.iter().zip(owners).enumerate() {
            if word.excluded.is_some() || word.text.trim().is_empty() {
                continue;
            }
            if owners == 0 {
                missing.push(i as u32);
            }
            if owners > 1 {
                repeated.push(i as u32);
            }
        }
        for (reason, ids) in [
            (Reason::UnplacedText, missing),
            (Reason::DuplicatePlacement, repeated),
        ] {
            if !ids.is_empty() {
                add(reason, ids.len(), ids);
            }
        }
        if c.kind == PageKind::ImageOnly {
            let read = p
                .raster_regions
                .iter()
                .any(|r| r.status == crate::layout::RasterStatus::NoText);
            add(
                if read {
                    Reason::NoTextRecognized
                } else {
                    Reason::NoTextLayer
                },
                c.images,
                vec![],
            );
        }
        if c.kind == PageKind::VectorOnly {
            add(Reason::VectorPage, 1, vec![]);
        }
        if c.kind != PageKind::ImageOnly {
            use crate::layout::RasterStatus;
            let (mut unread, mut missed) = (0, 0);
            for r in &p.raster_regions {
                if !p.needs_reading(r.bbox) {
                    continue;
                }
                match r.status {
                    RasterStatus::Unread => unread += 1,
                    RasterStatus::NoText => missed += 1,
                    _ => {}
                }
            }
            if unread > 0 {
                add(Reason::UnreadRaster, unread, vec![]);
            }
            if missed > 0 {
                add(Reason::NoTextRecognized, missed, vec![]);
            }
        }
        let excluded = |reason| {
            p.words
                .iter()
                .enumerate()
                .filter_map(|(i, w)| (w.excluded == Some(reason)).then_some(i as u32))
                .collect::<Vec<_>>()
        };
        for (reason, words) in [
            (Reason::CoveredText, excluded(Exclusion::Covered)),
            (Reason::UnplacedOcr, excluded(Exclusion::UnanchoredOcr)),
        ] {
            if !words.is_empty() {
                add(reason, words.len(), words);
            }
        }
        let digits: Vec<u32> = p
            .words
            .iter()
            .enumerate()
            .filter(|(_, w)| !w.tabular_digits.is_empty() && w.excluded.is_none())
            .map(|(i, _)| i as u32)
            .collect();
        if !digits.is_empty() {
            let count = digits
                .iter()
                .map(|&i| p.words[i as usize].tabular_digits.len())
                .sum();
            add(Reason::TabularDigits, count, digits);
        }
        if p.bad_chars > 0 {
            add(Reason::UnmappedGlyphs, p.bad_chars as usize, vec![]);
        }
    }
    for b in blocks {
        let e = &b.element;
        let p = &input.pages[e.page as usize - 1];
        let mut add = |reason, count, words| {
            issues.push(Finding {
                page: e.page,
                block: Some(e.id.clone()),
                reason,
                count,
                words,
            })
        };
        let conflicts: Vec<_> = e
            .words
            .iter()
            .copied()
            .filter(|&i| {
                matches!(
                    p.words[i as usize].excluded,
                    Some(Exclusion::OcrConflict(_))
                )
            })
            .collect();
        if !conflicts.is_empty() {
            add(Reason::ConflictingReadings, conflicts.len(), conflicts);
        }
        if !b.visible() {
            continue;
        }
        let raised: Vec<_> = super::targets::raised_slots(p, b).collect();
        if !raised.is_empty() {
            add(Reason::RaisedMark, raised.len(), raised);
        }
        let low: Vec<_> = e
            .words
            .iter()
            .copied()
            .filter(|&i| {
                let w = &p.words[i as usize];
                w.origin == Origin::Ocr && w.excluded.is_none() && w.confidence < 0.70
            })
            .collect();
        if !low.is_empty() {
            add(Reason::LowConfidence, low.len(), low);
        }
        if e.role == Role::Table {
            let empty = e.cells.iter().filter(|c| c.text.trim().is_empty()).count();
            if e.cells.is_empty() || empty * 2 > e.cells.len() {
                add(Reason::AmbiguousTable, empty, vec![]);
            }
        }
    }
    issues.sort_by_key(|i| i.page);
    issues
}
