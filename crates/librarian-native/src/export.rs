use crate::{
    config::{Config, Output},
    store::{Job, Library, now},
};
pub mod edition;
pub mod review;

use anyhow::{Context, Result, bail};
use librarian_core::corpus::{Content, Metadata, render_content, safe_filename};
use rusqlite::{OptionalExtension, params};
use serde_json::json;
use std::{
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub fn metadata(library: &Library, job: i64) -> Result<Metadata> {
    let payload: Option<String> = library
        .db
        .query_row("SELECT payload FROM job_metadata WHERE job=?", [job], |r| {
            r.get(0)
        })
        .optional()?;
    if let Some(payload) = payload {
        Ok(serde_json::from_str(&payload)?)
    } else {
        library.metadata(
            library
                .job(job)?
                .document
                .as_deref()
                .context("Job has no document")?,
        )
    }
}

pub fn body_block(
    block: &librarian_core::corpus::Segment,
    ordinal: u64,
    previous_list: bool,
    continuous_editorial: bool,
) -> Result<(&'static str, String, bool)> {
    let mut content = render_content(&block.content).map_err(anyhow::Error::msg)?;
    let is_list = matches!(block.content, Content::ListItem { .. });
    let separator = if ordinal == 0 || continuous_editorial {
        ""
    } else if block.continuation {
        if block.tight_join { "" } else { " " }
    } else if previous_list && is_list {
        "\n"
    } else {
        "\n\n"
    };
    if !continuous_editorial {
        content.truncate(content.trim_end_matches('\n').len());
    }
    Ok((separator, content, is_list))
}

struct Edition<'a> {
    library: &'a Library,
    state: Job,
    metadata: Metadata,
    sequence: Option<i64>,
    count: u64,
    review: u64,
}

impl<'a> Edition<'a> {
    fn load(library: &'a Library, state: Job) -> Result<Self> {
        let job = state.id;
        let metadata = metadata(library, job)?;
        let count: i64 =
            library
                .db
                .query_row("SELECT count(*) FROM planned WHERE job=?", [job], |r| {
                    r.get(0)
                })?;
        let accepted: i64 =
            library
                .db
                .query_row("SELECT count(*) FROM accepted WHERE job=?", [job], |r| {
                    r.get(0)
                })?;
        if count == 0 || count != accepted {
            bail!("Cannot publish incomplete block ownership ({accepted}/{count})");
        }
        let review: i64 = library.db.query_row(
            "SELECT count(*) FROM accepted WHERE job=? AND needs_review=1",
            [job],
            |r| r.get(0),
        )?;
        let sequence: Option<i64> = library
            .db
            .query_row("SELECT sequence FROM accessions WHERE job=?", [job], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(Self {
            library,
            state,
            metadata,
            sequence,
            count: count.try_into()?,
            review: review.try_into()?,
        })
    }

    fn status(&self) -> &'static str {
        if self.review > 0 {
            "needs_review"
        } else {
            "complete"
        }
    }

    fn filename(&self, output: &Output) -> Result<String> {
        let id = self
            .state
            .document
            .as_deref()
            .context("Missing document identity")?;
        let short: String = id.chars().take(12).collect();
        let template = output.filename.replace(
            "{sequence}",
            &format!("{:06}", self.sequence.unwrap_or(self.state.id)),
        );
        safe_filename(&template, &self.metadata, &short, self.state.id as u64)
            .map_err(anyhow::Error::msg)
    }

