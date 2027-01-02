//! Portable PDF projects. This route never initializes legacy job processing,
//! opens a credential store or fetches a missing engine.
pub mod comparison;
pub use comparison::{Report as ComparisonReport, compare_projects};
pub(crate) mod diagnostics;
pub mod host;
pub(crate) use diagnostics::{bundled_asset, engines_path, structure_assets};
pub use diagnostics::{
    bundled_ranker, readiness, restrict_discovery, restricted, standalone_binary,
};
mod dividers;
mod engine;
pub use dividers::{Outcome as DividerOutcome, Reading as DividerReading};
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod inventory;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub use inventory::verify_kit;
mod verify;
pub use verify::{PATCH_LIMIT, PrintSummary, Verification, verify};
mod render;
pub(crate) use render::sensitive;
pub use render::{
    ExportOptions, Preview, PreviewCache, PreviewInfo, PublicationHold, PublicationReason,
    PublicationStep, PublishedEdition, RecoveryPages,
};

/// Trusted boundaries for one-shot jobs. Preserve the cause for the terminal,
/// while the Mac host can map the type to a fixed recovery instruction.
#[derive(Debug, thiserror::Error)]
pub enum JobIssue {
    #[error("--job-errors requires a single PDF")]
    SinglePdf,
    #[error("{0}")]
    Cancelled(&'static str),
    #[error("Could not report progress")]
    Progress,
    #[error("Select a local GGUF model file")]
    Model,
    #[error("Check the local model and inference executable")]
    Runtime,
    #[error("Check the configured inference service")]
    Service,
    #[error(
        "Every newly attempted question returned an invalid answer. Check the local chat template, reasoning settings and token limit. For missing log probabilities use portable mode. No edition was published."
    )]
    Replies,
    #[error("{0}")]
    Destination(String),
    #[error(
        "Rereading would change a continuation on protected page {0}. The original project is unchanged."
    )]
    ProtectedContinuation(u32),
    #[error(
        "Cannot rule out covered text on page {0}. Inspect source.pdf and reimport it into a new project before refining."
    )]
    RefinementCheck(u32),
    #[error(
        "The cover check on page {0} exceeded the inspection budget. Inspect the original PDF privately."
    )]
    CoverBudget(u32),
}

/// A final check can fail after publication. Installing a PNG alone does
/// not commit a history edit.
#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("Project is busy. Wait for other project operations to finish, then retry")]
    Busy,
    #[error("Stale revision. Reopen the project before applying changes")]
    Stale,
    #[error("The project folder or block map was replaced. Reopen the intended project")]
    Moved,
    #[error(
        "Page {0} uses unsupported source words. Import source.pdf as a new project. Keep this project to compare your saved edits."
    )]
    UnsupportedReading(u32),
    #[error("Bookmarks changed. Reload the review.")]
    MarksChanged,
    #[error("Inspection status changed. Reload the review.")]
    InspectionsChanged,
    #[error(
        "Revision {0} was committed but durability is unconfirmed. Reopen it before taking another action"
    )]
    Published(String),
    #[error("Bookmarks {0} published but durability is unconfirmed. Reload before retrying.")]
    MarksPublished(String),
    #[error(
        "Inspection status {0} published but durability is unconfirmed. Reopen before retrying."
    )]
    InspectionsPublished(String),
    #[error(
        "PNG {0} was installed but the final check failed. No history edit was made. Reopen the intended project and check the image before retrying."
    )]
    ImagePublished(blake3::Hash),
    #[error(
        "Published {0} but could not confirm durability. Check the saved output before retrying"
    )]
    DirectoryPublished(String),
}

