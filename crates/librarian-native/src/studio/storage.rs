//! Private project directory. Publish snapshots once, then atomically replace
//! the single journal under a stable advisory lock. No input path is writable.
use crate::export::edition::publish_directory;
use anyhow::{Context, Result, ensure};
use librarian_core::studio::{Block, Change, Patch, SourceMap, digest};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::{NamedTempFile, TempDir};

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod journal;

const MAP: &str = "blocks.json";
const LOG: &str = "history.json";
const MAP_LIMIT: usize = 512 * 1024 * 1024;
const HISTORY_LIMIT: usize = 64 * 1024 * 1024;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

pub(super) fn check_dir(path: &Path) -> Result<()> {
    ensure!(
        path.symlink_metadata()?.is_dir(),
        "Expected a local directory, not a link at {}",
        path.display()
    );
    Ok(())
}

// The marker also protects an interrupted recovery stage from older
// builds that could leave project members alongside private evidence.
fn check_project_root(dir: &Path) -> Result<()> {
    check_dir(dir)?;
    ensure!(
        !super::recover::is_private_folder(dir)?,
        "Private recovery files cannot be opened as a project"
    );
    Ok(())
}

pub(super) use crate::export::open_regular as regular;

pub(super) struct LockedProject<'a> {
    dir: &'a Path,
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    root: File,
    anchor: File,
    history: File,
}

impl LockedProject<'_> {
    /// Read from offset zero after staging the writer's bytes. A second
    /// descriptor is intentional: try_clone shares the replay cursor.
    fn record(&self, name: &str) -> Result<Option<File>> {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        let result = journal::regular(&self.root, name);
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        let result = regular(&self.dir.join(name));
        match result {
            Ok(file) => Ok(Some(file)),
            Err(e) => {
                #[cfg(any(target_os = "macos", target_os = "linux"))]
                if e.downcast_ref::<rustix::io::Errno>() == Some(&rustix::io::Errno::NOENT) {
                    return Ok(None);
                }
                if e.downcast_ref::<io::Error>()
                    .is_some_and(|cause| cause.kind() == io::ErrorKind::NotFound)
                {
                    return Ok(None);
                }
                Err(e)
            }
        }
    }

    /// Keep a missing optional record distinct from a zero-byte file. A
    /// linked bookmark or inspection record is never a writable target.
    pub(super) fn stamp(&self, name: &str, limit: u64) -> Result<Option<String>> {
        let Some(file) = self.record(name)? else {
            return Ok(None);
        };
        #[cfg(unix)]
        if name != LOG {
            use std::os::unix::fs::MetadataExt;
            ensure!(
                file.metadata()?.nlink() == 1,
                "Refusing a linked {name} file"
            );
        }
        let mut hasher = blake3::Hasher::new();
        let count = io::copy(&mut file.take(limit + 1), &mut hasher)?;
        ensure!(count != 0 && count <= limit, "Invalid length for {name}");
        Ok(Some(hasher.finalize().to_hex().to_string()))
    }

    /// Stage and sync private bytes, then recheck the record under the original
    /// lock. The check returns whether a previous record may be replaced.
    pub(super) fn publish(
        self,
        name: &'static str,
        bytes: &[u8],
        revision: &str,
        check: impl FnOnce(&Self) -> Result<bool>,
        published: super::ProjectError,
    ) -> Result<()> {
        ensure!(
            matches!(name, LOG | "marks.json" | "inspections.json"),
            "Invalid project record"
        );
        // A restore can rewrite the same inode while we validate the edit.
        // Recheck the bytes as well as the directory entries under the lock.
        let verify = || {
            ensure!(
                self.stamp(LOG, HISTORY_LIMIT as u64)?.as_deref() == Some(revision),
                super::ProjectError::Stale
            );
            check(&self)
        };
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        self.write_record(name, bytes, verify, published)?;
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            self.check()?;
            let mut file = NamedTempFile::new_in(self.dir)?;
            file.write_all(bytes)?;
            file.as_file().sync_all()?;
            let replace = verify()?;
            self.check()?;
            drop(self.history);
            let path = self.dir.join(name);
            if replace {
                file.persist(path)?;
            } else {
                file.persist_noclobber(path)?;
            }
            sync_dir(self.dir).context(published)?;
        }
        Ok(())
    }
}

/// Open the journal only after acquiring the block map lock.
fn lock_project(dir: &Path, exclusive: bool) -> Result<LockedProject<'_>> {
    use std::time::{Duration, Instant};

    check_project_root(dir)?;
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    let root = journal::directory(dir)?;
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    let open = |name: &str| journal::regular(&root, name);
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let open = |name: &str| regular(&dir.join(name));
    let anchor = open(MAP)?;
    let deadline = Instant::now() + Duration::from_secs(2);
    let contention = fs2::lock_contended_error().raw_os_error();
    loop {
        let attempt = if exclusive {
            fs2::FileExt::try_lock_exclusive(&anchor)
        } else {
            fs2::FileExt::try_lock_shared(&anchor)
        };
        match attempt {
            Ok(()) => break,
            Err(e) if contention.is_some() && e.raw_os_error() == contention => {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(super::ProjectError::Busy.into());
                }
                std::thread::sleep(remaining.min(Duration::from_millis(25)));
            }
            Err(e) => {
                return Err(e).with_context(|| format!("Cannot lock {}", dir.join(MAP).display()));
            }
        }
    }

    // A rename during the wait can leave us holding an unrelated lock.
    let history = open(LOG)?;
    let locked = LockedProject {
        dir,
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        root,
        anchor,
        history,
    };
    locked.check()?;
    Ok(locked)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
impl LockedProject<'_> {
    fn check(&self) -> Result<()> {
        check_project_root(self.dir)?;
        for (name, file) in [(MAP, &self.anchor), (LOG, &self.history)] {
            let held = file.metadata()?;
            let current = self.dir.join(name).symlink_metadata()?;
            #[cfg(unix)]
            let matches = {
                use std::os::unix::fs::MetadataExt;
                held.dev() == current.dev() && held.ino() == current.ino()
            };
            // Portable metadata can detect some replacements but cannot prove identity.
            #[cfg(not(unix))]
            let matches = held.len() == current.len()
                && held.modified()? == current.modified()?
                && held.created().ok() == current.created().ok();
            ensure!(current.is_file() && matches, super::ProjectError::Stale);
        }
        Ok(())
    }
}

fn bounded(mut file: File, limit: usize) -> Result<Vec<u8>> {
    let size = file.metadata()?.len();
    ensure!(
        size <= limit as u64,
        "Project file exceeds the {} MiB processing limit",
        limit / (1024 * 1024)
    );
    let mut bytes = Vec::with_capacity(size as usize);
    (&mut file).take(limit as u64 + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "Project file grew during read");
    Ok(bytes)
}

pub(super) fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

