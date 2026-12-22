use crate::{
    config::{Config, Output},
    store::{Job, Library, now},
};
pub mod edition;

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
        mut visit: impl FnMut(u64, &Content) -> Result<()>,
    ) -> Result<()> {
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
        let mut review_notes = Vec::new();
        let continuous_editorial: bool = library.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM editorial_runs WHERE job=? AND version='editorial-v2')",
            [job],
            |r| r.get(0),
        )?;
        for ordinal in 0..self.count {
            let block = library
                .accepted(job, ordinal)?
                .context("Missing accepted block")?;
            let page = block.evidence.first().map(|e| e.page).unwrap_or(0);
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
            if output.is_some_and(|o| o.review_notes) && !block.findings.is_empty() {
                review_notes.push(format!(
                    "Block {} (page {}): {}",
                    ordinal + 1,
                    page,
                    block.findings.join("; ")
                ));
            }
            visit(ordinal + 1, &block.content)?;
        }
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
        Ok(())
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
    if let Some((path, digest, _)) = &prior {
        let path = PathBuf::from(path);
        if path.exists() && file_digest(&path)? == *digest {
            index(library, job, &metadata.title)?;
            library.finish(job, status, Some(&path.to_string_lossy()), None)?;
            return Ok(path);
        }
    }
    if target.exists() {
        let stem = target
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let mut n = 2;
        loop {
            let path = destination.join(format!("{stem} ({n}).md"));
            if !path.exists() {
                target = path;
                break;
            }
            n += 1;
            if n > 100_000 {
                bail!("Too many conflicting output filenames");
            }
        }
    }
    let mut temp = tempfile::NamedTempFile::new_in(&destination)?;

    edition.render(&mut temp, Some(&config.output), |done, content| {
        if !library.active(job)? {
            bail!("Job paused or cancelled before publication");
        }
        match content {
            Content::Figure { asset, .. } => edition::copy_asset(library, &destination, asset)?,
            Content::Markdown { text } | Content::MarkdownProse { text } => {
                for asset in edition::markdown_assets(text) {
                    edition::copy_asset(library, &destination, &asset)?;
                }
            }
            _ => {}
        }
        library.progress(job, "exporting", done, edition.count)
    })?;
    temp.as_file().sync_all()?;
    let digest = file_digest(temp.path())?;
    library.db.execute(
        "INSERT OR REPLACE INTO publications(job,path,digest,state) VALUES(?,?,?,'prepared')",
        params![job, target.to_string_lossy(), digest],
    )?;
    // The write transaction serializes publication with control changes. A pause
    // acknowledged before this transaction prevents publication; afterward the file
    // already exists and the completed result remains authoritative.
    let tx = library.db.unchecked_transaction()?;
    library
        .db
        .execute("UPDATE jobs SET updated=? WHERE id=?", params![now(), job])?;
    if !library.active(job)? {
        bail!("Job paused or cancelled before publication");
    }
    crate::persist_new(temp, &target)?;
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
            params![job, ordinal, title, segment.content.searchable_text()],
        )?;
    }
    drop(statement);
    tx.commit()?;
    Ok(())
}

pub fn file_digest(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hash = blake3::Hasher::new();
    let mut buffer = [0u8; 65536];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(hash.finalize().to_hex().to_string())
}
