//! Reusable choices contain no document text. Each key covers the source
//! digest, backend fingerprint, protocol, profile, exact question and both
//! request bodies. Mutable service aliases also require the project revision.
use super::storage;
use anyhow::{Context, Result, ensure};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs::{self, File},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[cfg(unix)]
pub(super) type Stamp = [u64; 5];
#[cfg(not(unix))]
pub(super) type Stamp = (
    u64,
    std::time::SystemTime,
    Option<std::time::SystemTime>,
    blake3::Hash,
);

struct Pending {
    path: PathBuf,
    before: Option<Stamp>,
    bytes: Option<Vec<u8>>,
}

// A concurrent refresh can retire an entry between inspection and open.
fn existing(path: &Path) -> Result<Option<File>> {
    match storage::regular(path) {
        Ok(file) => Ok(Some(file)),
        Err(e)
            if e.downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == ErrorKind::NotFound) =>
        {
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

fn stamp(file: &File) -> Result<Stamp> {
    #[cfg(unix)]
    let stamp = super::render::file_stamp(file).context("Cannot identify cached decision")?;
    #[cfg(not(unix))]
    let stamp = {
        // Portable timestamps can be coarse. Compare the bounded contents too.
        use std::io::Seek;
        let meta = file.metadata()?;
        let mut reader = file;
        reader.rewind()?;
        let mut digest = blake3::Hasher::new();
        std::io::copy(&mut reader.take(4097), &mut digest)?;
        (
            meta.len(),
            meta.modified()?,
            meta.created().ok(),
            digest.finalize(),
        )
    };
    Ok(stamp)
}

pub(super) struct Cache {
    dir: PathBuf,
    identity: blake3::Hasher,
    fresh: bool,
    pending: Vec<Pending>,
}

impl Cache {
    pub(super) fn open(dir: &Path, identity: &str, fresh: bool) -> Result<Self> {
        let dir = dir.join("decisions");
        match fs::create_dir(&dir) {
            Ok(()) => (),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e).context("Cannot create the private decision cache"),
        }
        storage::check_dir(&dir)?;
        let mut key = blake3::Hasher::new();
        key.update(identity.as_bytes());
        Ok(Self {
            dir,
            identity: key,
            fresh,
            pending: Vec::new(),
        })
    }

    fn file(&self, input: &[u8]) -> PathBuf {
        let hash = self.identity.clone().update(input).finalize();
        self.dir.join(format!("{}.json", hash.to_hex()))
    }

    fn checksum(&self, input: &[u8], payload: &[u8]) -> String {
        self.identity
            .clone()
            .update(input)
            .update(&[0])
            .update(payload)
            .finalize()
            .to_hex()
            .to_string()
    }

    fn entry(&self, input: &[u8]) -> Result<Option<File>> {
        storage::check_dir(&self.dir)?;
        existing(&self.file(input))
    }

    fn decode<T: DeserializeOwned>(&self, input: &[u8], file: &File) -> Result<Option<T>> {
        let mut bytes = Vec::new();
        file.take(4097).read_to_end(&mut bytes)?;
        // The cache is expendable. Never let a damaged entry block a new vote.
        if bytes.len() > 4096 {
            return Ok(None);
        }
        let Some((digest, raw)) = bytes.split_at_checked(64) else {
            return Ok(None);
        };
        if digest != self.checksum(input, raw).as_bytes() {
            return Ok(None);
        }
        // Serde can also build a struct from an array of fields in declaration
        // order. Accept only the named score and named vote pair we write and
        // can replay. Decode the original bytes so duplicate fields still fail.
        let Ok(json) = serde_json::from_slice::<serde_json::Value>(raw) else {
            return Ok(None);
        };
        if !json.is_object()
            && !json.as_array().is_some_and(|v| {
                v.len() == 2
                    && v.iter()
                        .all(|vote| matches!(vote["answer"].as_str(), Some("a" | "b")))
            })
        {
            return Ok(None);
        }
        Ok(serde_json::from_slice(raw).ok())
    }

    // Capture the missed entry on the same handle we inspected. A hit needs
    // neither a stamp nor a writer lock. Fresh never uses the saved value.
    pub(super) fn lookup<T: DeserializeOwned>(
        &self,
        input: &[u8],
        valid: impl FnOnce(&T) -> bool,
    ) -> Result<(Option<T>, Option<Stamp>)> {
        let Some(file) = self.entry(input)? else {
            return Ok((None, None));
        };
        if !self.fresh
            && let Some(value) = self.decode(input, &file)?.filter(valid)
        {
            return Ok((Some(value), None));
        }
        Ok((None, Some(stamp(&file)?)))
    }

    fn encode<T: Serialize>(&self, input: &[u8], value: &T) -> Result<Vec<u8>> {
        let bytes = serde_json::to_vec(value)?;
        ensure!(bytes.len() + 64 <= 4096, "Unexpected decision size");
        let mut entry = self.checksum(input, &bytes).into_bytes();
        entry.extend_from_slice(&bytes);
        Ok(entry)
    }

    fn temp(&self, bytes: &[u8]) -> Result<NamedTempFile> {
        storage::check_dir(&self.dir)?;
        let mut temp = NamedTempFile::new_in(&self.dir)?;
        temp.write_all(bytes)?;
        Ok(temp)
    }

    // Keep the hashed destination and encoded decision only. An abstention
    // may retire the old value in fresh mode, but never becomes a hit.
    pub(super) fn stage<T: Serialize>(
        &mut self,
        input: &[u8],
        before: Option<Stamp>,
        value: Option<&T>,
    ) -> Result<()> {
        if value.is_some() || (self.fresh && before.is_some()) {
            let path = self.file(input);
            let bytes = value.map(|s| self.encode(input, s)).transpose()?;
            self.pending.push(Pending {
                path,
                before,
                bytes,
            });
        }
        Ok(())
    }

    pub(super) fn pending(&self) -> usize {
        self.pending.len()
    }

    // Called under the current project's exclusive snapshot lock. There is
    // no project lock held while the scorer runs.
    pub(super) fn commit(&mut self) -> Result<()> {
        storage::check_dir(&self.dir)?;
        for change in std::mem::take(&mut self.pending) {
            let temp = change.bytes.as_deref().map(|b| self.temp(b)).transpose()?;
            storage::check_dir(&self.dir)?;
            // Only replace or retire the entry this comparison observed.
            let current = existing(&change.path)?.as_ref().map(stamp).transpose()?;
            if current == change.before {
                if let Some(temp) = temp {
                    temp.persist(change.path)?;
                } else {
                    fs::remove_file(change.path)?;
                }
            }
        }
        Ok(())
    }
}