fn occupied(path: &Path) -> io::Result<Option<fs::FileType>> {
    match fs::symlink_metadata(path) {
        Ok(m) => Ok(Some(m.file_type())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub(super) fn check_destination(output: &Path) -> Result<()> {
    ensure!(
        output.file_name().is_some() && occupied(output)?.is_none(),
        super::JobIssue::Destination(format!(
            "Choose a new output path. {} already exists or is invalid",
            output.display()
        ))
    );
    check_output_folder(parent(output))
}

/// Before writing a derivative or even a temporary file, check the
/// destination's existing ancestors. Both the project and the edition
/// depend on a closed inventory. Never follow or parse marker files.
pub fn check_output_folder(folder: &Path) -> Result<()> {
    let mut dir = if folder.as_os_str().is_empty() {
        Path::new(".")
    } else {
        folder
    };
    while occupied(dir)?.is_none() {
        ensure!(
            dir.file_name().is_some(),
            super::JobIssue::Destination(
                "Choose an output folder without unresolved parent components".into()
            )
        );
        dir = parent(dir);
    }
    let existing = dir.canonicalize()?;
    ensure!(
        existing.is_dir(),
        super::JobIssue::Destination(format!(
            "Choose a folder. {} is not a directory",
            dir.display()
        ))
    );
    for at in existing.ancestors() {
        ensure!(
            !super::recover::is_private_folder(at)?,
            super::JobIssue::Destination("Choose a folder outside the private recovery".into())
        );
        let marker = |name: &str| -> io::Result<bool> {
            Ok(occupied(&at.join(name))?.is_some_and(|k| k.is_file() || k.is_symlink()))
        };
        ensure!(
            !(marker("receipt.json")? && marker("text.md")?),
            super::JobIssue::Destination(format!(
                "Choose a folder outside {}. It contains both receipt.json and text.md and may be a saved edition.",
                at.display()
            ))
        );
        ensure!(
            !(marker(MAP)? && marker(LOG)? && marker("source.pdf")?),
            super::JobIssue::Destination(format!(
                "Choose an output folder outside the project at {}",
                at.display()
            ))
        );
    }
    Ok(())
}

pub(super) fn stage(output: &Path) -> Result<TempDir> {
    check_destination(output)?;
    fs::create_dir_all(parent(output))?;
    check_destination(output)?;
    let dir = tempfile::Builder::new()
        .prefix(".librarian-")
        .tempdir_in(parent(output))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700))?;
    }
    Ok(dir)
}

fn sync_dir(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

pub(super) fn finish(dir: TempDir, output: &Path) -> Result<()> {
    finish_checked(dir, output, super::host::check_publication)
}

pub(super) fn finish_checked(
    dir: TempDir,
    output: &Path,
    check: impl FnOnce() -> Result<()>,
) -> Result<()> {
    // All members and the optional assets directory have been synced on
    // the staging volume. On macOS this last directory sync requests
    // F_FULLFSYNC before publication. Keep the separate parent sync after
    // rename, when a failure must be reported as already published.
    sync_dir(dir.path())?;
    check_destination(output)?;
    check()?;
    // Last reversible boundary. After the rename always report the commit.
    super::host::check()?;
    publish_directory(dir.path(), output)
        .with_context(|| format!("Cannot publish {}. Choose an unused name", output.display()))?;
    let _ = dir.keep();
    sync_dir(parent(output))
        .with_context(|| super::ProjectError::DirectoryPublished(output.display().to_string()))
}

pub(super) fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut temp = NamedTempFile::new_in(parent(path))?;
    temp.write_all(bytes)?;
    crate::persist_new(temp, path)?;
    Ok(())
}

// Only private, disposable packages may defer the macOS drive flush.
// fcntl(2), F_FULLFSYNC also flushes earlier fsyncs on the same device.
// finish_checked requests the full flush while the directory is still
// private. The exclusive copy fallback still syncs its own destination.
fn install(stage: &TempDir, temp: NamedTempFile, path: &Path) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(
            temp.as_file().metadata()?.dev() == stage.path().metadata()?.dev(),
            "Studio package crosses volumes"
        );
        rustix::fs::fsync(temp.as_file())?;
        crate::publish_synced(temp, path).map_err(|failure| failure.error)?;
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = stage;
        crate::persist_new(temp, path)?;
    }
    Ok(())
}

fn stage_member(stage: &TempDir, path: &Path, bytes: &[u8]) -> Result<NamedTempFile> {
    let root = stage.path();
    let dir = parent(path);
    if dir != root {
        ensure!(dir == root.join("assets"), "Invalid Studio asset path");
        check_dir(dir)?;
    }
    let mut temp = NamedTempFile::new_in(dir)?;
    temp.write_all(bytes)?;
    Ok(temp)
}

pub(super) fn member(stage: &TempDir, path: &Path, bytes: &[u8]) -> Result<()> {
    install(stage, stage_member(stage, path, bytes)?, path)
}

type AssetSink<'a> = dyn FnMut(&Path, &[u8]) -> Result<()> + 'a;

/// The optional installer receives one open file at a time through a rendezvous.
/// Rendering never queues image buffers. Always join before the private package
/// can be inventoried, sealed, cleaned up or exposed to a reader.
pub(super) fn write_assets(
    stage: &TempDir,
    parallel: bool,
    render: impl FnOnce(&mut AssetSink<'_>) -> Result<()>,
) -> Result<u128> {
    use std::{sync::mpsc::sync_channel, thread, time::Instant};
    let mut micros = 0;
    thread::scope(|scope| {
        let (send, receive) = sync_channel::<(NamedTempFile, PathBuf)>(0);
        let install_next = move || -> Result<u128> {
            let mut work = 0;
            for (temp, path) in receive {
                let start = Instant::now();
                install(stage, temp, &path)?;
                work += start.elapsed().as_micros();
            }
            Ok(work)
        };
        let worker = if parallel {
            thread::Builder::new()
                .name("edition-write".into())
                .spawn_scoped(scope, install_next)
                .ok()
        } else {
            None
        };
        let rendering = render(&mut |path, bytes| {
            let start = Instant::now();
            if worker.is_some() {
                let temp = stage_member(stage, path, bytes)?;
                micros += start.elapsed().as_micros();
                send.send((temp, path.to_owned()))
                    .map_err(|_| anyhow::anyhow!("Edition installer stopped"))?;
            } else {
                member(stage, path, bytes)?;
                micros += start.elapsed().as_micros();
            }
            Ok(())
        });
        drop(send);
        if let Some(worker) = worker {
            micros += worker
                .join()
                .map_err(|_| anyhow::anyhow!("Edition installer failed"))??;
        }
        rendering?;
        Ok(micros)
    })
}

// Every package ends with a mandatory root file, even without pictures.
pub(super) fn seal(stage: &TempDir, name: &str, bytes: &[u8], assets: bool) -> Result<()> {
    let path = stage.path().join(name);
    ensure!(parent(&path) == stage.path(), "Invalid final package path");
    let mut temp = NamedTempFile::new_in(stage.path())?;
    temp.write_all(bytes)?;
    install(stage, temp, &path)?;
    if assets {
        let dir = stage.path().join("assets");
        check_dir(&dir)?;
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::fs::MetadataExt;
            let assets = File::open(&dir)?;
            ensure!(
                assets.metadata()?.dev() == stage.path().metadata()?.dev(),
                "Studio assets cross volumes"
            );
            rustix::fs::fsync(&assets)?;
        }
        #[cfg(not(target_os = "macos"))]
        sync_dir(&dir)?;
    }
    Ok(())
}

pub(super) fn copy_source(src: &Path, stage: &TempDir) -> Result<(u64, String)> {
    let dir = stage.path();
    let mut input = regular(src)?;
    let before = input.metadata()?;
    let mut out = NamedTempFile::new_in(dir)?;
    let size = io::copy(&mut input, &mut out)?;
    let after = input.metadata()?;
    ensure!(
        size == before.len()
            && size == after.len()
            && before.modified().ok() == after.modified().ok(),
        "PDF changed during import. Retry once it is stable"
    );
    let path = dir.join("source.pdf");
    install(stage, out, &path)?;
    let hash = crate::export::file_digest(&path)?;
    Ok((size, hash))
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Event {
    Apply { changes: Vec<Change> },
    Undo,
    Redo,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct History {
    base_blake3: String,
    events: Vec<Event>,
    #[serde(
        default,
        deserialize_with = "read_checksum",
        skip_serializing_if = "Option::is_none"
    )]
    history_blake3: Option<String>,
}

// Only absence denotes a legacy journal. An explicit null is corruption.
fn read_checksum<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Option<String>, D::Error> {
    String::deserialize(input).map(Some)
}

impl History {
    fn checksum(&self) -> Result<String> {
        let mut hash = blake3::Hasher::new();
        serde_json::to_writer(&mut hash, &(&self.base_blake3, &self.events))?;
        Ok(hash.finalize().to_hex().to_string())
    }

    fn sealed_bytes(&mut self) -> Result<Vec<u8>> {
        self.history_blake3 = Some(self.checksum()?);
        Ok(serde_json::to_vec(self)?)
    }

