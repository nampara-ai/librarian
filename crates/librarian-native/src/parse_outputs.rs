use crate::{export, parse, publish_synced};
use anyhow::{Context, Result, ensure};
use fs2::FileExt;
use std::{
    collections::BTreeSet,
    fs::{self, File, Metadata},
    io,
    path::{Component, Path, PathBuf},
};
use tempfile::{NamedTempFile, TempPath};

const PREFIX: &str = ".librarian-parse-";
const LOCK: &str = "lock";

pub struct Outputs {
    folder: PathBuf,
    staging: PathBuf,
    lock: Option<Held>,
}

pub struct Artifact {
    pub path: PathBuf,
    pub target: PathBuf,
    pub digest: String,
    // Only a previous, explicitly degraded result is eligible for automatic upgrade.
    pub prior: Option<String>,
}

pub struct Staged {
    pub source: PathBuf,
    pub source_digest: String,
    // Pictures and attachments. They are installed before the pair that names them.
    pub beside: Vec<Artifact>,
    pub layout: Artifact,
    pub markdown: Artifact,
    pub replace: bool,
}

fn same_layout(old: &[u8], new: &[u8]) -> bool {
    let without_timing = |bytes: &[u8]| -> Option<serde_json::Value> {
        let mut body: serde_json::Value = serde_json::from_slice(bytes).ok()?;
        body.get_mut("summary")?
            .as_object_mut()?
            .remove("timing_ms")?;
        Some(body)
    };
    let old = without_timing(old);
    old.is_some() && old == without_timing(new)
}

pub fn create(path: &Path) -> io::Result<File> {
    if let Some(folder) = path.parent()
        && !folder.as_os_str().is_empty()
        && !inspect(folder)?.is_some_and(|m| m.is_dir())
    {
        return Err(io::Error::new(
            io::ErrorKind::NotADirectory,
            "Invalid staging folder",
        ));
    }
    let mut options = File::options();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

pub fn sync(file: &File) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        Ok(rustix::fs::fsync(file)?)
    }
    #[cfg(not(target_os = "macos"))]
    {
        file.sync_all()
    }
}

fn inspect(path: &Path) -> io::Result<Option<Metadata>> {
    let info = match path.symlink_metadata() {
        Ok(info) => info,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let link = info.is_symlink();
    #[cfg(windows)]
    let link = {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        link || info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    };
    if link {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("Unexpected link at {}", path.display()),
        ));
    }
    Ok(Some(info))
}

fn below<'a>(folder: &Path, path: &'a Path) -> Result<&'a Path> {
    let relative = path
        .strip_prefix(folder)
        .context("Output left the parse folder")?;
    ensure!(
        relative.file_name().is_some()
            && relative.components().all(|part| {
                let Component::Normal(name) = part else {
                    return false;
                };
                // Reject drive resets, alternate streams and Win32 name aliases.
                let bytes = name.as_encoded_bytes();
                !(cfg!(windows)
                    && (bytes.contains(&b':') || bytes.ends_with(b".") || bytes.ends_with(b" ")))
            }),
        "Invalid parse path {}",
        path.display()
    );
    Ok(relative)
}

fn matches_file(original: &Metadata, now: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if original.dev() != now.dev() || original.ino() != now.ino() {
            return false;
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if original.creation_time() != now.creation_time() {
            return false;
        }
    }
    now.is_file() && original.len() == now.len() && original.modified().ok() == now.modified().ok()
}

// Keep the file open across comparisons. A path alone cannot authorize cleanup.
struct Held {
    path: PathBuf,
    file: File,
}

impl Held {
    fn current(&self) -> bool {
        let Ok(Some(now)) = inspect(&self.path) else {
            return false;
        };
        self.file.metadata().is_ok_and(|m| matches_file(&m, &now))
    }

    fn temporary(&self) -> Result<NamedTempFile> {
        ensure!(
            self.current(),
            "Staged file changed at {}",
            self.path.display()
        );
        let mut path = TempPath::try_from_path(&self.path)?;
        path.disable_cleanup(true);
        Ok(NamedTempFile::from_parts(self.file.try_clone()?, path))
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.path.file_name().is_some_and(|name| name == LOCK) {
            return; // FILE_FLAG_DELETE_ON_CLOSE removes the lock by handle.
        }
        if self.current() {
            let _ = fs::remove_file(&self.path);
        }
    }
}

impl Drop for Outputs {
    fn drop(&mut self) {
        // Never recurse, even inside this run's private staging directory.
        if !self.owns_stage() {
            return;
        }
        drop(self.lock.take());
        let _ = fs::remove_dir(&self.staging);
    }
}

