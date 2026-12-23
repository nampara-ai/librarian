//! Reusable choices contain no document text. Each key covers the source
//! digest, backend fingerprint, protocol, profile, exact question and both
//! request bodies. Mutable service aliases also require the project revision.
use super::storage;
use anyhow::{Context, Result, ensure};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
};
use tempfile::NamedTempFile;

pub(super) struct Cache {
    dir: PathBuf,
    identity: blake3::Hasher,
    fresh: bool,
}

impl Cache {
    pub(super) fn open(dir: &std::path::Path, identity: &str, fresh: bool) -> Result<Self> {
        let dir = dir.join("decisions");
        match fs::create_dir(&dir) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e).context("Cannot create the private decision cache"),
        }
        storage::check_dir(&dir)?;
        let mut key = blake3::Hasher::new();
        key.update(identity.as_bytes());
        Ok(Self {
            dir,
            identity: key,
            fresh,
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

    pub(super) fn read<T: DeserializeOwned>(&self, input: &[u8]) -> Result<Option<T>> {
        if self.fresh {
            return Ok(None);
        }
        let file = self.file(input);
        if !file.try_exists()? {
            return Ok(None);
        }
        storage::check_dir(&self.dir)?;
        let mut bytes = Vec::new();
        storage::regular(&file)?
            .take(4097)
            .read_to_end(&mut bytes)?;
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
        Ok(serde_json::from_slice(raw).ok())
    }

    pub(super) fn save<T: Serialize>(&self, input: &[u8], value: &T) -> Result<()> {
        storage::check_dir(&self.dir)?;
        let bytes = serde_json::to_vec(value)?;
        ensure!(bytes.len() + 64 <= 4096, "Unexpected decision size");
        let mut temp = NamedTempFile::new_in(&self.dir)?;
        temp.write_all(self.checksum(input, &bytes).as_bytes())?;
        temp.write_all(&bytes)?;
        temp.persist(self.file(input))?;
        Ok(())
    }
}