    fn changes(&self, active: Vec<usize>) -> impl Iterator<Item = &Change> {
        active.into_iter().flat_map(|id| match &self.events[id] {
            Event::Apply { changes } => changes.iter(),
            _ => unreachable!(),
        })
    }

    fn active(&self) -> Result<(Vec<usize>, Vec<usize>)> {
        self.walk(|_, _| Ok(()))
    }

    fn walk<'a>(
        &'a self,
        mut visit: impl FnMut(&[usize], &'a [Change]) -> Result<()>,
    ) -> Result<(Vec<usize>, Vec<usize>)> {
        let (mut active, mut redo) = (vec![], vec![]);
        for (i, event) in self.events.iter().enumerate() {
            match event {
                Event::Apply { changes } => {
                    ensure!(
                        !changes.is_empty() && changes.len() <= librarian_core::studio::MAX_CHANGES,
                        "Invalid project revision"
                    );
                    active.push(i);
                    redo.clear();
                    visit(&active, changes)?;
                }
                Event::Undo => redo.push(active.pop().context("Nothing to undo")?),
                Event::Redo => active.push(redo.pop().context("Nothing to redo")?),
            }
        }
        Ok((active, redo))
    }
}

#[derive(Debug, Serialize, Clone)]
pub struct Revision {
    pub source_blake3: String,
    pub revision: String,
    pub legacy_history: bool,
    pub sequence: usize,
    pub can_undo: bool,
    pub can_redo: bool,
}

fn version(source: &str, history: &History, bytes: &[u8]) -> Result<Revision> {
    let (undo, redo) = history.active()?;
    Ok(Revision {
        source_blake3: source.into(),
        revision: blake3::hash(bytes).to_hex().to_string(),
        legacy_history: history.history_blake3.is_none(),
        sequence: history.events.len(),
        can_undo: !undo.is_empty(),
        can_redo: !redo.is_empty(),
    })
}

pub(super) fn initialize(stage: &TempDir, map: &SourceMap) -> Result<Revision> {
    initialize_with_events(stage, map, Vec::new())
}

fn initialize_with_events(
    stage: &TempDir,
    map: &SourceMap,
    events: Vec<Event>,
) -> Result<Revision> {
    let dir = stage.path();
    let (bytes, mut history) = encode_map(map, events)?;
    member(stage, &dir.join(MAP), &bytes)?;
    drop(bytes);
    let events = seal_history(&mut history)?;
    let revision = version(&map.source.blake3, &history, &events)?;
    member(stage, &dir.join(LOG), &events)?;
    member(
        stage,
        &dir.join("blocks.schema.json"),
        &serde_json::to_vec_pretty(&schemars::schema_for!(SourceMap))?,
    )?;
    member(
        stage,
        &dir.join("patch.schema.json"),
        &serde_json::to_vec_pretty(&schemars::schema_for!(Patch))?,
    )?;
    Ok(revision)
}

fn encode_map(map: &SourceMap, events: Vec<Event>) -> Result<(Vec<u8>, History)> {
    let bytes = serde_json::to_vec(map)?;
    ensure!(
        bytes.len() <= MAP_LIMIT,
        "The block map exceeds 512 MiB. Split the PDF into smaller volumes"
    );
    let history = History {
        base_blake3: blake3::hash(&bytes).to_hex().to_string(),
        events,
        history_blake3: None,
    };
    Ok((bytes, history))
}

fn seal_history(history: &mut History) -> Result<Vec<u8>> {
    let events = history.sealed_bytes()?;
    ensure!(
        events
            .len()
            .saturating_add(history.active()?.0.len().saturating_mul(32))
            <= HISTORY_LIMIT,
        "The sealed history leaves insufficient space for undo"
    );
    Ok(events)
}

pub(super) struct Branch {
    pub base: Project,
    pub protected: std::collections::BTreeSet<u32>,
    history: History,
    targets: blake3::Hash,
}

impl History {
    // Record each target's page in journal order, not just the set: swapping
    // two original IDs between protected pages must not redirect their edits.
    fn footprint(
        &self,
        map: &SourceMap,
    ) -> Result<(std::collections::BTreeSet<u32>, blake3::Hash)> {
        use std::collections::{BTreeSet, HashMap};
        let mut pages = BTreeSet::new();
        let mut targets = blake3::Hasher::new();
        let originals: HashMap<_, _> = map
            .blocks
            .iter()
            .map(|b| (b.element.id.as_str(), b.element.page))
            .collect();
        let mut created: HashMap<&str, (usize, usize, u32)> = HashMap::new();
        self.walk(|active, changes| {
            // A definition lives exactly while its creating Apply occupies
            // this stack slot. Reuse requires a new Apply, which cuts off redo.
            let depth = active.len() - 1;
            for change in changes {
                let resolve = |id: &str| {
                    originals.get(id).copied().or_else(|| {
                        let &(slot, event, page) = created.get(id)?;
                        (active.get(slot) == Some(&event)).then_some(page)
                    })
                };
                let id = change.id();
                let (page, definition) = match change {
                    Change::InsertText { page, .. }
                    | Change::InsertImage { page, .. }
                    | Change::InsertCrop { page, .. } => (*page, Some(id)),
                    Change::Split { new_id, .. } => (
                        resolve(id).context("Unknown split target")?,
                        Some(new_id.as_str()),
                    ),
                    Change::Join { next: anchor, .. }
                    | Change::Reorder {
                        after: Some(anchor),
                        ..
                    } => {
                        let page = resolve(id).context("Unknown history target")?;
                        ensure!(
                            resolve(anchor) == Some(page),
                            "Missing or cross-page history link for {id}"
                        );
                        (page, None)
                    }
                    Change::Text { .. }
                    | Change::Cell { .. }
                    | Change::RestoreCell { .. }
                    | Change::Place { .. }
                    | Change::Crop { .. }
                    | Change::ReplaceImage { .. }
                    | Change::Alt { .. }
                    | Change::Structure { .. }
                    | Change::Reorder { after: None, .. }
                    | Change::Remove { .. } => (
                        resolve(id).with_context(|| format!("Unknown history target {id}"))?,
                        None,
                    ),
                };
                ensure!(
                    page != 0 && page as usize <= map.input.pages.len(),
                    "Invalid history page {page}"
                );
                if let Some(key) = definition {
                    ensure!(resolve(key).is_none(), "History ID {key} is already in use");
                    created.insert(key, (depth, active[depth], page));
                }
                pages.insert(page);
                targets.update(&page.to_le_bytes());
            }
            Ok(())
        })?;
        // Picture/caption pairs are page-local. Do not let a reread leave
        // either end of a protected link pointing into a regenerated page.
        for block in &map.blocks {
            if let Some(id) = block.caption_id.as_deref() {
                let page = block.element.page;
                let linked = originals.get(id).copied();
                if pages.contains(&page)
                    || linked.is_some_and(|p| pages.contains(&p))
                    || created.contains_key(id)
                {
                    ensure!(
                        linked == Some(page),
                        "Missing or cross-page caption link {id}"
                    );
                }
            }
        }
        Ok((pages, targets.finalize()))
    }
}

impl Branch {
    pub(super) fn capture(parent: &Project) -> Result<Self> {
        check_dir(&parent.dir)?;
        let (mut base, history) = Project::load(&parent.dir, regular(&parent.dir.join(MAP))?)?;
        ensure!(
            base.version.source_blake3 == parent.version.source_blake3
                && base.version.revision == parent.version.revision,
            "The project changed. Reopen it before rereading"
        );
        let (protected, targets) = history.footprint(&base.map)?;
        // Reread writes a new raw transcript from the base, even if an edit
        // removed the affected block. Check both views before doing any OCR.
        parent.check_readings()?;
        base.screen_readings();
        base.check_readings()?;
        Ok(Self {
            base,
            protected,
            history,
            targets,
        })
    }