#[cfg(target_os = "macos")]
mod vision;
pub use engine::{Engine, ImportBatch};
mod corroboration;
mod numbers;
pub use corroboration::{HeldReport, OpticalAudit, ScanEvidence, ScanMatch};
pub use numbers::{Agreement as NumberAgreement, NumberCheck, NumberReport};
#[cfg(feature = "chart-evidence")]
mod charts;
#[cfg(feature = "chart-evidence")]
pub use charts::{ChartReport, LayoutCharts};
mod forms;
pub use forms::{FormReport, FormReportV2};
mod inspections;
mod layers;
mod support;
#[doc(hidden)]
pub use layers::worker::ink_worker_if_requested;
pub use layers::{DarkRegionAudit, LayerAudit, SourceWork};
mod captions;
mod plates;
mod review;
mod surface;
pub use review::{
    BatchEvidence, BookmarkPlan, Disposition, Guidance, GuidanceKind, Mark, ReviewSheet,
};
mod cache;
mod marker_cache;
mod observations;
mod rank;
#[derive(Clone, Copy, Debug, Default, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CacheMode {
    #[default]
    Reuse,
    Fresh,
    Off,
}
mod inference;
mod proof;
pub(crate) mod runtime;
#[cfg(unix)]
#[doc(hidden)]
pub mod supervisor;
pub use proof::{
    Backend, ChatMode, CleanCoverage, CleanOptions, CleanReport, CleanStages, ImageWork,
    JobProgress, PreparationWork, Profile, Progress,
};
pub mod recover;
mod reread;
mod squares;
mod storage;
pub use reread::{PageRead, ReadRegion, RereadMode, RereadOptions, RereadPlan, RereadReport};
pub use storage::{CleanParent, Project, Revision, check_output_folder};

/// Current contracts for editors. Project-side schemas describe the version
/// at creation and can predate additive operations in a later worker.
pub fn schemas() -> serde_json::Value {
    serde_json::json!({
        "blocks": schemars::schema_for!(studio::SourceMap),
        "patch": schemars::schema_for!(studio::Patch),
    })
}

use crate::parse;
use anyhow::{Context, Result, ensure};
use librarian_core::studio::{self, Edition, Source};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recognize {
    Off,
    Missing,
    All,
    /// OCR every rendered page without mining the PDF text layer.
    Scan,
}

pub struct Import<'a> {
    pub source: &'a Path,
    pub output: &'a Path,
    pub library: &'a Path,
    pub pdfium: Option<&'a Path>,
    pub ocr: Recognize,
}

/// Report paths stay strings when possible. Only the hex field is lossless
/// in the tagged form; display is for readers, not filesystem operations.
pub fn serialize_report_path<S: serde::Serializer>(
    path: &Path,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    use serde::ser::Error as _;
    use std::fmt::Write;

    if let Some(text) = path.to_str() {
        return serializer.serialize_str(text);
    }

    #[derive(Serialize)]
    struct NativePath<'a> {
        display: std::borrow::Cow<'a, str>,
        encoding: &'static str,
        hex: String,
    }

    let mut hex = String::new();
    #[cfg(unix)]
    let encoding = {
        use std::os::unix::ffi::OsStrExt;
        for byte in path.as_os_str().as_bytes() {
            write!(hex, "{byte:02x}").map_err(S::Error::custom)?;
        }
        "unix_bytes"
    };
    #[cfg(windows)]
    let encoding = {
        use std::os::windows::ffi::OsStrExt;
        for unit in path.as_os_str().encode_wide() {
            write!(hex, "{unit:04x}").map_err(S::Error::custom)?;
        }
        "windows_u16"
    };
    NativePath {
        display: path.to_string_lossy(),
        encoding,
        hex,
    }
    .serialize(serializer)
}

#[derive(Serialize)]
pub struct Report {
    #[serde(serialize_with = "serialize_report_path")]
    pub project: PathBuf,
    #[serde(flatten)]
    pub version: Revision,
    pub pages: usize,
    pub words: u32,
    pub blocks: usize,
    pub visible: usize,
    pub findings: usize,
    pub replacement_character_pages: Vec<u32>,
    pub publication_holds: Vec<PublicationHold>,
    pub local_ocr_pages: Vec<u32>,
    /// Mapping attempts declined by the local coverage check.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mapping_retained: Vec<u32>,
    pub pixels_only: bool,
    /// Actual optical page workers. Zero when no page was read optically.
    pub optical_workers: u8,
    pub reader: Option<Engine>,
    pub parser: parse::Timing,
    pub stages_ms: ImportStages,
    pub elapsed_ms: u128,
}

#[derive(Debug, thiserror::Error)]
#[error("Import cancelled before publication")]
pub struct ImportCancelled;

/// Consecutive wall times for a published project. Differences of elapsed
/// milestones make the integer values add up even for sub-millisecond work.
#[derive(Default, Serialize)]
pub struct ImportStages {
    pub setup: u128,
    pub snapshot: u128,
    pub parse: u128,
    pub project: u128,
    pub validate: u128,
    pub initialize: u128,
    pub transcript: u128,
    pub publish: u128,
}