    fn render(
        &self,
        temp: &mut impl Write,
        output: Option<&Output>,
        mut visit: impl FnMut(u64) -> Result<()>,
    ) -> Result<edition::Images> {
        let mut images = edition::Images::default();
        let library = self.library;
        let state = &self.state;
        let job = state.id;
        let metadata = &self.metadata;
        if let Some(settings) = output.filter(|o| o.frontmatter) {
            let values = json!({"id":state.document,"title":metadata.title,"summary":metadata.summary,"tags":metadata.tags,"class_code":metadata.class_code,"taxonomy":metadata.taxonomy,"source":state.source,"status":self.status(),"sequence":self.sequence});
            writeln!(temp, "---")?;
            for (field, key) in &settings.fields {
                writeln!(temp, "{key}: {}", serde_json::to_string(&values[field])?)?;
            }
            writeln!(temp, "---\n")?;
        }
        if output.is_some_and(|o| o.title) && !metadata.title.is_empty() {
            writeln!(
                temp,
                "{}",
                render_content(&Content::Heading {
                    level: 1,
                    text: metadata.title.clone()
                })
                .map_err(anyhow::Error::msg)?
            )?;
        }
        if output.is_some_and(|o| o.summary) && !metadata.summary.is_empty() {
            writeln!(
                temp,
                "**Synopsis**\n\n{}\n",
                render_content(&Content::Prose {
                    text: metadata.summary.clone()
                })
                .map_err(anyhow::Error::msg)?
            )?;
        }
        let mut previous_page = 0;
        let mut previous_list = false;
        let mut review_notes = review::Summary::default();
        let continuous_editorial: bool = library.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM editorial_runs WHERE job=? AND version='editorial-v2')",
            [job],
            |r| r.get(0),
        )?;
        for ordinal in 0..self.count {
            let block = library
                .accepted(job, ordinal)?
                .context("Missing accepted block")?;
            let page = block
                .evidence
                .iter()
                .find_map(|e| e.source_page())
                .unwrap_or(0);
            if output.is_some_and(|o| o.page_markers)
                && page > 0
                && page != previous_page
                && !block.continuation
            {
                writeln!(
                    temp,
                    "\n<!-- Source page {page}; placed at the next logical block boundary. -->"
                )?;
                previous_page = page;
            }
            let (separator, content, is_list) =
                body_block(&block, ordinal, previous_list, continuous_editorial)?;
            // V2 passages are already continuous, source-owned Markdown. Rejoining
            // them as independent blocks can change literal data or page continuity.
            write!(temp, "{separator}{content}")?;
            previous_list = is_list;
            if output.is_some_and(|o| o.review_notes) {
                review_notes.record(&block, ordinal, None);
            }
            images.observe(&block, library, state.document.as_deref())?;
            visit(ordinal + 1)?;
        }
        let review_notes = review_notes.lines();
        if !review_notes.is_empty() {
            writeln!(temp, "\n\n## Review notes\n")?;
            for note in review_notes {
                writeln!(
                    temp,
                    "- {}",
                    render_content(&Content::Prose { text: note })
                        .map_err(anyhow::Error::msg)?
                        .trim()
                )?;
            }
        }
        writeln!(temp)?;
        Ok(images)
    }
}

