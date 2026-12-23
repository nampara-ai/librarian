//! Expendable grayscale evidence, never marker decisions. The caller checks
//! exact crop boundaries against the current sampling plan before use.
use super::{squares::Samples, storage};
use anyhow::{Result, anyhow, ensure};
use blake3::{Hash, Hasher};
use librarian_core::layout::{ListMarker, PageInput};
use std::{
    fs::{self, File},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};
use tempfile::NamedTempFile;

const LIMIT: u64 = 32 * 1024 * 1024;
const PROBES: usize = 128;
// Key-bound checksum, little-endian bitmap width and height, then raw crops.
const HEADER: usize = 32 + 4 + 4;
const MAX_ENTRY: usize = HEADER + PROBES * 64 * 64;

pub(super) struct MarkerCache {
    dir: PathBuf,
    identity: Hasher,
    writer: Option<Mutex<Writer>>,
}

struct Writer {
    _lock: File,
    free: u64,
}

#[cfg(windows)]
fn reject_reparse(meta: &fs::Metadata) -> Result<()> {
    use std::os::windows::fs::MetadataExt;
    // Junctions can report themselves as directories, not symlinks.
    const REPARSE_POINT: u32 = 0x400;
    ensure!(
        meta.file_attributes() & REPARSE_POINT == 0,
        "Unsafe cache path"
    );
    Ok(())
}

fn directory(path: &Path) -> Result<()> {
    storage::check_dir(path)?;
    #[cfg(windows)]
    reject_reparse(&path.symlink_metadata()?)?;
    Ok(())
}

fn check_dir(dir: &Path) -> Result<()> {
    directory(storage::parent(dir))?;
    directory(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(
            dir.symlink_metadata()?.mode() & 0o077 == 0,
            "Marker cache is not private"
        );
    }
    Ok(())
}

fn existing(path: &Path) -> Result<Option<File>> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
        #[cfg(windows)]
        Ok(meta) => reject_reparse(&meta)?,
        #[cfg(not(windows))]
        Ok(_) => {}
    }
    let file = storage::regular(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let m = file.metadata()?;
        ensure!(
            m.nlink() == 1 && m.mode() & 0o077 == 0,
            "Unsafe marker cache file"
        );
    }
    Ok(Some(file))
}

// One accounting scan per writer, including stale versions and interrupted
// writes. Other handles can still read published samples without waiting.
fn writer(dir: &Path) -> Result<Option<Mutex<Writer>>> {
    let path = dir.join(".lock");
    let lock = match existing(&path)? {
        Some(file) => file,
        None => match NamedTempFile::new_in(dir)?.persist_noclobber(&path) {
            Ok(file) => file,
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => {
                existing(&path)?.ok_or_else(|| anyhow!("Marker cache lock disappeared"))?
            }
            Err(e) => return Err(e.error.into()),
        },
    };
    if let Err(e) = fs2::FileExt::try_lock_exclusive(&lock) {
        if e.raw_os_error() == fs2::lock_contended_error().raw_os_error() {
            return Ok(None);
        }
        return Err(e.into());
    }
    let mut free = LIMIT;
    for entry in fs::read_dir(dir)? {
        let meta = entry?.metadata()?;
        ensure!(meta.is_file(), "Unsafe marker cache entry");
        free = free.saturating_sub(meta.len());
        if free == 0 {
            return Ok(None);
        }
    }
    Ok(Some(Mutex::new(Writer { _lock: lock, free })))
}

fn valid(sample: &Samples, count: usize) -> bool {
    (1..=2600).contains(&sample.width)
        && (1..=4200).contains(&sample.height)
        && (count * 10 * 10..=count * 64 * 64).contains(&sample.pixels.len())
}

