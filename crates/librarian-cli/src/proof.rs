//! Local proofreader. Everything selecting a model comes from the operator.
use crate::studio::{LocalReader, progress_step, progress_writer, reread};
use anyhow::{Context, Result, ensure};
use clap::{Args, ValueEnum};
use librarian_native::studio::{
    Backend, CacheMode, ChatMode, CleanOptions, CleanReport, JobIssue, JobProgress, Profile,
    Project, RereadOptions,
};
use std::{
    io::{IsTerminal, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, ValueEnum)]
enum Protocol {
    #[cfg(not(feature = "rank-only"))]
    Scored,
    #[cfg(not(feature = "rank-only"))]
    Portable,
    #[cfg(not(feature = "rank-only"))]
    Structured,
    /// Score two fixed readings locally without generation. You must review the result.
    Likelihood,
}

#[cfg(not(feature = "rank-only"))]
impl Protocol {
    fn server_profile(self) -> Result<Profile> {
        match self {
            Self::Scored => Ok(Profile::Scored),
            Self::Portable => Ok(Profile::Portable),
            Self::Structured => Ok(Profile::Structured),
            Self::Likelihood => anyhow::bail!("--profile likelihood requires --model-file"),
        }
    }
}

#[derive(Args)]
#[cfg_attr(
    not(feature = "rank-only"),
    command(group=clap::ArgGroup::new("engine").required(true).args(["model_file","endpoint"]))
)]
pub struct Clean {
    /// Existing project. Local OCR or decision caches may be written here.
    project: PathBuf,
    #[arg(long, hide = true)]
    project_binding: Option<String>,
    /// Maximum ink renderers (1 or 2). A second requires multiple embedded pages and a PDF up to 32 MiB.
    #[arg(long,default_value_t=1,value_parser=clap::value_parser!(u8).range(1..=2))]
    audit_workers: u8,
    /// Maximum image renderers (1 or 2). An extra renderer handles full pages in PDFs up to 32 MiB.
    #[arg(long,default_value_t=1,value_parser=clap::value_parser!(u8).range(1..=2))]
    image_workers: u8,
    /// Require the displayed project revision before planning or doing any work.
    #[arg(long)]
    revision: Option<String>,
    /// Require the displayed bookmark revision, including across an optical reread.
    #[arg(long)]
    mark_revision: Option<String>,
    /// Allow an internal working copy and model requests despite redaction or survey risks.
    #[arg(long)]
    sensitive_copy: bool,
    /// A new directory for the edition, assets, audit and proposed patch.
    #[arg(short, long)]
    output: PathBuf,
    /// Read selected ink into a new <output>.read.librarian project before AI.
    /// Check detached_pages for paragraph or table joins removed in this copy.
    #[arg(long, value_enum)]
    reread: Option<reread::Scope>,
    /// Offline OCR engine used only with --reread.
    #[arg(long, value_enum, requires = "reread")]
    reader: Option<LocalReader>,
    /// Installed Tesseract packs in priority order, e.g. mar+eng. Requires --reader tesseract.
    #[arg(long, requires="reader", value_name="PACKS", hide=librarian_native::studio::restricted())]
    ocr_language: Option<librarian_core::studio::TesseractLanguages>,
    /// Absolute or relative path to a local GGUF model.
    #[arg(long)]
    #[cfg_attr(feature = "rank-only", arg(required = true))]
    model_file: Option<PathBuf>,
    #[cfg(not(feature = "rank-only"))]
    /// Trusted standalone llama-server. Defaults to scored. Cannot use likelihood.
    #[arg(long, requires = "model_file")]
    llama_server: Option<PathBuf>,
    #[cfg(not(feature = "rank-only"))]
    /// Trusted librarian-rank path. Requires --model-file and implies likelihood only.
    #[arg(
        long,
        value_name = "PATH",
        requires = "model_file",
        conflicts_with = "llama_server"
    )]
    ranker: Option<PathBuf>,
    #[cfg(not(feature = "rank-only"))]
    /// Use standalone text chat on CPU with a 1024-token context and smaller batches.
    /// Defaults to one thread and keeps a separate decision cache.
    #[arg(long, requires = "model_file", conflicts_with = "ranker")]
    low_memory: bool,
    /// Worker threads for the standalone process.
    #[arg(long,requires="model_file",value_parser=clap::value_parser!(u8).range(1..=64))]
    threads: Option<u8>,
    #[cfg(not(feature = "rank-only"))]
    /// OpenAI-compatible local server via unix:///path.sock, loopback or private HTTPS.
    #[arg(long, requires = "model")]
    endpoint: Option<String>,
    #[cfg(not(feature = "rank-only"))]
    /// Model ID on the explicitly selected private service.
    #[arg(long, requires = "endpoint")]
    model: Option<String>,
    #[cfg(not(feature = "rank-only"))]
    /// Distinguish revisions when a service replaces weights under the same alias.
    #[arg(long, requires = "endpoint")]
    service_revision: Option<String>,
    #[cfg(not(feature = "rank-only"))]
    /// Trust a local PEM certificate in addition to standard trust roots.
    #[arg(long, requires = "endpoint")]
    ca: Option<PathBuf>,
    #[cfg(not(feature = "rank-only"))]
    /// Use the LIBRARIAN_LOCAL_TOKEN environment variable for this service.
    /// Disables decision caching. OCR keeps its requested cache mode.
    #[arg(long, requires = "endpoint")]
    use_local_token: bool,
    #[cfg(not(feature = "rank-only"))]
    /// Services default to portable. With --model-file alone, use likelihood if
    /// librarian-rank is beside Librarian, otherwise scored. Likelihood requires
    /// --model-file and scores fixed candidates locally. You must review the result.
    #[arg(long, value_enum)]
    profile: Option<Protocol>,
    #[cfg(feature = "rank-only")]
    /// Bundled librarian-rank scores fixed choices locally. Review the result.
    #[arg(long, value_enum, default_value = "likelihood")]
    profile: Protocol,
    #[command(flatten)]
    cache: reread::CacheArgs,
    /// Limit AI decisions to a single page. Still export the full edition.
    #[arg(long)]
    page: Option<u32>,
    /// Emit progress records as JSON lines on stderr.
    #[arg(long)]
    progress: bool,
}