    pub(super) fn initialize(self, parent: &Project, stage: &TempDir) -> Result<Revision> {
        let staged = stage.path();
        let Self {
            base,
            protected,
            history,
            targets,
        } = self;
        let map = &base.map;
        ensure!(
            parent.dir == base.dir
                && parent.version.revision == base.version.revision
                && parent.version.source_blake3 == base.version.source_blake3
                && map.source.blake3 == base.version.source_blake3
                && map.input.format == parent.map.input.format
                && map.input.pages.len() == parent.map.input.pages.len(),
            "Reread requires the captured project and source PDF"
        );
        check_dir(staged)?;
        check_dir(&parent.dir)?;
        let assets = staged.join("assets");
        fs::create_dir(&assets)?;
        let mut copied = std::collections::HashSet::new();
        for event in &history.events {
            if let Event::Apply { changes } = event {
                for hash in changes.iter().filter_map(Change::asset) {
                    if copied.insert(hash) {
                        let bytes = parent
                            .asset_bytes(hash)
                            .with_context(|| format!("Cannot retain image {hash}"))?;
                        member(stage, &assets.join(format!("{hash}.png")), &bytes)?;
                    }
                }
            }
        }
        let revision = initialize_with_events(stage, map, history.events)?;
        drop(base);
        let (mut child, journal) = Project::load(staged, regular(&staged.join(MAP))?)?;
        ensure!(
            child.version.revision == revision.revision
                && journal.footprint(&child.map)? == (protected, targets),
            "Rereading would redirect saved edits. The new project was not published"
        );
        // Continue from the current state in redo order, not from the base
        // for every prefix. The stored cursor and unedited map stay intact.
        let (active, mut redo) = journal.active()?;
        if !active.is_empty() {
            child.map.blocks = child.replayed_blocks(&journal, active)?;
        }
        if !redo.is_empty() {
            redo.reverse();
            child.replayed_blocks(&journal, redo)?;
        }
        Ok(revision)
    }
}

// A combined reread and clean must publish against the original project
// as well as its derived copy. Only the snapshot identities must stay in memory.
pub struct CleanParent {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    location: Option<journal::Location>,
    dir: PathBuf,
    base_blake3: String,
    pub(super) version: Revision,
}

fn lock_snapshot<'a>(
    dir: &'a Path,
    version: &Revision,
    base_blake3: &str,
    exclusive: bool,
) -> Result<LockedProject<'a>> {
    let mut locked = lock_project(dir, exclusive)?;
    let bytes = bounded(locked.history.try_clone()?, HISTORY_LIMIT)?;
    ensure!(
        blake3::hash(&bytes).to_hex().as_str() == version.revision,
        super::ProjectError::Stale
    );
    ensure!(
        crate::export::stream_digest(&mut locked.anchor)? == base_blake3,
        "The original block map changed. Open an intact copy"
    );
    ensure!(
        crate::export::stream_digest(&mut regular(&dir.join("source.pdf"))?)?
            == version.source_blake3,
        "The source changed. Open an intact copy"
    );
    // Bookmark and inspection writers start after the potentially long PDF read.
    locked.check()?;
    Ok(locked)
}

impl CleanParent {
    /// Verification has already authenticated the source and map. Check
    /// the two mutable records together after the edition assets are read.
    /// This short read lock must not replace snapshot_lock for publication.
    pub(super) fn verification_status(
        &self,
        expected_marks: Option<super::review::PublishedMarks>,
    ) -> Result<Option<bool>> {
        let locked = lock_project(&self.dir, false)?;
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if let Some(place) = &self.location {
            place.require(&locked.root, &locked.anchor)?;
        }
        ensure!(
            locked.stamp(LOG, HISTORY_LIMIT as u64)?.as_deref()
                == Some(self.version.revision.as_str()),
            super::ProjectError::Stale
        );
        let current = expected_marks
            .map(|expected| expected.current(&self.dir, &self.version.source_blake3))
            .transpose()?;
        locked.check()?;
        Ok(current)
    }

    pub(super) fn lock(&self, marks: &str) -> Result<File> {
        let locked = lock_snapshot(&self.dir, &self.version, &self.base_blake3, false)?;
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if let Some(place) = &self.location {
            place.require(&locked.root, &locked.anchor)?;
        }
        super::review::check_locked(&locked, marks)?;
        Ok(locked.anchor)
    }
}

impl Project {
    pub fn into_clean_parent(self) -> CleanParent {
        CleanParent {
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            location: self.location,
            dir: self.dir,
            base_blake3: self.base_blake3,
            version: self.version,
        }
    }
}

struct SourceBox {
    page: u32,
    id: String,
    bbox: librarian_core::layout::Rect,
}

#[derive(Default, Serialize)]
struct HistoryTargets {
    undo: Option<HistoryTarget>,
    redo: Option<HistoryTarget>,
}

#[derive(Serialize)]
struct HistoryTarget {
    op: &'static str,
    count: usize,
    page: Option<u32>,
    row: Option<u32>,
    col: Option<u32>,
}

impl History {
    fn target(&self, index: Option<&usize>, map: &SourceMap) -> Option<HistoryTarget> {
        let Event::Apply { changes } = self.events.get(*index?)? else {
            return None;
        };
        let first = changes.first()?;
        let op = match first {
            Change::Text { .. } => "text",
            Change::Cell { .. } => "cell",
            Change::RestoreCell { .. } => "restore_cell",
            Change::Place { .. } => "place",
            Change::Crop { .. } => "crop",
            Change::ReplaceImage { .. } => "replace_image",
            Change::Alt { .. } => "alt",
            Change::Structure { .. } => "structure",
            Change::Reorder { .. } => "reorder",
            Change::Remove { .. } => "remove",
            Change::Split { .. } => "split",
            Change::Join { .. } => "join",
            Change::InsertText { .. } => "insert_text",
            Change::InsertImage { .. } => "insert_image",
            Change::InsertCrop { .. } => "insert_crop",
        };
        let page = match first {
            Change::InsertText { page, .. }
            | Change::InsertImage { page, .. }
            | Change::InsertCrop { page, .. } => Some(*page),
            // Include removed blocks. A split targets the original, not its new half.
            _ => map
                .blocks
                .iter()
                .find(|b| b.element.id == first.id())
                .map(|b| b.element.page),
        }
        .filter(|&n| n != 0 && n as usize <= map.input.pages.len());
        let (row, col) = match first {
            Change::Cell { row, col, .. } | Change::RestoreCell { row, col, .. } => {
                (Some(*row), Some(*col))
            }
            _ => (None, None),
        };
        Some(HistoryTarget {
            op,
            count: changes.len(),
            page,
            row,
            col,
        })
    }
}

pub struct Project {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    location: Option<journal::Location>,
    history_targets: HistoryTargets,
    base_blake3: String,
    // None while map.blocks itself is the validated, page-sorted original.
    source_boxes: Option<Vec<SourceBox>>,
    pub(super) parallel_audit: bool,
    pub(super) parallel_images: bool,
    pub(super) native_ink: std::sync::OnceLock<blake3::Hash>,
    pub(super) layer_audit: std::sync::OnceLock<(blake3::Hash, super::LayerAudit)>,
    pub(super) dir: PathBuf,
    pub map: SourceMap,
    pub version: Revision,
}

pub(super) fn check_readings(map: &SourceMap) -> Result<()> {
    visit_readings(map, |_, _, _| {})
}

