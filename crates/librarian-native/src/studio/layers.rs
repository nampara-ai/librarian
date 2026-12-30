//! A low-contrast or displaced invisible layer can survive text-only checks.
//! Inspect the original source coordinates in the current projection. This
//! catches missing paint, not substitutions inside correctly placed boxes.
mod regions;
pub use regions::DarkRegionAudit;
pub(super) mod worker;

use super::{
    Project, host, storage,
    support::{self, Support},
};
use anyhow::{Context, Result, ensure};
use image::GrayImage;
use librarian_core::layout::{Exclusion, Origin, Word};
use pdfium_render::prelude::{PdfDocument, PdfRenderConfig};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::Path,
    sync::Arc,
    time::Instant,
};
use zeroize::Zeroizing;

const PREVIEW: u32 = 640;
const DETAIL: u32 = 1600;

/// Caller time inside the source audit. Reading a helper result measures
/// only waiting and transfer here, not CPU time concurrent with other work.
#[derive(Default, Serialize)]
pub struct SourceWork {
    pub paint_us: u128,
    pub ink_us: u128,
    pub ink_reused: bool,
    pub previews: usize,
    pub helper_previews: usize,
    pub preview_us: u128,
    pub details: usize,
    pub detail_us: u128,
    pub support_us: u128,
}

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
    fn new(required: usize) -> Self {
        Self {
            held_pages: Vec::new(),
            pages: Vec::with_capacity(required),
            scope: "Contrast at embedded OCR locations only. Verify wording and sensitive material separately.",
        }
    }

    fn require_support(&self) -> Result<()> {
        let pages = &self.held_pages;
        ensure!(
            pages.is_empty(),
            "Embedded OCR lacks reliable visible support on {} page(s), including {:?}. Run studio audit and inspect the original. Rescan eligible pages with studio reread --scan-pages or reimport with rip --ocr scan. Check the new project before publishing.",
            pages.len(),
            &pages[..pages.len().min(10)]
        );
        Ok(())
    }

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

/// At most two rasters for one page, scoped to one open document. A second
/// projection may reuse pixels, never the decision about its own word boxes.
struct PagePixels<'a, 'doc> {
    document: &'a PdfDocument<'doc>,
    remote: Option<&'a mut worker::Worker>,
    preview: Option<(Request, GrayImage)>,
    detail: Option<(Request, GrayImage)>,
}

impl<'a, 'doc> PagePixels<'a, 'doc> {
    fn new(document: &'a PdfDocument<'doc>, remote: Option<&'a mut worker::Worker>) -> Self {
        Self {
            document,
            remote,
            preview: None,
            detail: None,
        }
    }