#[cfg(not(feature = "rank-only"))]
pub(crate) fn standalone_binary() -> Result<PathBuf> {
    librarian_native::studio::standalone_binary()
        .context(JobIssue::Runtime)
        .context("Install llama-server offline or select a trusted executable with --llama-server")
}

#[cfg(not(feature = "rank-only"))]
pub(crate) fn bundled_ranker() -> Result<Option<PathBuf>> {
    let path = std::env::current_exe()?
        .with_file_name(format!("librarian-rank{}", std::env::consts::EXE_SUFFIX));
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
        Ok(_) => {
            check_ranker(&path)?;
            Ok(Some(path))
        }
    }
}

#[cfg(not(feature = "rank-only"))]
fn check_ranker(path: &Path) -> Result<()> {
    let metadata = path
        .symlink_metadata()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => anyhow::Error::new(error).context(JobIssue::Runtime),
            _ => error.into(),
        })
        .context("Cannot inspect librarian-rank")?;
    ensure!(metadata.is_file(), "Select a trusted librarian-rank file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        ensure!(
            metadata.permissions().mode() & 0o111 != 0,
            "librarian-rank is not executable"
        );
    }
    Ok(())
}

pub(crate) fn likelihood(
    #[cfg(not(feature = "rank-only"))] executable: PathBuf,
    model: PathBuf,
    threads: u8,
) -> Result<(Backend, Profile)> {
    #[cfg(not(feature = "rank-only"))]
    check_ranker(&executable)?;
    ensure!(model.is_file(), JobIssue::Model);
    #[cfg(feature = "rank-only")]
    let executable = {
        use std::io::Read;
        let mut magic = [0; 4];
        std::fs::File::open(&model)
            .and_then(|mut file| file.read_exact(&mut magic))
            .context(JobIssue::Model)
            .context("Cannot read the GGUF header")?;
        ensure!(&magic == b"GGUF", JobIssue::Model);
        librarian_native::studio::bundled_ranker().context(JobIssue::Runtime)?
    };
    Ok((
        Backend::Ranker {
            executable: std::path::absolute(executable)?,
            model: std::path::absolute(model)?,
            threads,
        },
        Profile::Likelihood,
    ))
}

