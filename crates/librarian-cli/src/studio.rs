//! Scriptable project editor. No library writes or provider setup on this path.
mod batch;
mod blocks;
mod comparison;
mod decide;
pub(crate) mod desk;
pub(crate) mod job;
mod numbers;
mod original;
mod print;
mod recover;
pub(crate) mod reread;
mod session;
mod transcript;
mod wire;
use anyhow::{Context, Result, ensure};
use clap::{Args, Subcommand, ValueEnum};
use librarian_core::studio::{Edition, Patch};
use librarian_native::studio::{
    Engine, ExportOptions, JobIssue, JobProgress, PATCH_LIMIT, Progress, Project, PublicationStep,
    Recognize, Revision, host, restricted,
};
use serde::Serialize;
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{
    io::{self, IsTerminal, Read, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, ValueEnum, Debug)]
enum Ocr {
    /// Use the existing PDF text layer, including embedded OCR.
    Off,
    /// Read images without usable words and pages with severely damaged native fonts.
    Missing,
    /// Read all image regions, including overlaps, and recover severely damaged native fonts.
    All,
    /// OCR every rendered page. Ignore PDF text, links and bookmarks.
    Scan,
}

impl Ocr {
    fn mode(self) -> Recognize {
        match self {
            Self::Off => Recognize::Off,
            Self::Missing => Recognize::Missing,
            Self::All => Recognize::All,
            Self::Scan => Recognize::Scan,
        }
    }
}

#[derive(Clone, Copy, ValueEnum, Debug)]
pub(crate) enum LocalReader {
    #[value(help = match (restricted(), cfg!(target_os = "macos")) {
        (true, true) => "Use Apple Vision only. Requires librarian-vision beside Studio.",
        (true, false) => "Use bundled PaddleOCR only.",
        (false, true) => "Try Apple Vision, then bundled PaddleOCR, then local Tesseract.",
        (false, false) => "Try bundled PaddleOCR, then local Tesseract.",
    })]
    Auto,
    /// Require the bundled engine with word timings.
    Paddle,
    /// Require local Tesseract. Defaults to English unless --ocr-language is set.
    #[value(hide = restricted())]
    Tesseract,
    /// Let Apple Vision detect the script for accurate recognition and language correction.
    #[cfg(target_os = "macos")]
    VisionDetect,
    /// Use the accurate English Apple Vision worker.
    #[cfg(target_os = "macos")]
    Vision,
    /// Use the fast English Apple Vision worker.
    #[cfg(target_os = "macos")]
    VisionFast,
}

impl LocalReader {
    pub(crate) fn with_language(
        self,
        language: Option<librarian_core::studio::TesseractLanguages>,
    ) -> Result<Engine> {
        if let Some(packs) = language {
            ensure!(
                !restricted() && matches!(self, Self::Tesseract),
                "--ocr-language requires --reader tesseract in the full librarian command"
            );
            return Ok(Engine::TesseractWith(packs));
        }
        Ok(self.engine())
    }

    pub(crate) fn engine(self) -> Engine {
        match self {
            Self::Auto => Engine::Auto,
            Self::Paddle => Engine::Paddle,
            Self::Tesseract => Engine::Tesseract,
            #[cfg(target_os = "macos")]
            Self::Vision => Engine::Vision,
            #[cfg(target_os = "macos")]
            Self::VisionFast => Engine::VisionFast,
            #[cfg(target_os = "macos")]
            Self::VisionDetect => Engine::VisionDetect,
        }
    }
}

#[derive(Args)]
pub struct Rip {
    /// A local PDF or folder of PDFs.
    source: PathBuf,
    /// Include subfolders for a folder import.
    #[arg(long)]
    recursive: bool,
    /// New project for a PDF, or destination parent for a folder of PDFs.
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// Additional local recognition. Never uses model or network services.
    #[arg(long,value_enum,default_value_t=Ocr::Off)]
    ocr: Ocr,
    /// Attempt private visible OCR on an inconclusive cover or unsupported reading.
    /// The original import still fails. Never publishes recovered text as a project.
    #[arg(long)]
    recover_on_failure: bool,
    /// Local reader for additional OCR or --recover-on-failure.
    #[arg(long, value_enum)]
    reader: Option<LocalReader>,
    /// Installed Tesseract packs in priority order, e.g. mar+eng. Requires --reader tesseract.
    #[arg(long, requires="reader", value_name="PACKS", hide=librarian_native::studio::restricted())]
    ocr_language: Option<librarian_core::studio::TesseractLanguages>,
    /// Cap concurrent page workers for --ocr scan (1 or 2). Defaults to 2 for Apple Vision, 1 otherwise.
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u8).range(1..=2))]
    scan_workers: Option<u8>,
    /// Emit per-page JSON progress records on stderr.
    #[arg(long)]
    progress: bool,
    /// Explicit PDFium dynamic library, otherwise use the installed engine.
    #[arg(long)]
    pdfium: Option<PathBuf>,
}

fn emit(value: &impl Serialize) -> Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    serde_json::to_writer(&mut out, value)?;
    writeln!(out)?;
    out.flush()?;
    Ok(())
}

// A pipe can stay open without draining. A redirected writer owns
// only a duplicate handle and one text-free line at a time. Never let
// it hold the stderr lock, import state, project files or a Tokio worker.
// If a synchronous OS write stalls, abandon that handle with the worker.
// The command can still finish its cleanup and report the stop on stdout.
#[cfg(any(unix, windows))]
struct ProgressPipe {
    input: std::sync::mpsc::SyncSender<String>,
    output: std::sync::mpsc::Receiver<io::Result<()>>,
}

#[cfg(any(unix, windows))]
impl ProgressPipe {
    fn open(err: &io::Stderr) -> io::Result<Self> {
        use std::sync::mpsc::sync_channel;
        #[cfg(unix)]
        let handle = std::os::fd::AsFd::as_fd(err).try_clone_to_owned()?;
        #[cfg(windows)]
        let handle = std::os::windows::io::AsHandle::as_handle(err).try_clone_to_owned()?;
        let mut sink = std::fs::File::from(handle);
        let (input, pending) = sync_channel::<String>(1);
        let (ack, output) = sync_channel(1);
        std::thread::Builder::new()
            .name("studio-progress".into())
            .spawn(move || {
                for line in pending {
                    let result = Self::write(&mut sink, line.as_bytes());
                    let failed = result.is_err();
                    if ack.send(result).is_err() || failed {
                        break;
                    }
                }
            })?;
        Ok(Self { input, output })
    }

    fn write(sink: &mut std::fs::File, mut line: &[u8]) -> io::Result<()> {
        let start = std::time::Instant::now();
        while !line.is_empty() {
            match sink.write(line) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(n) => line = &line[n..],
                Err(e) if e.kind() == io::ErrorKind::Interrupted => (),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(e) => return Err(e),
            }
            if start.elapsed() >= std::time::Duration::from_secs(10) {
                return Err(io::ErrorKind::TimedOut.into());
            }
        }
        Ok(())
    }

    fn send(
        &self,
        line: String,
        stop: Option<&AtomicBool>,
        mut signal: std::pin::Pin<&mut impl Future<Output = Result<()>>>,
    ) -> Result<()> {
        use std::sync::mpsc::RecvTimeoutError;
        use std::time::{Duration, Instant};
        let started = Instant::now();
        let closed = || io::Error::from(io::ErrorKind::BrokenPipe);
        self.input
            .try_send(line)
            .map_err(|_| closed())
            .context(JobIssue::Progress)?;
        loop {
            if let Some(stop) = stop {
                // The caller checks its flag immediately after the callback.
                if stop.load(Ordering::Acquire) || host::disconnected() {
                    return Ok(());
                }
            } else {
                host::check()?;
                let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
                if let std::task::Poll::Ready(status) = signal.as_mut().poll(&mut cx) {
                    status?;
                    anyhow::bail!(JobIssue::Cancelled("Stopped while reporting progress"));
                }
            }
            if started.elapsed() >= Duration::from_secs(10) {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Progress reader stalled",
                ))
                .context(JobIssue::Progress);
            }
            match self.output.recv_timeout(Duration::from_millis(50)) {
                Ok(result) => return result.context(JobIssue::Progress),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(closed()).context(JobIssue::Progress);
                }
                Err(RecvTimeoutError::Timeout) => (),
            }
        }
    }
}

