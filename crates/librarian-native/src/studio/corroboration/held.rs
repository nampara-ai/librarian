//! A read-only optical check for open model holds. No OCR cache, child
//! project or model calls. Each pixel sheet lives only for its comparison.
use super::{ScanMatch, collect_page_matches, compare};
use crate::{
    parse,
    studio::{Engine, Project, ProjectError, engine, host, render},
};
use anyhow::{Result, ensure};
use librarian_core::layout::Rect;
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Serialize)]
struct Reading {
    text: String,
    bbox: Rect,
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

impl Project {
    /// Passing no reader plans the job without opening PDFium or running OCR.
    pub fn check_held(
        &self,
        root: &Path,
        edition: &Path,
        reader: Option<Engine>,
        expected: Option<(&str, &str)>,
        include_reading: bool,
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
            if sheet.marks[i].is_some() || sheet.origins[i].and_then(|o| o.held).is_none() {
                continue;
            }
            let page = q.page;
            let number = i + 1;
            let status = if sensitive.contains(&page) {
                Finding::Protected { page }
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
        if let Some(choice) = reader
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
                let optical = parse::read_page_from_ink(&pdf, index, &mut session, 0)?;
                ensure!(
                    original.number == page
                        && optical.number == page
                        && original.width == optical.width
                        && original.height == optical.height
                        && original.pdf_to_view == optical.pdf_to_view,
                    "Different page coordinate frames on page {page}"
                );
                let covered = render::sensitive(&optical);
                let empty = optical.words.iter().all(|word| word.excluded.is_some());
                for &(number, _, _) in &candidates {
                    let finding = if covered {
                        Finding::Protected { page }
                    } else if empty {
                        Finding::NoText { page }
                    } else {
                        Finding::NoDistinctMatch { page }
                    };
                    questions.insert(number, finding);
                }
                if !covered && !empty {
                    let detail = compare(original, &slots[&page], &optical, true)?;
                    for (number, evidence) in
                        collect_page_matches(original, &optical, &detail, &candidates)
                    {
                        let reading = include_reading.then(|| {
                            let word = &optical.words[evidence.optical as usize];
                            Reading {
                                text: word.text.clone(),
                                bbox: word.bbox,
                            }
                        });
                        questions.insert(number, Finding::Difference { evidence, reading });
                    }
                }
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
                schema: "librarian.held.v1",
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