struct StageClock {
    start: Instant,
    elapsed_ms: u128,
}

impl StageClock {
    fn lap(&mut self) -> u128 {
        let now = self.start.elapsed().as_millis().max(self.elapsed_ms);
        now - std::mem::replace(&mut self.elapsed_ms, now)
    }
}

struct PreparedImport {
    dir: tempfile::TempDir,
    map: studio::SourceMap,
    local_ocr_pages: Vec<u32>,
    mapping_retained: Vec<u32>,
    reader: Option<Engine>,
    optical_workers: u8,
    parser: parse::Timing,
    clock: StageClock,
    stages: ImportStages,
    next: ImportBatch,
}

pub struct Transcript {
    pub replacement_character_pages: Vec<u32>,
    pub markdown: String,
    pub pages: usize,
    pub receipt: serde_json::Value,
}

fn check_stop(stop: &std::sync::atomic::AtomicBool) -> Result<()> {
    ensure!(
        !stop.load(std::sync::atomic::Ordering::Acquire) && !host::disconnected(),
        ImportCancelled
    );
    Ok(())
}

impl Import<'_> {
    pub fn run(&self, progress: impl FnMut(usize, usize) -> Result<()>) -> Result<Report> {
        self.run_with(Engine::Auto, progress)
    }

    pub fn run_with(
        &self,
        engine: Engine,
        progress: impl FnMut(usize, usize) -> Result<()>,
    ) -> Result<Report> {
        self.run_with_stop(engine, &std::sync::atomic::AtomicBool::new(false), progress)
    }

    pub fn run_with_stop(
        &self,
        engine: Engine,
        stop: &std::sync::atomic::AtomicBool,
        progress: impl FnMut(usize, usize) -> Result<()>,
    ) -> Result<Report> {
        self.run_with_workers(engine, stop, 2, progress)
    }

    /// Cap whole-page optical concurrency. Other import paths stay serial.
    pub fn run_with_workers(
        &self,
        engine: Engine,
        stop: &std::sync::atomic::AtomicBool,
        scan_workers: u8,
        progress: impl FnMut(usize, usize) -> Result<()>,
    ) -> Result<Report> {
        self.run_in_batch(&mut ImportBatch::new(engine), stop, scan_workers, progress)
    }

    /// Check out the idle process before any fallible work. Only publication
    /// returns it to the batch; all error paths drop it.
    fn prepare(
        &self,
        batch: &mut ImportBatch,
        stop: &std::sync::atomic::AtomicBool,
        scan_workers: u8,
        mut progress: impl FnMut(usize, usize) -> Result<()>,
        held: &mut Option<recover::Snapshot>,
    ) -> Result<PreparedImport> {
        let mut reader = batch.session(self.library, scan_workers);
        ensure!(
            (1..=2).contains(&scan_workers),
            "Choose a scan worker limit of 1 or 2"
        );
        let check = || check_stop(stop);
        check()?;
        ensure!(parse::supported(self.source), "Choose a PDF file");
        let mut clock = StageClock {
            start: Instant::now(),
            elapsed_ms: 0,
        };
        let pdfium = parse::pdfium(self.library, self.pdfium)?;
        check()?;
        let dir = storage::stage(self.output)?;
        check()?;
        let setup = clock.lap();
        let (bytes, blake3) = storage::copy_source(self.source, &dir)?;
        let snapshot_ms = clock.lap();
        check()?;
        let snapshot = dir.path().join("source.pdf");
        let pixels_only = self.ocr == Recognize::Scan;
        let parsed = match parse::parse_open(
            &pdfium,
            &snapshot,
            storage::regular(&snapshot)?,
            parse::Engines {
                reader: (self.ocr != Recognize::Off).then_some(&mut reader),
                modelled: None,
                drawing: None,
            },
            None,
            |page, pages| {
                check()?;
                progress(page, pages)?;
                check()
            },
            if pixels_only {
                parse::RasterPass::Pixels
            } else {
                parse::RasterPass::Studio {
                    only_missing: self.ocr == Recognize::Missing,
                }
            },
        ) {
            Ok(parsed) => parsed,
            Err(error) => {
                if parse::inconclusive_cover(&error) {
                    *held = Some(recover::Snapshot::new(dir, bytes, blake3));
                }
                return Err(error);
            }
        };
        check()?;
        ensure!(
            pixels_only == (parsed.input.format == "pdf-pixels"),
            "Parser returned the wrong source mode"
        );
        let used = reader.used();
        let optical_workers = reader.workers();
        let next = reader.into_batch();
        if pixels_only {
            let pages = &parsed.input.pages;
            ensure!(
                !pages.is_empty()
                    && used.is_some()
                    && parsed
                        .ocr_pages
                        .iter()
                        .copied()
                        .eq(pages.iter().map(|p| p.number))
                    && pages.iter().all(|p| p.raster_regions.len() == 1),
                "Scan requires one completed optical reading per page"
            );
        }
        let name = self
            .source
            .file_name()
            .context("Expected a source filename")?
            .to_string_lossy()
            .into_owned();
        let parse_ms = clock.lap();
        let mut map = studio::project(
            Source {
                name,
                bytes,
                blake3,
            },
            parsed.input,
            parsed.document,
        );
        if let Some(engine) = used {
            let reader = engine.recorded()?;
            map.page_readers = parsed
                .ocr_pages
                .iter()
                .map(|&page| studio::PageReader {
                    page,
                    reader,
                    languages: engine.languages(),
                })
                .collect();
            map.page_readers.sort_unstable_by_key(|p| p.page);
            map.page_readers.dedup_by_key(|p| p.page);
        }
        check()?;
        let project = clock.lap();
        storage::validate(&map)?;
        check()?;
        let stages = ImportStages {
            setup,
            snapshot: snapshot_ms,
            parse: parse_ms,
            project,
            validate: clock.lap(),
            ..ImportStages::default()
        };
        Ok(PreparedImport {
            dir,
            map,
            local_ocr_pages: parsed.ocr_pages,
            mapping_retained: parsed.mapping_retained,
            reader: used,
            optical_workers,
            parser: parsed.timing,
            clock,
            stages,
            next,
        })
    }

    pub fn run_in_batch(
        &self,
        batch: &mut ImportBatch,
        stop: &std::sync::atomic::AtomicBool,
        scan_workers: u8,
        progress: impl FnMut(usize, usize) -> Result<()>,
    ) -> Result<Report> {
        self.run_retaining(batch, stop, scan_workers, progress, &mut None)
    }

    /// Like run_in_batch. A typed visibility failure before publication
    /// can return the staged source for an explicit private pixel reading.
    /// Drop the snapshot to discard it. It is never a successful import.
    pub fn run_retaining(
        &self,
        batch: &mut ImportBatch,
        stop: &std::sync::atomic::AtomicBool,
        scan_workers: u8,
        progress: impl FnMut(usize, usize) -> Result<()>,
        held: &mut Option<recover::Snapshot>,
    ) -> Result<Report> {
        *held = None;
        let PreparedImport {
            dir,
            map,
            local_ocr_pages,
            mapping_retained,
            reader,
            optical_workers,
            parser,
            mut clock,
            mut stages,
            next,
        } = self.prepare(batch, stop, scan_workers, progress, held)?;
        // A held snapshot may be needed for private OCR. It must never
        // contain an openable project for the unsupported reading.
        check_stop(stop)?;
        if let Err(error) = storage::check_readings(&map) {
            if matches!(
                error.downcast_ref::<ProjectError>(),
                Some(ProjectError::UnsupportedReading(_))
            ) {
                *held = Some(recover::Snapshot::new(
                    dir,
                    map.source.bytes,
                    map.source.blake3,
                ));
            }
            return Err(error);
        }
        check_stop(stop)?;
        let version = storage::initialize(&dir, &map)?;
        stages.initialize = clock.lap();
        check_stop(stop)?;
        let raw = studio::markdown(&map, Edition::Transcript, |_| None);
        stages.transcript = clock.lap();
        fs::create_dir(dir.path().join("assets"))?;
        storage::seal(&dir, "raw.md", raw.as_bytes(), true)?;
        check_stop(stop)?;
        // Publication owns the outcome from here, including any parent sync error.
        storage::finish_checked(dir, self.output, || check_stop(stop))?;
        *batch = next;
        stages.publish = clock.lap();
        Ok(Report {
            project: self.output.to_owned(),
            version,
            pages: map.input.pages.len(),
            words: map.stats.words,
            blocks: map.blocks.len(),
            visible: map.blocks.iter().filter(|b| b.visible()).count(),
            findings: map.findings.len(),
            replacement_character_pages: render::replacement_character_pages(
                &map,
                Edition::Transcript,
            ),
            publication_holds: render::publication_holds(&map.input.pages),
            local_ocr_pages,
            mapping_retained,
            reader,
            optical_workers,
            pixels_only: self.ocr == Recognize::Scan,
            parser,
            stages_ms: stages,
            elapsed_ms: clock.elapsed_ms,
        })
    }

    /// Use the output's parent for a private snapshot, not a saved project.
    pub fn transcript(
        &self,
        engine: Engine,
        stop: &std::sync::atomic::AtomicBool,
    ) -> Result<Transcript> {
        self.transcript_checked(engine, stop, |_, _| Ok(()))
    }

    fn transcript_checked(
        &self,
        engine: Engine,
        stop: &std::sync::atomic::AtomicBool,
        inspect: impl FnOnce(&Project, &mut Transcript) -> Result<()>,
    ) -> Result<Transcript> {
        let PreparedImport {
            dir,
            map,
            local_ocr_pages,
            mapping_retained,
            reader,
            ..
        } = self.prepare(
            &mut ImportBatch::new(engine),
            stop,
            2,
            |_, _| Ok(()),
            &mut None,
        )?;
        let project = Project::staged(&dir, map, || check_stop(stop))?;
        check_stop(stop)?;
        host::check()?;
        project.check_publication_at(Some(self.library), false, |_| check_stop(stop))?;
        check_stop(stop)?;
        let markdown = studio::editor_transcript(&project.map).context(
            "Ambiguous page markers in transcript. Use rip to inspect the original blocks.",
        )?;
        let pages = project.map.input.pages.len();
        let replacement_character_pages = project.replacement_character_pages(Edition::Transcript);
        let receipt = serde_json::json!({
            "source_blake3": project.version.source_blake3,
            "pages": pages,
            "bytes": markdown.len(),
            "blocks": project.map.blocks.len(),
            "pixels_only": project.pixels_only(),
            "pages_needing_ocr": project.pending_ocr_pages(),
            "replacement_character_pages": &replacement_character_pages,
            "local_ocr_pages": local_ocr_pages,
            "mapping_retained": mapping_retained,
            "reader": reader,
        });
        let mut transcript = Transcript {
            replacement_character_pages,
            markdown,
            pages,
            receipt,
        };
        inspect(&project, &mut transcript)?;
        drop(project);
        dir.close().context("Cannot remove transcript snapshot")?;
        Ok(transcript)
    }
}