pub(super) fn visit_readings(
    map: &SourceMap,
    mut visit: impl FnMut(u32, u32, &librarian_core::layout::Word),
) -> Result<()> {
    use librarian_core::{
        layout::{Exclusion, Origin},
        studio::Layer,
    };
    // Active text and displaced OCR can both own a measurement. A finding
    // must refer to the actual positive slots, even after a block was edited.
    // Older captures can have no findings or no measurements at all.
    let mut ink_pages = std::collections::HashSet::new();
    for finding in &map.findings {
        if finding.reason != librarian_core::studio::Reason::ContrastingInk {
            continue;
        }
        let page = finding
            .page
            .checked_sub(1)
            .and_then(|i| map.input.pages.get(i as usize))
            .filter(|p| p.number == finding.page)
            .context("Missing page for a contrasting ink finding")?;
        // The producer emits at most one page-wide inventory. Check its
        // completeness even if a truncated list has a matching count.
        let mut ink = std::collections::HashSet::new();
        ensure!(
            ink_pages.insert(page.number)
                && finding.block.is_none()
                && finding.count > 0
                && finding.count == finding.words.len()
                && finding.count
                    == page
                        .words
                        .iter()
                        .filter(|w| w.contrasting_ink == Some(true))
                        .count()
                && finding.words.iter().all(|&slot| {
                    page.words
                        .get(slot as usize)
                        .is_some_and(|w| w.contrasting_ink == Some(true))
                        && ink.insert(slot)
                }),
            "Contrasting ink finding disagrees with measured words on page {}",
            page.number
        );
    }
    // Validate the link even when the duplicate is private or the user
    // removed the visible block. Both original slots must still exist.
    for page in &map.input.pages {
        for word in &page.words {
            if let Some(Exclusion::Coincident(keep)) = word.excluded
                && (word.origin != Origin::Native
                    || word.hidden
                    || !page.words.get(keep as usize).is_some_and(|kept| {
                        kept.origin == Origin::Native && kept.excluded.is_none() && !kept.hidden
                    }))
            {
                return Err(super::ProjectError::UnsupportedReading(page.number).into());
            }
        }
    }
    for block in &map.blocks {
        if block.removed || matches!(block.layer, Layer::Evidence | Layer::Background) {
            continue;
        }
        let e = &block.element;
        let page = map
            .input
            .pages
            .get(e.page.wrapping_sub(1) as usize)
            .context("Invalid reading page")?;
        let references = e
            .words
            .iter()
            .chain(block.marker.iter())
            .chain(e.cells.iter().flat_map(|cell| &cell.words));
        for &slot in references {
            let word = page
                .words
                .get(slot as usize)
                .filter(|w| !w.lacks_visible_support() && !w.repeated_paint())
                .ok_or(super::ProjectError::UnsupportedReading(e.page))?;
            visit(e.page, slot, word);
        }
    }
    Ok(())
}

pub(super) fn validate_pixel_page(
    p: &librarian_core::layout::PageInput,
    coverage: &librarian_core::studio::Coverage,
    fonts: usize,
) -> Result<()> {
    use librarian_core::{
        layout::{Exclusion, Origin, RasterStatus, Rect},
        studio::PageKind,
    };
    let sheet = Rect::new(0., 0., p.width, p.height);
    ensure!(
        p.images.as_slice() == [sheet]
            && p.overlays.is_some()
            && p.pdf_to_view
                .is_some_and(|m| m.into_iter().all(f32::is_finite))
            && p.text_chars == 0
            && p.bad_chars == 0
            && p.links.is_empty()
            && p.fills.is_empty()
            && p.drawings.is_empty(),
        "Invalid scan input on page {}",
        p.number
    );
    // Coverage skips excluded slots; inspect the entire sealed word array.
    let mut local = 0;
    for (slot, w) in p.words.iter().enumerate() {
        ensure!(
            w.origin == Origin::Ocr
                && !w.hidden
                && (w.font as usize) < fonts
                && match w.excluded {
                    None | Some(Exclusion::UnanchoredOcr) => true,
                    Some(Exclusion::OcrConflict(target)) =>
                        (target as usize) < slot && p.words[target as usize].excluded.is_none(),
                    _ => false,
                },
            "Invalid scan word {slot} on page {}",
            p.number
        );
        local += usize::from(w.excluded.is_none());
    }
    // Only the initial sheet contributes grid rules and readable words.
    // Focused rereads append observations, including NativeCovered for agreement.
    let (status, kind) = if local == 0 {
        (RasterStatus::NoText, PageKind::ImageOnly)
    } else {
        (RasterStatus::Recognized, PageKind::LocalOcr)
    };
    ensure!(
        p.raster_regions.first().is_some_and(|r| r.bbox == sheet
            && r.status == status
            && r.ruled != p.rules.is_empty())
            && p.raster_regions.iter().all(|r| {
                let b = r.bbox;
                r.asset.is_none()
                    && r.status != RasterStatus::Unread
                    && b.finite()
                    && b.w > 0.
                    && b.h > 0.
                    && b.x >= 0.
                    && b.y >= 0.
                    && b.right() <= p.width + 0.01
                    && b.bottom() <= p.height + 0.01
            }),
        "Invalid scan observation on page {}",
        p.number
    );
    ensure!(
        coverage.page == p.number
            && coverage.kind == kind
            && coverage.native == 0
            && coverage.embedded == 0
            && coverage.local == local
            && coverage.excluded == p.words.len() - local
            && coverage.images == 1
            && coverage.unexamined_regions == 0,
        "Invalid scan coverage on page {}",
        p.number
    );
    Ok(())
}