impl Outputs {
    pub fn open(folder: &Path) -> Result<Self> {
        let mut builder = tempfile::Builder::new();
        builder.prefix(PREFIX);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        let staging = builder
            .tempdir_in(folder)
            .with_context(|| format!("Cannot write in {}", folder.display()))?
            .keep();
        let mut outputs = Self {
            folder: folder.to_owned(),
            staging,
            lock: None,
        };
        let path = outputs.staging.join(LOCK);
        #[cfg(not(windows))]
        let lock = create(&path)?;
        #[cfg(windows)]
        let lock = {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
            File::options()
                .write(true)
                .create_new(true)
                .share_mode(0)
                .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
                .open(&path)?
        };
        let lock = outputs.lock.insert(Held { path, file: lock });
        lock.file
            .try_lock_exclusive()
            .with_context(|| format!("Cannot lock {}", lock.path.display()))?;
        Ok(outputs)
    }

    pub fn staging(&self) -> &Path {
        &self.staging
    }

    fn owns_stage(&self) -> bool {
        if !matches!(inspect(&self.staging), Ok(Some(m)) if m.is_dir()) {
            return false;
        }
        // Windows denies sharing and removes the lock by handle on close.
        self.lock
            .as_ref()
            .is_some_and(|lock| cfg!(windows) || lock.current())
    }