#[derive(Serialize)]
pub struct CellTraceView<'a> {
    pub version: &'a Revision,
    pub trace: librarian_core::records::CellTrace,
}

impl Project {
    pub fn cell_trace(
        &self,
        page: u32,
        block: &str,
        row: u32,
        col: u32,
    ) -> Result<CellTraceView<'_>> {
        let trace = librarian_core::records::trace_cell(&self.map, page, block, row, col)
            .map_err(anyhow::Error::msg)?;
        self.with_current(false, || {
            Ok(CellTraceView {
                version: &self.version,
                trace,
            })
        })
    }

    pub fn span_trace(
        &self,
        page: u32,
        block: &str,
        cell: Option<[u32; 2]>,
        bytes: [usize; 2],
        against: Option<&Self>,
    ) -> Result<studio::trace::SpanTrace> {
        let trace =
            studio::trace::trace_span(&self.map, page, block, cell, bytes, against.map(|p| &p.map))
                .map_err(anyhow::Error::msg)?;
        // Calculate outside the lock. Validate both saved snapshots together
        // before returning a result, even for a long-lived reader session.
        self.with_current(false, || match against {
            Some(other) => other.with_current(false, || Ok(trace)),
            None => Ok(trace),
        })
    }
}

#[derive(Serialize)]
pub struct PageView<'a> {
    /// Computed from the read layer, independent of editable block order.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub optical_recovery: Option<librarian_core::layout::decoding::OpticalRecovery>,
    pub publication_hold: Option<PublicationHold>,
    pub overlays: Option<&'a librarian_core::layout::Overlays>,
    pub version: &'a Revision,
    pub page: &'a studio::Coverage,
    pub route: Option<&'a librarian_core::layout::Route>,
    pub width: f32,
    pub height: f32,
    pub pdf_to_view: Option<[f32; 6]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scan_frame: Option<librarian_core::layout::ScanFrame>,
    pub blocks: Vec<&'a studio::Block>,
    /// Original block bounds on this page, independent of journal edits.
    pub source_boxes: std::collections::BTreeMap<&'a str, &'a librarian_core::layout::Rect>,
    /// Optional structured view. Carries the same revision as the blocks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tables: Option<Vec<librarian_core::records::Table>>,
    /// Visible or running tables requiring review at this revision. No text or values.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub table_reference_checks: std::collections::BTreeMap<&'a str, studio::ReferenceCheck>,
    /// Edited tables whose text and placement still match the printed grid.
    /// A display hint only. Reference warnings and exports remain independent.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub printed_grids: Vec<&'a str>,
    /// Source artwork used by illustrated reading copies, keyed by table ID.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub table_symbols: std::collections::BTreeMap<&'a str, Vec<studio::table_art::Symbol>>,
    pub words: Option<&'a [librarian_core::layout::Word]>,
}

