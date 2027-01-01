use super::{LocalReader, emit};
use anyhow::{Context, Result};
use clap::{Args, ValueEnum};
use librarian_native::studio::{
    CacheMode, Engine, JobIssue, Project, RereadMode, RereadOptions, RereadReport,
};
use std::{
    future::Future,
    pin::Pin,
    task::{Poll, Waker},
};

#[derive(Args)]
pub(crate) struct CacheArgs {
    /// Skip reuse but save new OCR observations and model decisions where applicable.
    #[arg(long, conflicts_with = "no_cache")]
    fresh: bool,
    /// Neither read nor write OCR or model caches.
    #[arg(long)]
    no_cache: bool,
}

impl CacheArgs {
    pub(crate) fn mode(&self) -> CacheMode {
        if self.no_cache {
            CacheMode::Off
        } else if self.fresh {
            CacheMode::Fresh
        } else {
            CacheMode::Reuse
        }
    }
}
use std::{
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
};

// Keep studio clean --reread limited to its original, cacheable OCR modes.
#[derive(Clone, Copy, Debug, ValueEnum)]
pub(crate) enum Scope {
    /// Check suspected OCR defects and missing text.
    Focused,
    /// Read placements missing text and try to recover damaged native PDF lettering.
    Missing,
    /// Read all unchecked images and try to recover damaged native PDF lettering.
    All,
}

impl From<Scope> for RereadMode {
    fn from(scope: Scope) -> Self {
        match scope {
            Scope::Focused => Self::Focused,
            Scope::Missing => Self::Missing,
            Scope::All => Self::All,
        }
    }
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum Mode {
    /// Check suspected OCR defects and missing text.
    Focused,
    /// Read placements missing text and try to recover damaged native PDF lettering.
    Missing,
    /// Read all unchecked images and try to recover damaged native PDF lettering.
    All,
    /// Use local OCR on unread image regions likely to need it. Some may remain unread.
    Selective,
    /// Check isolated alphabetical dividers in recognized scanned indexes.
    Dividers,
    /// Infer layout with installed structure models. No OCR.
    Structure,
}

impl From<Mode> for RereadMode {
    fn from(mode: Mode) -> Self {
        match mode {
            Mode::Focused => Self::Focused,
            Mode::Missing => Self::Missing,
            Mode::All => Self::All,
            Mode::Selective => Self::Selective,
            Mode::Structure => Self::Structure,
            Mode::Dividers => Self::Dividers,
        }
    }
}

pub(super) fn supports_cache(mode: RereadMode) -> bool {
    !matches!(
        mode,
        RereadMode::Selective | RereadMode::Structure | RereadMode::Dividers
    )
}

#[derive(Args)]
pub struct Reread {
    /// Existing project. Focused, missing, all and scan can write an OCR cache here.
    project: PathBuf,
    #[arg(long, hide = true)]
    project_binding: Option<String>,
    /// Require the displayed project revision before planning or doing any work.
    #[arg(long)]
    revision: Option<String>,
    #[command(flatten)]
    cache: CacheArgs,
    /// A new project with its own copy of the PDF and retained history.
    #[arg(
        short,
        long,
        required_unless_present = "plan_only",
        conflicts_with = "plan_only"
    )]
    output: Option<PathBuf>,
    /// Choose what to refine. Selective, dividers and structure skip sensitive
    /// and protected pages. All three run without a cache. Omit --fresh.
    /// In missing or all mode, mapping_displaced includes damaged tokens backed by matching OCR and independent lines. A single digit needs 98% confidence. A grouped reading must already contain the measured comma. See digit_source in the saved words.
    #[arg(long, value_enum, default_value = "focused")]
    mode: Mode,
    /// Keep language detection for selected pages on Mac. Set --reader auto to reset. Omit for structure.
    #[arg(long, value_enum)]
    reader: Option<LocalReader>,
    /// Installed Tesseract packs in priority order, e.g. mar+eng. Requires --reader tesseract.
    #[arg(long, requires="reader", value_name="PACKS", hide=librarian_native::studio::restricted())]
    ocr_language: Option<librarian_core::studio::TesseractLanguages>,
    /// Comma-separated one-based PDF page numbers. The child retains all pages.
    #[arg(long, value_delimiter = ',')]
    pages: Vec<u32>,
    /// In the child only, replace the selected PDF pages with full optical
    /// readings (for example 12,20). Replaces old text, links and outline
    /// entries for those pages. Check scan_no_text for missing readings.
    #[arg(long, value_delimiter = ',', conflicts_with_all = ["pages", "mode"])]
    scan_pages: Vec<u32>,
    /// Show OCR regions, layout candidates (structure_pages) and protected pages
    /// without loading engines or writing any files.
    #[arg(long)]
    plan_only: bool,
    /// Report work on stderr as JSON lines. The saving step omits page.
    #[arg(long)]
    progress: bool,
}

