use super::{Config, Job, Library, Mode};
use anyhow::{Context, Result, ensure};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    fs::{File, Metadata},
    io::Read,
    path::Path,
    time::{Duration, UNIX_EPOCH},
};

const CHANGED: &str =
    "The source changed since review. Check the file and review it again before processing.";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: Option<(bool, Duration)>,
    #[cfg(unix)]
    file: (u64, u64, i64, i64),
}

impl Stamp {
    fn read(metadata: &Metadata) -> Result<Self> {
        ensure!(metadata.is_file(), "Choose an ordinary source file");
        Ok(Self {
            len: metadata.len(),
            modified: metadata
                .modified()
                .ok()
                .map(|date| match date.duration_since(UNIX_EPOCH) {
                    Ok(duration) => (true, duration),
                    Err(error) => (false, error.duration()),
                }),
            #[cfg(unix)]
            file: {
                use std::os::unix::fs::MetadataExt;
                (
                    metadata.dev(),
                    metadata.ino(),
                    metadata.ctime(),
                    metadata.ctime_nsec(),
                )
            },
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Source {
    stamp: Option<Stamp>,
    digest: Option<String>,
}

impl Source {
    pub fn inspected(metadata: &Metadata) -> Result<Self> {
        Ok(Self {
            stamp: Some(Stamp::read(metadata)?),
            digest: None,
        })
    }

    pub fn review(&self, path: &Path, config: &Config) -> Result<Self> {
        let mut source = self.clone();
        if Mode::of(config) == Mode::Clean {
            let file = source.open(path)?;
            let limit = config.processing.max_file_bytes;
            ensure!(
                (1..=limit).contains(&file.metadata()?.len()),
                "Review requires a nonempty source within the configured file size limit"
            );
            let mut hash = blake3::Hasher::new();
            hash.update_reader((&file).take(limit.saturating_add(1)))?;
            source.verify_file(path, &file)?;
            source.digest = Some(hash.finalize().to_hex().to_string());
        }
        Ok(source)
    }

    pub(super) fn for_job(library: &Library, job: &Job, config: &Config) -> Result<Self> {
        if let Some(input) = library.retained_input(job)? {
            ensure!(
                job.document.is_none()
                    || !matches!(input.format.as_str(), "html" | "htm" | "xhtml")
                    || Self::load(library, job.id)?.is_some(),
                "An earlier HTML run may contain linked images. Choose New edition to use the retained HTML without those images."
            );
            return Ok(Self::retained(input.digest));
        }
        let path = Path::new(&job.source);
        Self::inspected(&path.symlink_metadata()?)?.review(path, config)
    }

    pub(crate) fn retained(digest: String) -> Self {
        Self {
            stamp: None,
            digest: Some(digest),
        }
    }

    pub fn save(&self, library: &Library, job: i64) -> Result<()> {
        library.db.execute(
            "INSERT INTO reviewed_inputs(job,source) VALUES(?,?) ON CONFLICT(job) DO UPDATE SET source=excluded.source",
            params![job,serde_json::to_string(self)?])?;
        Ok(())
    }

    pub(crate) fn load(library: &Library, job: i64) -> Result<Option<Self>> {
        let source: Option<String> = library
            .db
            .query_row(
                "SELECT source FROM reviewed_inputs WHERE job=?",
                [job],
                |r| r.get(0),
            )
            .optional()?;
        source
            .map(|s| serde_json::from_str(&s).context("Cannot verify the reviewed source"))
            .transpose()
    }

    pub(crate) fn open(&self, path: &Path) -> Result<File> {
        ensure!(
            self.stamp.is_some()
                && path.canonicalize()? == path
                && path.symlink_metadata()?.is_file(),
            CHANGED
        );
        let mut options = File::options();
        options.read(true);
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            use rustix::fs::OFlags;
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32);
        }
        let file = options.open(path)?;
        self.verify_file(path, &file)?;
        Ok(file)
    }

    pub(crate) fn verify_file(&self, path: &Path, file: &File) -> Result<()> {
        let stamp = self.stamp.as_ref().context(CHANGED)?;
        ensure!(
            Stamp::read(&file.metadata()?)? == *stamp
                && Stamp::read(&path.symlink_metadata()?)? == *stamp
                && path.canonicalize()? == path,
            CHANGED
        );
        Ok(())
    }

    pub(crate) fn check_digest(&self, digest: &str, config: &Config) -> Result<()> {
        ensure!(
            self.digest.as_deref() == Some(digest)
                || self.digest.is_none()
                    && self.stamp.is_some()
                    && Mode::of(config) == Mode::Extract,
            CHANGED
        );
        Ok(())
    }

    pub fn digest(&self) -> Option<&str> {
        self.digest.as_deref()
    }
    pub fn is_retained(&self) -> bool {
        self.stamp.is_none()
    }
}
