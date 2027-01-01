//! Reuse the immutable words and displayed placements in a Studio project.
//! Rereading publishes a new project. The starting point and edit journal
//! remain usable even if recognition, projection or publication fails.
use super::{CacheMode, Engine, JobIssue, Project, Revision, engine, host, storage};
use crate::parse;
use anyhow::{Context, Result, ensure};
use librarian_core::{
    layout::{DocumentInput, Exclusion, ListMarker, Origin, RasterStatus, Rect, Word},
    studio::{self, Edition},
};
use serde::Serialize;
use std::{
    collections::BTreeSet,
    mem,
    path::{Path, PathBuf},
    time::Instant,
};

// A child retains the parent's slots. Reuse a plain OCR face without
// aliasing a PDF's own font that happens to be named "ocr".
fn optical_font(input: &mut DocumentInput) -> u32 {
    let prior = input
        .fonts
        .iter()
        .rposition(|f| f.name == "ocr" && !f.bold && !f.italic && !f.mono);
    if let Some(slot) = prior
        && !input.pages.iter().any(|page| {
            page.words
                .iter()
                .any(|w| w.font as usize == slot && w.origin != Origin::Ocr)
        })
    {
        return slot as u32;
    }
    parse::ocr_font(&mut input.fonts)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RereadMode {
    Missing,
    Focused,
    All,
    /// Replace just the specified pages in a child using their rendered ink.
    Scan,
    /// Read only unread placements routed by the parser.
    Selective,
    /// Check omitted single-letter headings in an existing scanned index.
    Dividers,
    /// Refine page structure using the existing words, without OCR.
    Structure,
}

impl RereadMode {
    fn is_refinement(self) -> bool {
        matches!(self, Self::Selective | Self::Structure | Self::Dividers)
    }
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
    /// Indices refer to original placements. None means a line check, a divider gap or
    /// a complete scan or a page with mapping_words in the plan.
    pub placement: Option<usize>,
    /// First input word of the index entry immediately below a proposed gap.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub divider_before: Option<u32>,
    #[serde(skip)]
    probe: Option<studio::targets::PhraseProbe>,
}

impl ReadRegion {
    pub(super) fn divider(bbox: Rect, slot: u32) -> Self {
        Self {
            bbox,
            placement: None,
            probe: None,
            divider_before: Some(slot),
        }
    }
}

fn count_slots<S: serde::Serializer>(
    slots: &[usize],
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    serializer.serialize_u64(slots.len() as u64)
}

#[derive(Serialize)]
pub struct PageRead {
    /// Number of native words nominated for recovery, never an instruction
    /// to discard the original text layer. Keep private positions in memory.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        rename = "mapping_words",
        serialize_with = "count_slots"
    )]
    pub mapping_slots: Vec<usize>,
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
    /// Requested pages that cannot use the structure reader, by reason.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub structure_skipped: std::collections::BTreeMap<u32, &'static str>,
    /// Eligible pages after protection and geometry checks.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub structure_pages: Vec<u32>,
    pub regions: usize,
    pub marker_probes: usize,
    pub protected: Vec<u32>,
}

#[derive(Serialize)]
pub struct RereadReport {
    pub publication_holds: Vec<super::PublicationHold>,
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
    /// Pages processed by the structure reader.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub structure_pages: Vec<u32>,
    /// Pages whose cross-page paragraph or table link no longer matched.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub detached_pages: Vec<u32>,
    /// New active optical words, before subtracting any retired words.
    pub words_added: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub words_replaced: Option<usize>,
    /// Original native slots retained under a successful mapping recovery.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mapping_displaced: Option<usize>,
    /// Pages whose local read displaced a damaged font mapping.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mapping_recovered: Vec<u32>,
    /// The attempt left the entire native layer in place.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mapping_retained: Vec<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scan_no_text: Vec<u32>,
    pub new_conflicts: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub divider_readings: Vec<super::DividerReading>,
    pub elapsed_ms: u128,
}