pub(crate) fn progress_writer<T: Serialize>(
    stop: Option<&AtomicBool>,
) -> impl FnMut(&T) -> Result<()> + '_ {
    #[cfg(any(unix, windows))]
    let mut signal = Box::pin(crate::proof::shutdown_signal());
    #[cfg(any(unix, windows))]
    let mut pipe = None;
    move |record| {
        if stop.is_some_and(|s| s.load(Ordering::Acquire)) {
            return Ok(());
        }
        let mut line = serde_json::to_string(record).context(JobIssue::Progress)?;
        line.push('\n');
        let err = io::stderr();
        #[cfg(any(unix, windows))]
        if !err.is_terminal() {
            let sender = match &mut pipe {
                Some(sender) => sender,
                None => pipe.insert(ProgressPipe::open(&err).context(JobIssue::Progress)?),
            };
            return sender.send(line, stop, signal.as_mut());
        }
        err.lock()
            .write_all(line.as_bytes())
            .context(JobIssue::Progress)
    }
}

pub(crate) fn progress_step(phase: &'static str, step: PublicationStep) -> JobProgress {
    JobProgress {
        choices: Progress {
            phase,
            done: 0,
            total: 0,
            cached: 0,
        },
        step: Some(step),
    }
}

async fn render_worker<T: Send + 'static>(
    work: impl FnOnce(&AtomicBool) -> Result<T> + Send + 'static,
) -> Result<T> {
    job_worker(move |stop| host::with_interrupt(stop.clone(), || work(stop))).await
}

async fn job_worker<T: Send + 'static>(
    work: impl FnOnce(&std::sync::Arc<AtomicBool>) -> Result<T> + Send + 'static,
) -> Result<T> {
    use std::sync::Arc;
    use std::task::Poll;
    // Poll once before discovery: constructing the async listener does not register it.
    let mut shutdown = std::pin::pin!(crate::proof::shutdown_signal());
    let initial = std::future::poll_fn(|cx| Poll::Ready(shutdown.as_mut().poll(cx))).await;
    let listening = initial.is_pending();
    if let Poll::Ready(status) = initial {
        status.context("Cannot register shutdown listener")?;
    }
    let stop = Arc::new(AtomicBool::new(!listening));
    let worker_stop = Arc::clone(&stop);
    let mut worker = tokio::task::spawn_blocking(move || work(&worker_stop));
    let result = tokio::select! {
        result = &mut worker => result,
        signal = &mut shutdown, if listening => {
            stop.store(true, Ordering::Release);
            let result = worker.await;
            signal.context("Shutdown listener failed")?;
            result
        }
    };
    result.context("Studio worker failed")?
}

impl Rip {
    pub async fn run(self, root: &Path, json: bool, job_errors: bool) -> Result<u8> {
        ensure!(
            self.reader.is_none() || self.recover_on_failure || !matches!(self.ocr, Ocr::Off),
            "Choose --ocr missing, --ocr all, --ocr scan or --recover-on-failure to use a reader"
        );
        let progress = self.progress;
        let root = root.to_owned();
        let (report, single) =
            job_worker(move |stop| self.import(&root, json, job_errors, stop)).await?;
        // Stop reasons take precedence over individual failures. A stopped
        // import can itself contain a failed outcome with a private path.
        if job_errors && report.exit_code() != 0 {
            use batch::StopReason;
            match report.stop_reason {
                Some(StopReason::DiscoveryInterrupted | StopReason::Cancelled) => {
                    job::emit("cancelled")
                }
                Some(StopReason::ProgressFailed) => job::emit("progress_failed"),
                None => match report.failed.first() {
                    Some(failure) => job::emit_import_failure(failure),
                    None => job::emit("failed"),
                },
            }
            return Ok(report.exit_code());
        }
        match report.write_result(single, json, progress) {
            Ok(code) => Ok(code),
            Err(error) => {
                // A closed progress or result pipe must not turn a failed import into success.
                if !progress && report.stop_reason.is_none() {
                    let _ = writeln!(io::stderr().lock(), "Cannot write import result: {error:#}");
                }
                Ok(report.exit_code().max(1))
            }
        }
    }

    fn import(
        self,
        root: &Path,
        json: bool,
        job_errors: bool,
        stop: &std::sync::Arc<AtomicBool>,
    ) -> Result<(batch::Batch, bool)> {
        let reader = self.reader.unwrap_or(LocalReader::Auto);
        let engine = reader.with_language(self.ocr_language)?;
        let ocr = self.ocr.mode();
        ensure!(
            self.scan_workers.is_none() || ocr == Recognize::Scan,
            "--scan-workers requires --ocr scan"
        );
        let can_use_vision = cfg!(target_os = "macos")
            && !matches!(reader, LocalReader::Paddle | LocalReader::Tesseract);
        ensure!(
            self.scan_workers != Some(2) || can_use_vision,
            "--scan-workers 2 requires Apple Vision on macOS (reader auto, vision, vision-detect or vision-fast)"
        );
        let scan_workers = if ocr == Recognize::Scan && can_use_vision {
            self.scan_workers.unwrap_or(2)
        } else {
            1
        };
        let folder = self.source.is_dir();
        ensure!(
            !folder || !job_errors,
            librarian_native::studio::JobIssue::SinglePdf
        );
        let live = !json && !self.progress && io::stderr().is_terminal();
        let mut send = progress_writer(Some(stop));
        let progress = |i: usize, n: usize, path: &Path, p: usize, total: usize| -> Result<()> {
            if self.progress {
                let record = json!({
                    "phase": "read", "file": i, "files": n,
                    "page": (p + 1).min(total), "pages": total
                });
                send(&record)?;
            } else if live && (p == 0 || ocr != Recognize::Off) {
                let mut err = io::stderr().lock();
                if folder {
                    write!(
                        err,
                        "\r{i} of {n} · page {} of {total} · {}   ",
                        p + 1,
                        crate::ui::clean(&path.to_string_lossy())
                    )?;
                } else if p == 0 {
                    writeln!(err, "Reading {total} pages locally…")?;
                } else {
                    write!(err, "\rPreparing page {} of {total}  ", p + 1)?;
                }
                err.flush()?;
            }
            Ok(())
        };
        let settings = batch::Settings {
            library: root,
            pdfium: self.pdfium.as_deref(),
            ocr,
            engine,
            scan_workers,
            stop,
            recovery: self.recover_on_failure.then_some(batch::Recovery {
                stop,
                progress: self.progress,
            }),
        };
        let report = if folder {
            let out = self
                .output
                .context("Choose a folder for the projects with --output")?;
            match batch::queue(&self.source, &out, self.recursive, stop)? {
                batch::Discovery::Interrupted(partial) => partial,
                batch::Discovery::Ready(jobs) => {
                    ensure!(!jobs.is_empty(), "No eligible PDFs in this folder");
                    batch::run_with_settings(jobs, settings, progress)?
                }
            }
        } else {
            ensure!(!self.recursive, "--recursive requires a folder");
            let target = self
                .output
                .unwrap_or_else(|| self.source.with_extension("librarian"));
            settings.single(self.source, target, progress)
        };
        Ok((report, !folder))
    }
}

