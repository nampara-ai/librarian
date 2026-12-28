//! Compare immutable word positions in the same displayed page coordinates.
mod held;
use anyhow::{Result, ensure};
pub use held::HeldReport;
use librarian_core::layout::{Exclusion, Origin, PageInput, Rect, Word};
use librarian_core::studio::clean::Question;
use std::collections::{BTreeMap, BTreeSet};

/// Reciprocal differences only. A missing question does not imply agreement.
#[derive(serde::Serialize)]
pub struct ScanEvidence {
    pub revision: String,
    /// One-based question numbers, as used by `select`.
    pub questions: BTreeMap<usize, ScanMatch>,
}

#[derive(serde::Serialize)]
pub struct ScanMatch {
    pub page: u32,
    pub original: u32,
    pub optical: u32,
    pub numeric: bool,
    pub matches_alternative: bool,
}

#[derive(Default, serde::Serialize)]
struct Counts {
    live_original: usize,
    selected: usize,
    exact: usize,
    different: usize,
    ambiguous: usize,
    unlocated: usize,
    numeric_differences: usize,
    optical: usize,
    optical_matched: usize,
    optical_unmatched: usize,
    optical_out_of_scope: usize,
    optical_ambiguous: usize,
    original_conflicts: usize,
    optical_conflicts: usize,
}

impl Counts {
    fn add_page(&mut self, page: &Self) {
        self.live_original += page.live_original;
        self.selected += page.selected;
        self.exact += page.exact;
        self.different += page.different;
        self.ambiguous += page.ambiguous;
        self.unlocated += page.unlocated;
        self.numeric_differences += page.numeric_differences;
        self.optical += page.optical;
        self.optical_matched += page.optical_matched;
        self.optical_unmatched += page.optical_unmatched;
        self.optical_out_of_scope += page.optical_out_of_scope;
        self.optical_ambiguous += page.optical_ambiguous;
        self.original_conflicts += page.original_conflicts;
        self.optical_conflicts += page.optical_conflicts;
    }

    fn requires_review(&self) -> bool {
        self.different != 0
            || self.ambiguous != 0
            || self.unlocated != 0
            || self.original_conflicts != 0
            || self.optical_conflicts != 0
            || self.optical_ambiguous != 0
            || self.optical_unmatched != 0
    }
}

#[derive(Default, serde::Serialize)]
struct Alignment {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pairs: Vec<Pair>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    optical_unmatched_slots: Vec<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    optical_out_of_scope_slots: Vec<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    optical_ambiguous_slots: Vec<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    original_conflict_slots: Vec<Conflict>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    optical_conflict_slots: Vec<Conflict>,
}

#[derive(serde::Serialize)]
struct Conflict {
    alternate: u32,
    target: u32,
}

#[derive(serde::Serialize)]
struct Pair {
    original: u32,
    optical: u32,
    numeric: bool,
}

struct Entry {
    slot: u32,
    rect: Rect,
    max_bottom: f32,
}

fn usable(r: Rect) -> bool {
    r.finite()
        && r.right().is_finite()
        && r.bottom().is_finite()
        && r.right() > r.x
        && r.bottom() > r.y
        && r.area().is_finite()
        && r.area() > 0.
}

// Prefix maxima keep tall boxes in the search even when they start many rows above.
fn index(page: &PageInput, include: impl Fn(&Word) -> bool) -> Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for (i, word) in page.words.iter().enumerate() {
        if word.excluded.is_none() && include(word) && usable(word.bbox) {
            entries.push(Entry {
                slot: u32::try_from(i)?,
                rect: word.bbox,
                max_bottom: word.bbox.bottom(),
            });
        }
    }
    entries.sort_unstable_by(|a, b| a.rect.y.total_cmp(&b.rect.y));
    let mut bottom = f32::NEG_INFINITY;
    for entry in &mut entries {
        bottom = bottom.max(entry.max_bottom);
        entry.max_bottom = bottom;
    }
    Ok(entries)
}