    fn open_held(&self, held: &Path) -> Result<File> {
        let name = below(self.staging(), held)?;
        ensure!(
            name.components().count() == 1
                && !name
                    .as_os_str()
                    .eq_ignore_ascii_case(std::ffi::OsStr::new(LOCK))
                && self.owns_stage(),
            "Invalid staging path {}",
            held.display()
        );
        let info = inspect(held)?.context("Staged file is missing")?;
        ensure!(info.is_file(), "Expected a regular staged file");
        let mut options = File::options();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
            ensure!(info.nlink() == 1, "Unexpected hard link to a staged file");
            options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        }
        let file = options.open(held)?;
        ensure!(
            matches_file(&info, &file.metadata()?),
            "Staged file changed"
        );
        Ok(file)
    }

    // Check before comparing existing results. Only create missing directories
    // on the second pass, after every result has cleared the conflict checks.
    fn parents(&self, target: &Path, mut create: Option<&mut BTreeSet<PathBuf>>) -> Result<()> {
        let relative = below(&self.folder, target)?;
        let first = relative.iter().next().context("Missing output name")?;
        let stage = self.staging.file_name().context("Missing staging name")?;
        ensure!(
            !first.eq_ignore_ascii_case(stage),
            "Output points into its staging folder"
        );
        let mut folder = self.folder.clone();
        let parent = relative.parent().context("Output has no folder")?;
        for part in parent.components() {
            folder.push(part);
            let mut info = inspect(&folder)?;
            if info.is_none() {
                let Some(changed) = &mut create else {
                    break;
                };
                if let Err(error) = fs::create_dir(&folder)
                    && error.kind() != io::ErrorKind::AlreadyExists
                {
                    return Err(error.into());
                }
                changed.insert(folder.parent().context("Output has no folder")?.to_owned());
                info = inspect(&folder)?;
            }
            ensure!(
                info.is_some_and(|m| m.is_dir()),
                "Expected an output folder at {}",
                folder.display()
            );
        }
        Ok(())
    }

    /// Return the digest of the layout actually delivered for each document.
    /// A prior equivalent layout may have different timings. Markdown is exact.
    pub fn publish(&self, staged: Vec<Staged>) -> Result<Vec<Result<String>>> {
        #[cfg(target_os = "macos")]
        if let Some(last) = staged.last() {
            self.open_held(&last.markdown.path)?.sync_all()?;
        }
        let mut folders = BTreeSet::new();
        let results = staged
            .into_iter()
            .map(|entry| {
                let settled = self.settle(&entry, &mut folders);
                // A file that was refused or already in place stays staged.
                for artifact in &entry.beside {
                    self.clear(&artifact.path);
                }
                settled
            })
            .collect();
        #[cfg(unix)]
        for folder in folders {
            File::open(folder)?.sync_all().context(
                "Files were published but folder durability could not be confirmed. Retry this folder.",
            )?;
        }
        Ok(results)
    }

    /// Remove the staged files of an attempt that delivered nothing. `stem`
    /// is the start of their names. Folders are never entered or removed.
    pub fn discard(&self, stem: &str) {
        let Ok(entries) = fs::read_dir(&self.staging) else {
            return;
        };
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(stem) {
                self.clear(&entry.path());
            }
        }
    }

    fn clear(&self, held: &Path) {
        let own = below(self.staging(), held).is_ok_and(|name| name.components().count() == 1);
        if own && self.owns_stage() && matches!(inspect(held), Ok(Some(m)) if m.is_file()) {
            let _ = fs::remove_file(held);
        }
    }

    fn install(
        &self,
        held: &Held,
        target: &Path,
        existing: Option<&Metadata>,
        folders: &mut BTreeSet<PathBuf>,
    ) -> Result<()> {
        self.parents(target, Some(folders))?;
        folders.insert(target.parent().unwrap_or(&self.folder).to_owned());
        let file = held.temporary()?;
        if let Some(info) = existing {
            ensure!(
                inspect(target)?.is_some_and(|now| matches_file(info, &now)),
                "Output changed at {}",
                target.display()
            );
            file.persist(target).map(drop)
        } else {
            publish_synced(file, target)
        }
        .map_err(|failure| failure.error)
        .with_context(|| format!("Could not save {}", target.display()))
    }

    fn claim(&self, artifact: &Artifact) -> Result<Held> {
        let mut file = self.open_held(&artifact.path)?;
        ensure!(
            export::stream_digest(&mut file)? == artifact.digest,
            "Staged output changed at {}",
            artifact.path.display()
        );
        Ok(Held {
            path: artifact.path.clone(),
            file,
        })
    }

    fn settle(&self, entry: &Staged, folders: &mut BTreeSet<PathBuf>) -> Result<String> {
        // Check every file before publishing any. An interrupted run can reuse
        // identical bytes, but cannot silently replace a subsequent user edit.
        let layout = self.claim(&entry.layout)?;
        let markdown = self.claim(&entry.markdown)?;
        let mut layout_digest = entry.layout.digest.clone();
        parse::settled(&entry.source, |source| {
            ensure!(
                entry.source_digest == source,
                "Source changed before publication at {}",
                entry.source.display()
            );
            let mut waiting = Vec::new();
            // For a retry interrupted between the two installations, one
            // member may already match this complete reading. Never replace
            // that file. Any member that still differs must match the
            // recorded digest of the limited result. A missing member does
            // not authorize replacing a conflicting sibling.
            let mut upgrade = true;
            // A document can have thousands of pictures. Keep what identifies
            // each staged file, not an open handle. A limited result can lack
            // them, so a missing one does not prevent its upgrade.
            let mut beside = Vec::new();
            for artifact in &entry.beside {
                let target = &artifact.target;
                self.parents(target, None)?;
                let mut file = self.open_held(&artifact.path)?;
                let staged = file.metadata()?;
                ensure!(
                    export::stream_digest(&mut file)? == artifact.digest,
                    "Staged output changed at {}",
                    artifact.path.display()
                );
                let existing = inspect(target)?;
                if let Some(info) = &existing {
                    ensure!(
                        info.is_file(),
                        "Expected a regular file at {}",
                        target.display()
                    );
                    let digest = export::file_digest(target)?;
                    if artifact.digest == digest {
                        continue;
                    }
                    upgrade &= artifact.prior.as_ref() == Some(&digest);
                }
                beside.push((artifact, staged, existing));
            }
            for (artifact, held, is_layout) in [
                (&entry.layout, layout, true),
                (&entry.markdown, markdown, false),
            ] {
                let target = &artifact.target;
                self.parents(target, None)?;
                let existing = inspect(target)?;
                if let Some(info) = &existing {
                    ensure!(
                        info.is_file(),
                        "Expected a regular file at {}",
                        target.display()
                    );
                    let digest = export::file_digest(target)?;
                    if artifact.digest == digest {
                        continue;
                    }
                    if is_layout && same_layout(&fs::read(target)?, &fs::read(&held.path)?) {
                        layout_digest = digest;
                        continue;
                    }
                    upgrade &= artifact.prior.as_ref() == Some(&digest);
                } else {
                    upgrade = false;
                }
                waiting.push((held, target, existing));
            }
            let taken = waiting
                .iter()
                .map(|(_, target, existing)| (*target, existing))
                .chain(beside.iter().map(|(a, _, existing)| (&a.target, existing)))
                .find(|(_, existing)| existing.is_some());
            if !entry.replace
                && !upgrade
                && let Some((target, _)) = taken
            {
                anyhow::bail!(
                    "{} already contains a different result. Choose another output folder, or allow results to be replaced.",
                    target.display()
                );
            }
            for (artifact, staged, existing) in beside {
                let file = self.open_held(&artifact.path)?;
                ensure!(
                    matches_file(&staged, &file.metadata()?),
                    "Staged file changed at {}",
                    artifact.path.display()
                );
                let path = artifact.path.clone();
                let held = Held { path, file };
                self.install(&held, &artifact.target, existing.as_ref(), folders)?;
            }
            for (held, target, existing) in waiting {
                self.install(&held, target, existing.as_ref(), folders)?;
            }
            let beside = entry.beside.iter().map(|a| (&a.target, &a.digest));
            for (path, digest) in beside.chain([
                (&entry.layout.target, &layout_digest),
                (&entry.markdown.target, &entry.markdown.digest),
            ]) {
                self.parents(path, None)?;
                ensure!(
                    inspect(path)?.is_some_and(|m| m.is_file())
                        && export::file_digest(path)? == *digest,
                    "Output changed before confirmation at {}",
                    path.display()
                );
            }
            Ok(layout_digest)
        })
    }
}