impl batch::Batch {
    fn exit_code(&self) -> u8 {
        use batch::StopReason;
        match self.stop_reason {
            Some(StopReason::DiscoveryInterrupted | StopReason::Cancelled) => 130,
            Some(StopReason::ProgressFailed) => 1,
            None => u8::from(!self.failed.is_empty()),
        }
    }

    fn write_result(&self, single: bool, json: bool, progress: bool) -> Result<u8> {
        let code = self.exit_code();
        if let Some(report) = self.completed.first().filter(|_| single) {
            if json {
                emit(report)?;
            } else {
                let mut out = io::stdout().lock();
                writeln!(
                    out,
                    "{} pages · {} words · {} blocks · {} findings · {} ms",
                    report.pages, report.words, report.blocks, report.findings, report.elapsed_ms
                )?;
                writeln!(
                    out,
                    "Saved {}\nEdit with librarian studio desk or inspect blocks.json and the two schemas.",
                    desk::display(&report.project)
                )?;
                if !report.replacement_character_pages.is_empty() {
                    writeln!(
                        out,
                        "{}",
                        replacement_notice(&report.replacement_character_pages)
                    )?;
                }
                if code == 0 && report.reader.is_none() && !report.pixels_only && report.words > 0 {
                    writeln!(
                        out,
                        "For a missing chart or table, preview layout in Desk → Reread locally → Structure.\n\
                         For the CLI, replace PROJECT with the saved path and N with a page number.\n\
                         librarian studio reread PROJECT --mode structure --pages N --plan-only\n\
                         If N is in structure_pages, replace --plan-only with\n\
                         --output NEW_PROJECT --revision {}",
                        report.version.revision
                    )?;
                }
            }
        } else if json || self.stop_reason.is_some() {
            // Diagnostics cannot go back through a failed progress pipe.
            emit(self)?;
        } else {
            let mut out = io::stdout().lock();
            writeln!(
                out,
                "\n{} projects saved · {} failed",
                self.completed.len(),
                self.failed.len()
            )?;
            for r in &self.completed {
                writeln!(out, "{} · {} pages", desk::display(&r.project), r.pages)?;
                if !r.replacement_character_pages.is_empty() {
                    writeln!(
                        out,
                        "  {}",
                        replacement_notice(&r.replacement_character_pages)
                    )?;
                }
            }
            // Never send paths, raw failure messages or private review
            // receipts back to a potentially stalled progress consumer.
            let failures = |mut sink: &mut dyn Write| -> Result<()> {
                for err in &self.failed {
                    writeln!(
                        sink,
                        "{} · {}",
                        desk::display(&err.source),
                        crate::ui::clean(&err.message)
                    )?;
                    if let Some(recovery) = &err.recovery {
                        recovery.describe(&mut sink)?;
                    }
                }
                Ok(())
            };
            if progress {
                failures(&mut out)?;
            } else {
                drop(out);
                failures(&mut io::stderr().lock())?;
            }
        }
        Ok(code)
    }
}

#[derive(ValueEnum, Clone, Copy, Debug)]
pub enum Bookmark {
    Keep,
    Later,
    Clear,
}

#[derive(ValueEnum, Clone, Copy, Debug)]
pub enum InspectionStatus {
    Reviewed,
    Open,
}

#[derive(Args, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CellTarget {
    /// One-based PDF page.
    #[arg(long, value_name = "N")]
    page: u32,
    /// Table block ID.
    #[arg(long, value_name = "ID")]
    block: String,
    /// Zero-based physical row.
    #[arg(long, value_name = "R")]
    row: u32,
    /// Zero-based physical column.
    #[arg(long, value_name = "C")]
    col: u32,
}

impl CellTarget {
    fn trace(&self, project: &Project, revision: &str) -> Result<serde_json::Value> {
        ensure!(
            !revision.is_empty() && revision == project.version.revision,
            librarian_native::studio::ProjectError::Stale
        );
        let report = project.cell_trace(self.page, &self.block, self.row, self.col)?;
        Ok(serde_json::to_value(report)?)
    }
}

/// Inspect original positions without transferring a decision or proposing an edit.
#[derive(Args, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpanTarget {
    /// One-based PDF page.
    #[arg(long, value_name = "N")]
    page: u32,
    /// Visible block at this revision.
    #[arg(long, value_name = "ID")]
    block: String,
    /// First UTF-8 byte of the first selected word.
    #[arg(long, value_name = "A")]
    start: usize,
    /// UTF-8 byte immediately after the last selected word.
    #[arg(long, value_name = "B")]
    end: usize,
    /// Zero-based top row of a table cell. Requires --col.
    #[arg(long, requires = "col", value_name = "R")]
    row: Option<u32>,
    /// Zero-based left column of a table cell. Requires --row.
    #[arg(long, requires = "row", value_name = "C")]
    col: Option<u32>,
}
impl SpanTarget {
    fn trace(
        &self,
        project: &Project,
        revision: &str,
        against: Option<(&Project, &str)>,
    ) -> Result<serde_json::Value> {
        let require = |p: &Project, v: &str| -> Result<()> {
            ensure!(
                !v.is_empty() && v == p.version.revision,
                librarian_native::studio::ProjectError::Stale
            );
            Ok(())
        };
        require(project, revision)?;
        if let Some((other, v)) = against {
            require(other, v)?
        }
        let cell = match (self.row, self.col) {
            (None, None) => None,
            (Some(r), Some(c)) => Some([r, c]),
            _ => anyhow::bail!("Choose both row and column for a table cell"),
        };
        let trace = project.span_trace(
            self.page,
            &self.block,
            cell,
            [self.start, self.end],
            against.map(|(p, _)| p),
        )?;
        Ok(
            json!({"schema":"librarian-span-v1","version":&project.version,
            "against_version":against.map(|(p,_)|&p.version),"basis":"text_replay","trace":trace}),
        )
    }
}

#[derive(Clone, Copy, ValueEnum)]
pub enum FormVersion {
    /// Original report with left and upper caption hints.
    #[value(name = "1")]
    Original,
    /// Also support captions below ruled blanks.
    #[value(name = "2")]
    Extended,
}

