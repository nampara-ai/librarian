//! Reuse the immutable words and displayed placements in a Studio project.
//! Rereading publishes a new project. The starting point and edit journal
//! remain usable even if recognition, projection or publication fails.
use super::{CacheMode, Engine, Project, Revision, engine, storage};
use crate::parse;
use anyhow::{Context, Result, ensure};
use librarian_core::{
    layout::{Exclusion, ListMarker, RasterStatus, Rect},
    studio::{self, Edition},
};
use serde::Serialize;
use std::{
    collections::BTreeSet,
    mem,
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RereadMode {
    Missing,
    Focused,
    All,
}

pub struct RereadOptions<'a> {
    pub mode: RereadMode,
    pub engine: Engine,
    pub pages: &'a [u32],
    pub cache: CacheMode,
}

#[derive(Serialize)]
pub struct ReadRegion {
    pub bbox: Rect,
    /// None means corroborate existing slots only. Indices refer to the
    /// original displayed placements, in their original array order.
    pub placement: Option<usize>,
}

#[derive(Serialize)]
pub struct PageRead {
    pub page: u32,
    pub regions: Vec<ReadRegion>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub marker_probes: Vec<ListMarker>,
}

#[derive(Serialize)]
pub struct RereadPlan {
    pub parent: Revision,
    pub mode: RereadMode,
    pub pages: Vec<PageRead>,
    pub regions: usize,
    pub marker_probes: usize,
    pub protected: Vec<u32>,
}

#[derive(Serialize)]
pub struct RereadReport {
    pub project: PathBuf,
    pub version: Revision,
    pub plan: RereadPlan,
    pub reader: Option<Engine>,
    pub reader_id: Option<String>,
    pub cache: CacheMode,
    pub cached: usize,
    pub recognized: usize,
    pub list_markers_found: usize,
    pub marker_pages_cached: usize,
    pub pages_rendered: usize,
    pub words_added: usize,
    pub new_conflicts: usize,
    pub elapsed_ms: u128,
}

fn plan(branch: &storage::Branch, mode: RereadMode, pages: &[u32]) -> Result<RereadPlan> {
    let map = &branch.base.map;
    let wanted: BTreeSet<_> = pages.iter().copied().collect();
    ensure!(
        wanted
            .iter()
            .all(|&n| n > 0 && n as usize <= map.input.pages.len()),
        "Choose a page in this document"
    );
    let mut focus = if mode == RereadMode::Focused {
        studio::targets::targets(map)
    } else {
        Default::default()
    };
    let mut probes = if mode != RereadMode::Missing {
        studio::lists::candidates(map)
    } else {
        Default::default()
    };
    let mut work = RereadPlan {
        parent: branch.base.version.clone(),
        mode,
        pages: vec![],
        regions: 0,
        marker_probes: 0,
        protected: vec![],
    };
    for page in &map.input.pages {
        let n = page.number;
        if !wanted.is_empty() && !wanted.contains(&n) {
            continue;
        }
        if branch.protected.contains(&n) {
            work.protected.push(n);
            continue;
        }
        let mut regions = Vec::new();
        for (i, placement) in page.raster_regions.iter().enumerate() {
            let bbox = placement.bbox;
            if placement.status == RasterStatus::Unread
                && (mode == RereadMode::All || page.needs_reading(bbox))
            {
                regions.push(ReadRegion {
                    bbox,
                    placement: Some(i),
                });
            }
        }
        for bbox in focus.remove(&n).unwrap_or_default() {
            if !regions.iter().any(|r| r.bbox.contains_center(&bbox)) {
                regions.push(ReadRegion {
                    bbox,
                    placement: None,
                });
            }
        }
        let marker_probes = probes.remove(&n).unwrap_or_default();
        if !regions.is_empty() || !marker_probes.is_empty() {
            ensure!(
                regions.iter().all(|r| {
                    let b = r.bbox;
                    b.finite()
                        && b.w > 0.
                        && b.h > 0.
                        && b.x >= 0.
                        && b.y >= 0.
                        && b.right() <= page.width + 0.01
                        && b.bottom() <= page.height + 0.01
                }),
                "Invalid raster region on page {n}"
            );
            work.regions += regions.len();
            work.marker_probes += marker_probes.len();
            work.pages.push(PageRead {
                page: n,
                regions,
                marker_probes,
            });
        }
    }
    Ok(work)
}

impl Project {
    pub fn plan_reread(&self, mode: RereadMode, pages: &[u32]) -> Result<RereadPlan> {
        plan(&storage::Branch::capture(self)?, mode, pages)
    }