impl Project {
    /// Serialize the same f32s and source references as the immutable map.
    /// Routing geometry through an untyped JSON value promotes it to f64.
    pub fn page(&self, n: u32, words: bool) -> Result<PageView<'_>> {
        let i = n.checked_sub(1).context("Page numbers start at one")? as usize;
        let pg = self
            .map
            .input
            .pages
            .get(i)
            .context("Page outside this PDF")?;
        let blocks = &self.map.blocks;
        let start = blocks.partition_point(|b| b.element.page < n);
        let blocks: Vec<_> = blocks[start..]
            .iter()
            .take_while(|b| b.element.page == n)
            .collect();
        Ok(PageView {
            optical_recovery: librarian_core::layout::decoding::recovery(pg),
            publication_hold: render::publication_hold(pg),
            overlays: pg.overlays.as_ref(),
            version: &self.version,
            page: self.map.coverage.get(i).context("Missing page coverage")?,
            route: self.map.routing.get(i).filter(|r| r.page == n),
            width: pg.width,
            height: pg.height,
            pdf_to_view: pg.pdf_to_view,
            scan_frame: pg.scan_frame,
            source_boxes: self.page_source_boxes(n, &blocks),
            tables: None,
            printed_grids: blocks
                .iter()
                .filter(|b| {
                    b.keeps_printed_grid() && (b.visible() || b.layer == studio::Layer::Running)
                })
                .map(|b| b.element.id.as_str())
                .collect(),
            table_reference_checks: blocks
                .iter()
                .filter(|b| !b.removed && (b.visible() || b.layer == studio::Layer::Running))
                .filter_map(|b| {
                    self.map
                        .table_reference_check(b)
                        .map(|v| (b.element.id.as_str(), v))
                })
                .collect(),
            table_symbols: blocks
                .iter()
                .filter_map(|b| {
                    let symbols = studio::table_art::symbols(pg, b);
                    (!symbols.is_empty()).then_some((b.element.id.as_str(), symbols))
                })
                .collect(),
            blocks,
            words: words.then_some(&pg.words[..]),
        })
    }
    pub fn page_with_tables(&self, n: u32, words: bool) -> Result<PageView<'_>> {
        let mut page = self.page(n, words)?;
        page.tables =
            Some(librarian_core::records::page_tables(&self.map, n).map_err(anyhow::Error::msg)?);
        Ok(page)
    }

    /// True for a project whose original text came from rendered pages alone.
    pub fn pixels_only(&self) -> bool {
        self.map.input.format == "pdf-pixels"
    }

    pub fn path(&self) -> &Path {
        &self.dir
    }

    /// Self-contained Markdown preview with local references to the PDF.
    pub fn transcript(&self, edition: Edition) -> Result<String> {
        self.check_readings()?;
        Ok(studio::markdown(&self.map, edition, |b| {
            b.element
                .image_asset
                .as_ref()
                .map(|h| format!("assets/{h}.png"))
        }))
    }
}
