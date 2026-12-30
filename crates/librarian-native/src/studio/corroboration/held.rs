//! Read-only optical checks for open holds or manual questions.
//! No OCR cache, child project or model calls. Each pixel sheet lives only
//! for its comparison.
use super::{Location, ScanMatch, collect_page_matches, compare_with_locations, index, window};
use crate::{
    parse::{self, ReadRaster},
    studio::{Engine, GuidanceKind, Project, ProjectError, engine, host, render},
};
use anyhow::{Result, ensure};
use librarian_core::layout::{PageInput, Rect};
use librarian_core::studio::clean::Question;
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

// Compare printed words. A text line expanded for layout can overlap
// a neighboring line even when none of its ink does.
struct InkReader<'a>(&'a mut dyn ReadRaster);

impl ReadRaster for InkReader<'_> {
    fn observe(&mut self, image: &image::DynamicImage) -> Result<crate::ocr::Observation> {
        let mut observation = self.0.observe(image)?;
        for word in &mut observation.words {
            if word.turn == 0
                && let Some(box_) = word.ink
            {
                word.rect = box_;
            }
        }
        Ok(observation)
    }
}

#[derive(Serialize)]
struct Reading {
    text: String,
    bbox: Rect,
}

#[derive(Serialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
enum Reason {
    MatchesCurrent { original: u32, optical: u32 },
    Ambiguous,
    Unlocated,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum Finding {
    Planned {
        page: u32,
    },
    Protected {
        page: u32,
    },
    NotComparable {
        page: u32,
    },
    NoText {
        page: u32,
    },
    NoDistinctMatch {
        page: u32,
        #[serde(flatten)]
        reason: Reason,
    },
    Difference {
        #[serde(flatten)]
        evidence: ScanMatch,
        #[serde(skip_serializing_if = "Option::is_none")]
        reading: Option<Reading>,
    },
}

/// The keys are one-based question numbers on this exact sheet. Optical
/// slots refer to the temporary reading and are never editable word IDs.
#[derive(Serialize)]
pub struct HeldReport {
    schema: &'static str,
    revision: String,
    source_blake3: String,
    plan_id: String,
    mark_revision: String,
    plan_only: bool,
    reader: Option<Engine>,
    pages: Vec<u32>,
    questions: BTreeMap<usize, Finding>,
}

fn check_page(
    original: &PageInput,
    slots: &BTreeSet<u32>,
    optical: &PageInput,
    candidates: &[(usize, u32, &Question)],
    include_reading: bool,
    scope: Scope,
    questions: &mut BTreeMap<usize, Finding>,
) -> Result<()> {
    let page = original.number;
    let covered = render::sensitive(optical);
    if covered || optical.words.iter().all(|word| word.excluded.is_some()) {
        for &(number, _, _) in candidates {
            let finding = if covered {
                Finding::Protected { page }
            } else {
                Finding::NoText { page }
            };
            questions.insert(number, finding);
        }
        return Ok(());
    }

    // Measure the full selection, retaining locations only for these questions.
    let mut locations: BTreeMap<_, _> = candidates
        .iter()
        .map(|&(_, slot, _)| (slot, Location::Ambiguous))
        .collect();
    let detail = compare_with_locations(original, slots, optical, true, |slot, location| {
        if let Some(entry) = locations.get_mut(&slot) {
            *entry = location;
        }
    })?;
    // An exact reading cannot resolve a conflicting alternate on either side.
    let originals: BTreeSet<_> = detail
        .alignment
        .original_conflict_slots
        .iter()
        .map(|c| c.target)
        .collect();
    // A narrow fragment may fall below the ordinary area threshold when
    // the scan uses tall boxes. A second glyph in this slot still competes.
    // The same bounded window as the pairing pass fails closed on overflow.
    let ink = index(optical, |w| w.origin == librarian_core::layout::Origin::Ocr)?;
    // A manual correction can change a number. A scan overlapping part of
    // the next number can pass the ordinary center and area test. Require
    // enough separation from all other live words, including unselected ones.
    let neighbors = matches!(scope, Scope::Manual)
        .then(|| index(original, |_| true))
        .transpose()?;
    for (&slot, location) in &mut locations {
        if let Location::Unique(other) = *location {
            if let Some(entries) = &neighbors {
                let scan = &optical.words[other as usize];
                let rect = scan.bbox;
                if scan.text.contains(char::is_whitespace)
                    || window(rect, entries).is_none_or(|near| {
                        near.iter().any(|e| {
                            e.slot != slot
                                && rect.overlap_x(&e.rect) > 0.25 * e.rect.w
                                && rect.overlap_y(&e.rect) >= 0.5 * rect.h.min(e.rect.h)
                        })
                    })
                {
                    *location = Location::Ambiguous;
                    continue;
                }
            }
            let a = original.words[slot as usize].bbox;
            if window(a, &ink).is_none_or(|near| {
                near.iter().any(|e| {
                    let b = e.rect;
                    e.slot != other
                        && a.overlap_x(&b) >= 0.5 * b.w
                        && a.overlap_y(&b) >= 0.5 * a.h.min(b.h)
                })
            }) {
                *location = Location::Ambiguous;
            }
        }
    }
    let optical_conflicts: BTreeSet<_> = detail
        .alignment
        .optical_conflict_slots
        .iter()
        .map(|c| c.target)
        .collect();
    for &(number, slot, q) in candidates {
        let reason = match locations[&slot] {
            Location::Missing => Reason::Unlocated,
            Location::Unique(other)
                if !originals.contains(&slot)
                    && optical.words[other as usize].text == q.current
                    && !optical_conflicts.contains(&other) =>
            {
                Reason::MatchesCurrent {
                    original: slot,
                    optical: other,
                }
            }
            _ => Reason::Ambiguous,
        };
        questions.insert(number, Finding::NoDistinctMatch { page, reason });
    }
    // Only the existing difference filter can replace the fallback or expose a reading.
    for (number, evidence) in collect_page_matches(original, optical, &detail, candidates) {
        if locations[&evidence.original] != Location::Unique(evidence.optical) {
            continue;
        }
        let reading = include_reading.then(|| {
            let word = &optical.words[evidence.optical as usize];
            Reading {
                text: word.text.clone(),
                bbox: word.bbox,
            }
        });
        questions.insert(number, Finding::Difference { evidence, reading });
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Scope {
    Held,
    Manual,
}

impl Project {
    /// Passing no reader plans the job without opening PDFium or running OCR.
    pub fn check_held(
        &self,
        root: &Path,
        edition: &Path,
        reader: Option<Engine>,
        expected: Option<(&str, &str)>,
        include_reading: bool,
        progress: impl FnMut(usize, usize, u32) -> Result<()>,
    ) -> Result<HeldReport> {
        self.check_optical(
            root,
            edition,
            Scope::Held,
            reader.map(|engine| (engine, include_reading)),
            expected,
            progress,
        )
    }

    /// Check only unmarked manual questions covered by this edition.
    /// With no reader, return the plan without opening PDFium or running OCR.
    /// The `librarian.manual_optical.v1` report uses full-sheet question numbers.
    /// Only a difference with `matches_alternative` set to true supports that
    /// alternative at this occurrence. It never recommends or selects an edit.
    /// `include_reading` adds private OCR text and bounds on differences only.
    pub fn check_manual(
        &self,
        root: &Path,
        edition: &Path,
        reader: Option<Engine>,
        expected: Option<(&str, &str)>,
        include_reading: bool,
        progress: impl FnMut(usize, usize, u32) -> Result<()>,
    ) -> Result<HeldReport> {
        self.check_optical(
            root,
            edition,
            Scope::Manual,
            reader.map(|engine| (engine, include_reading)),
            expected,
            progress,
        )
    }

    fn check_optical(
        &self,
        root: &Path,
        edition: &Path,
        scope: Scope,
        reader: Option<(Engine, bool)>,
        expected: Option<(&str, &str)>,
        mut progress: impl FnMut(usize, usize, u32) -> Result<()>,
    ) -> Result<HeldReport> {
        host::check()?;
        let sheet = self.review(Some(edition))?;
        if let Some((plan, marks)) = expected {
            ensure!(sheet.plan_id == plan, ProjectError::Stale);
            ensure!(sheet.mark_revision == marks, ProjectError::MarksChanged);
        }
        let slots = self.layer_slots()?;
        let sensitive: BTreeSet<_> = self.sensitive_pages().into_iter().collect();
        let mut by_page = BTreeMap::<_, Vec<_>>::new();
        let mut questions = BTreeMap::new();
        for (i, q) in sheet.questions.iter().enumerate() {
            // A page-scoped edition has no origin outside its assessed page.
            let Some(origin) = sheet.origins[i] else {
                continue;
            };
            let selected = match scope {
                Scope::Held => origin.needs_source_check(),
                Scope::Manual => q.review && matches!(origin.kind, GuidanceKind::Manual),
            };
            if !selected || sheet.marks[i].is_some() {
                continue;
            }
            let page = q.page;
            let number = i + 1;
            let status = if sensitive.contains(&page) {
                Finding::Protected { page }
            } else if matches!(scope, Scope::Manual)
                && (q.current.contains(char::is_whitespace)
                    || q.alternative.contains(char::is_whitespace))
            {
                // A single label cannot confirm or rule out a detached page
                // number. Split readings also need more than one word box.
                Finding::NotComparable { page }
            } else if let [slot] = q.words.as_slice()
                && slots.get(&page).is_some_and(|live| live.contains(slot))
                && self.map.input.pages[page as usize - 1].words[*slot as usize].text == q.current
            {
                by_page.entry(page).or_default().push((number, *slot, q));
                Finding::Planned { page }
            } else {
                Finding::NotComparable { page }
            };
            questions.insert(number, status);
        }
        let pages: Vec<_> = by_page.keys().copied().collect();
        let mut used = None;
        if let Some((choice, include_reading)) = reader
            && !pages.is_empty()
        {
            let engine = parse::pdfium(root, None)?;
            let pdf = self.pdf(&engine)?;
            ensure!(
                pdf.pages().len() as usize == self.map.input.pages.len(),
                ProjectError::Stale
            );
            let mut session = engine::Session::new(root, choice);
            for (done, (page, candidates)) in by_page.into_iter().enumerate() {
                host::check()?;
                progress(done, pages.len(), page)?;
                let index = usize::try_from(page - 1)?;
                let original = &self.map.input.pages[index];
                // A standalone pixel sheet uses only its own OCR font (slot 0).
                let optical =
                    parse::read_page_from_ink(&pdf, index, &mut InkReader(&mut session), 0)?;
                ensure!(
                    original.number == page
                        && optical.number == page
                        && original.width == optical.width
                        && original.height == optical.height
                        && original.pdf_to_view == optical.pdf_to_view,
                    "Different page coordinate frames on page {page}"
                );
                check_page(
                    original,
                    &slots[&page],
                    &optical,
                    &candidates,
                    include_reading,
                    scope,
                    &mut questions,
                )?;
                progress(done + 1, pages.len(), page)?;
            }
            used = session.used();
            self.verified_source()?;
        }
        host::check()?;
        self.with_current(false, || {
            ensure!(
                self.marks_for(&[])?.1 == sheet.mark_revision,
                ProjectError::MarksChanged
            );
            Ok(HeldReport {
                schema: match scope {
                    Scope::Held => "librarian.held.v1",
                    Scope::Manual => "librarian.manual_optical.v1",
                },
                revision: sheet.revision,
                source_blake3: sheet.source_blake3,
                plan_id: sheet.plan_id,
                mark_revision: sheet.mark_revision,
                plan_only: reader.is_none(),
                reader: used,
                pages,
                questions,
            })
        })
    }
}