pub fn publish(library: &Library, job: i64, config: &Config) -> Result<PathBuf> {
    let state = library.job(job)?;
    if state.status != "running" {
        bail!("Job is not running; export cancelled");
    }
    let destination = PathBuf::from(&state.destination);
    if !destination.is_dir() {
        bail!("Selected output folder no longer exists");
    }
    crate::studio::check_output_folder(&destination)?;
    let edition = Edition::load(library, state)?;
    let metadata = &edition.metadata;
    let review = edition.review;
    let status = edition.status();
    let filename = edition.filename(&config.output)?;
    let mut target = destination.join(filename);
    let prior: Option<(String, String, String)> = library
        .db
        .query_row(
            "SELECT path,digest,state FROM publications WHERE job=?",
            [job],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let mut temp = tempfile::Builder::new()
        .prefix(".librarian-document-")
        .tempfile_in(&destination)?;

    let mut last_report = None;
    let active = || -> Result<()> {
        if !library.active(job)? {
            bail!("Job paused or cancelled before publication");
        }
        Ok(())
    };
    let images = edition.render(&mut temp, Some(&config.output), |done| {
        active()?;
        // The accepted blocks are already durable. Avoid a synchronous
        // database commit for every progress tick on long books.
        if done == edition.count
            || last_report.is_none_or(|at: std::time::Instant| {
                at.elapsed() >= std::time::Duration::from_millis(250)
            })
        {
            library.progress(job, "exporting", done, edition.count)?;
            last_report = Some(std::time::Instant::now());
        }
        Ok(())
    })?;
    let assets = images.staged(temp.as_file_mut(), active)?;
    edition::copy_assets(library, &destination, assets, active)?;
    let digest = file_digest(temp.path())?;
    let mut recovered = false;
    if let Some((path, previous, _)) = &prior {
        let path = PathBuf::from(path);
        if *previous == digest
            && path.parent() == Some(destination.as_path())
            && edition::same_file(&path, &digest)?
        {
            recovered = true;
            target = path;
        }
    }
    if !recovered {
        let stem = target
            .file_stem()
            .context("Missing edition filename")?
            .to_string_lossy()
            .into_owned();
        let mut n = 1;
        loop {
            match target.symlink_metadata() {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Err(e) => return Err(e.into()),
                _ => {}
            }
            n += 1;
            if n > 100_000 {
                bail!("Too many conflicting output filenames");
            }
            target = destination.join(format!("{stem} ({n}).md"));
        }
        temp.as_file().sync_all()?;
        library.db.execute(
            "INSERT OR REPLACE INTO publications(job,path,digest,state) VALUES(?,?,?,'prepared')",
            params![job, target.to_string_lossy(), digest],
        )?;
    }
    let tx = library.db.unchecked_transaction()?;
    library
        .db
        .execute("UPDATE jobs SET updated=? WHERE id=?", params![now(), job])?;
    if !library.active(job)? {
        bail!("Job paused or cancelled before publication");
    }
    if recovered {
        if !edition::same_file(&target, &digest)? {
            bail!(
                "The previous edition changed while resuming. Preserve that copy and resume again."
            );
        }
    } else {
        // The prepared publication above already synchronized this file.
        crate::publish_synced(temp, &target).map_err(|failure| failure.error)?;
    }
    #[cfg(unix)]
    File::open(&destination)?
        .sync_all()
        .context("Markdown published, but output directory durability could not be confirmed")?;
    library.db.execute(
        "UPDATE publications SET state='published' WHERE job=?",
        [job],
    )?;
    tx.commit()?;
    index(library, job, &metadata.title)?;
    library.finish(job, status, Some(&target.to_string_lossy()), None)?;
    library.event(
        job,
        "info",
        &format!(
            "Wrote {} ({status}; {review} blocks need review)",
            target.display()
        ),
    )?;
    Ok(target)
}

pub fn index(library: &Library, job: i64, title: &str) -> Result<()> {
    let tx = library.db.unchecked_transaction()?;
    library
        .db
        .execute("DELETE FROM search_index WHERE job=?", [job])?;
    let mut statement = library
        .db
        .prepare("SELECT ordinal,payload FROM accepted WHERE job=? ORDER BY ordinal")?;
    let rows = statement.query_map([job], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (ordinal, payload) = row?;
        let segment: librarian_core::corpus::Segment = serde_json::from_str(&payload)?;
        library.db.execute(
            "INSERT INTO search_index(job,ordinal,title,body) VALUES(?,?,?,?)",
            params![
                job,
                ordinal,
                title,
                crate::passage::index_terms(&segment.content.searchable_text())
            ],
        )?;
    }
    drop(statement);
    tx.commit()?;
    Ok(())
}

#[derive(PartialEq)]
pub struct FileVersion {
    #[cfg(unix)]
    fields: (u64, u64, u64, i64, i64, i64, i64),
    digest: Option<blake3::Hash>,
}

pub fn file_version(file: &mut File) -> Result<FileVersion> {
    use std::io::Seek;
    let m = file.metadata()?;
    anyhow::ensure!(m.is_file(), "Expected an ordinary file");
    #[cfg(unix)]
    let fields = {
        use std::os::unix::fs::MetadataExt;
        anyhow::ensure!(m.nlink() == 1, "Unexpected link to a retained file");
        (
            m.dev(),
            m.ino(),
            m.len(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec(),
        )
    };
    #[cfg(unix)]
    let coarse = fields.4 == 0 && fields.6 == 0;
    #[cfg(not(unix))]
    let coarse = true;
    let digest = if coarse {
        file.rewind()?;
        let hash = blake3::Hasher::new().update_reader(&mut *file)?.finalize();
        file.rewind()?;
        Some(hash)
    } else {
        None
    };
    Ok(FileVersion {
        #[cfg(unix)]
        fields,
        digest,
    })
}

pub fn read_hashed_json<T: serde::de::DeserializeOwned>(
    file: &mut File,
) -> Result<(T, blake3::Hash)> {
    let length = file.metadata()?.len();
    if length <= 32 * 1024 * 1024 {
        let mut bytes = vec![0; length as usize];
        file.read_exact(&mut bytes)?;
        anyhow::ensure!(file.read(&mut [0u8])? == 0, "The layout grew while reading");
        return Ok((serde_json::from_slice(&bytes)?, blake3::hash(&bytes)));
    }
    struct Hashed<'a>(&'a mut File, blake3::Hasher);
    impl Read for Hashed<'_> {
        fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
            let n = self.0.read(bytes)?;
            self.1.update(&bytes[..n]);
            Ok(n)
        }
    }
    let mut input = Hashed(file, blake3::Hasher::new());
    let item = serde_json::from_reader(std::io::BufReader::with_capacity(64 * 1024, &mut input))?;
    Ok((item, input.1.finalize()))
}