#[derive(Clone, Copy, PartialEq)]
enum Location {
    Missing,
    Unique(u32),
    Ambiguous,
}

fn window(a: Rect, entries: &[Entry]) -> Option<&[Entry]> {
    // Never infer uniqueness or absence from a truncated search.
    const MAX_WINDOW: usize = 2048;
    let start = entries.partition_point(|e| e.max_bottom <= a.y);
    let end = entries.partition_point(|e| e.rect.y < a.bottom());
    entries.get(start..end).filter(|w| w.len() <= MAX_WINDOW)
}

// A contained fragment competes even if it is too small to match alone.
fn corresponds(a: Rect, b: Rect) -> bool {
    (a.contains_center(&b) || b.contains_center(&a))
        && a.intersection_area(&b) >= 0.5 * a.area().min(b.area())
}

fn locate(a: Rect, entries: &[Entry]) -> Location {
    let Some(candidates) = window(a, entries) else {
        return Location::Ambiguous;
    };
    let mut found = Location::Missing;
    for entry in candidates {
        let b = entry.rect;
        if !corresponds(a, b) {
            continue;
        }
        // Embedded boxes often hug the ink. A scanner may use line height
        // for the very same word. Keep all neighboring candidates in play.
        let short = a.h.min(b.h);
        let tall = a.h.max(b.h);
        let vertical = a.overlap_y(&b);
        let centered = a.contains_center(&b) && b.contains_center(&a) && vertical >= 0.5 * tall;
        let inset = short >= 0.25 * tall
            && vertical >= 0.75 * short
            && (a.cy() - b.cy()).abs() <= 0.25 * tall;
        if found != Location::Missing
            || (a.cx() - b.cx()).abs() > 0.5 * a.w.min(b.w)
            || a.overlap_x(&b) < 0.5 * a.w.max(b.w)
            || !(centered || inset)
        {
            return Location::Ambiguous;
        }
        found = Location::Unique(entry.slot);
    }
    found
}

// A scan word belongs outside the comparison only when the unselected
// source word uniquely corresponds in both directions.
enum Coverage {
    Unmatched,
    OutOfScope,
    Ambiguous,
}

fn coverage(
    rect: Rect,
    slot: u32,
    live: &[Entry],
    pixels: &[Entry],
    original: &PageInput,
    selected: &BTreeSet<u32>,
) -> Coverage {
    if !usable(rect) {
        return Coverage::Ambiguous;
    }
    match locate(rect, live) {
        Location::Missing => Coverage::Unmatched,
        Location::Unique(other)
            if !selected.contains(&other)
                && locate(original.words[other as usize].bbox, pixels)
                    == Location::Unique(slot) =>
        {
            Coverage::OutOfScope
        }
        _ => Coverage::Ambiguous,
    }
}

// Count alternate records, not distinct targets. Exclusions never enter either
// live denominator. The conflict link is page-local, not a geometric inference.
fn conflicts(
    page: &PageInput,
    targets: &BTreeSet<u32>,
    mut details: Option<&mut Vec<Conflict>>,
) -> Result<usize> {
    let mut count = 0;
    for (i, word) in page.words.iter().enumerate() {
        let Some(Exclusion::OcrConflict(target)) = word.excluded else {
            continue;
        };
        let Some(source) = page
            .words
            .get(usize::try_from(target)?)
            .filter(|w| w.excluded.is_none())
        else {
            anyhow::bail!("Invalid conflict link at word {i} on page {}", page.number)
        };
        if targets.contains(&target) && word.text != source.text {
            count += 1;
            if let Some(events) = &mut details {
                events.push(Conflict {
                    alternate: u32::try_from(i)?,
                    target,
                });
            }
        }
    }
    Ok(count)
}

fn compare(
    original: &PageInput,
    slots: &BTreeSet<u32>,
    optical: &PageInput,
    include_alignment: bool,
) -> Result<Detail> {
    compare_with_locations(original, slots, optical, include_alignment, |_, _| {})
}