fn capture_plan(
    project: &Project,
    mode: RereadMode,
    pages: &[u32],
    check: &mut impl FnMut() -> Result<()>,
) -> Result<(storage::Branch, RereadPlan)> {
    check()?;
    let branch = storage::Branch::capture(project)?;
    check()?;
    let map = &branch.base.map;
    let wanted: BTreeSet<_> = pages.iter().copied().collect();
    ensure!(
        wanted
            .iter()
            .all(|&n| n > 0 && n as usize <= map.input.pages.len()),
        "Choose a page in this document"
    );
    let mut protected = branch.protected.clone();
    if mode == RereadMode::Scan {
        ensure!(!wanted.is_empty(), "Select PDF pages to rescan");
    }
    if mode == RereadMode::Scan || mode.is_refinement() {
        // Preserve covered slots and keep sensitive pages out of refinement.
        protected.extend(branch.base.sensitive_pages());
    }
    let mut focus = if mode == RereadMode::Focused {
        studio::targets::checks_for(map, |n| {
            (wanted.is_empty() || wanted.contains(&n)) && !protected.contains(&n)
        })
    } else {
        Default::default()
    };
    let mut probes = if matches!(mode, RereadMode::Focused | RereadMode::All) {
        check()?;
        studio::lists::candidates(map)
    } else {
        Default::default()
    };
    let mut gaps = if mode == RereadMode::Dividers {
        super::dividers::plan(map, &wanted, &protected, check)?
    } else {
        Default::default()
    };
    let mut work = RereadPlan {
        parent: branch.base.version.clone(),
        mode,
        pages: vec![],
        structure_pages: vec![],
        structure_skipped: Default::default(),
        regions: 0,
        marker_probes: 0,
        protected: vec![],
    };
    let broken =
        if matches!(mode, RereadMode::Missing | RereadMode::All) && map.input.format == "pdf" {
            librarian_core::layout::decoding::broken_native_fonts(&map.input)
        } else {
            Vec::new()
        };
    for page in &map.input.pages {
        check()?;
        let n = page.number;
        if !wanted.is_empty() && !wanted.contains(&n) {
            continue;
        }
        if protected.contains(&n) {
            work.protected.push(n);
            continue;
        }
        if mode == RereadMode::Structure {
            if let Some(reason) = parse::structure_skip(page) {
                work.structure_skipped.insert(n, reason);
            } else {
                work.structure_pages.push(n);
            }
            continue;
        }
        // A page with no image placements can still contain a failed font.
        // Never plan marker or line checks against that invalid transcript.
        let mapping_slots = if !broken.is_empty() && page.raster_regions.is_empty() {
            parse::studio_candidates(page, &broken)
        } else {
            Vec::new()
        };
        if mode == RereadMode::Scan || !mapping_slots.is_empty() {
            ensure!(
                page.width.is_finite()
                    && page.height.is_finite()
                    && page.width > 0.
                    && page.height > 0.,
                "Invalid recovery bounds on page {n}"
            );
            work.regions += 1;
            work.pages.push(PageRead {
                mapping_slots,
                page: n,
                regions: vec![ReadRegion {
                    bbox: Rect::new(0., 0., page.width, page.height),
                    placement: None,
                    divider_before: None,
                    probe: None,
                }],
                marker_probes: Vec::new(),
            });
            continue;
        }
        let unread = page
            .raster_regions
            .iter()
            .enumerate()
            .filter(|(_, r)| r.status == RasterStatus::Unread)
            .map(|(i, r)| (i, r.bbox));
        let placement = |(i, bbox)| ReadRegion {
            bbox,
            placement: Some(i),
            divider_before: None,
            probe: None,
        };
        let mut regions: Vec<_> = if mode == RereadMode::Dividers {
            gaps.remove(&n).unwrap_or_default()
        } else if mode == RereadMode::Selective {
            parse::raster::select_for_studio(page, unread)
                .map(placement)
                .collect()
        } else {
            unread
                .filter(|&(_, bbox)| mode == RereadMode::All || page.needs_reading(bbox))
                .map(placement)
                .collect()
        };
        for studio::targets::Check { bbox, probe } in focus.remove(&n).unwrap_or_default() {
            if probe.is_some_and(|p| p.raised() || p.subject() || p.locator().is_some())
                && super::render::sensitive(page)
            {
                continue;
            }
            if !regions.iter().any(|r| r.bbox.contains_center(&bbox)) {
                regions.push(ReadRegion {
                    bbox,
                    placement: None,
                    divider_before: None,
                    probe,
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
                mapping_slots: Vec::new(),
                marker_probes,
            });
        }
    }
    check()?;
    Ok((branch, work))
}

impl Project {
    pub fn plan_reread(&self, mode: RereadMode, pages: &[u32]) -> Result<RereadPlan> {
        self.plan_reread_with_stop(mode, pages, host::check)
    }

    /// Poll for cancellation while planning, without staging a child or opening a reader.
    pub fn plan_reread_with_stop(
        &self,
        mode: RereadMode,
        pages: &[u32],
        mut check: impl FnMut() -> Result<()>,
    ) -> Result<RereadPlan> {
        let (_, work) = capture_plan(self, mode, pages, &mut check)?;
        Ok(work)
    }

    /// Progress reports completed units, total units and the current page.
    /// Structure counts eligible pages. Page zero marks a saving checkpoint,
    /// including just before publication. An empty plan reports (0, 0, 0).
    pub fn reread(
        &self,
        root: &Path,
        output: &Path,
        options: RereadOptions<'_>,
        progress: impl FnMut(usize, usize, u32) -> Result<()>,
    ) -> Result<RereadReport> {
        self.reread_with_stop(root, output, options, host::check, progress)
    }

    /// Poll independently of progress, including before the first page and under
    /// the final project lock. The stop check must not block.
    pub fn reread_with_stop(
        &self,
        root: &Path,
        output: &Path,
        options: RereadOptions<'_>,
        mut check: impl FnMut() -> Result<()>,
        mut progress: impl FnMut(usize, usize, u32) -> Result<()>,
    ) -> Result<RereadReport> {
        let RereadOptions {
            mode,
            engine,
            pages,
            mut cache,
        } = options;
        let start = Instant::now();
        if mode.is_refinement() {
            // Both Reuse and Fresh can write observations into the parent.
            cache = CacheMode::Off;
            // Staging creates missing directories. Check the existing ancestor
            // before it can create anything inside the original project.
            let mut target = storage::parent(output);
            while target.file_name().is_some() && !target.try_exists()? {
                target = storage::parent(target);
            }
            ensure!(
                !target.canonicalize()?.starts_with(self.dir.canonicalize()?),
                super::JobIssue::Destination(
                    "Choose a refinement destination outside the original project".into()
                )
            );
        }
        check()?;
        let dir = storage::stage(output)?;
        let (mut branch, work) = capture_plan(self, mode, pages, &mut check)?;
        ensure!(
            mode != RereadMode::Scan || work.protected.is_empty(),
            "Cannot replace pages with edit history, covered text, redactions, blank previews with text or incomplete annotation checks. Inspect the protected pages in the plan and select other pages"
        );
        let mut fixed = branch.protected.clone();
        fixed.extend(branch.base.sensitive_pages());
        let mut detached_pages = Vec::new();
        let map = &mut branch.base.map;
        check()?;
        let (bytes, hash) = storage::copy_source(&self.dir.join("source.pdf"), &dir)?;
        ensure!(
            hash == map.source.blake3 && bytes == map.source.bytes,
            "Source changed during reread"
        );
        check()?;
        let (mut replaced, mut scan_no_text) = (0, Vec::new());
        let (mut mapping_recovered, mut mapping_retained) = (Vec::new(), Vec::new());
        let (mut words_added, mut new_conflicts) = (0, 0);
        let (mut used, mut cached, mut recognized, mut reader_id) = (None, 0, 0, None);
        let mut list_markers_found = 0;
        let mut marker_pages_cached = 0;
        let mut pages_rendered = 0;
        let mut structure_pages = Vec::new();
        let mut divider_readings = Vec::new();
        let mut rebuild = BTreeSet::new();
        let mut observed = BTreeSet::new();
        let total = work.regions
            + work.structure_pages.len()
            + work
                .pages
                .iter()
                .filter(|job| !job.marker_probes.is_empty())
                .count();
        let embedded = |word: &Word| matches!(word.origin, Origin::Native | Origin::OcrLayer);
        let selected: BTreeSet<_> = work
            .pages
            .iter()
            .map(|job| job.page)
            .chain(work.structure_pages.iter().copied())
            .collect();
        if total > 0 || map.input.pages.iter().any(|p| p.words.iter().any(embedded)) {
            let subjects = work
                .pages
                .iter()
                .flat_map(|job| &job.regions)
                .any(|target| target.probe.is_some_and(|p| p.subject()))
                .then(|| studio::targets::SubjectWords::collect(map, |n| !fixed.contains(&n)));
            let input = &mut map.input;
            let path = parse::pdfium_engine(root)?;
            let pdfium = parse::pdfium(root, Some(&path))?;
            let pdf = pdfium
                .load_pdf_from_reader(storage::regular(&dir.path().join("source.pdf"))?, None)?;
            ensure!(
                pdf.pages().len() as usize == input.pages.len(),
                "The page count changed"
            );
            check()?;
            // Every child writes the complete transcript, including pages
            // outside the requested plan. Refresh checks on retained text.
            // A pixel replacement discards the old readings on that sheet.
            for page in &input.pages {
                check()?;
                let n = page.number;
                if mode == RereadMode::Scan && selected.contains(&n) {
                    continue;
                }
                let promote = mode.is_refinement() && selected.contains(&n);
                let eligible =
                    |word: &Word| embedded(word) && (promote || !word.lacks_visible_support());
                if page.words.iter().any(eligible) {
                    let source = pdf
                        .pages()
                        .get((n - 1).try_into()?)
                        .map_err(|_| JobIssue::RefinementCheck(n))?;
                    if let Err(error) =
                        parse::check_overpaint(&source, page, |_, w| eligible(w), &mut check)
                    {
                        // Leave a caller's stop request distinguishable from an unreadable source.
                        check()?;
                        if matches!(
                            error.downcast_ref::<JobIssue>(),
                            Some(JobIssue::Cancelled(_))
                        ) {
                            return Err(error);
                        }
                        return Err(JobIssue::RefinementCheck(n).into());
                    }
                }
            }
            let candidates = &work.structure_pages;
            if let Some(&last) = candidates.last() {
                check()?;
                progress(0, total, candidates[0])?;
                structure_pages =
                    parse::structure_for_studio(root, &pdf, input, candidates, &mut |n| {
                        check()?;
                        let done = candidates.partition_point(|&p| p < n);
                        if done > 0 {
                            progress(done, total, n)?;
                        }
                        Ok(())
                    })?;
                check()?;
                progress(total, total, last)?;
                pages_rendered = structure_pages.len();
                rebuild.extend(structure_pages.iter().copied());
            } else if total > 0 {
                let original_fonts = input.fonts.len();
                // ink::style indexes regular, bold, italic and bold italic
                // relative to the first face. A single prior OCR font may
                // be followed by arbitrary native fonts.
                let font = if work.pages.iter().any(|job| !job.mapping_slots.is_empty()) {
                    parse::ocr_faces(&mut input.fonts)
                } else {
                    optical_font(input)
                };
                let mut done = 0;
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
                let mut reader = engine::CachedReader::new(root, engine, &self.dir, &hash, cache);
                for job in &work.pages {
                    let n = job.page;
                    let i = n as usize - 1;
                    let page = &mut input.pages[i];
                    check()?;
                    progress(done, total, n)?;
                    if mode == RereadMode::Scan {
                        let sheet = parse::read_page_from_ink(&pdf, i, &mut reader, font)?;
                        ensure!(
                            (sheet.width - page.width).abs() < 0.01
                                && (sheet.height - page.height).abs() < 0.01,
                            "Page dimensions changed on page {n}"
                        );
                        let read = sheet.words.iter().filter(|w| w.excluded.is_none()).count();
                        if read == 0 {
                            scan_no_text.push(n);
                        }
                        words_added += read;
                        replaced += page.words.iter().filter(|w| w.excluded.is_none()).count();
                        *page = sheet;
                        observed.insert(n);
                        rebuild.insert(n);
                        pages_rendered += 1;
                        done += 1;
                        check()?;
                        progress(done, total, n)?;
                        continue;
                    }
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
                        check()?;
                        progress(done, total, n)?;
                        continue;
                    }
                    let source_page = pdf.pages().get(i as i32)?;
                    let image = parse::render_page(&source_page, page.width)?;
                    let windows = parse::PageWindows::new(&source_page);
                    check()?;
                    pages_rendered += 1;
                    if !job.mapping_slots.is_empty() {
                        check()?;
                        let pass = parse::RasterPass::Studio {
                            only_missing: mode == RereadMode::Missing,
                        };
                        let before = page.words.len();
                        let accepted = parse::recover_mapping(
                            page,
                            &image,
                            &job.mapping_slots,
                            &mut reader,
                            font,
                            pass,
                        )
                        .with_context(|| format!("Checking damaged text on page {n}"))?;
                        check()?;
                        if let Some(displaced) = accepted {
                            parse::contrast::observe(page, &image);
                            for w in &page.words[before..] {
                                match w.excluded {
                                    None => words_added += 1,
                                    Some(Exclusion::OcrConflict(_)) => new_conflicts += 1,
                                    _ => (),
                                }
                            }
                            replaced += displaced;
                            rebuild.insert(n);
                            observed.insert(n);
                            mapping_recovered.push(n);
                        } else {
                            // Preserve existing reader provenance on a rejected trial.
                            mapping_retained.push(n);
                        }
                        done += 1;
                        progress(done, total, n)?;
                        continue;
                    }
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
                        check()?;
                        progress(done, total, n)?;
                    }
                    let from = page.words.len();
                    let prior_reads = reader.recognized + reader.cached;
                    let mut sheet = (mode == RereadMode::Dividers)
                        .then(|| super::dividers::Sheet::new(&image, page))
                        .transpose()?;
                    for target in &job.regions {
                        if let Some(before) = target.divider_before {
                            let sheet = sheet.as_mut().context("Missing index sheet")?;
                            let reading = sheet
                                .read(&mut reader, page, target.bbox, before, font)
                                .with_context(|| {
                                    format!("Checking an index divider on page {n}")
                                })?;
                            divider_readings.push(reading);
                        } else if let Some(slot) = target.placement {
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
                        } else if let Some(probe) = target.probe.filter(|p| p.subject()) {
                            parse::raster::read_subject(
                                &windows,
                                page,
                                target.bbox,
                                &mut reader,
                                font,
                                probe,
                                subjects.as_ref().context("Missing index vocabulary")?,
                            )
                            .with_context(|| format!("Checking an index subject on page {n}"))?;
                        } else if let Some(probe) = target.probe.filter(|p| p.raised()) {
                            parse::raster::read_raised(
                                &windows,
                                page,
                                target.bbox,
                                &mut reader,
                                font,
                                probe,
                            )
                            .with_context(|| format!("Reading raised print on page {n}"))?;
                        } else {
                            parse::raster::read_slice(
                                page,
                                target.bbox,
                                &image,
                                &mut reader,
                                font,
                                target.probe,
                            )
                            .with_context(|| format!("Checking a line on page {n}"))?;
                        }
                        done += 1;
                        check()?;
                        progress(done, total, n)?;
                    }
                    if mode != RereadMode::Dividers
                        && reader.recognized + reader.cached > prior_reads
                    {
                        parse::contrast::observe(page, &image);
                        observed.insert(n);
                    }
                    for w in &page.words[from..] {
                        match w.excluded {
                            None => words_added += 1,
                            Some(Exclusion::OcrConflict(_)) => new_conflicts += 1,
                            _ => (),
                        }
                    }
                }
                if words_added == 0
                    && input.fonts.len() > original_fonts
                    && !input.pages.iter().any(|page| {
                        page.words.iter().any(|w| {
                            w.font as usize >= original_fonts
                                || w.ink_font
                                    .is_some_and(|slot| slot as usize >= original_fonts)
                        })
                    })
                {
                    input.fonts.truncate(original_fonts);
                }
                used = reader.used();
                cached = reader.cached;
                recognized = reader.recognized;
                reader_id = reader.identity;
            }
        }
        check()?;
        progress(total, total, 0)?;
        if mode == RereadMode::Dividers {
            let anchors: std::collections::BTreeMap<_, _> = divider_readings
                .iter()
                .filter_map(|r| Some(((r.page, r.before), r.added?)))
                .collect();
            ensure!(
                anchors.len() == words_added && map.place_index_dividers(&anchors),
                "Cannot add index dividers without changing existing entries"
            );
            if words_added > 0 {
                let doc = parse::reconstruct(&map.input)?;
                check()?;
                map.stats = doc.stats;
                map.routing = doc.routing;
            }
        } else if !work.pages.is_empty() || !structure_pages.is_empty() {
            let mut input = mem::take(&mut map.input);
            if mode == RereadMode::Scan {
                input.outline.retain(|item| !rebuild.contains(&item.page));
            }
            check()?;
            let doc = parse::reconstruct(&input)?;
            check()?;
            let mut updated = studio::project(map.source.clone(), input, doc);
            let detached = updated.keep_layout(map, &rebuild);
            if let Some(page) = detached.intersection(&fixed).next() {
                anyhow::bail!(JobIssue::ProtectedContinuation(*page));
            }
            detached_pages.extend(detached);
            updated.page_readers = mem::take(&mut map.page_readers);
            if !observed.is_empty() {
                let engine = used.context("Missing page reader")?;
                let reader = engine.recorded()?;
                updated.page_readers.retain(|p| !observed.contains(&p.page));
                updated
                    .page_readers
                    .extend(observed.into_iter().map(|page| studio::PageReader {
                        page,
                        reader,
                        languages: engine.languages(),
                    }));
                updated.page_readers.sort_unstable_by_key(|p| p.page);
            }
            *map = updated;
        }
        check()?;
        storage::validate(map)?;
        if mode == RereadMode::Scan {
            for job in &work.pages {
                check()?;
                let i = job.page as usize - 1;
                storage::validate_pixel_page(
                    &map.input.pages[i],
                    &map.coverage[i],
                    map.input.fonts.len(),
                )?;
            }
        }
        storage::check_readings(map)?;
        check()?;
        let raw = studio::markdown(map, Edition::Transcript, |_| None);
        storage::member(&dir, &dir.path().join("raw.md"), raw.as_bytes())?;
        check()?;
        let publication_holds = super::render::publication_holds(&map.input.pages);
        let version = branch.initialize(self, &dir)?;
        check()?;
        let report = RereadReport {
            publication_holds,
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
            structure_pages,
            detached_pages,
            words_added,
            words_replaced: (mode == RereadMode::Scan).then_some(replaced),
            mapping_displaced: (!mapping_recovered.is_empty() || !mapping_retained.is_empty())
                .then_some(replaced),
            mapping_recovered,
            mapping_retained,
            scan_no_text,
            new_conflicts,
            divider_readings,
            elapsed_ms: start.elapsed().as_millis(),
        };
        storage::seal(
            &dir,
            "reread.json",
            &serde_json::to_vec_pretty(&report)?,
            true,
        )?;
        check()?;
        self.with_current(false, || {
            check()?;
            self.copy_marks(dir.path())?;
            self.copy_inspections(dir.path())?;
            check()?;
            progress(total, total, 0)?;
            check()?;
            storage::finish_checked(dir, output, check)
        })?;
        Ok(report)
    }
}
