//! A low-contrast or displaced invisible layer can survive text-only checks.
//! Inspect the original source coordinates in the current projection. This
//! catches missing paint, not substitutions inside correctly placed boxes.
use super::{
    Project, storage,
    support::{self, Support},
};
use anyhow::{Context, Result, ensure};
use librarian_core::layout::{Origin, Rect, Word};
use pdfium_render::prelude::{PdfPage, PdfRenderConfig};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Clone, Debug, Serialize)]
pub struct LayerAudit {
    pub held_pages: Vec<u32>,
    pages: Vec<PageAudit>,
    scope: &'static str,
}

#[derive(Clone, Debug, Serialize)]
struct PageAudit {
    page: u32,
    words: usize,
    longest_edge: u32,
    #[serde(flatten)]
    support: Support,
}

fn embedded(w: &Word) -> bool {
    w.origin == Origin::OcrLayer || (w.origin == Origin::Native && w.hidden)
}

fn probe(
    page: &PdfPage<'_>,
    width: f32,
    height: f32,
    boxes: &[Rect],
    edge: i32,
) -> Result<(u32, Support)> {
    ensure!(
        width.is_finite() && height.is_finite() && width > 0. && height > 0.,
        "Unusable source dimensions"
    );
    let target = (width / width.max(height) * edge as f32).ceil().max(1.) as i32;
    let preview = page
        .render_with_config(
            &PdfRenderConfig::new()
                .set_target_width(target)
                .set_maximum_height(edge)
                .limit_render_image_cache_size(true),
        )?
        .as_image()?
        .into_luma8();
    let (w, h) = preview.dimensions();
    Ok((w.max(h), support::measure(&preview, width, height, boxes)))
}

impl Project {
    /// Only inventories the hidden word references. No PDFium or OCR.
    pub fn embedded_pages(&self) -> Result<Vec<u32>> {
        let mut pages = BTreeSet::new();
        storage::visit_readings(&self.map, |n, _, w| {
            if embedded(w) {
                pages.insert(n);
            }
        })?;
        Ok(pages.into_iter().collect())
    }

    pub(super) fn layer_slots(&self) -> Result<BTreeMap<u32, BTreeSet<u32>>> {
        let mut slots = BTreeMap::<u32, BTreeSet<u32>>::new();
        storage::visit_readings(&self.map, |n, slot, w| {
            if embedded(w) {
                slots.entry(n).or_default().insert(slot);
            }
        })?;
        Ok(slots)
    }

    /// Reuse measurements only in this process and project, for exactly the
    /// same source and live references. Never accept a persisted pass flag.
    pub fn audit_layers(
        &self,
        library: &Path,
        mut tick: impl FnMut(u32) -> Result<()>,
    ) -> Result<LayerAudit> {
        let slots = self.layer_slots()?;
        let mut report = LayerAudit {
            held_pages: Vec::new(),
            pages: Vec::with_capacity(slots.len()),
            scope: "Contrast at embedded OCR locations only. Verify wording and sensitive material separately.",
        };
        let Some(&first) = slots.keys().next() else {
            return Ok(report);
        };
        let mut hash = blake3::Hasher::new_derive_key("Librarian Studio in-memory layer audit v1");
        hash.update(self.version.source_blake3.as_bytes());
        hash.update(self.base_digest().as_bytes());
        serde_json::to_writer(&mut hash, &slots)?;
        let key = hash.finalize();
        if let Some((seen, cached)) = self.layer_audit.get()
            && key == *seen
        {
            return Ok(cached.clone());
        }
        tick(first)?;
        let engine = crate::parse::pdfium(library,None).with_context(|| format!(
            "Cannot check embedded OCR on page {first}. Install the local PDFium engine before exporting."
        ))?;
        let document = self.pdf(&engine)?;
        for (number, indices) in slots {
            if number != first {
                tick(number)?;
            }
            let input = &self.map.input.pages[number as usize - 1];
            let boxes: Vec<_> = indices
                .iter()
                .map(|i| input.words[*i as usize].bbox)
                .collect();
            let mut check = || -> Result<PageAudit> {
                let p = document.pages().get((number - 1).try_into()?)?;
                let measure = |edge| probe(&p, input.width, input.height, &boxes, edge);
                let (mut longest_edge, mut support) = measure(640)?;
                // A second look separates downsampling and thin ink from real gaps.
                if support.suspect || support.uncertain {
                    tick(number)?;
                    (longest_edge, support) = measure(1600)?;
                }
                Ok(PageAudit {
                    page: number,
                    words: boxes.len(),
                    longest_edge,
                    support,
                })
            };
            let page = check().with_context(|| format!(
                "Cannot check embedded OCR on page {number}. Inspect the original and try a new import with --ocr scan."
            ))?;
            if page.support.suspect || page.support.uncertain {
                report.held_pages.push(number);
            }
            report.pages.push(page);
        }
        let _ = self.layer_audit.set((key, report.clone()));
        Ok(report)
    }

    pub(super) fn check_layers(
        &self,
        library: Option<&Path>,
        tick: impl FnMut(u32) -> Result<()>,
    ) -> Result<()> {
        let fallback;
        let root = match library {
            Some(root) => root,
            None => {
                if self.embedded_pages()?.is_empty() {
                    return Ok(());
                }
                fallback = std::env::current_exe()?;
                fallback
                    .parent()
                    .context("Cannot locate the local PDF engine")?
            }
        };
        let audit = self.audit_layers(root, tick)?;
        let pages = &audit.held_pages;
        ensure!(
            pages.is_empty(),
            "Embedded OCR lacks reliable visible support on {} page(s), including {:?}. Run studio audit, inspect the original and reimport with rip --ocr scan before publishing.",
            pages.len(),
            &pages[..pages.len().min(10)]
        );
        Ok(())
    }
}