#[derive(Subcommand)]
pub enum Action {
    /// Compare two verified Studio projects, including words, tables and rendered source pages.
    Compare {
        left: PathBuf,
        right: PathBuf,
        /// Require this saved revision on the left. A mismatch aborts the report.
        #[arg(long)]
        left_revision: Option<String>,
        /// Require this saved revision on the right.
        #[arg(long)]
        right_revision: Option<String>,
        /// Review a read-only comparison in the terminal instead of printing JSON.
        #[arg(long)]
        interactive: bool,
        /// Internal working copy only. Allow text from projects with a disclosure warning.
        #[arg(long)]
        sensitive_copy: bool,
    },
    /// Inspect original chart regions as JSON or a review worksheet. Requires an unedited capture.
    #[cfg(feature = "chart-evidence")]
    Charts {
        project: PathBuf,
        /// Page number starting at one.
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
        page: u32,
        /// Revision from the current capture.
        #[arg(long)]
        revision: String,
        /// Research only. Include unverified estimates and inferred associations,
        /// including percent labels linked to a line by repeated pointers.
        #[arg(long)]
        experimental_series: bool,
        /// Print a separate Markdown worksheet of the proposed associations.
        /// Requires --experimental-series. Never changes the project.
        #[arg(long, requires = "experimental_series")]
        review_markdown: bool,
    },
    /// JSON Schema for the experimental chart region report.
    #[cfg(feature = "chart-evidence")]
    ChartsSchema,
    /// Inventory original form widgets as JSON without changing the project.
    Forms {
        project: PathBuf,
        /// One PDF page number, starting at 1. Omit for the document inventory.
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
        page: Option<u32>,
        /// Require this project revision. A mismatch aborts the report.
        #[arg(long)]
        revision: Option<String>,
        /// Private evidence only. Include eligible stored values on one page, unverified against print.
        #[arg(long, requires = "page")]
        include_values: bool,
        /// Suggest source word indices for printed captions on one verified page.
        #[arg(long, requires = "page")]
        captions: bool,
        /// Choose the report format. Version 2 also supports captions below blanks.
        #[arg(long, value_enum, default_value = "1")]
        schema_version: FormVersion,
    },
    /// JSON Schema for the form inventory and private value evidence.
    FormsSchema {
        /// Select the format requested from studio forms.
        #[arg(long, value_enum, default_value = "1")]
        schema_version: FormVersion,
    },
    /// JSON Schema for reports from studio compare.
    CompareSchema,
    /// Write a new, text-only Markdown file from one PDF. No persistent project.
    Transcript(transcript::Transcript),
    /// Private OCR of visible PDF pages. Review every result. Missing readings exit 2.
    Recover(recover::Recover),
    /// JSON Schemas for the private recovery manifest and word evidence.
    RecoverSchema,
    /// Keep a single verified project open. Commands and replies are bounded JSON lines.
    Session {
        project: PathBuf,
        /// Permit the plan action to attach this reviewed local edition.
        #[arg(long)]
        edition: Option<PathBuf>,
    },
    /// Print the JSON schema for one entry returned by sections.
    SectionSchema,
    /// Browse this revision's headings or trace a visible block to its ancestors.
    /// PDF bookmarks contribute only where they match visible headings.
    Sections {
        project: PathBuf,
        /// Return the enclosing headings, starting with the outermost.
        #[arg(long, value_name = "BLOCK_ID", conflicts_with_all = ["offset", "limit","query"])]
        at: Option<String>,
        /// Match a phrase in the heading text. Ignore case and runs of whitespace.
        #[arg(long, value_name = "PHRASE")]
        query: Option<String>,
        /// Skip this many matching headings before returning results.
        #[arg(long)]
        offset: Option<usize>,
        /// Headings to return. The default is 50 and the maximum is 200.
        #[arg(long)]
        limit: Option<usize>,
    },
    /// Find current text and original UTF-8 byte offsets, including table cells.
    Search {
        project: PathBuf,
        /// A literal phrase. Matching ignores case and runs of whitespace.
        query: String,
        #[arg(long)]
        page: Option<u32>,
        #[arg(long)]
        include_hidden: bool,
        #[arg(long)]
        include_removed: bool,
        #[arg(long, default_value_t = 0)]
        offset: usize,
        /// Number of hits to return (up to 200). The total includes all matches.
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
    /// Apply operator-selected corrections while checking both the plan and review marks.
    Accept {
        project: PathBuf,
        #[arg(long)]
        plan_id: String,
        #[arg(long)]
        mark_revision: String,
        #[arg(long, value_delimiter = ',', required = true)]
        questions: Vec<usize>,
    },
    /// Check PDFium and inventory offline OCR and inference helpers. No network or jobs.
    Doctor,
    /// Compare a copied Mac Studio kit with an approved inventory. Run from a trusted installation.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    VerifyKit {
        /// Folder containing SHA256SUMS. No code from this folder is run.
        kit: PathBuf,
        /// Approved SHA-256 of SHA256SUMS from a separate trusted source (64 hex digits).
        #[arg(long)]
        sha256: String,
    },
    /// Print the live JSON schemas for source blocks and edit patches.
    Schema,
    /// Save a private read-only sheet of printed examples for a 1 versus l disagreement.
    ComparePrint(print::ComparePrint),
    /// Reveal the exact source-linked decisions, without starting any model.
    Plan {
        project: PathBuf,
        /// Include raw unresolved readings and additional source evidence for private local review.
        #[arg(long)]
        include_alignment: bool,
        #[arg(long)]
        edition: Option<PathBuf>,
        /// Include question evidence from a separate scan project.
        #[arg(long, value_name = "SCAN")]
        against: Option<PathBuf>,
    },
    /// Build a patch from one-based question numbers. Does not apply it.
    Select {
        project: PathBuf,
        #[arg(long)]
        plan_id: String,
        #[arg(long)]
        mark_revision: String,
        #[arg(long, value_delimiter = ',', required = true)]
        questions: Vec<usize>,
    },
    /// Record a source inspection without selecting either OCR reading.
    Inspection {
        project: PathBuf,
        #[arg(long)]
        revision: String,
        #[arg(long)]
        plan_id: String,
        #[arg(long)]
        mark_revision: String,
        #[arg(long)]
        stamp: String,
        #[arg(long)]
        pair_id: String,
        #[arg(long, value_enum)]
        status: InspectionStatus,
        #[arg(long)]
        edition: Option<PathBuf>,
    },
    /// Record human review progress without changing the text.
    Mark {
        project: PathBuf,
        #[arg(long)]
        plan_id: String,
        #[arg(long)]
        mark_revision: String,
        #[arg(long, value_delimiter = ',', required = true)]
        questions: Vec<usize>,
        #[arg(long, value_enum)]
        status: Bookmark,
    },
    /// Review alternatives interactively. Optionally show a saved AI edition.
    Review {
        project: PathBuf,
        #[arg(long)]
        edition: Option<PathBuf>,
        /// Show question evidence from a separate scan project.
        #[arg(long, value_name = "SCAN")]
        against: Option<PathBuf>,
    },
    /// Open the interactive PDF project editor and local cleanup tools.
    Desk { project: Option<PathBuf> },
    /// Inspect selected ink locally and publish a new project with its own history.
    Reread(reread::Reread),
    /// Compare open holds or manual questions with fresh page pixels. Emits evidence only.
    CheckHeld(reread::CheckHeld),
    /// Check up to 32 disputed amounts, weak OCR or suspect native numbers on one page at two scales. A damaged_encoding hold identifies one native word at both addresses. Evidence only, no model, cache or edits.
    /// The comma_evidence field lists positions supporting a possible grouping mark in an unnamed font. Check the print before changing the amount.
    /// A possible_missing_sign flag asks you to check the original even if the two readings match.
    CheckNumbers(reread::CheckNumbers),
    /// Compare alternate readings locally and publish a separate reading edition.
    /// Keep receipt_blake3 separately for later verification.
    Clean(Box<crate::proof::Clean>),
    /// Show the current revision and page coverage, or one page with all its blocks.
    Inspect {
        project: PathBuf,
        #[arg(long)]
        page: Option<u32>,
        #[arg(long)]
        words: bool,
        /// Include the current visible table records and amount holds. Use with --page and optionally --words.
        #[arg(long, requires = "page")]
        tables: bool,
        /// Require the current saved revision. A mismatch aborts before any report is written.
        #[arg(long, value_name = "TOKEN")]
        revision: Option<String>,
    },
    /// Trace whole words by exact UTF-8 bytes in a visible block or physical cell.
    /// Compare a second saved project only when source slots and geometry agree.
    TraceSpan {
        project: PathBuf,
        #[arg(long, value_name = "TOKEN")]
        revision: String,
        #[command(flatten)]
        target: SpanTarget,
        /// Saved project for the same PDF. A changed owner may split the selection.
        #[arg(long, requires = "against_revision", value_name = "OTHER")]
        against: Option<PathBuf>,
        #[arg(long, requires = "against", value_name = "TOKEN")]
        against_revision: Option<String>,
    },
    /// Trace a table cell at the current revision as JSON.
    /// A dot_leader points to measured dots, even when the text layer reports dashes.
    /// A paired_dash locates two printed dashes under a single OCR separator in a row label.
    TraceCell {
        project: PathBuf,
        #[arg(long, value_name = "TOKEN")]
        revision: String,
        #[command(flatten)]
        target: CellTarget,
    },
    /// Inspect original pages for dark bands, shaded panels or redaction annotations. No transcription. Candidates or incomplete reports exit 2.
    DarkRegions {
        project: PathBuf,
        /// One-based PDF page, repeatable for up to 32 distinct pages. Never certifies redaction.
        #[arg(long, required = true, value_name = "N")]
        page: Vec<u32>,
    },
    /// Check whether embedded OCR regions contain visible contrast. Holds exit 2.
    Audit {
        project: PathBuf,
        /// Maximum ink renderers (1 or 2). A second requires multiple embedded pages and a PDF up to 32 MiB.
        #[arg(long,default_value_t=1,value_parser=clap::value_parser!(u8).range(1..=2))]
        audit_workers: u8,
        /// Compare original input words with an independent rip --ocr scan
        /// of this PDF. The report includes both revisions. Saved edits are outside this check.
        #[arg(long)]
        against: Option<PathBuf>,
        /// Include differing original and optical word indices. Both are zero-based.
        #[arg(long, requires = "against")]
        include_alignment: bool,
    },
    /// Return specific extraction findings, separate from the transcript.
    Findings {
        project: PathBuf,
        #[arg(long)]
        page: Option<u32>,
    },
    /// Start a JSON patch at the current source and revision.
    Template { project: PathBuf },
    /// Apply a JSON patch atomically. Use - to read from stdin.
    ///
    /// Include edits for marked, emphasized, raised or lowered text, even when retyping the same letters.
    /// Each replacement uses UTF-8 byte offsets start and end in before,
    /// and new_end in after. Both end offsets are exclusive.
    Apply { project: PathBuf, patch: PathBuf },
    /// Undo one transaction at the requested revision.
    Undo {
        project: PathBuf,
        #[arg(long)]
        revision: String,
    },
    /// Restore an undone transaction at the requested revision.
    Redo {
        project: PathBuf,
        #[arg(long)]
        revision: String,
    },
    /// Stage a replacement image locally and return its asset digest.
    Image {
        project: PathBuf,
        #[arg(long, hide = true)]
        project_binding: Option<String>,
        #[arg(required_unless_present = "stdin", conflicts_with = "stdin")]
        image: Option<PathBuf>,
        /// Read up to 64 MiB of image data from standard input.
        #[arg(long)]
        stdin: bool,
        // Studio records the open file's metadata when the picker returns.
        #[cfg(unix)]
        #[arg(long, requires = "stdin", hide = true)]
        stdin_stamp: Option<String>,
        /// Refuse to import the image if this revision is no longer current.
        #[arg(long)]
        revision: Option<String>,
    },
    /// Render a page or a block into a new PNG, without editing the original.
    Preview {
        project: PathBuf,
        #[arg(long)]
        page: u32,
        #[arg(long)]
        block: Option<String>,
        #[arg(long, default_value_t = 1300)]
        width: u32,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Check edition files against the receipt for integrity.
    Verify {
        /// Edition folder produced by export or clean.
        edition: PathBuf,
        /// Match source, block map and revision. Replay proposal choices against this project.
        #[arg(long)]
        project: Option<PathBuf>,
        /// BLAKE3 digest of receipt.json obtained independently.
        #[arg(long)]
        expected_receipt: Option<String>,
    },
    /// Save a new Markdown edition, its local images and a revision receipt.
    /// Keep receipt_blake3 separately for later verification.
    /// Reading preserves raised table references supported by source positions and spans.
    /// Use studio audit --against to compare original input words with an optical reading.
    Export {
        project: PathBuf,
        #[arg(long, hide = true)]
        project_binding: Option<String>,
        /// Maximum ink renderers (1 or 2). A second requires multiple embedded pages and a PDF up to 32 MiB.
        #[arg(long,default_value_t=1,value_parser=clap::value_parser!(u8).range(1..=2))]
        audit_workers: u8,
        /// Maximum image renderers (1 or 2). An extra renderer handles full pages in PDFs up to 32 MiB.
        #[arg(long,default_value_t=1,value_parser=clap::value_parser!(u8).range(1..=2))]
        image_workers: u8,
        /// Refuse to export if this revision is no longer current.
        #[arg(long)]
        revision: Option<String>,
        #[arg(short, long)]
        output: PathBuf,
        /// Keep page markers and running matter.
        #[arg(long)]
        transcript: bool,
        /// Publish text.md and its receipt without rendering image assets.
        #[arg(long)]
        text_only: bool,
        /// Refuse to create the output folder when any image region still needs OCR.
        #[arg(long)]
        fail_on_pending_ocr: bool,
        /// Stop before writing if an included text block or table cell contains U+FFFD.
        #[arg(long)]
        fail_on_replacement: bool,
        /// Stop before publishing if an earlier edit could have moved a strike, underline or highlight.
        #[arg(long)]
        fail_on_legacy_marks: bool,
        /// Stop if edited table cells could lose the printed position of a reference.
        #[arg(long)]
        fail_on_uncertain_reference: bool,
        /// Stop before publishing if any visible table has a disputed amount or an incomplete amount review.
        #[arg(long)]
        fail_on_disputed_amount: bool,
        /// Allow an internal working copy despite redactions, covered text, blank previews with text or missing annotation checks.
        #[arg(long)]
        sensitive_copy: bool,
        /// Emit current source pages, image regions and saving status as JSON on stderr.
        #[arg(long)]
        progress: bool,
        /// Drop the in-memory source page after each crop. Export never trusts a disk cache.
        #[arg(long)]
        no_cache: bool,
    },
}

fn page_notice(pages: &[u32], label: &str) -> String {
    let shown = pages
        .iter()
        .take(6)
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    let more = if pages.len() > 6 { " …" } else { "" };
    format!("{label} ({}) · {shown}{more}", pages.len())
}

fn pending_ocr_notice(pages: &[u32]) -> String {
    page_notice(pages, "Pages needing OCR")
}

fn reference_notice(pages: &[u32]) -> String {
    let list = page_notice(pages, "Check edited table references on pages");
    format!(
        "{list}. Raised or lowered digits can run into a date or amount. Compare the edited cell and its Markdown with the PDF."
    )
}

fn legacy_mark_notice(pages: &[u32]) -> String {
    let list = page_notice(pages, "Check printed marks on pages");
    format!(
        "{list}. An earlier edit did not record the selected letters. Compare strikes, underlines and highlights with the PDF."
    )
}

fn amount_notice(review: &[librarian_core::records::AmountReview]) -> String {
    let pages: Vec<_> = review.iter().map(|r| r.page).collect();
    let list = page_notice(&pages, "Check table amounts on pages");
    format!(
        "{list}. Resolve disputed values or incomplete checks against the PDF. Use studio check-numbers for source readings."
    )
}

fn replacement_notice(pages: &[u32]) -> String {
    let list = page_notice(pages, "Pages with U+FFFD replacement characters");
    format!(
        "{list}. Compare the text with the print. Use Reread locally → Scan pages to inspect an optical copy."
    )
}

fn read_patch(source: &Path) -> Result<Patch> {
    let file: Box<dyn Read> = if source == Path::new("-") {
        Box::new(io::stdin())
    } else {
        Box::new(std::fs::File::open(source)?)
    };
    let mut bytes = Vec::new();
    file.take(PATCH_LIMIT + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= PATCH_LIMIT,
        "A patch may contain at most 16 MiB. Use fewer changes and refresh the revision after applying them."
    );
    serde_json::from_slice(&bytes)
        .context("Invalid patch. Use studio schema for the current edit contract")
}

#[cfg(unix)]
fn check_image_stamp(expected: &str, read: usize) -> Result<()> {
    use std::os::{fd::AsFd, unix::fs::MetadataExt};

    let file = std::fs::File::from(io::stdin().as_fd().try_clone_to_owned()?);
    let info = file.metadata()?;
    let stamp = format!(
        "{}:{}:{}:{}:{}:{}",
        info.ino(),
        info.len(),
        info.mtime(),
        info.mtime_nsec(),
        info.ctime(),
        info.ctime_nsec()
    );
    ensure!(
        info.is_file() && info.len() == read as u64 && stamp == expected,
        "The selected image changed. Choose it again."
    );
    Ok(())
}

/// A host can pass its resident binding to a separate job. Pin the same
/// Project used by the job rather than doing a disposable preflight open.
pub(crate) fn open_bound(
    path: &std::path::Path,
    expected: Option<&str>,
) -> anyhow::Result<Project> {
    let project = Project::open(path)?;
    if let Some(expected) = expected {
        ensure!(
            project.session_binding()?.as_deref() == Some(expected),
            librarian_native::studio::ProjectError::Moved
        );
    }
    Ok(project)
}

fn section_schema() -> schemars::Schema {
    schemars::schema_for!(librarian_core::studio::navigation::Section)
}

/// Return either a page of headings or the complete path to one visible block.
fn section_report(
    p: &Project,
    at: Option<&str>,
    query: Option<&str>,
    offset: Option<usize>,
    limit: Option<usize>,
) -> Result<serde_json::Value> {
    use librarian_core::studio::navigation::{navigable, sections};
    ensure!(
        at.is_none() || (offset.is_none() && limit.is_none() && query.is_none()),
        "Choose a block or filter and paginate the section list"
    );
    let offset = offset.unwrap_or(0);
    let limit = limit.unwrap_or(50);
    ensure!(
        (1..=200).contains(&limit),
        "Choose a section limit from 1 through 200"
    );
    let mut entries = sections(&p.map);
    if let Some(id) = at {
        let index = p
            .map
            .blocks
            .iter()
            .position(|b| navigable(b) && b.element.id == id)
            .context("Choose a visible block in this revision")?;
        entries.retain(|s| s.contains(index));
    } else if let Some(phrase) = query {
        let folded = |text: &str| {
            text.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase()
        };
        let needle = folded(phrase);
        ensure!(!needle.is_empty(), "Enter a heading to find");
        entries.retain(|s| folded(s.title).contains(&needle));
    }
    let start = offset.min(entries.len());
    let end = (start + limit).min(entries.len());
    Ok(
        json!({"version":p.version,"at":at,"total":entries.len(),"offset":offset,"items":&entries[start..end]}),
    )
}

fn summary(p: &Project) -> serde_json::Value {
    let reading_hold = p.check_readings().err().and_then(|error| {
        use librarian_native::studio::ProjectError;
        match error.downcast_ref::<ProjectError>() {
            Some(issue @ ProjectError::UnsupportedReading(_)) => Some(issue.to_string()),
            _ => None,
        }
    });
    let holds = p.publication_holds();
    let sensitive: Vec<_> = holds.iter().map(|h| h.page).collect();
    json!({
        "version": p.version,
        "history": p.history_targets(),
        "pixels_only": p.pixels_only(),
        "embedded_pages": p.embedded_pages().ok(),
        "pending_ocr_pages": p.pending_ocr_pages(),
        "recovery_pages": p.recovery_pages(),
        "amount_review": p.amount_review(),
        "page_readers": p.map.page_readers,
        "replacement_character_pages": p.replacement_character_pages(Edition::Transcript),
        "legacy_mark_pages": p.legacy_mark_pages(Edition::Transcript),
        "uncertain_reference_pages": p.uncertain_reference_pages(Edition::Transcript),
        "reading_hold": reading_hold,
        "damaged_images": p.damaged_images(),
        "source": p.map.source,
        "pages": p.map.coverage,
        "sensitive_pages": sensitive,
        "publication_holds": holds,
        "stats": p.map.stats,
        "blocks": p.map.blocks.len(),
        "visible": p.map.blocks.iter().filter(|b|b.visible()).count(),
        "findings": p.map.findings.len()
    })
}

impl Action {
    pub(crate) fn is_job(&self) -> bool {
        matches!(
            self,
            Self::Clean(_)
                | Self::Recover(_)
                | Self::Reread(_)
                | Self::CheckHeld(_)
                | Self::CheckNumbers(_)
                | Self::Export { .. }
                | Self::Verify { .. }
                | Self::Image { .. }
                | Self::Doctor
        )
    }