/// Only the combined CLI operation owns the preceding reread. Keep its
/// changed page boundaries visible alongside the clean edition counts.
#[derive(serde::Serialize)]
pub struct CleanOutput {
    #[serde(flatten)]
    report: CleanReport,
    #[serde(skip_serializing_if = "Option::is_none")]
    ocr_cache: Option<CacheMode>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    detached_pages: Vec<u32>,
}

/// Comparisons before the first ranker exchange may all be cached.
/// Once a live exchange has finished, give the worker a bounded chance
/// to validate its results and exit. A failed worker cannot save scores.
#[derive(Default)]
pub(crate) struct ScoreCheckpoint {
    connected: std::sync::atomic::AtomicBool,
    completed: std::sync::atomic::AtomicBool,
}

impl ScoreCheckpoint {
    pub(crate) fn observe(&self, event: &JobProgress) {
        use std::sync::atomic::Ordering::Relaxed;
        match event.choices.phase {
            "connect" => self.connected.store(true, Relaxed),
            "compare" if self.connected.load(Relaxed) => self.completed.store(true, Relaxed),
            _ => {}
        }
    }

    pub(crate) fn pending(&self, profile: Profile, cache: CacheMode) -> bool {
        profile == Profile::Likelihood
            && cache != CacheMode::Off
            && self.completed.load(std::sync::atomic::Ordering::Relaxed)
            && !librarian_native::studio::host::disconnected()
    }

    pub(crate) async fn finish(
        job: impl Future<Output = Result<CleanReport>>,
        timeout_message: &'static str,
    ) -> Result<CleanReport> {
        tokio::time::timeout(std::time::Duration::from_secs(5), job)
            .await
            .map_err(|_| JobIssue::Cancelled(timeout_message))?
    }
}