pub(crate) fn open_regular(path: &Path) -> Result<File> {
    open_with(path, &mut File::options())
}

fn open_with(path: &Path, options: &mut std::fs::OpenOptions) -> Result<File> {
    anyhow::ensure!(
        path.symlink_metadata()
            .with_context(|| format!("Cannot inspect {}", path.display()))?
            .is_file(),
        "Expected a regular file at {}",
        path.display()
    );
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    anyhow::ensure!(
        file.metadata()?.is_file(),
        "Expected a regular file at {}",
        path.display()
    );
    Ok(file)
}

/// A digest-checked input. Keep a handle across PDFium's inspection and
/// compare both it and the current directory entry before using the result.
#[must_use = "Call finish after dropping the reader"]
pub(crate) struct Inspection<'a> {
    path: &'a Path,
    file: File,
    before: FileVersion,
}
impl<'a> Inspection<'a> {
    pub(crate) fn open(
        path: &'a Path,
        expected: &str,
        check: impl FnMut() -> Result<()>,
    ) -> Result<(Self, File)> {
        use std::io::Seek;
        let mut options = File::options();
        // Keep the retained handle open without write or delete sharing
        // on Windows, where the version fallback compares digests only.
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_SHARE_READ: u32 = 1;
            options.share_mode(FILE_SHARE_READ);
        }
        let mut file = open_with(path, &mut options)?;
        let before = file_version(&mut file)?;
        anyhow::ensure!(
            checked_stream_digest(&mut file, check)? == expected,
            "The retained PDF changed before inspection"
        );
        file.rewind()?;
        let reader = file.try_clone()?;
        Ok((Self { path, file, before }, reader))
    }

    pub(crate) fn finish(mut self) -> Result<()> {
        anyhow::ensure!(
            self.before == file_version(&mut self.file)?
                && self.before == file_version(&mut open_regular(self.path)?)?,
            "The retained PDF changed during inspection"
        );
        Ok(())
    }
}

pub fn file_digest(path: &Path) -> Result<String> {
    stream_digest(&mut File::open(path)?)
}

pub(crate) fn stream_digest(file: &mut File) -> Result<String> {
    checked_stream_digest(file, || Ok(()))
}

pub(crate) fn checked_stream_digest(
    file: &mut File,
    mut check: impl FnMut() -> Result<()>,
) -> Result<String> {
    let mut hash = blake3::Hasher::new();
    let mut buffer = [0u8; 65536];
    loop {
        check()?;
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(hash.finalize().to_hex().to_string())
}