    fn get(&mut self, request: Request, poll: impl FnMut() -> Result<()>) -> Result<&GrayImage> {
        let slot = if request.edge == DETAIL {
            &mut self.detail
        } else {
            &mut self.preview
        };
        if slot.as_ref().is_none_or(|(seen, _)| *seen != request) {
            let image = if let Some(helper) = self.remote.as_deref_mut() {
                // The preview was requested while measuring the preceding page.
                if request.edge == DETAIL {
                    helper.request(request)?;
                }
                helper.pixels(request, poll)?
            } else {
                request.render(self.document)?
            };
            *slot = Some((request, image));
        }
        Ok(&slot.as_ref().context("Missing ink raster")?.1)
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
        pixels: &mut PagePixels<'_, '_>,
        number: u32,
        indices: &BTreeSet<u32>,
        tick: &mut impl FnMut(u32) -> Result<()>,
        work: &mut SourceWork,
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
            let remote = pixels.remote.is_some();
            let start = Instant::now();
            let preview = pixels.get(request, || tick(number))?;
            if edge == PREVIEW {
                work.preview_us += start.elapsed().as_micros();
                work.previews += 1;
                work.helper_previews += usize::from(remote);
            } else {
                work.detail_us += start.elapsed().as_micros();
                work.details += 1;
            }
            let start = Instant::now();
            let support = support::measure(preview, input.width, input.height, &boxes);
            work.support_us += start.elapsed().as_micros();
            Ok(PageAudit {
                page: number,
                words: boxes.len(),
                longest_edge: preview.width().max(preview.height()),
                support,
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
    pub(super) fn ink_snapshot(&self) -> Result<Option<Arc<Zeroizing<Vec<u8>>>>> {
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

    fn reading_key(&self, slots: &BTreeMap<u32, BTreeSet<u32>>) -> blake3::Hash {
        let mut hash = blake3::Hasher::new_derive_key("Librarian Studio in-memory layer audit v2");
        hash.update(self.version.source_blake3.as_bytes());
        hash.update(self.base_digest().as_bytes());
        for (&page, indices) in slots {
            let input = &self.map.input.pages[page as usize - 1];
            hash.update(&page.to_le_bytes());
            hash.update(&input.width.to_le_bytes());
            hash.update(&input.height.to_le_bytes());
            hash.update(&indices.len().to_le_bytes());
            for &slot in indices {
                let word = &input.words[slot as usize];
                hash.update(&[word.hidden as u8]);
                let b = word.bbox;
                hash.update(&slot.to_le_bytes());
                for field in [b.x, b.y, b.w, b.h] {
                    hash.update(&field.to_le_bytes());
                }
            }
        }
        hash.finalize()
    }

    /// A pass is local to these exact reading coordinates. Older projects
    /// do not record full-sheet backgrounds, so inspect the original paint
    /// order before any model request or export, even in text-only mode.
    fn check_native_paint(
        &self,
        library: &Path,
        snapshot: Option<&[u8]>,
        tick: &mut impl FnMut(u32) -> Result<()>,
    ) -> Result<()> {
        let mut slots = BTreeMap::<u32, BTreeSet<u32>>::new();
        // A displaced PDF word can supply an alternate reading without
        // owning a block. Check it only while its target is in use.
        let mut alternatives = BTreeMap::<(u32, u32), Vec<u32>>::new();
        for page in &self.map.input.pages {
            for (i, w) in page.words.iter().enumerate() {
                if let Some(Exclusion::OcrConflict(target)) = w.excluded
                    && w.origin == Origin::Native
                {
                    alternatives
                        .entry((page.number, target))
                        .or_default()
                        .push(i.try_into()?);
                }
            }
        }
        storage::visit_readings(&self.map, |page, slot, w| {
            if w.origin == Origin::Native && !w.hidden {
                slots.entry(page).or_default().insert(slot);
            }
            if let Some(extra) = alternatives.remove(&(page, slot)) {
                slots.entry(page).or_default().extend(extra);
            }
        })?;
        if slots.is_empty() {
            return Ok(());
        }
        let key = self.reading_key(&slots);
        if self.native_ink.get() == Some(&key) {
            self.verified_source()?;
            return Ok(());
        }
        host::check()?;
        let engine = crate::parse::pdfium(library, None)
            .context("Install the local PDFium engine to check for covered text")?;
        let path = self.dir.join("source.pdf");
        let pdf = self.open_render(&engine, &path, snapshot)?;
        for (n, indices) in slots {
            host::check()?;
            tick(n)?;
            let page = pdf.document.pages().get((n - 1).try_into()?)?;
            crate::parse::check_overpaint(
                &page,
                &self.map.input.pages[n as usize - 1],
                |i, _| indices.contains(&(i as u32)),
                || {
                    host::check()?;
                    tick(n)
                },
            )?;
        }
        pdf.finish()?;
        self.verified_source()?;
        let _ = self.native_ink.set(key);
        Ok(())
    }

    /// Reuse measurements only in this process and project, for exactly the
    /// same source and live references. Never accept a persisted pass flag.
    pub fn audit_layers(
        &self,
        library: &Path,
        tick: impl FnMut(u32) -> Result<()>,
    ) -> Result<LayerAudit> {
        self.measured_layers(library, tick, &mut SourceWork::default())
    }

    fn measured_layers(
        &self,
        library: &Path,
        mut tick: impl FnMut(u32) -> Result<()>,
        work: &mut SourceWork,
    ) -> Result<LayerAudit> {
        let slots = self.layer_slots()?;
        let mut report = LayerAudit::new(slots.len());
        let Some(&first) = slots.keys().next() else {
            return Ok(report);
        };
        host::check()?;
        let key = self.reading_key(&slots);
        if let Some((seen, cached)) = self.layer_audit.get()
            && key == *seen
        {
            self.verified_source()?;
            work.ink_reused = true;
            return Ok(cached.clone());
        }
        tick(first)?;
        let snapshot = if self.parallel_audit && slots.len() > 1 {
            self.ink_snapshot()?
        } else {
            None
        };
        let engine = crate::parse::pdfium(library, None).with_context(|| format!(
            "Cannot check embedded OCR on page {first}. Install the local PDFium engine before exporting."
        ))?;
        let path = self.dir.join("source.pdf");
        let source = self.open_render(&engine, &path, snapshot.as_ref().map(|s| s.as_slice()))?;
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
                .inspect_ink(
                    &mut PagePixels::new(&source.document, remote),
                    number,
                    &indices,
                    &mut tick,
                    work,
                )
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
        source.finish()?;
        let _ = self.layer_audit.set((key, report.clone()));
        Ok(report)
    }

    /// When both snapshots refer to one original, walk the union of source
    /// page numbers. Alignment links can cross pages and must not be used here.
    /// Keep large files and the CLI prefetch worker on the ordinary audit path.
    pub(super) fn check_comparison_layers(
        &self,
        other: &Self,
        library: &Path,
        mut tick: impl FnMut(u32) -> Result<()>,
    ) -> Result<()> {
        let separate = |tick: &mut dyn FnMut(u32) -> Result<()>| -> Result<()> {
            self.check_layers(Some(library), &mut *tick)?;
            other.check_layers(Some(library), tick)
        };
        if self.version.source_blake3 != other.version.source_blake3
            || self.parallel_audit
            || other.parallel_audit
        {
            return separate(&mut tick);
        }
        let left = self.layer_slots()?;
        let right = other.layer_slots()?;
        if !left.keys().any(|page| right.contains_key(page)) {
            return separate(&mut tick);
        }
        host::check()?;
        let Some(bytes) = self.ink_snapshot()? else {
            return separate(&mut tick);
        };
        self.check_native_paint(library, Some(&bytes), &mut tick)?;
        other.check_native_paint(library, Some(&bytes), &mut tick)?;
        other.verified_source()?;
        let engine = crate::parse::pdfium(library, None)?;
        let pdf = engine.load_pdf_from_byte_slice(&bytes, None)?;
        let mut one = LayerAudit::new(left.len());
        let mut two = LayerAudit::new(right.len());
        let pages: BTreeSet<_> = left.keys().chain(right.keys()).copied().collect();
        for number in pages {
            host::check()?;
            tick(number)?;
            let mut pixels = PagePixels::new(&pdf, None);
            for (project, slots, audit) in [(self, &left, &mut one), (other, &right, &mut two)] {
                if let Some(indices) = slots.get(&number) {
                    audit.record(
                        project
                            .inspect_ink(
                                &mut pixels,
                                number,
                                indices,
                                &mut tick,
                                &mut SourceWork::default(),
                            )
                            .with_context(|| {
                                format!("Cannot finish the embedded OCR check on page {number}")
                            })?,
                    );
                }
            }
        }
        host::check()?;
        self.verified_source()?;
        other.verified_source()?;
        ensure!(
            one.pages.len() == left.len() && two.pages.len() == right.len(),
            "Incomplete ink audit"
        );
        one.require_support()?;
        two.require_support()
    }

    pub(super) fn check_layers(
        &self,
        library: Option<&Path>,
        mut tick: impl FnMut(u32) -> Result<()>,
    ) -> Result<()> {
        self.walk_layers(library, |page, _| tick(page)).map(|_| ())
    }

    pub(super) fn publication_checks(
        &self,
        library: Option<&Path>,
        mut report: impl FnMut(super::PublicationStep) -> Result<()>,
    ) -> Result<SourceWork> {
        use super::PublicationStep;
        let pages = self.map.input.pages.len();
        let mut previous = None;
        self.walk_layers(library, |page, embedded| {
            let step = if embedded {
                PublicationStep::CheckInk { page, pages }
            } else {
                PublicationStep::CheckPaint { page, pages }
            };
            // Detail passes and worker polls can revisit the current page.
            // Keep host cancellation live without filling the progress pipe.
            host::check()?;
            if previous != Some(step) {
                report(step)?;
                previous = Some(step);
            }
            Ok(())
        })
    }

    fn walk_layers(
        &self,
        library: Option<&Path>,
        mut tick: impl FnMut(u32, bool) -> Result<()>,
    ) -> Result<SourceWork> {
        let fallback;
        let root = match library {
            Some(root) => root,
            None => {
                fallback = std::env::current_exe()?;
                fallback
                    .parent()
                    .context("Cannot locate the local PDF engine")?
            }
        };
        let start = Instant::now();
        self.check_native_paint(root, None, &mut |n| tick(n, false))?;
        let mut work = SourceWork {
            paint_us: start.elapsed().as_micros(),
            ..Default::default()
        };
        let start = Instant::now();
        let audit = self.measured_layers(root, |n| tick(n, true), &mut work)?;
        audit.require_support()?;
        work.ink_us = start.elapsed().as_micros();
        Ok(work)
    }
}