impl MarkerCache {
    pub(super) fn open(project: &Path, source: &str, pdfium_digest: &str) -> Result<Self> {
        directory(project)?;
        let dir = project.join(".marker-cache");
        #[cfg(unix)]
        use std::os::unix::fs::DirBuilderExt;
        #[cfg(unix)]
        let created = fs::DirBuilder::new().mode(0o700).create(&dir);
        #[cfg(not(unix))]
        let created = fs::create_dir(&dir);
        if let Err(e) = created
            && e.kind() != ErrorKind::AlreadyExists
        {
            return Err(e.into());
        }
        check_dir(&dir)?;
        let mut identity = Hasher::new();
        // Bump when rendering or crop sampling changes, not for classification.
        identity.update(b"librarian/marker-render-samples/v1\0");
        for part in [source, pdfium_digest, std::env::consts::ARCH] {
            identity
                .update(&(part.len() as u64).to_le_bytes())
                .update(part.as_bytes());
        }
        Ok(Self {
            writer: writer(&dir)?,
            dir,
            identity,
        })
    }

    fn entry(&self, page: &PageInput, probes: &[ListMarker]) -> Result<(Hash, PathBuf)> {
        check_dir(&self.dir)?;
        let mut hash = self.identity.clone();
        hash.update(&page.number.to_le_bytes())
            .update(&page.width.to_le_bytes())
            .update(&page.height.to_le_bytes());
        for probe in probes {
            hash.update(&probe.first.to_le_bytes())
                .update(&probe.body.to_le_bytes());
            let r = probe.bbox;
            for value in [r.x, r.y, r.w, r.h] {
                hash.update(&value.to_le_bytes());
            }
        }
        let key = hash.finalize();
        Ok((key, self.dir.join(format!("{}.gray", key.to_hex()))))
    }

    pub(super) fn get(&self, page: &PageInput, probes: &[ListMarker]) -> Result<Option<Samples>> {
        if !(1..=PROBES).contains(&probes.len()) {
            return Ok(None);
        }
        let (key, path) = self.entry(page, probes)?;
        let Some(file) = existing(&path)? else {
            return Ok(None);
        };
        let len = file.metadata()?.len();
        if !(HEADER as u64..=MAX_ENTRY as u64).contains(&len) {
            return Ok(None);
        }
        let mut bytes = Vec::with_capacity(len as usize + 1);
        file.take(len + 1).read_to_end(&mut bytes)?;
        if bytes.len() != len as usize {
            return Ok(None);
        }
        let (checksum, raw) = bytes.split_at(32);
        if checksum != blake3::keyed_hash(key.as_bytes(), raw).as_bytes() {
            return Ok(None);
        }
        let sample = Samples {
            width: u32::from_le_bytes(raw[..4].try_into()?),
            height: u32::from_le_bytes(raw[4..8].try_into()?),
            pixels: raw[8..].to_vec(),
        };
        Ok(valid(&sample, probes.len()).then_some(sample))
    }

    pub(super) fn put(
        &self,
        page: &PageInput,
        probes: &[ListMarker],
        sample: &Samples,
    ) -> Result<()> {
        if !(1..=PROBES).contains(&probes.len()) || !valid(sample, probes.len()) {
            return Ok(());
        }
        let Some(writer) = &self.writer else {
            return Ok(());
        };
        let mut writer = writer
            .lock()
            .map_err(|_| anyhow!("Marker cache unavailable"))?;
        let (key, path) = self.entry(page, probes)?;
        let previous = match existing(&path)? {
            Some(file) => file.metadata()?.len(),
            None => 0,
        };
        // Reserve the entire temporary file before crediting any replacement.
        let size = (HEADER + sample.pixels.len()) as u64;
        if size > writer.free {
            return Ok(());
        }
        let width = sample.width.to_le_bytes();
        let height = sample.height.to_le_bytes();
        let checksum = Hasher::new_keyed(key.as_bytes())
            .update(&width)
            .update(&height)
            .update(&sample.pixels)
            .finalize();
        let mut temp = NamedTempFile::new_in(&self.dir)?;
        temp.write_all(checksum.as_bytes())?;
        temp.write_all(&width)?;
        temp.write_all(&height)?;
        temp.write_all(&sample.pixels)?;
        temp.persist(path).map_err(|e| e.error)?;
        writer.free = (writer.free - size).saturating_add(previous).min(LIMIT);
        Ok(())
    }
}
