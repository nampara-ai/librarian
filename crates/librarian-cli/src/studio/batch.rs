//! Shared, serial folder import. Discovery never creates output directories.
use anyhow::{Context, Result, ensure};
use librarian_native::studio::{Import, ImportBatch, Recognize, Report};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

type Paths = (PathBuf, PathBuf);
pub(super) type Jobs = Vec<Job>;

pub(super) struct Job {
    paths: Paths,
    pin: Option<Result<SourceIdentity>>,
}

// The desk also uses run for a single, explicitly selected file.
pub(super) fn explicit(source: PathBuf, target: PathBuf) -> Jobs {
    vec![Job {
        paths: (source, target),
        pin: None,
    }]
}

#[derive(PartialEq, Eq)]
struct SourceIdentity {
    len: u64,
    modified: std::time::SystemTime,
    #[cfg(unix)]
    unix: (u64, u64, i64, i64),
}

impl SourceIdentity {
    fn read(source: &Path) -> Result<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;

        let meta = fs::symlink_metadata(source)
            .with_context(|| format!("Cannot inspect {}", source.display()))?;
        ensure!(meta.is_file(), "Expected a regular PDF file");
        Ok(Self {
            len: meta.len(),
            modified: meta
                .modified()
                .context("Cannot read PDF modification time")?,
            #[cfg(unix)]
            unix: (meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec()),
        })
    }
}

pub(super) enum Discovery {
    Ready(Jobs),
    Interrupted(Batch),
}

#[derive(Serialize, Default)]
pub(super) struct Batch {
    pub completed: Vec<Report>,
    pub failed: Vec<Failure>,
    pub outcomes: Vec<Outcome>,
    pub stop_reason: Option<StopReason>,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum StopReason {
    DiscoveryInterrupted,
    Cancelled,
    ProgressFailed,
}

#[derive(Serialize)]
pub(super) struct Outcome {
    #[serde(serialize_with = "librarian_native::studio::serialize_report_path")]
    pub source: PathBuf,
    #[serde(serialize_with = "librarian_native::studio::serialize_report_path")]
    pub target: PathBuf,
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Status {
    Completed,
    Failed,
    ExistingUnverified,
    Cancelled,
    NotStarted,
}

impl Batch {
    fn pending(jobs: impl IntoIterator<Item = Paths>) -> Self {
        let outcomes = jobs
            .into_iter()
            .map(|(source, target)| Outcome {
                source,
                target,
                status: Status::NotStarted,
                index: None,
            })
            .collect();
        Self {
            outcomes,
            ..Self::default()
        }
    }

    fn interrupted(mut jobs: Jobs) -> Discovery {
        jobs.sort_unstable_by(|a, b| a.paths.cmp(&b.paths));
        let mut batch = Self::pending(jobs.into_iter().map(|job| job.paths));
        batch.stop_reason = Some(StopReason::DiscoveryInterrupted);
        Discovery::Interrupted(batch)
    }
}

#[derive(Serialize)]
pub(super) struct Failure {
    /// Never copy file names or free-form diagnostics to the single-job channel.
    #[serde(skip)]
    pub code: &'static str,
    #[serde(skip)]
    pub page: Option<u32>,
    #[serde(serialize_with = "librarian_native::studio::serialize_report_path")]
    pub source: PathBuf,
    pub message: String,
}

// Check from the root down: even probing a leaf first would follow parent links.
fn check_dirs(path: &Path, allow_missing: bool) -> Result<()> {
    for dir in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        if dir.as_os_str().is_empty() {
            continue;
        }
        match fs::symlink_metadata(dir) {
            Ok(meta) => ensure!(meta.is_dir(), "Not a plain directory: {}", dir.display()),
            Err(e) if allow_missing && e.kind() == ErrorKind::NotFound => {
                ensure!(
                    !path
                        .strip_prefix(dir)?
                        .components()
                        .any(|c| c == Component::ParentDir),
                    "Cannot resolve .. below missing directory {}",
                    dir.display()
                );
                return Ok(());
            }
            Err(e) => return Err(e).with_context(|| format!("Cannot inspect {}", dir.display())),
        }
    }
    Ok(())
}

pub(super) fn queue(
    source: &Path,
    output: &Path,
    recursive: bool,
    stop: &AtomicBool,
) -> Result<Discovery> {
    ensure!(!source.as_os_str().is_empty(), "Choose a source folder");
    ensure!(!output.as_os_str().is_empty(), "Choose an output folder");
    let mut jobs = Vec::new();
    if stop.load(Ordering::Acquire) {
        return Ok(Batch::interrupted(jobs));
    }
    check_dirs(source, false)?;
    let mut pending = vec![source.to_owned()];
    while let Some(dir) = pending.pop() {
        if stop.load(Ordering::Acquire) {
            return Ok(Batch::interrupted(jobs));
        }
        let entries =
            fs::read_dir(&dir).with_context(|| format!("Cannot list {}", dir.display()))?;
        let mut files = Vec::new();
        let mut children = Vec::new();
        let mut project = false;
        for entry in entries {
            let entry = entry?;
            if stop.load(Ordering::Acquire) {
                return Ok(Batch::interrupted(jobs));
            }
            let kind = entry.file_type()?;
            let path = entry.path();
            if kind.is_dir() && recursive && !entry.file_name().to_string_lossy().starts_with('.') {
                children.push(path);
            } else if kind.is_file()
                && path
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("pdf"))
            {
                if entry.file_name() == "source.pdf"
                    && (dir
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("librarian"))
                        || dir.join("blocks.json").is_file() && dir.join("history.json").is_file())
                {
                    project = true;
                    break;
                }
                // Keep inspection errors with the item, not the directory walk.
                let pin = SourceIdentity::read(&path);
                files.push((path, pin));
            }
        }
        if !project {
            pending.extend(children);
            for (path, pin) in files {
                if stop.load(Ordering::Acquire) {
                    return Ok(Batch::interrupted(jobs));
                }
                let target = output
                    .join(path.strip_prefix(source)?)
                    .with_extension("librarian");
                jobs.push(Job {
                    paths: (path, target),
                    pin: Some(pin),
                });
            }
        }
    }
    if stop.load(Ordering::Acquire) {
        return Ok(Batch::interrupted(jobs));
    }
    jobs.sort_unstable_by(|a, b| a.paths.cmp(&b.paths));
    Ok(Discovery::Ready(jobs))
}