    pub fn reread(
        &self,
        root: &Path,
        output: &Path,
        options: RereadOptions<'_>,
        mut progress: impl FnMut(usize, usize, u32) -> Result<()>,
    ) -> Result<RereadReport> {
        let RereadOptions {
            mode,
            engine,
            pages,
            cache,
        } = options;
        let start = Instant::now();
        let dir = storage::stage(output)?;
        let mut branch = storage::Branch::capture(self)?;
        let work = plan(&branch, mode, pages)?;
        let original = &mut branch.base.map;
        let (bytes, hash) = storage::copy_source(&self.dir.join("source.pdf"), &dir)?;
        ensure!(
            hash == original.source.blake3 && bytes == original.source.bytes,
            "Source changed during reread"
        );
        let (mut words_added, mut new_conflicts) = (0, 0);
        let (mut used, mut cached, mut recognized, mut reader_id) = (None, 0, 0, None);
        let mut list_markers_found = 0;
        let mut marker_pages_cached = 0;
        let mut pages_rendered = 0;
        let total = work.regions
            + work
                .pages
                .iter()
                .filter(|job| !job.marker_probes.is_empty())
                .count();
        let map = if work.pages.is_empty() {
            // Publish a consistent derivative even for a native-only batch.
            // No engine, model or PDFium required.
            original
        } else {
            let mut input = mem::take(&mut original.input);
            let mut rebuild = BTreeSet::new();
            let font = parse::ocr_font(&mut input);
            let mut done = 0;
            {
                let path = parse::pdfium_engine(root)?;
                let pdfium = parse::pdfium(root, Some(&path))?;
                // Cache small grayscale windows on marker-only pages. A page
                // with text regions already needs its full raster for OCR.
                let samples = if cache != CacheMode::Off
                    && work
                        .pages
                        .iter()
                        .any(|job| job.regions.is_empty() && !job.marker_probes.is_empty())
                {
                    let lib = path.canonicalize()?;
                    let digest = crate::export::stream_digest(&mut storage::regular(&lib)?)?;
                    Some(super::marker_cache::MarkerCache::open(&self.dir,&hash,&digest)
                        .context("Cannot open the project's private marker cache. Check permissions or use --no-cache")?)
                } else {
                    None
                };
                let pdf = pdfium.load_pdf_from_reader(
                    storage::regular(&dir.path().join("source.pdf"))?,
                    None,
                )?;
                ensure!(
                    pdf.pages().len() as usize == input.pages.len(),
                    "The page count changed"
                );
                let mut reader = engine::CachedReader::new(root, engine, &self.dir, &hash, cache);
                for job in &work.pages {
                    let n = job.page;
                    let i = n as usize - 1;
                    let page = &mut input.pages[i];
                    progress(done, total, n)?;
                    let probes = &job.marker_probes;
                    let store = samples.as_ref().filter(|_| job.regions.is_empty());
                    if cache == CacheMode::Reuse
                        && let Some(store) = store
                        && let Some(raw) = store.get(page, probes)?
                        && let Some(hits) = raw.detect(page, probes)
                    {
                        marker_pages_cached += 1;
                        list_markers_found += hits.len();
                        page.list_markers = hits;
                        page.markers_checked = true;
                        rebuild.insert(n);
                        done += 1;
                        progress(done, total, n)?;
                        continue;
                    }
                    let image = parse::render_page(&pdf.pages().get(i as i32)?, page.width)?;
                    pages_rendered += 1;
                    if !probes.is_empty() {
                        let raw = super::squares::Samples::capture(&image, page, probes);
                        let hits = raw
                            .detect(page, probes)
                            .context("Invalid marker sampling geometry")?;
                        if let Some(store) = store {
                            store.put(page, probes, &raw)?;
                        }
                        list_markers_found += hits.len();
                        page.list_markers = hits;
                        page.markers_checked = true;
                        rebuild.insert(n);
                        done += 1;
                        progress(done, total, n)?;
                    }
                    let from = page.words.len();
                    for target in &job.regions {
                        if let Some(slot) = target.placement {
                            parse::raster::read_for_studio(
                                page,
                                target.bbox,
                                Some(&image),
                                Some(&mut reader),
                                font,
                                |_| Ok(None),
                            )
                            .with_context(|| format!("Reading page {n}"))?;
                            let region =
                                page.raster_regions.pop().context("Missing observation")?;
                            ensure!(
                                region.status != RasterStatus::Unread,
                                "Unreadable crop on page {n}"
                            );
                            page.raster_regions[slot] = region;
                            rebuild.insert(n);
                        } else {
                            parse::raster::read_slice(page, target.bbox, &image, &mut reader, font)
                                .with_context(|| format!("Checking a line on page {n}"))?;
                        }
                        done += 1;
                        progress(done, total, n)?;
                    }
                    for w in &page.words[from..] {
                        match w.excluded {
                            None => words_added += 1,
                            Some(Exclusion::OcrConflict(_)) => new_conflicts += 1,
                            _ => (),
                        }
                    }
                }
                used = reader.used();
                cached = reader.cached;
                recognized = reader.recognized;
                reader_id = reader.identity;
            }
            let doc = parse::reconstruct(&input)?;
            let mut updated = studio::project(original.source.clone(), input, doc);
            updated.keep_layout(original, &rebuild);
            *original = updated;
            original
        };
        storage::validate(map)?;
        storage::check_readings(map)?;
        let raw = studio::markdown(map, Edition::Transcript, |_| None);
        storage::member(&dir, &dir.path().join("raw.md"), raw.as_bytes())?;
        let version = branch.initialize(self, &dir)?;
        let report = RereadReport {
            project: output.to_owned(),
            version,
            plan: work,
            reader: used,
            reader_id,
            cache,
            cached,
            recognized,
            list_markers_found,
            marker_pages_cached,
            pages_rendered,
            words_added,
            new_conflicts,
            elapsed_ms: start.elapsed().as_millis(),
        };
        storage::seal(
            &dir,
            "reread.json",
            &serde_json::to_vec_pretty(&report)?,
            true,
        )?;
        self.with_current(false, || {
            self.copy_marks(dir.path())?;
            storage::finish(dir, output)
        })?;
        Ok(report)
    }
}
