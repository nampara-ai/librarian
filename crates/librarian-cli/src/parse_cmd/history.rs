//! Shared by the desktop and terminal. A missing journal is empty. An unreadable
//! one is evidence to preserve, including when a parse has just completed.
use super::Outcome;
use anyhow::{Context, Result, ensure};
use std::{
    fs::File,
    io::{self, BufReader, BufWriter, Read, Write},
    path::Path,
};

const FILE: &str = "parse-history.json";
const KEEP: usize = 20;
const LIMIT: u64 = 128 * 1024 * 1024;

pub(crate) fn regular_file(path: &Path) -> Result<File> {
    let metadata = path
        .symlink_metadata()
        .context("Cannot find this output on disk")?;
    ensure!(
        metadata.is_file(),
        "Expected a regular file without a symbolic link"
    );
    let mut options = File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options
        .open(path)
        .context("Cannot read the recorded file")?;
    let opened = file.metadata()?;
    ensure!(opened.is_file(), "Expected an ordinary file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(
            metadata.dev() == opened.dev() && metadata.ino() == opened.ino() && opened.nlink() == 1,
            "The recorded file was linked or replaced"
        );
    }
    Ok(file)
}

pub(crate) fn load(root: &Path) -> Result<Vec<Outcome>> {
    let path = root.join(FILE);
    if let Err(e) = path.symlink_metadata() {
        if e.kind() == io::ErrorKind::NotFound {
            return Ok(Vec::new());
        }
        return Err(e.into());
    }
    let file = regular_file(&path)?;
    ensure!(
        file.metadata()?.len() <= LIMIT,
        "The parse history is too large to open safely"
    );
    let mut bytes = BufReader::new(file).take(LIMIT + 1);
    let mut past: Vec<Outcome> = serde_json::from_reader(&mut bytes)
        .context("Cannot read parse-history.json. Existing history was preserved.")?;
    ensure!(
        bytes.limit() > 0,
        "The parse history grew while it was being read"
    );
    past.truncate(KEEP);
    Ok(past)
}

pub(crate) fn remember(root: &Path, result: &Outcome) -> Result<()> {
    // The history itself is replaced by rename. Hold a separate, stable lock
    // across the entire read/modify/write so overlapping finishes cannot lose a row.
    let path = root.join("parse-history.lock");
    let mut options = File::options();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let lock = options.open(&path)?;
    ensure!(
        lock.metadata()?.is_file() && path.symlink_metadata()?.is_file(),
        "Invalid parse history lock"
    );
    lock.lock().context("Cannot lock parse history")?;
    let past = load(root)?;
    let rows = std::iter::once(result)
        .chain(&past)
        .take(KEEP)
        .collect::<Vec<_>>();
    let mut copy = tempfile::NamedTempFile::new_in(root)?;
    {
        let mut writer = BufWriter::new(copy.as_file_mut());
        serde_json::to_writer(&mut writer, &rows)?;
        writer.flush()?;
    }
    ensure!(
        copy.as_file().metadata()?.len() <= LIMIT,
        "History exceeds the reader limit. The previous history was preserved."
    );
    copy.as_file().sync_all()?;
    copy.persist(root.join(FILE))?;
    Ok(())
}