pub(super) fn validate(map: &SourceMap) -> Result<()> {
    use std::collections::HashSet;
    let mut ids = HashSet::new();
    ensure!(
        digest(&map.source.blake3)
            && !map.input.pages.is_empty()
            && map.input.pages.len() == map.coverage.len(),
        "Invalid source or page map"
    );
    ensure!(
        map.page_readers
            .iter()
            .all(|p| (1..=map.input.pages.len()).contains(&(p.page as usize))
                && (p.languages.is_none()
                    || p.reader == librarian_core::studio::OpticalReader::Tesseract))
            && map
                .page_readers
                .windows(2)
                .all(|pair| pair[0].page < pair[1].page),
        "Invalid optical reader page list"
    );
    let pixels = map.input.format == "pdf-pixels";
    if pixels {
        let fonts = &map.input.fonts;
        ensure!(
            map.input.outline.is_empty()
                && !fonts.is_empty()
                && fonts
                    .iter()
                    .all(|f| f.name == "ocr" && !f.bold && !f.italic && !f.mono),
            "Invalid scan outline or fonts"
        );
    }
    for (i, p) in map.input.pages.iter().enumerate() {
        if pixels {
            validate_pixel_page(p, &map.coverage[i], map.input.fonts.len())?;
        }
        ensure!(
            p.number as usize == i + 1
                && p.width > 0.
                && p.height > 0.
                && p.width.is_finite()
                && p.height.is_finite(),
            "Invalid page geometry"
        );
        ensure!(
            p.words
                .iter()
                .all(|w| w.valid_native_measurements(p.width, p.height)
                    && w.valid_digit_source(&p.words)),
            "Invalid native word measurements"
        );
        ensure!(
            p.raster_regions
                .iter()
                .all(|r| r.rejected_strips.as_ref().is_none_or(|boxes| {
                    r.status != librarian_core::layout::RasterStatus::Unread
                        && r.bbox.finite()
                        && boxes.iter().all(|b| {
                            b.finite()
                                && b.w > 0.
                                && b.h > 0.
                                && b.x >= r.bbox.x.max(0.)
                                && b.y >= r.bbox.y.max(0.)
                                && b.right() <= r.bbox.right().min(p.width) + 0.01
                                && b.bottom() <= r.bbox.bottom().min(p.height) + 0.01
                        })
                }))
                && p.recovery_rejected_strips.iter().flatten().all(|b| {
                    b.finite()
                        && b.w > 0.
                        && b.h > 0.
                        && b.x >= 0.
                        && b.y >= 0.
                        && b.right() <= p.width + 0.01
                        && b.bottom() <= p.height + 0.01
                }),
            "Invalid rejected OCR strip on page {}",
            p.number
        );
        ensure!(
            p.overlays
                .as_ref()
                .map(librarian_core::studio::OverlayCounts::from)
                == map.coverage[i].overlays,
            "Inconsistent overlay counts on page {}",
            p.number
        );
        if let Some(s) = &p.overlays {
            ensure!(
                s.items.len() <= librarian_core::layout::MAX_OVERLAY_ITEMS
                    && s.items.windows(2).all(|w| w[0].index < w[1].index)
                    && s.items.iter().all(|a| a.index
                        < librarian_core::layout::MAX_ANNOTATION_SLOTS as u32
                        && a.bbox.map_or(a.hidden || !s.complete, |r| r.finite()
                            && r.w > 0.
                            && r.h > 0.
                            && r.x >= 0.
                            && r.y >= 0.
                            && r.right() <= p.width + 0.01
                            && r.bottom() <= p.height + 0.01)),
                "Invalid overlay map on page {}",
                p.number
            );
        }
        ensure!(
            p.covered_text.len() <= 96
                && p.covered_text.windows(2).all(|r| r[0].object < r[1].object)
                && p.covered_text.iter().all(|r| {
                    (!r.slots.is_empty() || p.overlays.as_ref().is_some_and(|v| !v.complete))
                        && r.slots.windows(2).all(|w| w[0] < w[1])
                        && r.slots.iter().all(|&i| {
                            p.words.get(i as usize).is_some_and(|w| {
                                w.origin == librarian_core::layout::Origin::Native
                                    && w.excluded
                                        == Some(librarian_core::layout::Exclusion::Covered)
                            })
                        })
                }),
            "Invalid covered text evidence on page {}",
            p.number
        );
        // The slot, letter and reader travel together. Reopening a project
        // must not require installing the original machine's OCR engine.
        ensure!(
            p.index_letters.windows(2).all(|a| a[0].slot < a[1].slot)
                && p.index_letters.iter().all(|a| {
                    let Some(w) = p.words.get(a.slot as usize) else {
                        return false;
                    };
                    let Some(next) = p.words.get(a.before as usize) else {
                        return false;
                    };
                    a.before < a.slot
                        && a.optical.is_ascii_alphabetic()
                        && w.origin == librarian_core::layout::Origin::Ocr
                        && w.text.len() == 1
                        && w.text.as_bytes()[0] == a.optical.to_ascii_uppercase() as u8
                        && (0.5..=1.).contains(&w.confidence)
                        && next
                            .text
                            .trim_start()
                            .chars()
                            .next()
                            .is_some_and(|c| c.eq_ignore_ascii_case(&a.optical))
                        && match a.reader.as_str() {
                            "tesseract" => a.reader_id.is_none(),
                            "vision" | "vision_fast" | "vision_detect" | "paddle" => {
                                a.reader_id.as_deref().is_some_and(digest)
                            }
                            _ => false,
                        }
                }),
            "Invalid index letter evidence on page {}",
            p.number
        );
        ensure!(
            p.list_markers.iter().all(|m| {
                let b = m.bbox;
                p.markers_checked
                    && (m.first as usize) < p.words.len()
                    && (m.body as usize) < p.words.len()
                    && b.finite()
                    && b.x >= 0.
                    && b.y >= 0.
                    && b.w > 0.
                    && b.h > 0.
                    && b.right() <= p.width + 0.01
                    && b.bottom() <= p.height + 0.01
            }),
            "Invalid list marker on page {}",
            p.number
        );
    }
    librarian_core::layout::Element::check_legend_sources(map.blocks.iter().map(|b| &b.element))
        .map_err(|msg| anyhow::anyhow!(msg))?;
    let mut last = 0;
    for (n, b) in map.blocks.iter().enumerate() {
        let e = &b.element;
        let page = map
            .input
            .pages
            .get(e.page.wrapping_sub(1) as usize)
            .context("Invalid page reference")?;
        ensure!(
            e.page >= last
                && n == e.order as usize
                && ids.insert(&e.id)
                && !e.id.is_empty()
                && e.id.len() <= 128
                && e.id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')),
            "Invalid block identity or sequence"
        );
        ensure!(
            e.image_asset.is_none()
                && e.bbox.finite()
                && e.words
                    .iter()
                    .chain(e.cells.iter().flat_map(|c| c.words.iter()))
                    .all(|&id| (id as usize) < page.words.len()),
            "Invalid source reference"
        );
        ensure!(
            u64::from(e.rows) * u64::from(e.cols) <= 1_000_000
                && e.cells.iter().all(|c| c.rowspan > 0
                    && c.colspan > 0
                    && c.row.checked_add(c.rowspan).is_some_and(|n| n <= e.rows)
                    && c.col.checked_add(c.colspan).is_some_and(|n| n <= e.cols)),
            "Invalid or unsupported table dimensions"
        );
        last = e.page;
    }
    Ok(())
}

impl Project {
    fn load(dir: &Path, file: File) -> Result<(Self, History)> {
        Self::load_files(dir, file, regular(&dir.join(LOG))?)
    }

    fn load_files(dir: &Path, file: File, log: File) -> Result<(Self, History)> {
        check_project_root(dir)?;
        let bytes = bounded(log, HISTORY_LIMIT)?;
        let history: History =
            serde_json::from_slice(&bytes).context("Cannot decode the project history")?;
        if let Some(expected) = history.history_blake3.as_deref() {
            ensure!(
                history.checksum()? == expected,
                "Project history checksum mismatch. Open an intact copy of the project"
            );
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        let location = journal::Location::bind(dir, &file)?;
        let base = bounded(file, MAP_LIMIT)?;
        ensure!(
            blake3::hash(&base).to_hex().as_str() == history.base_blake3,
            "The original block map changed. Open an intact copy of the project"
        );
        let (project, history) = Self::from_encoded(dir, base, history, &bytes)?;
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        let project = Self {
            location: Some(location),
            ..project
        };
        Ok((project, history))
    }

    /// Keep the same map round trip and source verification as a reopened import.
    pub(super) fn staged(
        stage: &TempDir,
        map: SourceMap,
        check: impl Fn() -> Result<()>,
    ) -> Result<Self> {
        let dir = stage.path();
        check_dir(dir)?;
        let (base, mut history) = encode_map(&map, Vec::new())?;
        check()?;
        check_readings(&map)?;
        drop(map);
        check()?;
        let bytes = seal_history(&mut history)?;
        let (mut project, _) = Self::from_encoded(dir, base, history, &bytes)?;
        project.screen_readings();
        Ok(project)
    }

    fn from_encoded(
        dir: &Path,
        base: Vec<u8>,
        history: History,
        bytes: &[u8],
    ) -> Result<(Self, History)> {
        let map: SourceMap =
            serde_json::from_slice(&base).context("Cannot decode the block map")?;
        drop(base);
        validate(&map)?;
        let mut original = regular(&dir.join("source.pdf"))?;
        ensure!(
            original.metadata()?.len() == map.source.bytes
                && crate::export::stream_digest(&mut original)? == map.source.blake3,
            "The PDF no longer matches the project. Restore the original copy"
        );
        let version = version(&map.source.blake3, &history, bytes)?;
        Ok((
            Self {
                dir: dir.to_owned(),
                #[cfg(any(target_os = "macos", target_os = "linux"))]
                location: None,
                map,
                version,
                base_blake3: history.base_blake3.clone(),
                history_targets: HistoryTargets::default(),
                source_boxes: None,
                parallel_audit: false,
                parallel_images: false,
                native_ink: std::sync::OnceLock::new(),
                layer_audit: std::sync::OnceLock::new(),
            },
            history,
        ))
    }

    /// An optional host continuity check for a particular open directory and
    /// map. This is neither authorization nor an identity for archived copies.
    pub fn session_binding(&self) -> Result<Option<String>> {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if let Some(held) = &self.location {
            use std::os::unix::fs::MetadataExt;
            let mut tag = blake3::Hasher::new();
            tag.update(b"librarian.studio.location.v1");
            for file in [&held.root, &held.map] {
                let meta = file.metadata()?;
                tag.update(&meta.dev().to_le_bytes());
                tag.update(&meta.ino().to_le_bytes());
            }
            return Ok(Some(tag.finalize().to_hex().to_string()));
        }
        Ok(None)
    }

    fn load_snapshot(dir: &Path) -> Result<(Self, History)> {
        check_project_root(dir)?;
        Self::load(dir, regular(&dir.join(MAP))?)
    }

    pub fn open(dir: &Path) -> Result<Self> {
        let (mut project, history) = Self::load_snapshot(dir)?;
        project.map.supplement_numeric_findings();
        project.replay(&history)?;
        project.screen_readings();
        Ok(project)
    }

    /// Integrity checks on a historic edition replay its original inputs. This
    /// view is never used for a new reading, a model request or publication.
    pub(super) fn open_archive(dir: &Path) -> Result<Self> {
        let (mut project, history) = Self::load_snapshot(dir)?;
        project.replay(&history)?;
        Ok(project)
    }

    // Always replay against the original word slots first. This working
    // projection is never written back to the sealed base or its journal.
    fn screen_readings(&mut self) {
        for page in &mut self.map.input.pages {
            page.screen_invisible();
        }
    }

    /// Do not try to remove individual strings from an edited paragraph.
    /// A mixed block may no longer match its source text. The private page
    /// inspector and history remain available for recovery.
    pub fn check_readings(&self) -> Result<()> {
        check_readings(&self.map)
    }

    /// Text-free targets for this projection, independent of later journal writes.
    pub fn history_targets(&self) -> impl Serialize + '_ {
        &self.history_targets
    }