impl Clean {
    pub async fn run(self, root: &Path) -> Result<CleanOutput> {
        // The direct local path audits in Project::clean alongside hashing.
        // Gate rereads and service configuration here as before.
        let check_parent = self.reread.is_some() || self.model_file.is_none();
        #[cfg(feature = "rank-only")]
        let (backend, profile) = match self.profile {
            Protocol::Likelihood => likelihood(
                self.model_file.context("Choose --model-file")?,
                self.threads.unwrap_or(3),
            )?,
        };
        let project = crate::studio::open_bound(&self.project, self.project_binding.as_deref())?
            .with_audit_workers(self.audit_workers)?
            .with_image_workers(self.image_workers)?;
        anyhow::ensure!(
            self.revision
                .as_deref()
                .is_none_or(|rev| rev == project.version.revision),
            librarian_native::studio::ProjectError::Stale
        );
        let mut send = progress_writer(None);
        use std::sync::atomic::{AtomicBool, Ordering};
        let scores = ScoreCheckpoint::default();
        let stopping = AtomicBool::new(false);
        let mut report = |event: JobProgress| -> Result<()> {
            if stopping.load(Ordering::Relaxed) {
                return Err(JobIssue::Cancelled(
                    "Stopped. Run again without --fresh to reuse saved decisions.",
                )
                .into());
            }
            scores.observe(&event);
            if self.progress {
                send(&event)?;
            } else if std::io::stderr().is_terminal() {
                let mut err = std::io::stderr().lock();
                write!(err, "\r{:<76}    ", event.to_string())?;
                err.flush()?;
            }
            Ok(())
        };
        if check_parent {
            project.check_publication_with_progress(Some(root), self.sensitive_copy, |step| {
                report(progress_step("prepare", step))
            })?;
        }
        let mark_revision = project.marks_for(&[])?.1;
        ensure!(
            self.mark_revision
                .as_deref()
                .is_none_or(|id| id == mark_revision),
            librarian_native::studio::ProjectError::MarksChanged
        );
        #[cfg(feature = "rank-only")]
        let chat_mode = ChatMode::Automatic;
        #[cfg(not(feature = "rank-only"))]
        let chat_mode = if self.low_memory {
            ensure!(
                !matches!(self.profile, Some(Protocol::Likelihood)),
                "--low-memory selects chat and cannot use likelihood"
            );
            ChatMode::LowMemory
        } else {
            ChatMode::Automatic
        };
        #[cfg(not(feature = "rank-only"))]
        let (backend, profile) = if let Some(model) = self.model_file {
            let threads = self.threads.unwrap_or(if self.low_memory { 1 } else { 3 });
            let ranker = match (self.ranker, self.profile, &self.llama_server) {
                (_, Some(Protocol::Likelihood), Some(_)) => {
                    anyhow::bail!("--profile likelihood cannot use --llama-server")
                }
                (Some(path), None | Some(Protocol::Likelihood), None) => Some(path),
                (Some(_), _, _) => {
                    anyhow::bail!("--ranker requires likelihood without --llama-server")
                }
                (None, Some(Protocol::Likelihood), None) => {
                    Some(bundled_ranker()?.context(JobIssue::Runtime).context(
                        "Install librarian-rank beside Librarian or specify --ranker PATH",
                    )?)
                }
                (None, None, None) if !self.low_memory => bundled_ranker()?,
                _ => None,
            };
            if let Some(executable) = ranker {
                likelihood(executable, model, threads)?
            } else {
                let executable = match self.llama_server {
                    Some(path) => path,
                    None => standalone_binary()?,
                };
                (
                    Backend::Standalone {
                        executable,
                        model,
                        threads,
                    },
                    self.profile.unwrap_or(Protocol::Scored).server_profile()?,
                )
            }
        } else {
            let profile = self
                .profile
                .unwrap_or(Protocol::Portable)
                .server_profile()?;
            let endpoint = self.endpoint.context("Choose --endpoint or --model-file")?;
            let model = self.model.context("Choose the model on that server")?;
            let ca = if let Some(p) = self.ca {
                let m = p.metadata()?;
                ensure!(
                    m.is_file() && m.len() <= 2 * 1024 * 1024,
                    "Choose a local PEM file under 2 MiB"
                );
                Some(std::fs::read(p)?)
            } else {
                None
            };
            let bearer = if self.use_local_token {
                // VarError::NotUnicode contains the original token bytes.
                Some(
                    std::env::var("LIBRARIAN_LOCAL_TOKEN")
                        .ok()
                        .context("Set LIBRARIAN_LOCAL_TOKEN for this local server")?,
                )
            } else {
                None
            };
            (
                Backend::Service {
                    endpoint,
                    model,
                    revision: self.service_revision,
                    ca,
                    bearer,
                },
                profile,
            )
        };
        let cache = self.cache.mode();
        let decision_cache = backend.decision_cache_mode(cache);
        if decision_cache != cache && !self.progress && std::io::stderr().is_terminal() {
            eprintln!(
                "\nDecision caching is off for authenticated services. OCR caching is unchanged."
            );
        }
        let mut shutdown = std::pin::pin!(shutdown_signal());
        let (project, parent, detached_pages) = if let Some(mode) = self.reread {
            ensure!(
                matches!(self.output.symlink_metadata(), Err(e) if e.kind()==std::io::ErrorKind::NotFound),
                JobIssue::Destination("Choose a new output directory".into())
            );
            let mut name = self
                .output
                .file_name()
                .context("Choose a named edition folder")?
                .to_os_string();
            name.push(".read.librarian");
            let child = self.output.with_file_name(name);
            ensure!(
                matches!(child.symlink_metadata(), Err(e) if e.kind()==std::io::ErrorKind::NotFound),
                "Choose a new edition name. To resume an earlier reread, inspect {} and run studio clean on that project without --reread",
                child.display()
            );
            let options = RereadOptions {
                mode: mode.into(),
                engine: self
                    .reader
                    .unwrap_or(LocalReader::Auto)
                    .with_language(self.ocr_language)?,
                pages: self.page.as_slice(),
                cache,
            };
            let report = reread::run(
                &project,
                root,
                &child,
                options,
                self.progress,
                shutdown.as_mut(),
            )?;
            let parent = project.into_clean_parent();
            let fresh = Project::open(&child)?
                .with_audit_workers(self.audit_workers)?
                .with_image_workers(self.image_workers)?;
            ensure!(
                fresh.version.revision == report.version.revision
                    && fresh.version.source_blake3 == report.version.source_blake3,
                librarian_native::studio::ProjectError::Stale
            );
            (fresh, Some(parent), report.detached_pages)
        } else {
            (project, None, Vec::new())
        };
        let derived = self.reread.map(|_| project.path().to_owned());
        let job = project.clean_with_chat_mode(
            root,
            CleanOptions {
                sensitive_copy: self.sensitive_copy,
                parent,
                mark_revision,
                backend,
                profile,
                output: self.output,
                cache,
                page: self.page,
            },
            chat_mode,
            report,
        );
        // A second listener stays armed across the final synchronous export.
        // Polling the selector's own listener here would replace its waker.
        let mut before_rename = Box::pin(shutdown_signal());
        reread::check_stop(before_rename.as_mut())?;
        // Image helpers can wait synchronously for a reply or process exit.
        // Latch cancellation so no error path can poll a completed listener.
        let mut stopped = false;
        let job = librarian_native::studio::host::with_publication_check(
            move || {
                if stopped {
                    anyhow::bail!(JobIssue::Cancelled("Local job stopped"));
                }
                let status = reread::check_stop(before_rename.as_mut());
                stopped = status.is_err();
                status
            },
            job,
        );
        tokio::pin!(job);
        let result = tokio::select! {
            biased;
            signal = shutdown.as_mut() => {
                signal?;
                if decision_cache == CacheMode::Off {
                    Err(JobIssue::Cancelled("Stopped. Decisions were not cached.").into())
                } else if scores.pending(profile, decision_cache) {
                    // Propagate any validation failure instead of promising reuse.
                    stopping.store(true, Ordering::Relaxed);
                    ScoreCheckpoint::finish(
                        job.as_mut(),
                        "Stopped. Could not confirm the last checkpoint. Use --fresh to recompute decisions.",
                    ).await
                } else {
                    Err(JobIssue::Cancelled("Stopped. Run again without --fresh to reuse saved decisions.").into())
                }
            },
            result = job.as_mut() => result,
        };
        if !self.progress && std::io::stderr().is_terminal() {
            eprintln!();
        }
        let report = if let Some(child) = derived {
            result.with_context(|| {
                format!(
                    "Reread saved in {}. Check edits and bookmarks in both projects. To resume independently on the reread, omit --reread and --reader",
                    child.display()
                )
            })
        } else {
            result
        }?;
        Ok(CleanOutput {
            report,
            ocr_cache: self.reread.map(|_| cache),
            detached_pages,
        })
    }
}

pub(crate) async fn shutdown_signal() -> Result<()> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut terminate = signal(SignalKind::terminate())?;
        let mut hangup = signal(SignalKind::hangup())?;
        tokio::select! {
            status=tokio::signal::ctrl_c()=>status?,
            _=terminate.recv()=>(),
            _=hangup.recv()=>(),
            _=async {
                while !librarian_native::studio::host::disconnected() {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
            }, if librarian_native::studio::host::watching()=>(),
        }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c().await?;
    Ok(())
}