fn key(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_lowercase())
}

// Reject both sides of a conflict, including a project used as another's parent.
fn conflicts(jobs: &[(PathBuf, PathBuf)]) -> Vec<bool> {
    let mut owners = HashMap::new();
    let mut blocked = vec![false; jobs.len()];
    for (i, (_, target)) in jobs.iter().enumerate() {
        if let Some(other) = owners.insert(key(target), i) {
            blocked[other] = true;
            blocked[i] = true;
        }
    }
    for (i, (_, target)) in jobs.iter().enumerate() {
        for parent in target.ancestors().skip(1) {
            if let Some(&other) = owners.get(&key(parent)) {
                blocked[other] = true;
                blocked[i] = true;
            }
        }
    }
    blocked
}

fn occupied(target: &Path) -> Result<bool> {
    match fs::symlink_metadata(target) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e).with_context(|| format!("Cannot inspect {}", target.display())),
    }
}

fn target_in_use(
    target: &Path,
    blocked: bool,
    listings: &mut HashMap<PathBuf, HashSet<PathBuf>>,
) -> Result<bool> {
    ensure!(!blocked, "Conflicting project path: {}", target.display());
    let parent = target.parent().context("Missing output parent")?;
    check_dirs(parent, true)?;
    if occupied(target)? {
        return Ok(true);
    }
    // Check case variants even on case-sensitive volumes. Scan each parent once.
    if !listings.contains_key(parent) {
        let mut names = HashSet::new();
        let dir = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        match fs::read_dir(dir) {
            Ok(entries) => {
                for entry in entries {
                    names.insert(key(&parent.join(entry?.file_name())));
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => (),
            Err(e) => return Err(e).with_context(|| format!("Cannot list {}", dir.display())),
        }
        listings.insert(parent.to_owned(), names);
    }
    Ok(listings[parent].contains(&key(target)))
}

pub(super) fn run(
    jobs: Jobs,
    library: &Path,
    pdfium: Option<&Path>,
    ocr: Recognize,
    engine: librarian_native::studio::Engine,
    stop: &AtomicBool,
    progress: impl FnMut(usize, usize, &Path, usize, usize) -> Result<()>,
) -> Result<Batch> {
    // Keep desk imports serial.
    let settings = Settings {
        library,
        pdfium,
        ocr,
        engine,
        scan_workers: 1,
        stop,
    };
    run_with_settings(jobs, settings, progress)
}

pub(super) fn run_with_settings(
    jobs: Jobs,
    settings: Settings<'_>,
    progress: impl FnMut(usize, usize, &Path, usize, usize) -> Result<()>,
) -> Result<Batch> {
    if !jobs.is_empty() && settings.stop.load(Ordering::Acquire) {
        let mut batch = Batch::pending(jobs.into_iter().map(|job| job.paths));
        batch.stop_reason = Some(StopReason::Cancelled);
        return Ok(batch);
    }
    let (paths, mut pins): (Vec<_>, Vec<_>) =
        jobs.into_iter().map(|job| (job.paths, job.pin)).unzip();
    let blocked = conflicts(&paths);
    let mut listings = HashMap::new();
    Ok(settings.execute(paths, progress, |i, source, target| {
        let existing = target_in_use(target, blocked[i], &mut listings)?;
        let pin = pins[i].take().transpose()?;
        if existing && pin.is_none() {
            return Ok(true);
        }
        check_dirs(source.parent().context("Missing input parent")?, false)?;
        if let Some(expected) = pin {
            // Detect changes while queued. Import still opens the path separately.
            ensure!(
                SourceIdentity::read(source)? == expected,
                "Source PDF changed since discovery: {}",
                source.display()
            );
        } else {
            ensure!(
                fs::symlink_metadata(source)?.is_file(),
                "Expected a regular PDF file"
            );
        }
        Ok(existing)
    }))
}

pub(super) struct Settings<'a> {
    pub library: &'a Path,
    pub pdfium: Option<&'a Path>,
    pub ocr: Recognize,
    pub engine: librarian_native::studio::Engine,
    pub scan_workers: u8,
    pub stop: &'a AtomicBool,
}

impl Settings<'_> {
    // Explicit single paths do not need the folder tree and collision scan.
    pub(super) fn single(
        self,
        source: PathBuf,
        target: PathBuf,
        progress: impl FnMut(usize, usize, &Path, usize, usize) -> Result<()>,
    ) -> Batch {
        self.execute(vec![(source, target)], progress, |_, _, path| {
            occupied(path)
        })
    }

    fn execute(
        self,
        jobs: Vec<Paths>,
        mut progress: impl FnMut(usize, usize, &Path, usize, usize) -> Result<()>,
        mut check: impl FnMut(usize, &Path, &Path) -> Result<bool>,
    ) -> Batch {
        let total = jobs.len();
        let mut batch = Batch::pending(jobs);
        let mut imports = ImportBatch::new(self.engine);
        for (i, item) in batch.outcomes.iter_mut().enumerate() {
            if self.stop.load(Ordering::Acquire) {
                batch.stop_reason = Some(StopReason::Cancelled);
                break;
            }
            let mut callback_failed = false;
            let result = match check(i, &item.source, &item.target) {
                Err(error) => Err(error),
                Ok(true) => {
                    item.status = Status::ExistingUnverified;
                    Err(anyhow::anyhow!(
                        "Output name in use; existing target not verified: {}",
                        item.target.display()
                    ))
                }
                Ok(false) => Import {
                    source: &item.source,
                    output: &item.target,
                    library: self.library,
                    pdfium: self.pdfium,
                    ocr: self.ocr,
                }
                .run_in_batch(
                    &mut imports,
                    self.stop,
                    self.scan_workers,
                    |page, pages| {
                        let update = progress(i + 1, total, &item.source, page, pages);
                        callback_failed = update.is_err();
                        update.context("Batch progress callback failed")
                    },
                ),
            };
            match result {
                Ok(report) => {
                    item.status = Status::Completed;
                    item.index = Some(batch.completed.len());
                    batch.completed.push(report);
                }
                Err(error)
                    if !callback_failed
                        && error.is::<librarian_native::studio::ImportCancelled>() =>
                {
                    item.status = Status::Cancelled;
                    batch.stop_reason = Some(StopReason::Cancelled);
                    break;
                }
                Err(error) => {
                    // Preflight failures never enter run_in_batch.
                    imports = ImportBatch::new(self.engine);
                    if item.status != Status::ExistingUnverified {
                        item.status = Status::Failed;
                    }
                    item.index = Some(batch.failed.len());
                    batch.failed.push(Failure {
                        page: if item.status == Status::ExistingUnverified {
                            None
                        } else {
                            super::job::page(&error)
                        },
                        code: if item.status == Status::ExistingUnverified {
                            "destination"
                        } else {
                            super::job::code(&error)
                        },
                        source: item.source.clone(),
                        message: format!("{error:#}"),
                    });
                    if callback_failed {
                        batch.stop_reason = Some(StopReason::ProgressFailed);
                        break;
                    }
                }
            }
        }
        batch
    }
}
