//! Expendable OCR responses. One cache per project writer; never evict evidence.
use super::storage;
use crate::ocr::OcrWord;
#[cfg(unix)]
use anyhow::ensure;
use anyhow::{Result, anyhow};
use blake3::{Hash, Hasher};
use image::DynamicImage;
use std::{
    fs::{self, File},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};
use tempfile::NamedTempFile;

const ENTRIES: usize = 1024;
const BYTES: usize = 256 * 1024;
const WORDS: usize = 4096;

pub(super) struct Observations {
    dir: PathBuf,
    identity: Hasher,
    remaining: Mutex<usize>,
}

fn directory(path: &Path) -> Result<()> {
    storage::check_dir(path).map_err(|_| anyhow!("Unsafe or inaccessible OCR cache directory"))
}

fn valid(image: &DynamicImage, words: &[OcrWord]) -> bool {
    let mut budget = 64 * 1024usize;
    words.len() <= WORDS
        && words.iter().all(|word| {
            let [x, y, w, h] = word.rect;
            let n = word.text.len();
            if n > budget || n > 4096 {
                return false;
            }
            budget -= n;
            !word.text.trim().is_empty()
                && !word.text.contains(char::is_control)
                && word.line < WORDS as u32
                && (0.0..=1.0).contains(&word.score)
                && x >= 0.0
                && y >= 0.0
                && w > 0.0
                && h > 0.0
                && x + w <= image.width() as f32
                && y + h <= image.height() as f32
        })
}

impl Observations {
    pub(super) fn open(project: &Path, source: &str, reader: &str) -> Result<Self> {
        directory(project)?;
        let dir = project.join("observations");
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
        directory(&dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            ensure!(
                dir.symlink_metadata()?.mode() & 0o077 == 0,
                "OCR cache is not private"
            );
        }
        let mut free = ENTRIES;
        for entry in fs::read_dir(&dir)?.take(ENTRIES) {
            entry?;
            free -= 1;
        }
        let mut identity = Hasher::new();
        identity.update(b"librarian/ocr-observations/v1\0");
        for part in [source, reader] {
            identity
                .update(&(part.len() as u64).to_le_bytes())
                .update(part.as_bytes());
        }
        Ok(Self {
            dir,
            identity,
            remaining: Mutex::new(free),
        })
    }

    pub(super) fn key(&self, image: &DynamicImage) -> Hash {
        self.identity
            .clone()
            .update(&image.width().to_le_bytes())
            .update(&image.height().to_le_bytes())
            .update(format!("{:?}\0", image.color()).as_bytes())
            .update(image.as_bytes())
            .finalize()
    }

    fn entry(&self, key: &Hash) -> Result<(PathBuf, Option<File>)> {
        directory(storage::parent(&self.dir))?;
        directory(&self.dir)?;
        let path = self.dir.join(format!("{}.ocr", key.to_hex()));
        match path.symlink_metadata() {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok((path, None)),
            Err(e) => return Err(e.into()),
            Ok(_) => {}
        }
        let file =
            storage::regular(&path).map_err(|_| anyhow!("Unsafe or inaccessible OCR entry"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let m = file.metadata()?;
            ensure!(m.nlink() == 1 && m.mode() & 0o077 == 0, "Unsafe OCR entry");
        }
        Ok((path, Some(file)))
    }

    pub(super) fn get(&self, key: &Hash, image: &DynamicImage) -> Result<Option<Vec<OcrWord>>> {
        let (_, Some(file)) = self.entry(key)? else {
            return Ok(None);
        };
        if file.metadata()?.len() > BYTES as u64 {
            return Ok(None);
        }
        let mut bytes = Vec::new();
        file.take(BYTES as u64 + 1).read_to_end(&mut bytes)?;
        let Some((digest, raw)) = bytes.split_at_checked(32) else {
            return Ok(None);
        };
        if bytes.len() > BYTES || digest != blake3::keyed_hash(key.as_bytes(), raw).as_bytes() {
            return Ok(None);
        }
        Ok(serde_json::from_slice::<Vec<OcrWord>>(raw)
            .ok()
            .filter(|words| valid(image, words)))
    }

    pub(super) fn put(&self, key: &Hash, image: &DynamicImage, words: &[OcrWord]) -> Result<()> {
        if !valid(image, words) {
            return Ok(());
        }
        let mut free = self
            .remaining
            .lock()
            .map_err(|_| anyhow!("OCR cache unavailable"))?;
        let (path, existing) = self.entry(key)?;
        let new = existing.is_none();
        drop(existing);
        if new && *free == 0 {
            return Ok(());
        }
        let raw = serde_json::to_vec(words).map_err(|_| anyhow!("Cannot encode OCR response"))?;
        if raw.len() + 32 > BYTES {
            return Ok(());
        }
        let mut temp = NamedTempFile::new_in(&self.dir)?;
        temp.write_all(blake3::keyed_hash(key.as_bytes(), &raw).as_bytes())?;
        temp.write_all(&raw)?;
        temp.persist(path).map_err(|e| e.error)?;
        if new {
            *free -= 1;
        }
        Ok(())
    }
}