// Held checks can retain reciprocal locations without adding them to the audit.
// Conflict links are resolved separately, after the measured slots are known.
fn compare_with_locations(
    original: &PageInput,
    slots: &BTreeSet<u32>,
    optical: &PageInput,
    include_alignment: bool,
    mut observe: impl FnMut(u32, Location),
) -> Result<Detail> {
    let mut counts = Counts {
        live_original: original
            .words
            .iter()
            .filter(|w| w.excluded.is_none())
            .count(),
        selected: slots.len(),
        ..Counts::default()
    };
    let mut alignment = Alignment::default();
    let mut matched = BTreeSet::new();
    // Unselected live neighbors still compete for a merged optical token.
    let live = index(original, |_| true)?;
    let pixels = index(optical, |w| w.origin == Origin::Ocr)?;
    for &slot in slots {
        let Some(source) = original.words.get(usize::try_from(slot)?) else {
            anyhow::bail!("Original word slot is out of range");
        };
        ensure!(source.excluded.is_none(), "Original word slot is excluded");
        let location = if !usable(source.bbox) || source.text.trim().is_empty() {
            Location::Missing
        } else {
            locate(source.bbox, &pixels)
        };
        let other = match location {
            Location::Missing => {
                counts.unlocated += 1;
                observe(slot, location);
                continue;
            }
            Location::Ambiguous => {
                counts.ambiguous += 1;
                observe(slot, location);
                continue;
            }
            Location::Unique(id) => id,
        };
        let scan = &optical.words[usize::try_from(other)?];
        if locate(scan.bbox, &live) != Location::Unique(slot) || scan.text.trim().is_empty() {
            counts.ambiguous += 1;
            observe(slot, Location::Ambiguous);
            continue;
        }
        observe(slot, Location::Unique(other));
        matched.insert(other);
        if source.text == scan.text {
            counts.exact += 1;
        } else {
            let numeric = source
                .text
                .chars()
                .chain(scan.text.chars())
                .any(char::is_numeric);
            counts.different += 1;
            counts.numeric_differences += usize::from(numeric);
            if include_alignment {
                alignment.pairs.push(Pair {
                    original: slot,
                    optical: other,
                    numeric,
                });
            }
        }
    }
    alignment
        .pairs
        .sort_unstable_by_key(|p| (!p.numeric, p.original));

    counts.optical_matched = matched.len();
    for (i, word) in optical.words.iter().enumerate() {
        if word.excluded.is_some() || word.origin != Origin::Ocr {
            continue;
        }
        counts.optical += 1;
        let slot = u32::try_from(i)?;
        if matched.contains(&slot) {
            continue;
        }
        let events = match coverage(word.bbox, slot, &live, &pixels, original, slots) {
            Coverage::Unmatched => {
                counts.optical_unmatched += 1;
                &mut alignment.optical_unmatched_slots
            }
            Coverage::OutOfScope => {
                counts.optical_out_of_scope += 1;
                &mut alignment.optical_out_of_scope_slots
            }
            Coverage::Ambiguous => {
                counts.optical_ambiguous += 1;
                &mut alignment.optical_ambiguous_slots
            }
        };
        if include_alignment {
            events.push(slot);
        }
    }
    counts.original_conflicts = conflicts(
        original,
        slots,
        include_alignment.then_some(&mut alignment.original_conflict_slots),
    )?;
    counts.optical_conflicts = conflicts(
        optical,
        &matched,
        include_alignment.then_some(&mut alignment.optical_conflict_slots),
    )?;
    Ok(Detail {
        page: original.number,
        requires_review: counts.requires_review(),
        counts,
        alignment,
    })
}

/// Compare retained source slots only. Edits cannot change either reading.
#[derive(serde::Serialize)]
pub struct OpticalAudit {
    scan: super::Revision,
    scope: &'static str,
    #[serde(flatten)]
    counts: Counts,
    pub requires_review: bool,
    pages: Vec<Detail>,
}

