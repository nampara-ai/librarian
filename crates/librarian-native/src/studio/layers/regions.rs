//! Read-only triage of horizontal marks and shaded panels in the retained PDF.
//! This report is never input to transcription, exclusion or publication.
mod bands;
mod panels;

use super::{DETAIL, Project, host};
use crate::studio::Revision;
use anyhow::{Context, Result, ensure};
use librarian_core::layout::{Exclusion, Origin, OverlayKind, PageInput, Rect};
use serde::Serialize;
use std::{collections::BTreeSet, path::Path};

/// A finding is a reason to look at the source. Absence is not clearance.
#[derive(Debug, Serialize)]
pub struct DarkRegionAudit {
    pub requires_review: bool,
    status: &'static str,
    scope: &'static str,
    version: Revision,
    pixels_only: bool,
    pages: Vec<Sheet>,
}

#[derive(Debug, Serialize)]
struct Sheet {
    page: u32,
    width: f32,
    height: f32,
    pixels: [u32; 2],
    annotations_complete: bool,
    detection_complete: bool,
    intersections_complete: bool,
    regions: Vec<Region>,
}

#[derive(Debug, Serialize)]
struct Region {
    bbox: Option<Rect>,
    #[serde(flatten)]
    evidence: Evidence,
    intersections: Vec<Intersection>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Evidence {
    DarkBand { dark_per_mille: u16 },
    ShadedPanel { fill_per_mille: u16 },
    Redaction { annotation: u32, hidden: bool },
}

// Keep this a closed list of geometric and provenance fields. A Word or
// an annotation can itself contain the text someone intended to conceal.
#[derive(Debug, Serialize)]
struct Intersection {
    slot: u32,
    origin: Origin,
    hidden: bool,
    excluded: Option<Exclusion>,
    partial: bool,
}

struct Budget {
    regions: usize,
    checks: usize,
    hits: usize,
}

fn usable(b: &Rect) -> bool {
    b.finite() && b.w > 0. && b.h > 0. && b.right().is_finite() && b.bottom().is_finite()
}

impl Sheet {
    fn add(&mut self, bbox: Option<Rect>, evidence: Evidence, budget: &mut Budget) -> bool {
        if budget.regions == 0 {
            return false;
        }
        budget.regions -= 1;
        self.regions.push(Region {
            bbox,
            evidence,
            intersections: Vec::new(),
        });
        true
    }

    fn locate(&mut self, p: &PageInput, budget: &mut Budget) {
        if self.regions.is_empty() {
            return;
        }
        if p.words.len() > 100_000 {
            self.intersections_complete = false;
            return;
        }
        for region in &mut self.regions {
            let Some(b) = region.bbox else {
                self.intersections_complete = false;
                continue;
            };
            if p.words.len() > budget.checks {
                self.intersections_complete = false;
                return;
            }
            budget.checks -= p.words.len();
            for (slot, w) in p.words.iter().enumerate() {
                let r = w.bbox;
                if !usable(&r) {
                    self.intersections_complete = false;
                    continue;
                }
                if b.intersection_area(&r) <= 0. {
                    continue;
                }
                if budget.hits == 0 {
                    self.intersections_complete = false;
                    return;
                }
                budget.hits -= 1;
                region.intersections.push(Intersection {
                    slot: slot as u32,
                    origin: w.origin,
                    hidden: w.hidden,
                    excluded: w.excluded,
                    partial: r.x < b.x
                        || r.y < b.y
                        || r.right() > b.right()
                        || r.bottom() > b.bottom(),
                });
            }
        }
    }

