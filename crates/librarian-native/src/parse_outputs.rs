use crate::publish_synced;
use anyhow::{Context, Result, ensure};
use fs2::FileExt;
use std::{
    collections::BTreeSet,
    fs::File,
    io,
    path::{Path, PathBuf},
};
use tempfile::{NamedTempFile, TempDir, TempPath};

const PREFIX: &str = ".librarian-parse-";
const LOCK: &str = "lock";

pub struct Outputs {
    folder: PathBuf,
    staging: TempDir,
    _lock: File,
}

pub struct Staged {
    pub files: Vec<(PathBuf, PathBuf)>,
    pub replace: bool,
}

pub fn create(path: &Path) -> io::Result<File> {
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

fn abandoned(folder: &Path) -> Result<()> {
    for entry in std::fs::read_dir(folder)?.flatten() {
        if !entry.file_name().to_string_lossy().starts_with(PREFIX)
            || !entry.file_type().is_ok_and(|kind| kind.is_dir())
        {
            continue;
        }
        let free = match File::open(entry.path().join(LOCK)) {
            Ok(lock) => lock.try_lock_exclusive().is_ok(),
            Err(_) => false,
        };
        if free {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    Ok(())
}

impl Outputs {
    pub fn open(folder: &Path) -> Result<Self> {
        abandoned(folder).with_context(|| format!("Cannot read {}", folder.display()))?;
        let staging = tempfile::Builder::new()
            .prefix(PREFIX)
            .tempdir_in(folder)
            .with_context(|| format!("Cannot write in {}", folder.display()))?;
        let lock = create(&staging.path().join(LOCK))?;
        let _ = lock.try_lock_exclusive();
        Ok(Self {
            folder: folder.to_owned(),
            staging,
            _lock: lock,
        })
    }

    pub fn staging(&self) -> &Path {
        self.staging.path()
    }

    pub fn publish(
        &self,
        staged: Vec<Staged>,
        same: impl Fn(&Path, &Path) -> Result<bool>,
    ) -> Result<Vec<Result<Vec<PathBuf>>>> {
        #[cfg(target_os = "macos")]
        if let Some((held, _)) = staged.iter().rev().find_map(|entry| entry.files.last()) {
            File::open(held)?.sync_all()?;
        }
        let mut folders = BTreeSet::new();
        let results = staged
            .into_iter()
            .map(|entry| self.settle(entry, &same, &mut folders))
            .collect();
        #[cfg(unix)]
        for folder in folders {
            File::open(folder)?.sync_all().context(
                "Files were published but folder durability could not be confirmed. Retry this folder.",
            )?;
        }
        Ok(results)
    }

    fn settle(
        &self,
        entry: Staged,
        same: &impl Fn(&Path, &Path) -> Result<bool>,
        folders: &mut BTreeSet<PathBuf>,
    ) -> Result<Vec<PathBuf>> {
        let mut waiting = Vec::new();
        let mut kept = Vec::new();
        for (held, target) in entry.files {
            let held = TempPath::try_from_path(held)?;
            let folder = target.parent().context("Output has no folder")?;
            ensure!(
                folder.starts_with(&self.folder),
                "Output left the parse folder"
            );
            let kind = match target.symlink_metadata() {
                Ok(metadata) => Some(metadata.file_type()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(error.into()),
            };
            if let Some(kind) = kind {
                if kind.is_file() && same(&target, &held)? {
                    kept.push(target);
                    continue;
                }
                ensure!(
                    kind.is_file() && entry.replace,
                    "{} already contains a different result. Choose another output folder, or allow results to be replaced.",
                    target.display()
                );
            }
            waiting.push((held, target, kind.is_some()));
        }
        for (held, target, taken) in waiting {
            let folder = target.parent().unwrap_or(&self.folder);
            if !folder.is_dir() {
                std::fs::create_dir_all(folder)?;
                folders.extend(
                    folder
                        .ancestors()
                        .take_while(|up| up.starts_with(&self.folder))
                        .map(Path::to_owned),
                );
            }
            folders.insert(folder.to_owned());
            let file = NamedTempFile::from_parts(File::open(&held)?, held);
            if taken {
                file.persist(&target).map_err(|failure| failure.error)
            } else {
                publish_synced(file, &target)
                    .map(|()| File::open(&target))
                    .map_err(|failure| failure.error)?
            }
            .with_context(|| format!("Could not save {}", target.display()))?;
        }
        Ok(kept)
    }
}