impl OpticalAudit {
    /// Counts refer to uniquely paired original input slots. A pairing says
    /// nothing about saved edits or a word the scan could not locate.
    pub fn comparison(&self) -> (&'static str, usize) {
        let paired = self.counts.exact + self.counts.different;
        let status = if self.counts.selected == 0 {
            "no_selected_embedded_words"
        } else if paired == 0 {
            "no_unique_optical_pairs"
        } else if self.counts.different > 0 {
            "compared_pairs_differ"
        } else {
            "compared_pairs_exact"
        };
        (status, paired)
    }
}

#[derive(serde::Serialize)]
struct Detail {
    page: u32,
    requires_review: bool,
    #[serde(flatten)]
    counts: Counts,
    #[serde(flatten)]
    alignment: Alignment,
}

fn collect_page_matches(
    original: &PageInput,
    optical: &PageInput,
    detail: &Detail,
    candidates: &[(usize, u32, &Question)],
) -> Vec<(usize, ScanMatch)> {
    let original_words = &original.words;
    let optical_words = &optical.words;
    let alignment = &detail.alignment;
    let mut pairs: BTreeMap<_, _> = alignment
        .pairs
        .iter()
        .map(|pair| (pair.original, pair))
        .collect();
    let conflicts: BTreeSet<_> = alignment
        .optical_conflict_slots
        .iter()
        .map(|c| c.target)
        .collect();
    pairs.retain(|_, pair| !conflicts.contains(&pair.optical));
    let mut alternates = BTreeMap::<_, BTreeSet<_>>::new();
    for conflict in &alignment.original_conflict_slots {
        alternates
            .entry(conflict.target)
            .or_default()
            .insert(original_words[conflict.alternate as usize].text.as_str());
    }
    let mut matches = Vec::new();
    for &(number, slot, q) in candidates {
        let Some(pair) = pairs.get(&slot) else {
            continue;
        };
        if original_words[slot as usize].text != q.current
            || alternates
                .get(&slot)
                .is_some_and(|texts| texts.len() != 1 || !texts.contains(q.alternative.as_str()))
        {
            continue;
        }
        matches.push((
            number,
            ScanMatch {
                page: detail.page,
                original: slot,
                optical: pair.optical,
                numeric: pair.numeric || q.alternative.chars().any(char::is_numeric),
                matches_alternative: optical_words[pair.optical as usize].text == q.alternative,
            },
        ));
    }
    matches
}

impl super::Project {
    /// Attach retained input differences for human review, never for selection.
    pub fn annotate_scan(
        &self,
        sheet: &mut super::ReviewSheet,
        scan: &super::Project,
    ) -> Result<()> {
        sheet.optical_evidence = None;
        self.check_sheet(sheet)?;
        let audit = self.compare_layers(scan, true, |_| Ok(()))?;
        let sensitive: BTreeSet<_> = self
            .sensitive_pages()
            .into_iter()
            .chain(scan.sensitive_pages())
            .collect();
        let mut by_page = BTreeMap::<_, Vec<_>>::new();
        for (i, q) in sheet.questions.iter().enumerate() {
            if let [slot] = q.words.as_slice() {
                by_page.entry(q.page).or_default().push((i + 1, *slot, q));
            }
        }

        let mut questions = BTreeMap::new();
        for detail in audit.pages {
            let page = detail.page;
            let Some(candidates) = by_page.remove(&page) else {
                continue;
            };
            // compare() emits a pair only when the two slots locate each
            // other uniquely. An ambiguous word elsewhere on this page
            // cannot invalidate that pair or count as confirming evidence.
            if sensitive.contains(&page) {
                continue;
            }
            let index = usize::try_from(page - 1)?;
            questions.extend(collect_page_matches(
                &self.map.input.pages[index],
                &scan.map.input.pages[index],
                &detail,
                &candidates,
            ));
        }
        sheet.optical_evidence = Some(ScanEvidence {
            revision: audit.scan.revision,
            questions,
        });
        Ok(())
    }