/// Reapply only language detection. A project must never opt the user into a
/// particular executable from the environment. Index crops have a separate policy.
pub(super) fn default_reader(project: &Project, mode: RereadMode, pages: &[u32]) -> Result<Engine> {
    use librarian_core::studio::OpticalReader;
    let entries = &project.map.page_readers;
    if matches!(mode, RereadMode::Structure | RereadMode::Dividers) {
        return Ok(Engine::Auto);
    }
    let detect = if pages.is_empty() {
        entries
            .iter()
            .any(|p| p.reader == OpticalReader::VisionDetect)
    } else {
        pages.iter().any(|page| {
            entries
                .binary_search_by_key(page, |p| p.page)
                .is_ok_and(|i| entries[i].reader == OpticalReader::VisionDetect)
        })
    };
    if !detect {
        return Ok(Engine::Auto);
    }
    #[cfg(target_os = "macos")]
    {
        Ok(Engine::VisionDetect)
    }
    #[cfg(not(target_os = "macos"))]
    anyhow::bail!(
        "The selection used Apple language detection. Choose a local --reader explicitly on this computer"
    )
}

impl Reread {
    pub fn run(self, root: &Path) -> Result<()> {
        let (mode, pages) = if self.scan_pages.is_empty() {
            (self.mode.into(), self.pages)
        } else {
            (RereadMode::Scan, self.scan_pages)
        };
        anyhow::ensure!(
            mode != RereadMode::Structure || self.reader.is_none(),
            "--mode structure does not use OCR. Omit --reader"
        );
        let cache = if supports_cache(mode) {
            self.cache.mode()
        } else {
            anyhow::ensure!(
                !self.cache.fresh,
                "--fresh cannot be used with --mode selective, --mode structure or --mode dividers. All three run without a cache"
            );
            CacheMode::Off
        };
        let mut shutdown = std::pin::pin!(crate::proof::shutdown_signal());
        check_stop(shutdown.as_mut())?;
        let project = crate::studio::open_bound(&self.project, self.project_binding.as_deref())?;
        anyhow::ensure!(
            self.revision
                .as_deref()
                .is_none_or(|rev| rev == project.version.revision),
            librarian_native::studio::ProjectError::Stale
        );
        // Check combinations even in planning mode. No reader or installed
        // pack inventory is needed until executing the plan.
        let selected = self
            .reader
            .map(|choice| choice.with_language(self.ocr_language))
            .transpose()?;
        if self.plan_only {
            let plan = tokio::task::block_in_place(|| {
                project.plan_reread_with_stop(mode, &pages, || check_stop(shutdown.as_mut()))
            })?;
            check_stop(shutdown.as_mut())?;
            return emit(&plan);
        }
        let output = self.output.context("Choose a new project with --output")?;
        let options = RereadOptions {
            mode,
            engine: match selected {
                Some(engine) => engine,
                None => default_reader(&project, mode, &pages)?,
            },
            pages: &pages,
            cache,
        };
        emit(&run(
            &project,
            root,
            &output,
            options,
            self.progress,
            shutdown,
        )?)
    }
}

/// Register before starting work. The multithreaded runtime drives signal
/// delivery while synchronous readers poll at page or region boundaries.
pub(crate) fn check_stop(mut shutdown: Pin<&mut impl Future<Output = Result<()>>>) -> Result<()> {
    librarian_native::studio::host::check()?;
    let mut cx = std::task::Context::from_waker(Waker::noop());
    if let Poll::Ready(status) = shutdown.as_mut().poll(&mut cx) {
        status?;
        anyhow::bail!(JobIssue::Cancelled("Local job stopped"));
    }
    Ok(())
}

#[derive(Args)]
pub struct CheckNumbers {
    project: PathBuf,
    #[arg(long, hide = true)]
    project_binding: Option<String>,
    /// One-based source page. Pages with publication holds cannot be checked.
    #[arg(long)]
    page: u32,
    /// Require this project revision before reading any pixels.
    #[arg(long)]
    revision: Option<String>,
    /// Check any OCR number or a native number flagged for damaged font mapping. Repeat for up to 32 distinct zero-based slots.
    #[arg(long, conflicts_with = "from_word")]
    word: Vec<u32>,
    /// Continue the flagged number list at a zero-based word position, inclusive.
    #[arg(long)]
    from_word: Option<u32>,
    /// List the selected positions without rendering or starting a reader.
    #[arg(long,conflicts_with_all=["reader","progress","include_reading"])]
    plan_only: bool,
    #[arg(long, value_enum)]
    reader: Option<LocalReader>,
    /// Installed packs in priority order. Requires --reader tesseract.
    #[arg(long,requires="reader",value_name="PACKS",hide=librarian_native::studio::restricted())]
    ocr_language: Option<librarian_core::studio::TesseractLanguages>,
    /// Include private original OCR text and both local readings.
    #[arg(long)]
    include_reading: bool,
    /// Emit bounded JSON word progress on stderr.
    #[arg(long)]
    progress: bool,
}