    fn incomplete(&self) -> bool {
        !(self.annotations_complete && self.detection_complete && self.intersections_complete)
    }
}

impl Project {
    /// Inspect one to 32 distinct source pages in caller order. Report
    /// original page slots, including already excluded words, never edits.
    pub fn dark_regions(
        &self,
        library: &Path,
        pages: &[u32],
        mut tick: impl FnMut(u32) -> Result<()>,
    ) -> Result<DarkRegionAudit> {
        ensure!(
            (1..=32).contains(&pages.len()),
            "Choose between one and 32 pages"
        );
        let input = &self.map.input.pages;
        let mut selected = BTreeSet::new();
        for &n in pages {
            ensure!(
                n > 0 && n as usize <= input.len(),
                "Page {n} is outside the project"
            );
            ensure!(selected.insert(n), "Repeated page {n}");
        }
        host::check()?;
        tick(pages[0])?;
        let engine = crate::parse::pdfium(library, None)?;
        let source = self.dir.join("source.pdf");
        let (inspection, reader) =
            crate::export::Inspection::open(&source, &self.version.source_blake3, || {
                host::check()?;
                tick(pages[0])
            })?;
        let doc = engine.load_pdf_from_reader(reader, None)?;
        ensure!(
            doc.pages().len() as usize == input.len(),
            "Source page count changed"
        );
        let mut output = Vec::with_capacity(pages.len());
        let mut budget = Budget {
            regions: 2048,
            checks: 8_000_000,
            hits: 8192,
        };
        for &n in pages {
            host::check()?;
            tick(n)?;
            let p = &input[n as usize - 1];
            ensure!(p.number == n && !p.unopened, "Unavailable source page {n}");
            let request = self.ink_request(n, DETAIL)?;
            let (annotations, same) = {
                let page = doc.pages().get((n - 1).try_into()?)?;
                crate::parse::original_overlays(&page, p, crate::parse::OverlayScope::Redactions)
            };
            ensure!(same, "Cannot match source geometry on page {n}");
            let image = request
                .render(&doc)
                .with_context(|| format!("Cannot inspect the print on page {n}"))?;
            let (w, h) = image.dimensions();
            ensure!(
                w > 0 && h > 0 && w.max(h) <= DETAIL,
                "Unexpected image dimensions on page {n}"
            );
            let mut sheet = Sheet {
                page: n,
                width: p.width,
                height: p.height,
                pixels: [w, h],
                annotations_complete: annotations.complete,
                detection_complete: true,
                intersections_complete: true,
                regions: Vec::new(),
            };
            for a in annotations.items {
                if a.kind != OverlayKind::Redaction {
                    continue;
                }
                let bbox = a.bbox.filter(usable);
                if bbox.is_none() {
                    sheet.annotations_complete = false;
                }
                if !sheet.add(
                    bbox,
                    Evidence::Redaction {
                        annotation: a.index,
                        hidden: a.hidden,
                    },
                    &mut budget,
                ) {
                    sheet.annotations_complete = false;
                    break;
                }
            }
            tick(n)?;
            let x = |v: usize| v as f32 / w as f32 * p.width;
            let y = |v: usize| v as f32 / h as f32 * p.height;
            if let Some(bands) = bands::find(image.as_raw(), w as usize, h as usize) {
                for b in bands {
                    let rect = Rect::from_edges(x(b.left), y(b.top), x(b.right), y(b.bottom));
                    if !usable(&rect)
                        || !sheet.add(
                            Some(rect),
                            Evidence::DarkBand {
                                dark_per_mille: b.dark_per_mille,
                            },
                            &mut budget,
                        )
                    {
                        sheet.detection_complete = false;
                        break;
                    }
                }
            } else {
                sheet.detection_complete = false;
            }
            tick(n)?;
            if let Some(panels) = panels::find(image.as_raw(), w as usize, h as usize) {
                for b in panels {
                    let rect = Rect::from_edges(x(b.left), y(b.top), x(b.right), y(b.bottom));
                    if !usable(&rect)
                        || !sheet.add(
                            Some(rect),
                            Evidence::ShadedPanel {
                                fill_per_mille: b.fill_per_mille,
                            },
                            &mut budget,
                        )
                    {
                        sheet.detection_complete = false;
                        break;
                    }
                }
            } else {
                sheet.detection_complete = false;
            }
            sheet.locate(p, &mut budget);
            output.push(sheet);
        }
        host::check()?;
        drop(doc);
        inspection.finish()?;
        tick(*pages.last().unwrap())?;
        let incomplete = output.iter().any(Sheet::incomplete);
        let found = output.iter().any(|p| !p.regions.is_empty());
        Ok(DarkRegionAudit {
            requires_review: incomplete || found,
            status: if incomplete {
                "incomplete"
            } else if found {
                "possible_marks"
            } else {
                "no_candidates"
            },
            scope: "Selected pages only. Dark horizontal bands, uniform shaded panels and redaction annotations. Annotation completeness covers subtype checks and redaction geometry only. Bounds in top-left page points, original word slots zero-based. Both false alarms and missed marks are possible. Never use this report to certify redaction.",
            version: self.version.clone(),
            pixels_only: self.pixels_only(),
            pages: output,
        })
    }
}