    pub fn compare_layers(
        &self,
        scan: &super::Project,
        include_alignment: bool,
        mut tick: impl FnMut(u32) -> Result<()>,
    ) -> Result<OpticalAudit> {
        ensure!(
            !self.pixels_only(),
            "Choose the project with an embedded text layer first"
        );
        ensure!(
            scan.pixels_only(),
            "Use an independent rip --ocr scan project for --against"
        );
        let a = &self.map.input.pages;
        let b = &scan.map.input.pages;
        ensure!(
            self.version.source_blake3 == scan.version.source_blake3 && a.len() == b.len(),
            "Both projects must use the same original PDF"
        );
        scan.check_readings()?;
        let mut report = OpticalAudit {
            scan: scan.version.clone(),
            scope: concat!(
                "Selected live embedded words against live optical OCR. Edits do not alter source evidence. ",
                "Numeric differences include punctuation in a numeric word. Optical matches are reciprocal; ",
                "unmatched means no spatial correspondence to any live original. Out-of-scope words ",
                "uniquely match unselected originals in both directions. Conflicts count differing alternates targeting selected ",
                "original or matched optical slots separately. Slots are zero-based within each page."
            ),
            counts: Counts::default(),
            requires_review: false,
            pages: Vec::new(),
        };
        let mut slots = self.layer_slots()?;
        for (i, (x, y)) in a.iter().zip(b).enumerate() {
            let page = u32::try_from(i + 1)?;
            tick(page)?;
            ensure!(
                x.number == page
                    && y.number == page
                    && x.width == y.width
                    && x.height == y.height
                    && x.pdf_to_view == y.pdf_to_view,
                "Different page coordinate frames on page {page}"
            );
            let ids = slots.remove(&page).unwrap_or_default();
            let detail = compare(x, &ids, y, include_alignment)?;
            report.counts.add_page(&detail.counts);
            report.requires_review |= detail.requires_review;
            report.pages.push(detail);
        }
        ensure!(slots.is_empty(), "Embedded reference page is out of range");
        Ok(report)
    }
}

/// A visible, unselected title can coexist with a missing clause or a
/// substituted amount. Both directions must agree before a page can pass.
#[test]
fn partial_text_layer_cannot_clear_an_omission_or_a_substituted_amount() -> Result<()> {
    let word = |text: &str, x: f32, y: f32, origin| Word {
        text: text.to_owned(),
        bbox: Rect::new(x, y, 34.0, 10.0),
        origin,
        ..Word::default()
    };
    let page = |words| PageInput {
        number: 1,
        width: 612.0,
        height: 792.0,
        words,
        ..PageInput::default()
    };
    let mut embedded = page(vec![word("Terms", 60.0, 30.0, Origin::Native)]);
    let mut scan = page(vec![word("Terms", 60.0, 30.0, Origin::Ocr)]);
    let none = BTreeSet::new();
    assert!(!compare(&embedded, &none, &scan, false)?.requires_review);

    scan.words.push(word("not", 60.0, 90.0, Origin::Ocr));
    assert!(compare(&embedded, &none, &scan, false)?.requires_review);
    scan.words.push(word("900.00", 105.0, 90.0, Origin::Ocr));
    embedded
        .words
        .push(word("100.00", 105.0, 90.0, Origin::OcrLayer));
    let selected = BTreeSet::from([1]);
    let result = compare(&embedded, &selected, &scan, true)?;
    assert!(result.requires_review);
    assert_eq!(result.alignment.optical_unmatched_slots, [1]);
    assert_eq!(result.alignment.optical_out_of_scope_slots, [0]);
    assert_eq!(result.counts.numeric_differences, 1);
    embedded.words[1].text = "900.00".into();
    embedded
        .words
        .push(word("not", 60.0, 90.0, Origin::OcrLayer));
    assert!(!compare(&embedded, &selected, &scan, false)?.requires_review);
    // The same optical word cannot clear two identical source boxes.
    embedded.words.push(embedded.words[1].clone());
    assert!(compare(&embedded, &selected, &scan, false)?.requires_review);
    Ok(())
}