impl CheckNumbers {
    pub fn run(self, root: &Path) -> Result<()> {
        let mut shutdown = std::pin::pin!(crate::proof::shutdown_signal());
        check_stop(shutdown.as_mut())?;
        let project = super::open_bound(&self.project, self.project_binding.as_deref())?;
        anyhow::ensure!(
            self.revision
                .as_ref()
                .is_none_or(|r| r == &project.version.revision),
            "The project revision changed. Reopen the page before checking numbers."
        );
        let reader = (!self.plan_only)
            .then(|| {
                self.reader
                    .unwrap_or(LocalReader::Auto)
                    .with_language(self.ocr_language)
            })
            .transpose()?;
        let options = librarian_native::studio::NumberCheck {
            page: self.page,
            words: self.word,
            from_word: self.from_word.unwrap_or(0),
            reader,
            include_reading: self.include_reading,
        };
        let mut send = super::progress_writer(None);
        let report = tokio::task::block_in_place(|| {
            project.check_numbers(root,options,|done,total|{
            check_stop(shutdown.as_mut())?;
            if self.progress {
                send(&serde_json::json!({"phase":"check_numbers","page":self.page,"done":done,"total":total}))?;
            }
            Ok(())
        })
        })?;
        check_stop(shutdown.as_mut())?;
        emit(&report)
    }
}

#[derive(Args)]
pub struct CheckHeld {
    project: PathBuf,
    #[arg(long, hide = true)]
    project_binding: Option<String>,
    /// An attached clean edition for the current project revision.
    #[arg(long)]
    edition: PathBuf,
    /// Pin the displayed question list and marks together.
    #[arg(long, requires = "mark_revision")]
    plan_id: Option<String>,
    #[arg(long, requires = "plan_id")]
    mark_revision: Option<String>,
    /// Compare unmarked manual questions. By default check held choices, including those skipped before inference.
    #[arg(long)]
    manual_only: bool,
    /// Show the selected PDF page numbers without running OCR.
    #[arg(long, conflicts_with_all = ["reader", "progress"])]
    plan_only: bool,
    #[arg(long, value_enum)]
    reader: Option<LocalReader>,
    /// Installed Tesseract packs in priority order, e.g. mar+eng. Requires --reader tesseract.
    #[arg(long, requires="reader", value_name="PACKS", hide=librarian_native::studio::restricted())]
    ocr_language: Option<librarian_core::studio::TesseractLanguages>,
    /// Include private recognized text and page-coordinate boxes for differences.
    #[arg(long, conflicts_with = "plan_only")]
    include_reading: bool,
    /// Emit bounded JSON page progress on stderr.
    #[arg(long)]
    progress: bool,
}

impl CheckHeld {
    pub fn run(self, root: &Path) -> Result<()> {
        let mut shutdown = std::pin::pin!(crate::proof::shutdown_signal());
        check_stop(shutdown.as_mut())?;
        let project = crate::studio::open_bound(&self.project, self.project_binding.as_deref())?;
        let expected = self.plan_id.as_deref().zip(self.mark_revision.as_deref());
        let reader = (!self.plan_only)
            .then(|| {
                self.reader
                    .unwrap_or(LocalReader::Auto)
                    .with_language(self.ocr_language)
            })
            .transpose()?;
        let mut send = super::progress_writer(None);
        let report = tokio::task::block_in_place(|| {
            let progress = |done: usize, total: usize, page: u32| {
                check_stop(shutdown.as_mut())?;
                if self.progress {
                    send(
                        &serde_json::json!({"phase":"check_held","done":done,"total":total,"page":page}),
                    )?;
                }
                Ok(())
            };
            if self.manual_only {
                project.check_manual(
                    root,
                    &self.edition,
                    reader,
                    expected,
                    self.include_reading,
                    progress,
                )
            } else {
                project.check_held(
                    root,
                    &self.edition,
                    reader,
                    expected,
                    self.include_reading,
                    progress,
                )
            }
        })?;
        check_stop(shutdown.as_mut())?;
        emit(&report)
    }
}

pub(crate) fn run(
    project: &Project,
    root: &Path,
    output: &Path,
    options: RereadOptions<'_>,
    progress: bool,
    mut shutdown: Pin<&mut impl Future<Output = Result<()>>>,
) -> Result<RereadReport> {
    let mut check = || check_stop(shutdown.as_mut());
    check()?;
    let mut send = super::progress_writer(None);
    let tty = !progress && io::stderr().is_terminal();
    let result = tokio::task::block_in_place(|| {
        let mut saving = false;
        project.reread_with_stop(root, output, options, check, |done, total, page| {
            if page == 0 {
                // The native reread checks for cancellation again under a
                // read lock. Only the first saving event may write to a pipe.
                if !std::mem::replace(&mut saving, true) {
                    if progress {
                        send(&serde_json::json!({"phase":"reread","step":"saving","done":done,"total":total}))?;
                    } else if tty {
                        eprint!("\rSaving and verifying the new project…                    ");
                        io::stderr().flush()?;
                    }
                }
            } else if progress {
                send(&serde_json::json!({"phase":"reread","done":done,"total":total,"page":page}))?;
            } else if tty {
                eprint!("\rLocal reread · page {page} · {done}/{total} complete    ");
                io::stderr().flush()?;
            }
            Ok(())
        })
    });
    if tty {
        eprintln!();
    }
    result
}