    pub async fn run(self, root: &Path, json: bool) -> Result<u8> {
        let version: Revision = match self {
            Self::Compare {
                left,
                right,
                left_revision,
                right_revision,
                interactive,
                sensitive_copy,
            } => {
                // An inherited global option may precede the subcommand.
                // Check the resolved flags before any terminal or file access.
                if interactive && json {
                    let _ = writeln!(
                        io::stderr().lock(),
                        "error: --interactive and --json cannot be used together"
                    );
                    return Ok(2);
                }
                if interactive {
                    desk::terminal(|t| {
                        comparison::review(
                            t,
                            root,
                            left,
                            right,
                            left_revision,
                            right_revision,
                            sensitive_copy,
                        )
                    })?;
                    return Ok(0);
                }
                emit(&librarian_native::studio::compare_projects(
                    root,
                    &left,
                    &right,
                    left_revision.as_deref(),
                    right_revision.as_deref(),
                    sensitive_copy,
                )?)?;
                return Ok(0);
            }
            #[cfg(feature = "chart-evidence")]
            Self::Charts {
                project,
                page,
                revision,
                experimental_series,
                review_markdown,
            } => {
                ensure!(
                    !review_markdown || !json,
                    "Choose either --json or --review-markdown"
                );
                let p = Project::open(&project)?;
                let report = p.inspect_charts(root, page, &revision, experimental_series)?;
                if review_markdown {
                    let worksheet = report.review_markdown()?;
                    let mut out = io::stdout().lock();
                    out.write_all(worksheet.as_bytes())?;
                    out.flush()?;
                } else {
                    emit(&report)?;
                }
                return Ok(0);
            }
            #[cfg(feature = "chart-evidence")]
            Self::ChartsSchema => {
                emit(&schemars::schema_for!(
                    librarian_native::studio::ChartReport
                ))?;
                return Ok(0);
            }
            Self::Forms {
                project,
                page,
                revision,
                include_values,
                captions,
                schema_version,
            } => {
                let p = Project::open(&project)?;
                ensure!(
                    revision.as_deref().is_none_or(|r| r == p.version.revision),
                    librarian_native::studio::ProjectError::Stale
                );
                if matches!(schema_version, FormVersion::Extended) {
                    emit(&p.inspect_forms_v2(root, page, include_values, captions)?)?;
                    return Ok(0);
                }
                let inventory = if captions {
                    p.inspect_form_captions(
                        root,
                        page.context("Choose a page for caption hints")?,
                        include_values,
                    )?
                } else {
                    p.inspect_forms(root, page, include_values)?
                };
                emit(&inventory)?;
                return Ok(0);
            }
            Self::FormsSchema { schema_version } => {
                match schema_version {
                    FormVersion::Original => {
                        emit(&schemars::schema_for!(librarian_native::studio::FormReport))?
                    }
                    FormVersion::Extended => emit(&schemars::schema_for!(
                        librarian_native::studio::FormReportV2
                    ))?,
                }
                return Ok(0);
            }
            Self::CompareSchema => {
                emit(&schemars::schema_for!(
                    librarian_native::studio::ComparisonReport
                ))?;
                return Ok(0);
            }
            Self::Transcript(args) => return args.run(root).await,
            Self::Recover(args) => return args.run(root).await,
            Self::RecoverSchema => {
                emit(&librarian_native::studio::recover::schemas())?;
                return Ok(0);
            }
            Self::Session { project, edition } => {
                session::run(root, &project, edition.as_deref())?;
                return Ok(0);
            }
            Self::SectionSchema => {
                emit(&section_schema())?;
                return Ok(0);
            }
            Self::Sections {
                project,
                at,
                query,
                offset,
                limit,
            } => {
                let p = Project::open(&project)?;
                emit(&section_report(
                    &p,
                    at.as_deref(),
                    query.as_deref(),
                    offset,
                    limit,
                )?)?;
                return Ok(0);
            }
            Self::Search {
                project,
                query,
                page,
                include_hidden,
                include_removed,
                offset,
                limit,
            } => {
                use librarian_core::studio::search::{SearchOptions, search};
                let p = Project::open(&project)?;
                let results = search(
                    &p.map,
                    &query,
                    SearchOptions {
                        page,
                        include_hidden,
                        include_removed,
                        offset,
                        limit,
                    },
                )
                .map_err(anyhow::Error::msg)?;
                emit(&json!({"version":p.version,"results":results}))?;
                return Ok(0);
            }
            Self::Accept {
                project,
                plan_id,
                mark_revision,
                questions,
            } => Project::open(&project)?.accept(&plan_id, &mark_revision, &questions)?,
            Self::Schema => {
                emit(&librarian_native::studio::schemas())?;
                return Ok(0);
            }
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            Self::VerifyKit { kit, sha256 } => {
                emit(&librarian_native::studio::verify_kit(&kit, &sha256)?)?;
                return Ok(0);
            }
            Self::Doctor => {
                let mut report = librarian_native::studio::readiness(root)?;
                report["cli_rank_only"] = json!(cfg!(feature = "rank-only"));
                report["studio_version"] = json!(env!("CARGO_PKG_VERSION"));
                report["studio_protocol"] = json!(1);
                emit(&report)?;
                return Ok(if report["rip_ready"] == true { 0 } else { 1 });
            }
            Self::ComparePrint(command) => {
                command.run(root)?;
                return Ok(0);
            }
            Self::Plan {
                project,
                edition,
                include_alignment,
                against,
            } => {
                let p = Project::open(&project)?;
                let mut sheet = p.review(edition.as_deref())?;
                if let Some(path) = against {
                    let scan = Project::open(&path)?;
                    p.annotate_scan(&mut sheet, &scan)?;
                }
                if include_alignment {
                    emit(&p.private_plan(&sheet)?)?;
                } else {
                    emit(&sheet)?;
                }
                return Ok(0);
            }
            Self::Select {
                project,
                plan_id,
                mark_revision,
                questions,
            } => {
                let p = Project::open(&project)?;
                emit(&p.select(&plan_id, &mark_revision, &questions)?)?;
                return Ok(0);
            }
            Self::Inspection {
                project,
                revision,
                plan_id,
                mark_revision,
                stamp,
                pair_id,
                status,
                edition,
            } => {
                let p = Project::open(&project)?;
                ensure!(
                    p.version.revision == revision,
                    librarian_native::studio::ProjectError::Stale
                );
                let sheet = p.inspection_sheet(edition.as_deref(), &plan_id, &mark_revision)?;
                let next = p.set_inspection(
                    &sheet,
                    &stamp,
                    &pair_id,
                    matches!(status, InspectionStatus::Reviewed),
                )?;
                emit(&json!({"version":p.version,"stamp":next}))?;
                return Ok(0);
            }
            Self::Mark {
                project,
                plan_id,
                mark_revision,
                questions,
                status,
            } => {
                use librarian_native::studio::Mark;
                let p = Project::open(&project)?;
                let mark = match status {
                    Bookmark::Keep => Some(Mark::Keep),
                    Bookmark::Later => Some(Mark::Later),
                    Bookmark::Clear => None,
                };
                let revision = p.mark(&plan_id, &mark_revision, &questions, mark)?;
                emit(
                    &json!({"mark_revision":revision,"plan_id":plan_id,"questions":questions,"status":mark}),
                )?;
                return Ok(0);
            }
            Self::Review {
                project,
                edition,
                against,
            } => {
                desk::terminal(|t| {
                    desk::review(t, root, &project, edition.as_deref(), against.as_deref())
                })?;
                return Ok(0);
            }
            Self::Desk { project } => {
                desk::terminal(|t| desk::run(t, root, project))?;
                return Ok(0);
            }
            Self::CheckNumbers(args) => {
                args.run(root)?;
                return Ok(0);
            }
            Self::CheckHeld(args) => {
                args.run(root)?;
                return Ok(0);
            }
            Self::Reread(args) => {
                args.run(root)?;
                return Ok(0);
            }
            Self::Clean(args) => {
                emit(&args.run(root).await?)?;
                return Ok(0);
            }
            Self::DarkRegions { project, page } => {
                let root = root.to_owned();
                let report = render_worker(move |_| {
                    let p = Project::open(&project)?;
                    let report = p.dark_regions(&root, &page, |_| host::check())?;
                    host::check()?;
                    Ok(report)
                })
                .await?;
                emit(&report)?;
                return Ok(if report.requires_review { 2 } else { 0 });
            }
            Self::Audit {
                project,
                audit_workers,
                against,
                include_alignment,
            } => {
                let root = root.to_owned();
                let (version, report, optical) = render_worker(move |_| {
                    let p = Project::open(&project)?.with_audit_workers(audit_workers)?;
                    let poll = |_| host::check();
                    let optical = if let Some(path) = against {
                        let other = Project::open(&path)?;
                        Some(p.compare_layers(&other, include_alignment, poll)?)
                    } else {
                        None
                    };
                    let audit = p.audit_layers(&root, poll)?;
                    host::check()?;
                    Ok((p.version, audit, optical))
                })
                .await?;
                let held = !report.held_pages.is_empty()
                    || optical.as_ref().is_some_and(|o| o.requires_review);
                let (status, compared) = optical
                    .as_ref()
                    .map_or(("not_requested", 0), |o| o.comparison());
                let written = emit(&json!({
                    "version": version, "audit": report, "optical": optical,
                    "comparison_status": status,
                    "source_words_compared": compared,
                }));
                if let Err(error) = written {
                    let _ = writeln!(io::stderr().lock(), "Cannot write audit report: {error:#}");
                    return Ok(if held { 2 } else { 1 });
                }
                return Ok(if held { 2 } else { 0 });
            }
            Self::Inspect {
                project,
                page,
                words,
                tables,
                revision,
            } => {
                let p = Project::open(&project)?;
                if let Some(token) = revision {
                    ensure!(
                        !token.is_empty() && token == p.version.revision,
                        librarian_native::studio::ProjectError::Stale
                    );
                }
                if let Some(n) = page {
                    if tables {
                        emit(&p.page_with_tables(n, words)?)?;
                    } else {
                        emit(&p.page(n, words)?)?;
                    }
                } else {
                    ensure!(!words, "Choose --page N to include --words");
                    emit(&summary(&p))?;
                }
                return Ok(0);
            }
            Self::TraceSpan {
                project,
                revision,
                target,
                against,
                against_revision,
            } => {
                let p = Project::open(&project)?;
                let other = against.as_deref().map(Project::open).transpose()?;
                let report = target.trace(
                    &p,
                    &revision,
                    other.as_ref().zip(against_revision.as_deref()),
                )?;
                emit(&report)?;
                return Ok(0);
            }
            Self::TraceCell {
                project,
                revision,
                target,
            } => {
                let p = Project::open(&project)?;
                emit(&target.trace(&p, &revision)?)?;
                return Ok(0);
            }
            Self::Findings { project, page } => {
                let p = Project::open(&project)?;
                ensure!(
                    page.is_none_or(|n| n > 0 && n as usize <= p.map.input.pages.len()),
                    "Page outside this PDF"
                );
                emit(
                    &p.map
                        .findings
                        .iter()
                        .filter(|f| page.is_none_or(|n| n == f.page))
                        .collect::<Vec<_>>(),
                )?;
                return Ok(0);
            }
            Self::Template { project } => {
                emit(&Project::open(&project)?.template())?;
                return Ok(0);
            }
            Self::Apply { project, patch } => Project::apply(&project, read_patch(&patch)?)?,
            Self::Undo { project, revision } => Project::undo(&project, &revision)?,
            Self::Redo { project, revision } => Project::redo(&project, &revision)?,
            Self::Image {
                project,
                project_binding,
                image,
                stdin,
                #[cfg(unix)]
                stdin_stamp,
                revision,
            } => {
                // Freeze stdin before the potentially slow project open. Never reread it to decode.
                let input = if stdin {
                    let mut bytes = Vec::new();
                    io::stdin()
                        .lock()
                        .take(Project::IMAGE_LIMIT + 1)
                        .read_to_end(&mut bytes)?;
                    ensure!(
                        bytes.len() as u64 <= Project::IMAGE_LIMIT,
                        "Choose an image smaller than 64 MiB"
                    );
                    #[cfg(unix)]
                    if let Some(stamp) = stdin_stamp {
                        check_image_stamp(&stamp, bytes.len())?;
                    }
                    Some(bytes)
                } else {
                    None
                };
                let p = open_bound(&project, project_binding.as_deref())?;
                ensure!(
                    revision
                        .as_deref()
                        .is_none_or(|rev| rev == p.version.revision),
                    librarian_native::studio::ProjectError::Stale
                );
                let asset = match (image, input) {
                    (Some(path), None) => p.import_image(&path)?,
                    (None, Some(bytes)) => p.import_image_bytes(bytes)?,
                    _ => anyhow::bail!("Choose either an image file or --stdin"),
                };
                emit(&json!({"asset":asset,"version":p.version}))?;
                return Ok(0);
            }
            Self::Preview {
                project,
                output,
                page,
                width,
                block,
            } => {
                let p = Project::open(&project)?;
                ensure!(
                    output.to_str().is_some(),
                    "Choose a UTF-8 path for the preview receipt"
                );
                librarian_native::studio::check_output_folder(
                    output.parent().context("Choose a preview file")?,
                )?;
                let preview = p.preview_with_info(root, page, width, block.as_deref())?;
                librarian_native::write_new_file(&output, &preview.png)?;
                emit(
                    &json!({"output":output,"page":page,"version":p.version,"info":preview.info}),
                )?;
                return Ok(0);
            }
            Self::Verify {
                edition,
                project,
                expected_receipt,
            } => {
                emit(&librarian_native::studio::verify(
                    &edition,
                    expected_receipt.as_deref(),
                    project.as_deref(),
                )?)?;
                return Ok(0);
            }
            Self::Export {
                project,
                project_binding,
                audit_workers,
                image_workers,
                revision,
                output,
                transcript,
                text_only,
                fail_on_pending_ocr,
                fail_on_replacement,
                fail_on_legacy_marks,
                fail_on_uncertain_reference,
                fail_on_disputed_amount,
                progress,
                no_cache,
                sensitive_copy,
            } => {
                let root = root.to_owned();
                ensure!(
                    output.to_str().is_some(),
                    "Choose a UTF-8 path for the export receipt"
                );
                let (output, pending, recovery, replacements, legacy_marks, references, amount_review, saved, sensitive, version) = render_worker(move |stop| {
                let p = open_bound(&project, project_binding.as_deref())?
                    .with_audit_workers(audit_workers)?
                    .with_image_workers(image_workers)?;
                ensure!(
                    revision
                        .as_deref()
                        .is_none_or(|rev| rev == p.version.revision),
                    librarian_native::studio::ProjectError::Stale
                );
                let mode = if transcript {
                    Edition::Transcript
                } else {
                    Edition::Reading
                };
                let pending = p.pending_ocr_pages();
                let amount_review = p.amount_review();
                ensure!(
                    !fail_on_disputed_amount || amount_review.is_empty(),
                    "{}",
                    amount_notice(&amount_review)
                );
                let recovery = p.recovery_pages();
                let replacements=p.replacement_character_pages(mode);
                let legacy_marks=p.legacy_mark_pages(mode);
                let references=p.uncertain_reference_pages(mode);
                ensure!(!fail_on_uncertain_reference || references.is_empty(), "{}", reference_notice(&references));
                ensure!(!fail_on_legacy_marks||legacy_marks.is_empty(),"{}",legacy_mark_notice(&legacy_marks));
                ensure!(
                    !fail_on_replacement || replacements.is_empty(),
                    "{}",
                    replacement_notice(&replacements)
                );
                ensure!(
                    !fail_on_pending_ocr || pending.is_empty(),
                    "{}. Text may be incomplete. Run studio reread and export the resulting project.",
                    pending_ocr_notice(&pending)
                );
                let mut send = progress_writer(Some(stop));
                let saved = p.publish_edition(
                    &root,
                    &output,
                    ExportOptions {
                        edition: mode,
                        text_only,
                        reuse_page: !no_cache,
                        sensitive_copy,
                    },
                    |step| {
                        host::check()?;
                        if progress {
                            send(&progress_step("publish", step))?;
                        }
                        host::check()
                    },
                )?;
                    // The rename is authoritative even if a signal arrives during final sync.
                    Ok((output, pending, recovery, replacements, legacy_marks, references, amount_review, saved, p.sensitive_pages(), p.version))
                }).await?;
                let file = if text_only { "text.md" } else { "edition.md" };
                emit(
                    &json!({"output":output.join(file),"text":output.join("text.md"),"images":saved.images,"receipt_blake3":saved.receipt_blake3,"pages_needing_ocr":pending,"recovery_pages":recovery,"amount_review":amount_review,"replacement_character_pages":replacements,"legacy_mark_pages":legacy_marks,"uncertain_reference_pages":references,"sensitive_pages":sensitive,"sensitive_copy":sensitive_copy,"version":version}),
                )?;
                return Ok(0);
            }
        };
        emit(&version)?;
        Ok(0)
    }
}
