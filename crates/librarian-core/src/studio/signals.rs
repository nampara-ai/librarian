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
    /// Visible text may use a legacy mapping even though it contains no replacement characters.
    SuspectEncoding,
    /// Original positions without enough optical support, never edit targets.
    RecoveryMissing,
    RecoveryWeak,
    RecoveryUnmeasured,
    TabularDigits,
    CurrencySigns,
    MathSigns,
    ConflictingReadings,
    LowConfidence,
    /// Digit-shaped letters in OCR values, without an inferred replacement.
    NumericLookalike,
    AdjacentSchedules,
    AmbiguousTable,
    RaisedMark,
    ContrastingInk,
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
    /// Supplement the working view of an older capture before replay. Retain
    /// original finding indexes and owners so bookmarks and later splits
    /// still resolve. Do not mutate the archived evidence or its edition.
    pub fn supplement_numeric_findings(&mut self) {
        let mut seen: std::collections::HashSet<_> = self
            .findings
            .iter()
            .filter(|f| matches!(f.reason, Reason::LowConfidence | Reason::NumericLookalike))
            .flat_map(|f| f.words.iter().map(move |&slot| (f.page, slot)))
            .collect();
        let mut layers = std::collections::HashMap::new();
        for b in self.blocks.iter().filter(|b| b.visible()) {
            let e = &b.element;
            let Some(page) = e
                .page
                .checked_sub(1)
                .and_then(|i| self.input.pages.get(i as usize))
                .filter(|p| p.number == e.page)
            else {
                continue;
            };
            let words: Vec<_> = e
                .words
                .iter()
                .copied()
                .filter(|&slot| {
                    let Some(w) = page.words.get(slot as usize) else {
                        return false;
                    };
                    // A readable scan layer can contribute to a visible block.
                    // Like a fresh finding, this is a source pointer only. The
                    // number reader still requires an eligible visible word.
                    if (w.origin == Origin::Ocr && w.confidence < 0.70)
                        || !crate::layout::decoding::numeric_lookalike_at(page, slot as usize)
                        || seen.contains(&(e.page, slot))
                    {
                        return false;
                    }
                    let layer = w.hidden
                        && *layers
                            .entry(e.page)
                            .or_insert_with(|| page.has_hidden_ocr_layer());
                    page.readable(w, layer) && seen.insert((e.page, slot))
                })
                .collect();
            if !words.is_empty() {
                self.findings.push(Finding {
                    page: e.page,
                    block: Some(e.id.clone()),
                    reason: Reason::NumericLookalike,
                    count: words.len(),
                    words,
                });
            }
        }

        // Append after the numeric findings. Never renumber a saved bookmark.
        append_schedules(&mut self.findings, &self.blocks, &self.input);
    }

    /// Resolve the original evidence against this revision. Splits, joins
    /// and removals change ownership while the findings stay immutable.
    /// A unique destination is a navigation hint, never edit permission.
    pub fn finding_targets<'a>(&'a self, entries: &[&'a Finding]) -> Vec<FindingTarget<'a>> {
        self.finding_locations(entries)
            .into_iter()
            .map(|(target, _)| target)
            .collect()
    }

    /// The unique linked page word, when this destination covers one
    /// supported slot. A displaced reading points to its visible host.
    /// Never guess a word for grouped, shared or page-only evidence.
    pub fn finding_locations<'a>(
        &'a self,
        entries: &[&'a Finding],
    ) -> Vec<(FindingTarget<'a>, Option<u32>)> {
        self.resolve_findings(entries, |_, _, _, _| {})
    }

    /// Individually addressable issues in this visible block. Page word
    /// numbers identify the evidence first and the current host second.
    /// Displaced and retained slots can have different readings.
    pub fn block_finding_words(&self, block: &Block) -> Vec<(Reason, u32, u32)> {
        if !block.visible() {
            return Vec::new();
        }
        let page = block.element.page;
        let entries: Vec<_> = self.findings.iter().filter(|f| f.page == page).collect();
        let mut words = Vec::new();
        let _ = self.resolve_findings(&entries, |id, reason, original, host| {
            if id == block.element.id {
                words.push((reason, original, host));
            }
        });
        words
    }

    fn resolve_findings<'a>(
        &'a self,
        entries: &[&'a Finding],
        mut link: impl FnMut(&str, Reason, u32, u32),
    ) -> Vec<(FindingTarget<'a>, Option<u32>)> {
        use std::collections::{BTreeMap, BTreeSet};
        enum Owner<'a> {
            Unseen,
            Unique(&'a str),
            Shared,
        }
        let supported = |f: &Finding| {
            matches!(
                f.reason,
                Reason::LowConfidence
                    | Reason::NumericLookalike
                    | Reason::AdjacentSchedules
                    | Reason::SuspectEncoding
                    | Reason::RaisedMark
                    | Reason::ContrastingInk
                    | Reason::MathSigns
                    | Reason::ConflictingReadings
            ) && !f.words.is_empty()
                && f.words.len() == f.count
        };
        let host = |f: &Finding, slot: u32| {
            let words = &self.input.pages.get(f.page.checked_sub(1)? as usize)?.words;
            let exclusion = words.get(slot as usize)?.excluded;
            match (f.reason, exclusion) {
                (
                    Reason::ConflictingReadings | Reason::ContrastingInk,
                    Some(Exclusion::OcrConflict(other)),
                ) => words
                    .get(other as usize)?
                    .excluded
                    .is_none()
                    .then_some(other),
                (
                    Reason::LowConfidence
                    | Reason::NumericLookalike
                    | Reason::AdjacentSchedules
                    | Reason::SuspectEncoding
                    | Reason::RaisedMark
                    | Reason::ContrastingInk
                    | Reason::MathSigns,
                    None,
                ) => Some(slot),
                _ => None,
            }
        };

        // Limit the index to requested slots and tables, even for a book.
        let pages: BTreeSet<_> = entries.iter().map(|f| f.page).collect();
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
                if !pages.contains(&e.page) {
                    continue;
                }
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
                targets.push((
                    FindingTarget {
                        page,
                        block,
                        count: f.count,
                    },
                    None,
                ));
                continue;
            }
            let mut counts = BTreeMap::new();
            for &slot in &f.words {
                let word = host(f, slot);
                let target = word.and_then(|word| match owners.get(&(page, word)) {
                    Some(Owner::Unique(id)) => Some(*id),
                    _ => None,
                });
                if let (Some(id), Some(host)) = (target, word) {
                    link(id, f.reason, slot, host);
                }
                let entry = counts.entry(target).or_insert((0, word));
                entry.0 += 1;
            }
            targets.extend(counts.into_iter().map(|(block, (count, word))| {
                let slot = if block.is_some() && count == 1 {
                    word
                } else {
                    None
                };
                (FindingTarget { page, block, count }, slot)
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
    let suspect_fonts = crate::layout::decoding::suspect_fonts(input);
    let mut by_page = blocks.iter().peekable();
    let review = crate::layout::decoding::recovery_review(input);
    for ((p, c), recovered) in input.pages.iter().zip(coverage).zip(review) {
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
        let symbols: Vec<u32> = p
            .words
            .iter()
            .enumerate()
            .filter(|(_, w)| !w.currency_signs.is_empty() && w.excluded.is_none())
            .map(|(i, _)| i as u32)
            .collect();
        if !symbols.is_empty() {
            let count = symbols
                .iter()
                .map(|&i| p.words[i as usize].currency_signs.len())
                .sum();
            add(Reason::CurrencySigns, count, symbols);
        }
        // Optical evidence survives hidden, omitted or disputed text.
        // Resolve its destination against the current revision at navigation time.
        let mixed: Vec<u32> = p
            .words
            .iter()
            .enumerate()
            .filter(|(_, w)| w.contrasting_ink == Some(true))
            .map(|(slot, _)| slot as u32)
            .collect();
        if !mixed.is_empty() {
            add(Reason::ContrastingInk, mixed.len(), mixed);
        }
        let math: Vec<u32> = p
            .words
            .iter()
            .enumerate()
            .filter(|(_, w)| w.math_sign.is_some() && w.excluded.is_none())
            .map(|(i, _)| i as u32)
            .collect();
        if !math.is_empty() {
            add(Reason::MathSigns, math.len(), math);
        }
        if let Some(recovered) = recovered {
            if let Some(gaps) = recovered.coverage {
                if !gaps.missing.is_empty() {
                    add(Reason::RecoveryMissing, gaps.missing.len(), gaps.missing);
                }
                if !gaps.weak.is_empty() {
                    add(Reason::RecoveryWeak, gaps.weak.len(), gaps.weak);
                }
            } else {
                add(Reason::RecoveryUnmeasured, recovered.displaced, vec![]);
            }
        }
        let mut suspect = crate::layout::decoding::suspect_slots(p, &suspect_fonts);
        if input.format == "pdf" {
            let numbers = crate::layout::decoding::damaged_numbers(p);
            if !numbers.is_empty() {
                suspect.extend(numbers);
                suspect.sort_unstable();
                suspect.dedup();
            }
        }
        if !suspect.is_empty() {
            add(Reason::SuspectEncoding, suspect.len(), suspect);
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
        let mut low = Vec::new();
        let mut ambiguous = Vec::new();
        for &i in &e.words {
            let word = &p.words[i as usize];
            if word.origin == Origin::Ocr && word.excluded.is_none() && word.confidence < 0.70 {
                low.push(i);
            } else if crate::layout::decoding::numeric_lookalike_at(p, i as usize) {
                ambiguous.push(i);
            }
        }
        if !low.is_empty() {
            add(Reason::LowConfidence, low.len(), low);
        }
        if !ambiguous.is_empty() {
            add(Reason::NumericLookalike, ambiguous.len(), ambiguous);
        }
        if e.role == Role::Table {
            let empty = e.cells.iter().filter(|c| c.text.trim().is_empty()).count();
            if e.cells.is_empty() || empty * 2 > e.cells.len() {
                add(Reason::AmbiguousTable, empty, vec![]);
            }
        }
    }
    append_schedules(&mut issues, blocks, input);
    issues.sort_by_key(|i| i.page);
    issues
}

fn append_schedules(issues: &mut Vec<Finding>, blocks: &[Block], input: &DocumentInput) {
    let mut dividers = std::collections::HashMap::new();
    let known: std::collections::HashSet<_> = issues
        .iter()
        .filter(|f| f.reason == Reason::AdjacentSchedules)
        .filter_map(|f| f.block.clone())
        .collect();
    for block in blocks.iter().filter(|b| b.visible()) {
        let e = &block.element;
        if known.contains(&e.id) {
            continue;
        }
        let words: Vec<_> = if let Some(labels) = crate::layout::tables::parallel::headings(e) {
            labels
                .into_iter()
                .flat_map(|c| c.words.iter().copied())
                .collect()
        } else {
            // Old rapid captures sometimes included only a fragment of the
            // headings. Prove each side independently on the original page.
            if e.cols < 4 || e.rows < 2 {
                continue;
            }
            let Some(page) = e
                .page
                .checked_sub(1)
                .and_then(|i| input.pages.get(i as usize))
                .filter(|p| p.number == e.page && e.bbox.w > 0.5 * p.width)
            else {
                continue;
            };
            let Some(sides) = dividers
                .entry(e.page)
                .or_insert_with(|| crate::layout::tables::underlines::membership(page))
                .as_ref()
            else {
                continue;
            };
            let mut first = [None, None];
            let mut both = Vec::new();
            // Anchor the first real crossing. If the grid put the panels
            // in different bands, show a word from each instead.
            for row in e.cells.chunk_by(|a, b| a.row == b.row) {
                let mut seen = [false; 2];
                for id in row.iter().flat_map(|c| &c.words) {
                    if let Some(&Some(k)) = sides.get(*id as usize) {
                        first[k].get_or_insert(*id);
                        seen[k] = true;
                    }
                }
                if seen == [true, true] {
                    both.extend(row.iter().flat_map(|c| c.words.iter().copied()));
                    break;
                }
            }
            let [Some(a), Some(b)] = first else {
                continue;
            };
            if both.is_empty() { vec![a, b] } else { both }
        };
        issues.push(Finding {
            page: e.page,
            block: Some(e.id.clone()),
            reason: Reason::AdjacentSchedules,
            count: words.len(),
            words,
        });
    }
}
