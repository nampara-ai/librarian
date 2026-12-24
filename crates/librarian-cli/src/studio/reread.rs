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

#[derive(Clone, Copy, Debug, ValueEnum)]
pub(crate) enum Scope {
    /// Check suspected OCR defects and missing text.
    Focused,
    /// Only read the placements that lack a usable text layer.
    Missing,
    /// Read all still-unexamined raster placements.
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

#[derive(Args)]
pub struct Reread {
    /// Existing project. A reusable local OCR cache may be written here.
    project: PathBuf,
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
    #[arg(long, value_enum, default_value = "focused")]
    mode: Scope,
    #[arg(long, value_enum)]
    reader: Option<LocalReader>,
    /// Comma-separated one-based PDF page numbers. The child retains all pages.
    #[arg(long, value_delimiter = ',')]
    pages: Vec<u32>,
    /// In the child only, replace the selected PDF pages with full optical
    /// readings (for example 12,20). Replaces old text, links and outline
    /// entries for those pages. Check scan_no_text for missing readings.
    #[arg(long, value_delimiter = ',', conflicts_with_all = ["pages", "mode"])]
    scan_pages: Vec<u32>,
    /// Show the selected regions without loading a reader or writing any files.
    #[arg(long)]
    plan_only: bool,
    /// Emit JSON progress records on stderr.
    #[arg(long)]
    progress: bool,
}

impl Reread {
    pub fn run(self, root: &Path) -> Result<()> {
        let project = Project::open(&self.project)?;
        anyhow::ensure!(
            self.revision
                .as_deref()
                .is_none_or(|rev| rev == project.version.revision),
            librarian_native::studio::ProjectError::Stale
        );
        let (mode, pages) = if self.scan_pages.is_empty() {
            (self.mode.into(), self.pages)
        } else {
            (RereadMode::Scan, self.scan_pages)
        };
        if self.plan_only {
            return emit(&project.plan_reread(mode, &pages)?);
        }
        let output = self.output.context("Choose a new project with --output")?;
        let options = RereadOptions {
            mode,
            engine: self.reader.map_or(Engine::Auto, LocalReader::engine),
            pages: &pages,
            cache: self.cache.mode(),
        };
        let shutdown = std::pin::pin!(crate::proof::shutdown_signal());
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
fn check_stop(mut shutdown: Pin<&mut impl Future<Output = Result<()>>>) -> Result<()> {
    librarian_native::studio::host::check()?;
    let mut cx = std::task::Context::from_waker(Waker::noop());
    if let Poll::Ready(status) = shutdown.as_mut().poll(&mut cx) {
        status?;
        anyhow::bail!(JobIssue::Cancelled("Local OCR job stopped"));
    }
    Ok(())
}

#[derive(Args)]
pub struct CheckHeld {
    project: PathBuf,
    /// An attached clean edition for the current project revision.
    #[arg(long)]
    edition: PathBuf,
    /// Pin the displayed question list and marks together.
    #[arg(long, requires = "mark_revision")]
    plan_id: Option<String>,
    #[arg(long, requires = "plan_id")]
    mark_revision: Option<String>,
    /// Show the selected PDF page numbers without running OCR.
    #[arg(long, conflicts_with_all = ["reader", "progress"])]
    plan_only: bool,
    #[arg(long, value_enum)]
    reader: Option<LocalReader>,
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
        let project = Project::open(&self.project)?;
        let expected = self.plan_id.as_deref().zip(self.mark_revision.as_deref());
        let reader =
            (!self.plan_only).then(|| self.reader.map_or(Engine::Auto, LocalReader::engine));
        let report = tokio::task::block_in_place(|| {
            project.check_held(root, &self.edition, reader, expected, self.include_reading, |done, total, page| {
                check_stop(shutdown.as_mut())?;
                if self.progress {
                    writeln!(
                        io::stderr().lock(),
                        "{}",
                        serde_json::json!({"phase":"check_held","done":done,"total":total,"page":page})
                    )
                    .context(JobIssue::Progress)?;
                }
                Ok(())
            })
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
    let tty = !progress && io::stderr().is_terminal();
    let result = tokio::task::block_in_place(|| {
        project.reread(root, output, options, |done, total, page| {
            check()?;
            if progress {
                writeln!(
                    io::stderr().lock(),
                    "{}",
                    serde_json::json!({"phase":"reread","done":done,"total":total,"page":page})
                )
                .context(JobIssue::Progress)?;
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