    fn replay(&mut self, history: &History) -> Result<()> {
        let (active, redo) = history.active()?;
        let undo = active.last().copied();
        if !active.is_empty() {
            self.install_blocks(self.replayed_blocks(history, active)?);
        }
        self.history_targets = HistoryTargets {
            undo: history.target(undo.as_ref(), &self.map),
            redo: history.target(redo.last(), &self.map),
        };
        Ok(())
    }

    fn install_blocks(&mut self, blocks: Vec<Block>) {
        // Replay and a new edit can both install blocks during one commit.
        // Move IDs out of the original only once, never out of a replay.
        if self.source_boxes.is_none() {
            let mut boxes = Vec::with_capacity(self.map.blocks.len());
            for b in self.map.blocks.drain(..) {
                boxes.push(SourceBox {
                    page: b.element.page,
                    id: b.element.id,
                    bbox: b.element.bbox,
                });
            }
            self.source_boxes = Some(boxes);
        }
        self.map.blocks = blocks;
    }

    pub(super) fn page_source_boxes<'a>(
        &'a self,
        n: u32,
        blocks: &[&'a Block],
    ) -> std::collections::BTreeMap<&'a str, &'a librarian_core::layout::Rect> {
        if let Some(boxes) = &self.source_boxes {
            let start = boxes.partition_point(|b| b.page < n);
            boxes[start..]
                .iter()
                .take_while(|b| b.page == n)
                .map(|b| (b.id.as_str(), &b.bbox))
                .collect()
        } else {
            blocks
                .iter()
                .map(|&b| (b.element.id.as_str(), &b.element.bbox))
                .collect()
        }
    }

    fn replayed_blocks(&self, history: &History, active: Vec<usize>) -> Result<Vec<Block>> {
        Ok(self.map.replayed(history.changes(active))?)
    }

    /// A damaged replacement must not prevent inspecting or undoing the edit.
    pub fn base_digest(&self) -> &str {
        &self.base_blake3
    }
    pub fn damaged_images(&self) -> Vec<&str> {
        self.map
            .blocks
            .iter()
            .filter(|b| {
                !b.removed
                    && b.element
                        .image_asset
                        .as_ref()
                        .is_some_and(|hash| self.asset_bytes(hash).is_err())
            })
            .map(|b| b.element.id.as_str())
            .collect()
    }

    /// Verify the exact immutable snapshot under the same lock used by
    /// edits. Reading through the locked handle also works on Windows.
    pub(super) fn with_current<T>(
        &self,
        exclusive: bool,
        run: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let _locked = self.snapshot_lock(exclusive)?;
        run()
    }

    /// First saved reading for a visible, flagged cell. No other cell or
    /// journal value is part of this preview. It does not authorize a write.
    pub fn reference_preview(
        &self,
        page: u32,
        block: &str,
        row: u32,
        col: u32,
    ) -> Result<(&str, &[librarian_core::layout::Span])> {
        use librarian_core::studio::{Layer, ReferenceCheck};
        let mut tables = self.map.blocks.iter().filter(|b| b.element.id == block);
        let table = tables.next().context("Missing reference table")?;
        ensure!(
            tables.next().is_none()
                && table.element.page == page
                && table.layer == Layer::Content
                && !self.sensitive_pages().contains(&page)
                && matches!(self.map.table_reference_check(table),
                    Some(ReferenceCheck::Cells { cells }) if cells.contains(&[row, col])),
            "Select a visible reference requiring review"
        );
        let original = table
            .original_cell(row, col)
            .context("Unknown cell history")?;
        self.with_current(false, || Ok(original))
    }

    /// Point-in-time check before presenting private evidence. A bookmark
    /// update can leave the project revision unchanged. Verify both under
    /// the reader lock, without adopting a different directory or revision.
    pub fn confirm_review_state(&self, mark_revision: &str) -> Result<()> {
        self.with_current(false, || {
            super::review::ensure_current(&self.dir, mark_revision)
        })
    }

