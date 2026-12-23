//! A low-contrast or displaced invisible layer can survive text-only checks.
//! Inspect the original source coordinates in the current projection. This
//! catches missing paint, not substitutions inside correctly placed boxes.
pub(super) mod worker;

use super::{
    Project, host, storage,
    support::{self, Support},
};
use anyhow::{Context, Result, ensure};
use image::GrayImage;
use librarian_core::layout::{Origin, Word};
use pdfium_render::prelude::{PdfDocument, PdfRenderConfig};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::Path,
    sync::Arc,
};
use zeroize::Zeroizing;

const PREVIEW: u32 = 640;
const DETAIL: u32 = 1600;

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

impl LayerAudit {
    fn record(&mut self, page: PageAudit) {
        if page.support.suspect || page.support.uncertain {
            self.held_pages.push(page.page);
        }
        self.pages.push(page);
    }
}

fn embedded(w: &Word) -> bool {
    w.origin == Origin::OcrLayer || (w.origin == Origin::Native && w.hidden)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Request {
    page: u32,
    target: u32,
    edge: u32,
}

impl Request {
    fn render(self, pdf: &PdfDocument<'_>) -> Result<GrayImage> {
        ensure!(
            self.page > 0
                && matches!(self.edge, PREVIEW | DETAIL)
                && (1..=self.edge).contains(&self.target),
            "Invalid ink request"
        );
        let page = pdf.pages().get((self.page - 1).try_into()?)?;
        let bitmap = page.render_with_config(
            &PdfRenderConfig::new()
                .set_target_width(self.target as i32)
                .set_maximum_height(self.edge as i32)
                .limit_render_image_cache_size(true),
        )?;
        Ok(bitmap.as_image()?.into_luma8())
    }
}

impl Project {
    /// Upper bound for the optional CLI renderer. Library callers default to
    /// one. Only opt in from a binary that dispatches ink_worker_if_requested.
    pub fn with_audit_workers(mut self, workers: u8) -> Result<Self> {
        ensure!(
            (1..=2).contains(&workers),
            "Choose one or two ink renderers"
        );
        self.parallel_audit = workers == 2;
        Ok(self)
    }

    fn ink_request(&self, page: u32, edge: u32) -> Result<Request> {
        let input = &self.map.input.pages[page as usize - 1];
        let (w, h) = (input.width, input.height);
        ensure!(
            w.is_finite() && h.is_finite() && w > 0. && h > 0.,
            "Unusable source dimensions"
        );
        let target = (w / w.max(h) * edge as f32).ceil().max(1.) as u32;
        Ok(Request { page, target, edge })
    }

    fn inspect_ink(
        &self,
        pdf: &PdfDocument<'_>,
        number: u32,
        indices: &BTreeSet<u32>,
        mut remote: Option<&mut worker::Worker>,
        tick: &mut impl FnMut(u32) -> Result<()>,
    ) -> Result<PageAudit> {
        let input = &self.map.input.pages[number as usize - 1];
        let boxes: Vec<_> = indices
            .iter()
            .map(|i| input.words[*i as usize].bbox)
            .collect();
        let mut measure = |edge| -> Result<PageAudit> {
            host::check()?;
            if edge == DETAIL {
                tick(number)?;
            }
            let request = self.ink_request(number, edge)?;
            let preview = if let Some(helper) = remote.as_deref_mut() {
                // The preview was requested while measuring the preceding page.
                if edge == DETAIL {
                    helper.request(request)?;
                }
                helper.pixels(request, || tick(number))?
            } else {
                request.render(pdf)?
            };
            Ok(PageAudit {
                page: number,
                words: boxes.len(),
                longest_edge: preview.width().max(preview.height()),
                support: support::measure(&preview, input.width, input.height, &boxes),
            })
        };
        let first = measure(PREVIEW)?;
        // A second look separates downsampling and thin ink from real gaps.
        if first.support.suspect || first.support.uncertain {
            measure(DETAIL)
        } else {
            Ok(first)
        }
    }

    // A small immutable snapshot lets both processes render exactly the same
    // verified bytes, even if another program writes to the open file.
    fn ink_snapshot(&self) -> Result<Option<Arc<Zeroizing<Vec<u8>>>>> {
        let mut file = storage::regular(&self.dir.join("source.pdf"))?;
        let len = file.metadata()?.len();
        if len > worker::LIMIT {
            return Ok(None);
        }
        let mut bytes = Zeroizing::new(vec![0; len as usize]);
        file.read_exact(&mut bytes)?;
        ensure!(
            file.read(&mut [0])? == 0
                && blake3::hash(&bytes).to_hex().as_str() == self.version.source_blake3,
            "Source changed before rendering"
        );
        Ok(Some(Arc::new(bytes)))
    }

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
        host::check()?;
        tick(first)?;
        let mut hash = blake3::Hasher::new_derive_key("Librarian Studio in-memory layer audit v2");
        hash.update(self.version.source_blake3.as_bytes());
        hash.update(self.base_digest().as_bytes());
        for (&page, indices) in &slots {
            let input = &self.map.input.pages[page as usize - 1];
            hash.update(&page.to_le_bytes());
            hash.update(&input.width.to_le_bytes());
            hash.update(&input.height.to_le_bytes());
            hash.update(&indices.len().to_le_bytes());
            for &slot in indices {
                let b = input.words[slot as usize].bbox;
                hash.update(&slot.to_le_bytes());
                for field in [b.x, b.y, b.w, b.h] {
                    hash.update(&field.to_le_bytes());
                }
            }
        }
        let key = hash.finalize();
        if let Some((seen, cached)) = self.layer_audit.get()
            && key == *seen
        {
            self.verified_source()?;
            return Ok(cached.clone());
        }
        let snapshot = if self.parallel_audit && slots.len() > 1 {
            self.ink_snapshot()?
        } else {
            None
        };
        let engine = crate::parse::pdfium(library, None).with_context(|| format!(
            "Cannot check embedded OCR on page {first}. Install the local PDFium engine before exporting."
        ))?;
        let document = match snapshot.as_deref() {
            Some(bytes) => engine.load_pdf_from_byte_slice(bytes, None)?,
            None => self.pdf(&engine)?,
        };
        let mut helper = snapshot
            .as_ref()
            .map(|bytes| worker::Worker::start(library, Arc::clone(bytes)))
            .transpose()?;
        let required = slots.len();
        let mut pages = slots.into_iter();
        let mut inspect = |(number, indices), remote: Option<&mut worker::Worker>| -> Result<()> {
            if number != first {
                tick(number)?;
            }
            let page = self
                .inspect_ink(&document, number, &indices, remote, &mut tick)
                .with_context(|| {
                    format!("Cannot finish the embedded OCR check on page {number}")
                })?;
            report.record(page);
            Ok(())
        };
        while let Some(current) = pages.next() {
            if let Some(worker) = helper.as_mut()
                && let Some(next) = pages.next()
            {
                worker.request(self.ink_request(next.0, PREVIEW)?)?;
                inspect(current, None)?;
                inspect(next, Some(worker))?;
            } else {
                inspect(current, None)?;
            }
        }
        ensure!(report.pages.len() == required, "Incomplete ink audit");
        if let Some(worker) = helper {
            worker.finish()?;
        }
        host::check()?;
        self.verified_source()?;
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