    fn snapshot_lock(&self, exclusive: bool) -> Result<LockedProject<'_>> {
        let locked = lock_snapshot(&self.dir, &self.version, &self.base_blake3, exclusive)?;
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if let Some(place) = &self.location {
            place.require(&locked.root, &locked.anchor)?;
        }
        Ok(locked)
    }

    pub(super) fn with_writer<T>(
        &self,
        run: impl FnOnce(LockedProject<'_>) -> Result<T>,
    ) -> Result<T> {
        run(self.snapshot_lock(true)?)
    }

    pub fn template(&self) -> Patch {
        Patch {
            schema: librarian_core::studio::PatchFormat::V1,
            source_blake3: self.version.source_blake3.clone(),
            revision: self.version.revision.clone(),
            mark_revision: None,
            changes: vec![],
        }
    }

    /// Return the projection checked under the write lock. It matches a fresh
    /// open of the published journal. A failed final sync returns no projection.
    fn commit(
        dir: &Path,
        opened: Option<&Self>,
        revision: &str,
        source: Option<&str>,
        marks: Option<&str>,
        event: Event,
    ) -> Result<Self> {
        let locked = lock_project(dir, true)?;
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if let Some(place) = opened.and_then(|p| p.location.as_ref()) {
            place.require(&locked.root, &locked.anchor)?;
        }
        let (mut project, mut history) =
            Self::load_files(dir, locked.anchor.try_clone()?, locked.history.try_clone()?)?;
        project.map.supplement_numeric_findings();
        ensure!(
            source.is_none_or(|s| s == project.map.source.blake3),
            "This patch belongs to another source PDF"
        );
        ensure!(
            revision == project.version.revision
                && opened.is_none_or(
                    |p| p.version.revision == revision && p.base_blake3 == project.base_blake3
                ),
            super::ProjectError::Stale
        );
        if let Some(expected) = marks {
            ensure!(
                project.marks_for(&[])?.1 == expected,
                super::ProjectError::MarksChanged
            );
        }
        // A bookmark can be added after Undo without changing the edit
        // revision. Check the projection before Redo, and pin even an
        // empty bookmark file through publication of the journal.
        let mut redo_marks = None;
        if matches!(&event, Event::Redo) {
            let (active, redo) = history.active()?;
            let target = *redo.last().context("Nothing to redo")?;
            if let Event::Apply { changes } = &history.events[target]
                && changes
                    .iter()
                    .any(|c| matches!(c, Change::Text { edits: Some(_), .. }))
            {
                let (saved, stamp) =
                    super::review::saved_marks(dir, &project.version.source_blake3)?;
                if !saved.is_empty() {
                    let base = if active.is_empty() {
                        None
                    } else {
                        let current = project.replayed_blocks(&history, active)?;
                        Some(std::mem::replace(&mut project.map.blocks, current))
                    };
                    super::review::check_redo(&project.map, &saved, changes)?;
                    if let Some(blocks) = base {
                        project.map.blocks = blocks;
                    }
                }
                redo_marks = Some(stamp);
            }
        }
        let marks = marks.or(redo_marks.as_deref());
        // Check the exact numbers that a subsequent replay will decode.
        let event: Event = serde_json::from_slice(&serde_json::to_vec(&event)?)
            .context("This edit could not be encoded for the journal")?;
        let applying = matches!(&event, Event::Apply { .. });
        if let Event::Apply { changes } = &event {
            let active = history.active()?.0;
            let candidate = project.map.replay_with(history.changes(active), changes)?;
            project.check_assets(&candidate)?;
            project.install_blocks(candidate);
        }
        // Replay both states from the original map. A digest on another block
        // (or a removed block) must not excuse a newly broken reference.
        let mut retained = std::collections::HashMap::new();
        if matches!(&event, Event::Undo) {
            let active = history.active()?.0;
            ensure!(!active.is_empty(), "Nothing to undo");
            for b in project.replayed_blocks(&history, active)? {
                if !b.removed
                    && let Some(hash) = b.element.image_asset
                {
                    retained.insert(b.element.id, hash);
                }
            }
        }
        history.events.push(event);
        let bytes = history.sealed_bytes()?;
        // Reserve enough space for one Undo record per applied revision.
        let (active, redo) = history.active()?;
        ensure!(
            bytes.len().saturating_add(active.len().saturating_mul(32)) <= HISTORY_LIMIT,
            "History limit reached. The edit was not saved"
        );
        let next = version(&project.version.source_blake3, &history, &bytes)?;
        if applying {
            // The installed projection includes the new revision.
            project.history_targets = HistoryTargets {
                undo: history.target(active.last(), &project.map),
                redo: history.target(redo.last(), &project.map),
            };
        } else {
            project.replay(&history)?;
            project.check_assets_except(&project.map.blocks, &retained)?;
        }
        locked.publish(
            LOG,
            &bytes,
            revision,
            |lock| {
                if let Some(expected) = marks {
                    super::review::check_locked(lock, expected)?;
                }
                Ok(true)
            },
            super::ProjectError::Published(next.revision.clone()),
        )?;
        project.version = next;
        project.screen_readings();
        Ok(project)
    }

    pub fn apply(dir: &Path, patch: Patch) -> Result<Revision> {
        Ok(Self::apply_and_open(dir, patch)?.version)
    }

    pub fn undo(dir: &Path, revision: &str) -> Result<Revision> {
        Ok(Self::undo_and_open(dir, revision)?.version)
    }

    pub fn redo(dir: &Path, revision: &str) -> Result<Revision> {
        Ok(Self::redo_and_open(dir, revision)?.version)
    }

    /// Reload another writer's revision only if the opened project is still here.
    pub fn refresh(&self) -> Result<Self> {
        let fresh = Self::open(&self.dir)?;
        ensure!(
            fresh.base_blake3 == self.base_blake3,
            super::ProjectError::Moved
        );
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if let (Some(held), Some(now)) = (&self.location, &fresh.location) {
            held.require(&now.root, &now.map)?;
        }
        Ok(fresh)
    }

    /// Continue a resident session from the committed projection, under
    /// the same source, revision and directory binding as the displayed edit.
    pub fn save_patch(&self, patch: Patch) -> Result<Self> {
        Self::commit_patch(&self.dir, Some(self), patch)
    }
    pub fn undo_edit(&self) -> Result<Self> {
        Self::commit(
            &self.dir,
            Some(self),
            &self.version.revision,
            None,
            None,
            Event::Undo,
        )
    }
    pub fn redo_edit(&self) -> Result<Self> {
        Self::commit(
            &self.dir,
            Some(self),
            &self.version.revision,
            None,
            None,
            Event::Redo,
        )
    }

    pub fn apply_and_open(dir: &Path, patch: Patch) -> Result<Self> {
        Self::commit_patch(dir, None, patch)
    }
    fn commit_patch(dir: &Path, opened: Option<&Self>, patch: Patch) -> Result<Self> {
        Self::commit(
            dir,
            opened,
            &patch.revision,
            Some(&patch.source_blake3),
            patch.mark_revision.as_deref(),
            Event::Apply {
                changes: patch.changes,
            },
        )
    }

    pub fn undo_and_open(dir: &Path, revision: &str) -> Result<Self> {
        Self::commit(dir, None, revision, None, None, Event::Undo)
    }

    pub fn redo_and_open(dir: &Path, revision: &str) -> Result<Self> {
        Self::commit(dir, None, revision, None, None, Event::Redo)
    }

    pub(super) fn check_assets(&self, blocks: &[Block]) -> Result<()> {
        self.check_assets_except(blocks, &std::collections::HashMap::new())
    }

    fn check_assets_except(
        &self,
        blocks: &[Block],
        retained: &std::collections::HashMap<String, String>,
    ) -> Result<()> {
        let mut seen = std::collections::HashSet::new();
        for b in blocks.iter().filter(|b| !b.removed) {
            if let Some(asset) = b.element.image_asset.as_ref()
                && retained.get(&b.element.id) != Some(asset)
                && seen.insert(asset)
            {
                self.asset_bytes(asset)?;
            }
        }
        Ok(())
    }

    pub(super) fn publish_png(&self, bytes: &[u8]) -> Result<String> {
        ensure!(
            bytes.len() as u64 <= Self::IMAGE_LIMIT,
            "The decoded PNG exceeds 64 MiB"
        );
        ensure!(bytes.starts_with(PNG_SIGNATURE), "Invalid PNG signature");
        let hash = blake3::hash(bytes);
        self.with_writer(|locked| locked.write_png(&hash, bytes))?;
        Ok(hash.to_hex().to_string())
    }

    pub(super) fn asset_bytes(&self, hash: &str) -> Result<Vec<u8>> {
        ensure!(digest(hash), "Invalid image identifier");
        let assets = self.dir.join("assets");
        check_dir(&assets)?;
        let bytes = bounded(
            regular(&assets.join(format!("{hash}.png")))?,
            Self::IMAGE_LIMIT as usize,
        )?;
        ensure!(
            blake3::hash(&bytes).to_hex().as_str() == hash && bytes.starts_with(PNG_SIGNATURE),
            "Image does not match its saved digest"
        );
        Ok(bytes)
    }
}

// A different length proves a mismatch even for an oversized damaged asset.
// With equal lengths a failed read must never authorize replacement.
fn png_matches(file: File, bytes: &[u8]) -> Result<bool> {
    Ok(file.metadata()?.len() == bytes.len() as u64
        && bounded(file, Project::IMAGE_LIMIT as usize)? == bytes)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
impl LockedProject<'_> {
    fn write_png(&self, hash: &blake3::Hash, bytes: &[u8]) -> Result<()> {
        let dir = self.dir.join("assets");
        let check = || {
            self.check()?;
            check_dir(&dir)
        };
        check()?;
        let path = dir.join(format!("{hash}.png"));
        match path.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => write(&path, bytes)?,
            Err(e) => return Err(e.into()),
            Ok(_) => {
                let identical = png_matches(regular(&path)?, bytes)?;
                check()?;
                if identical {
                    return Ok(());
                }
                let mut temp = NamedTempFile::new_in(&dir)?;
                temp.write_all(bytes)?;
                temp.as_file().sync_all()?;
                check()?;
                ensure!(
                    path.symlink_metadata()?.is_file(),
                    "Image destination is no longer a regular file"
                );
                temp.persist(&path)?;
            }
        }
        (|| -> Result<()> {
            sync_dir(&dir)?;
            check_dir(&dir)?;
            ensure!(
                png_matches(regular(&path)?, bytes)?,
                "Image does not match its saved digest"
            );
            check()
        })()
        .context(super::ProjectError::ImagePublished(*hash))
    }
}
