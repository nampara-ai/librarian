use anyhow::{Context, Result, bail};
use fs2::FileExt;
use librarian_core::corpus::{Metadata, Segment};
pub use rusqlite::params as sql_params;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    fs::{File, OpenOptions},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub id: i64,
    pub source: String,
    pub destination: String,
    pub status: String,
    pub stage: String,
    pub done: i64,
    pub total: i64,
    pub document: Option<String>,
    pub output: Option<String>,
    pub error: Option<String>,
    pub requests: i64,
    pub cache_hits: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cached_tokens: i64,
    pub cost: Option<f64>,
    pub created: i64,
    pub updated: i64,
}

enum Access {
    Native,
    LaunchProfile,
    SelectedFolder { bundled: PathBuf },
}

pub struct Library {
    pub root: PathBuf,
    pub db: Connection,
    access: Access,
    pub(crate) tables: crate::passage::Tables,
}
pub struct RetainedInput {
    pub digest: String,
    pub original: String,
    pub format: String,
}

fn input_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<RetainedInput> {
    Ok(RetainedInput {
        digest: r.get(0)?,
        original: r.get(1)?,
        format: r.get(2)?,
    })
}

pub struct WorkerLock {
    _file: File,
}

fn check_workspace(db: &Connection) -> Result<()> {
    let objects: i64 = db.query_row(
        "SELECT COUNT(*) FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%'",
        [],
        |row| row.get(0),
    )?;
    if objects == 0 {
        return Ok(());
    }
    let version_table: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='schema_version')",
        [],
        |row| row.get(0),
    )?;
    if !version_table {
        bail!(
            "The file library.sqlite3 is not a recognized Librarian database. Choose another folder."
        );
    }
    let (count, version): (i64, Option<i64>) = db
        .query_row(
            "SELECT count(*), min(version) FROM schema_version",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .context("Cannot read the library schema version")?;
    let Some(version) = version.filter(|_| count == 1) else {
        bail!("The library has a missing or ambiguous schema version. Open a known good backup.");
    };
    if version != 1 {
        bail!(
            "Library schema {version} is unsupported by this binary. Open it with a compatible version."
        );
    }
    let required: i64 = db.query_row(
        "SELECT count(*) FROM sqlite_schema WHERE type='table' AND name IN ('jobs','documents','accepted','observations')",
        [], |row| row.get(0),
    )?;
    if required != 4 {
        bail!("The library schema is incomplete. Open a known good backup.");
    }
    Ok(())
}

pub fn check_library_folder(root: &Path) -> Result<()> {
    match root.join("librarian.sqlite").symlink_metadata() {
        Ok(_) => bail!(
            "This folder contains a legacy Librarian library. Keep it with the previous app and choose a separate folder for this version."
        ),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

impl Library {
    pub fn open(root: &Path) -> Result<Self> {
        Self::open_with(root, Access::Native)
    }
    /// Inspect a saved edition without initializing a library or running migrations.
    pub fn open_for_review(root: &Path) -> Result<Self> {
        use rusqlite::OpenFlags;
        let root = root
            .canonicalize()
            .context("Cannot locate library for review")?;
        check_library_folder(&root)?;
        let db = Connection::open_with_flags(
            root.join("library.sqlite3"),
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )
        .context("Cannot open library for review")?;
        db.busy_timeout(Duration::from_secs(15))?;
        db.execute_batch("PRAGMA trusted_schema=OFF")?;
        check_workspace(&db)?;
        Ok(Self {
            root,
            db,
            access: Access::Native,
            tables: Default::default(),
        })
    }
    pub fn open_for_gui(root: &Path, trusted_profile: bool) -> Result<Self> {
        if trusted_profile {
            return Self::open_with(root, Access::LaunchProfile);
        }
        let bundled = std::env::current_exe()?
            .parent()
            .context("Cannot locate bundled engines")?
            .to_owned();
        Self::open_with(root, Access::SelectedFolder { bundled })
    }
    fn open_with(root: &Path, access: Access) -> Result<Self> {
        crate::studio::check_output_folder(root)?;
        std::fs::create_dir_all(root)?;
        let root = root.canonicalize()?;
        check_library_folder(&root)?;
        let folders = ["originals", "assets", "engines"];
        for folder in folders {
            let path = root.join(folder);
            if path.try_exists()? {
                crate::studio::check_output_folder(&path)?;
            }
        }
        let mut db = Connection::open(root.join("library.sqlite3"))?;
        db.busy_timeout(Duration::from_secs(15))?;
        if matches!(access, Access::SelectedFolder { .. }) {
            db.execute_batch("PRAGMA trusted_schema=OFF")?;
            db.set_db_config(
                rusqlite::config::DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER,
                false,
            )?;
        }
        check_workspace(&db)?;
        for folder in folders {
            std::fs::create_dir_all(root.join(folder))?;
        }
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;",
        )?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        check_workspace(&tx)?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS schema_version(version INTEGER NOT NULL);
            INSERT INTO schema_version SELECT 1 WHERE NOT EXISTS(SELECT 1 FROM schema_version);
            CREATE TABLE IF NOT EXISTS jobs(id INTEGER PRIMARY KEY AUTOINCREMENT, source TEXT NOT NULL, destination TEXT NOT NULL,
              config TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'queued', stage TEXT NOT NULL DEFAULT 'queued', done INTEGER NOT NULL DEFAULT 0, total INTEGER NOT NULL DEFAULT 0,
              document TEXT, output TEXT, error TEXT, requests INTEGER NOT NULL DEFAULT 0, cache_hits INTEGER NOT NULL DEFAULT 0, input_tokens INTEGER NOT NULL DEFAULT 0,
              output_tokens INTEGER NOT NULL DEFAULT 0, cached_tokens INTEGER NOT NULL DEFAULT 0, cost REAL, created INTEGER NOT NULL, updated INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS documents(id TEXT PRIMARY KEY, digest TEXT NOT NULL, original TEXT NOT NULL, format TEXT NOT NULL, metadata TEXT NOT NULL,
              extraction_complete INTEGER NOT NULL DEFAULT 0, extraction_key TEXT NOT NULL, created INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS job_inputs(job INTEGER PRIMARY KEY REFERENCES jobs(id), digest TEXT NOT NULL, original TEXT NOT NULL, format TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS reviewed_inputs(job INTEGER PRIMARY KEY REFERENCES jobs(id), source TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS observations(document TEXT NOT NULL REFERENCES documents(id), ordinal INTEGER NOT NULL, payload TEXT NOT NULL, PRIMARY KEY(document,ordinal));
            CREATE TABLE IF NOT EXISTS segments(document TEXT NOT NULL REFERENCES documents(id), ordinal INTEGER NOT NULL, source TEXT NOT NULL, PRIMARY KEY(document,ordinal));
            CREATE TABLE IF NOT EXISTS accepted(job INTEGER NOT NULL REFERENCES jobs(id), ordinal INTEGER NOT NULL, payload TEXT NOT NULL, needs_review INTEGER NOT NULL, PRIMARY KEY(job,ordinal));
            CREATE TABLE IF NOT EXISTS job_metadata(job INTEGER PRIMARY KEY REFERENCES jobs(id), payload TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS planned(job INTEGER NOT NULL REFERENCES jobs(id), ordinal INTEGER NOT NULL, payload TEXT NOT NULL, PRIMARY KEY(job,ordinal));
            CREATE TABLE IF NOT EXISTS publications(job INTEGER PRIMARY KEY REFERENCES jobs(id), path TEXT NOT NULL, digest TEXT NOT NULL, state TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS interpreted(document TEXT NOT NULL REFERENCES documents(id), ordinal INTEGER NOT NULL, profile TEXT NOT NULL, payload TEXT NOT NULL, PRIMARY KEY(document,ordinal,profile));
            CREATE TABLE IF NOT EXISTS inference_cache(key TEXT PRIMARY KEY, payload TEXT NOT NULL, created INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS events(id INTEGER PRIMARY KEY AUTOINCREMENT, job INTEGER, level TEXT NOT NULL, message TEXT NOT NULL, created INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS attempts(id INTEGER PRIMARY KEY AUTOINCREMENT, job INTEGER NOT NULL, cache_key TEXT NOT NULL, status TEXT NOT NULL, detail TEXT NOT NULL, created INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS request_reservations(attempt INTEGER PRIMARY KEY REFERENCES attempts(id), job INTEGER NOT NULL REFERENCES jobs(id), output_tokens INTEGER NOT NULL, cost REAL, settled INTEGER NOT NULL DEFAULT 0);
            CREATE VIRTUAL TABLE IF NOT EXISTS search_index USING fts5(job UNINDEXED, ordinal UNINDEXED, title, body, tokenize='unicode61 remove_diacritics 2');")?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS editorial_runs(job INTEGER PRIMARY KEY REFERENCES jobs(id), version TEXT NOT NULL, extraction_done INTEGER NOT NULL DEFAULT 0, extraction_error TEXT, provisional TEXT);
            CREATE TABLE IF NOT EXISTS editorial_pages(job INTEGER NOT NULL REFERENCES jobs(id), page INTEGER NOT NULL, observation INTEGER NOT NULL, part INTEGER NOT NULL, image TEXT NOT NULL, native TEXT NOT NULL, ocr TEXT, reading TEXT, cleaned TEXT, PRIMARY KEY(job,page), UNIQUE(job,observation,part));
            CREATE TABLE IF NOT EXISTS editorial_observations(job INTEGER NOT NULL, ordinal INTEGER NOT NULL, PRIMARY KEY(job,ordinal));
            CREATE TABLE IF NOT EXISTS editorial_stages(job INTEGER NOT NULL REFERENCES jobs(id), stage TEXT NOT NULL, unit TEXT NOT NULL, payload TEXT NOT NULL, PRIMARY KEY(job,stage,unit));
            CREATE TABLE IF NOT EXISTS category_sequences(class TEXT PRIMARY KEY, next INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS accessions(job INTEGER PRIMARY KEY REFERENCES jobs(id), class TEXT NOT NULL, sequence INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS editor_documents(job INTEGER PRIMARY KEY REFERENCES jobs(id), payload TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS editor_briefs(job INTEGER PRIMARY KEY REFERENCES jobs(id), payload TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS editor_sections(job INTEGER NOT NULL REFERENCES jobs(id), section INTEGER NOT NULL, state TEXT NOT NULL, round INTEGER NOT NULL, payload TEXT NOT NULL, updated INTEGER NOT NULL, PRIMARY KEY(job,section));
            CREATE TABLE IF NOT EXISTS clean_ledger(job INTEGER NOT NULL REFERENCES jobs(id), ordinal INTEGER NOT NULL, payload TEXT NOT NULL, created INTEGER NOT NULL, PRIMARY KEY(job,ordinal));
            CREATE TABLE IF NOT EXISTS budget_amendments(id INTEGER PRIMARY KEY AUTOINCREMENT, job INTEGER NOT NULL REFERENCES jobs(id), field TEXT NOT NULL, previous TEXT NOT NULL, amended TEXT NOT NULL, requests INTEGER NOT NULL, output_tokens INTEGER NOT NULL, cost REAL, origin TEXT NOT NULL, created INTEGER NOT NULL);")?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS editorial_sources(job INTEGER NOT NULL REFERENCES jobs(id), id TEXT NOT NULL, page INTEGER NOT NULL, kind TEXT NOT NULL, parent TEXT NOT NULL, start INTEGER NOT NULL, end INTEGER NOT NULL, sha256 TEXT NOT NULL, content TEXT NOT NULL, PRIMARY KEY(job,id));
            CREATE INDEX IF NOT EXISTS editorial_sources_page ON editorial_sources(job,page,kind);
            CREATE TABLE IF NOT EXISTS editorial_source_links(job INTEGER NOT NULL,child TEXT NOT NULL,parent TEXT NOT NULL,relation TEXT NOT NULL,PRIMARY KEY(job,child,parent,relation));
            CREATE TABLE IF NOT EXISTS editorial_packets(job INTEGER NOT NULL, stage TEXT NOT NULL, unit TEXT NOT NULL, round INTEGER NOT NULL, payload TEXT NOT NULL, PRIMARY KEY(job,stage,unit,round));
            CREATE TABLE IF NOT EXISTS editorial_results(job INTEGER NOT NULL, stage TEXT NOT NULL, unit TEXT NOT NULL, input_hash TEXT NOT NULL, markdown TEXT NOT NULL, response TEXT NOT NULL, PRIMARY KEY(job,stage,unit));
            CREATE TABLE IF NOT EXISTS editorial_ledger(job INTEGER NOT NULL, stage TEXT NOT NULL, category TEXT NOT NULL, key TEXT NOT NULL, value TEXT NOT NULL, unit TEXT NOT NULL, updated INTEGER NOT NULL, PRIMARY KEY(job,stage,category,key));
            CREATE TABLE IF NOT EXISTS editorial_coverage(job INTEGER NOT NULL, stage TEXT NOT NULL, unit TEXT NOT NULL, source_id TEXT NOT NULL, disposition TEXT NOT NULL, reason TEXT NOT NULL, PRIMARY KEY(job,stage,unit,source_id));
            CREATE TABLE IF NOT EXISTS editorial_owned(job INTEGER NOT NULL, stage TEXT NOT NULL, unit TEXT NOT NULL, source_id TEXT NOT NULL, is_primary INTEGER NOT NULL, status TEXT NOT NULL, PRIMARY KEY(job,stage,unit,source_id));
            CREATE UNIQUE INDEX IF NOT EXISTS editorial_unique_ownership ON editorial_owned(job,stage,source_id) WHERE status='complete' AND is_primary=1;
            CREATE TABLE IF NOT EXISTS editorial_revisions(id INTEGER PRIMARY KEY, job INTEGER NOT NULL, unit TEXT NOT NULL, target TEXT NOT NULL, before_hash TEXT NOT NULL, after_hash TEXT NOT NULL, payload TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS editorial_interventions(id INTEGER PRIMARY KEY, job INTEGER NOT NULL, stage TEXT NOT NULL, unit TEXT NOT NULL, payload TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS editorial_feedback(id INTEGER PRIMARY KEY, job INTEGER NOT NULL REFERENCES jobs(id), segment TEXT NOT NULL, original_source TEXT NOT NULL, model_text TEXT NOT NULL, corrected_text TEXT NOT NULL, reason TEXT NOT NULL, created INTEGER NOT NULL);")?;
        tx.commit()?;
        Ok(Self {
            root,
            db,
            access,
            tables: Default::default(),
        })
    }
    pub fn engine_root(&self) -> &Path {
        match &self.access {
            Access::SelectedFolder { bundled } => bundled,
            _ => &self.root,
        }
    }
    pub(crate) fn gui(&self) -> bool {
        !matches!(self.access, Access::Native)
    }
    pub(crate) fn restricted(&self) -> bool {
        matches!(self.access, Access::SelectedFolder { .. })
    }
    pub fn reserve_worker(&self) -> Result<WorkerLock> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.root.join("worker.lock"))?;
        file.try_lock_exclusive()
            .context("Another Librarian worker is already processing this library")?;
        Ok(WorkerLock { _file: file })
    }
    pub fn lock_worker(&self) -> Result<WorkerLock> {
        let lock = self.reserve_worker()?;
        // Acquiring the OS lock establishes that no previous worker remains alive.
        self.db.execute(
            "UPDATE jobs SET status='queued', stage='recovering', updated=? WHERE status='running'",
            [now()],
        )?;
        Ok(lock)
    }
    pub fn worker_running(&self) -> Result<bool> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.root.join("worker.lock"))?;
        match file.try_lock_exclusive() {
            Ok(()) => Ok(false),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(true),
            Err(e) => Err(e.into()),
        }
    }
    pub fn enqueue(
        &self,
        source: &Path,
        destination: &Path,
        config: &crate::config::Config,
    ) -> Result<i64> {
        self.db.execute(
            "INSERT INTO jobs(source,destination,config,created,updated) VALUES(?,?,?,?,?)",
            params![
                source
                    .to_str()
                    .context("The job queue requires a UTF-8 source path")?,
                destination
                    .to_str()
                    .context("The job queue requires a UTF-8 destination path")?,
                serde_json::to_string(config)?,
                now(),
                now()
            ],
        )?;
        Ok(self.db.last_insert_rowid())
    }
    pub fn config(&self, id: i64) -> Result<crate::config::Config> {
        let s: String = self
            .db
            .query_row("SELECT config FROM jobs WHERE id=?", [id], |r| r.get(0))?;
        let value: serde_json::Value = serde_json::from_str(&s)?;
        let mut config: crate::config::Config = serde_json::from_value(value.clone())?;
        if value["processing"].get("pipeline").is_none() {
            config.processing.pipeline = "archival".into();
        }
        Ok(config)
    }
    pub fn jobs(&self, limit: usize) -> Result<Vec<Job>> {
        let mut q = self.db.prepare("SELECT id,source,destination,status,stage,done,total,document,output,error,requests,cache_hits,input_tokens,output_tokens,cached_tokens,cost,created,updated FROM jobs ORDER BY id DESC LIMIT ?")?;
        Ok(q.query_map([limit as i64], job_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?)
    }
    pub fn job(&self, id: i64) -> Result<Job> {
        Ok(self.db.query_row("SELECT id,source,destination,status,stage,done,total,document,output,error,requests,cache_hits,input_tokens,output_tokens,cached_tokens,cost,created,updated FROM jobs WHERE id=?",[id],job_row)?)
    }
    pub fn next_job(&self) -> Result<Option<i64>> {
        Ok(self
            .db
            .query_row(
                "SELECT id FROM jobs WHERE status='queued' ORDER BY id LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?)
    }
    pub fn control(&self, id: Option<i64>, action: &str) -> Result<usize> {
        let (status, eligible) = match action {
            "pause" => ("paused", "('queued','running')"),
            "cancel" => ("cancelled", "('queued','running','paused')"),
            "resume" => (
                "queued",
                "('paused','cancelled','failed','budget_exhausted')",
            ),
            _ => bail!("Unknown job action"),
        };
        Ok(self.db.execute(&format!("UPDATE jobs SET status=?,updated=? WHERE status IN {eligible} AND (? IS NULL OR id=?)"), params![status,now(),id,id])?)
    }
    pub fn active(&self, id: i64) -> Result<bool> {
        Ok(self.job(id)?.status == "running")
    }
    pub fn start(&self, id: i64) -> Result<()> {
        self.db.execute(
            "UPDATE jobs SET status='running',error=NULL,updated=? WHERE id=? AND status='queued'",
            params![now(), id],
        )?;
        Ok(())
    }
    pub fn progress(&self, id: i64, stage: &str, done: u64, total: u64) -> Result<()> {
        self.db.execute(
            "UPDATE jobs SET stage=?,done=?,total=?,updated=? WHERE id=? AND status='running'",
            params![
                stage,
                i64::try_from(done)?,
                i64::try_from(total)?,
                now(),
                id
            ],
        )?;
        Ok(())
    }
    pub fn event(&self, id: i64, level: &str, message: &str) -> Result<()> {
        self.db.execute(
            "INSERT INTO events(job,level,message,created) VALUES(?,?,?,?)",
            params![id, level, message, now()],
        )?;
        Ok(())
    }
    pub fn finish(
        &self,
        id: i64,
        status: &str,
        output: Option<&str>,
        error: Option<&str>,
    ) -> Result<()> {
        self.db.execute("UPDATE jobs SET status=?,stage=?,output=COALESCE(?,output),error=?,updated=? WHERE id=? AND status='running'",params![status,status,output,error,now(),id])?;
        Ok(())
    }
    pub fn events(&self, id: Option<i64>, limit: usize) -> Result<Vec<(i64, String, String)>> {
        let mut s = self.db.prepare("SELECT created,level,message FROM events WHERE (? IS NULL OR job=?) ORDER BY id DESC LIMIT ?")?;
        Ok(s.query_map(params![id, id, limit as i64], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?)
    }
    pub fn metadata(&self, document: &str) -> Result<Metadata> {
        let s: String = self.db.query_row(
            "SELECT metadata FROM documents WHERE id=?",
            [document],
            |r| r.get(0),
        )?;
        Ok(serde_json::from_str(&s)?)
    }
    /// Resolve the recorded original by content. A later import can have
    /// recovered intact bytes under a numbered name while preserving a damaged
    /// canonical file. Older jobs may only have a documents row.
    pub fn retained_input(&self, job: &Job) -> Result<Option<RetainedInput>> {
        let saved = self
            .db
            .query_row(
                "SELECT digest,original,format FROM job_inputs WHERE job=?",
                [job.id],
                input_row,
            )
            .optional()?;
        let document = match &job.document {
            Some(id) => Some(
                self.db
                    .query_row(
                        "SELECT digest,original,format FROM documents WHERE id=?",
                        [id],
                        input_row,
                    )
                    .context("Missing retained document record")?,
            ),
            None => None,
        };
        if let (Some(input), Some(doc)) = (&saved, &document) {
            anyhow::ensure!(
                input.digest == doc.digest && input.format == doc.format,
                "Job {} and its document disagree about the retained input",
                job.id
            );
        }
        let document_name = document.as_ref().map(|doc| doc.original.clone());
        let Some(mut input) = saved.or(document) else {
            return Ok(None);
        };
        let folder = self.root.join("originals");
        if self.gui() {
            anyhow::ensure!(
                folder.symlink_metadata()?.is_dir() && folder.canonicalize()? == folder,
                "Unexpected retained originals folder"
            );
        }
        let verified = |name: &str| -> Result<bool> {
            if Path::new(name).file_name().and_then(|s| s.to_str()) != Some(name) {
                return Ok(false);
            }
            let path = folder.join(name);
            match path.symlink_metadata() {
                Ok(info) if info.is_file() => {
                    #[cfg(unix)]
                    if self.gui() {
                        use std::os::unix::fs::MetadataExt;
                        anyhow::ensure!(info.nlink() == 1, "Unexpected link to a retained file");
                    }
                    Ok(crate::export::file_digest(&path)? == input.digest)
                }
                Ok(_) => Ok(false),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
                Err(err) => Err(err.into()),
            }
        };
        if verified(&input.original)? {
            return Ok(Some(input));
        }
        if let Some(other) = document_name
            && other != input.original
            && verified(&other)?
        {
            input.original = other;
            return Ok(Some(input));
        }
        // Include a retained replacement whose database transaction did not
        // finish, as well as those recorded by subsequent imports.
        let canonical = format!("{}.{}", input.digest, input.format);
        let prefix = format!("{}-", input.digest);
        let suffix = format!(".{}", input.format);
        for entry in std::fs::read_dir(&folder)? {
            let name = entry?.file_name();
            let Some(name) = name.to_str() else { continue };
            let numbered = name
                .strip_prefix(&prefix)
                .and_then(|s| s.strip_suffix(&suffix))
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
            if (name == canonical || numbered) && name != input.original && verified(name)? {
                input.original = name.to_owned();
                return Ok(Some(input));
            }
        }
        bail!(
            "No intact retained original matches BLAKE3 {} for job {}. Re-import the intact source to restore a verified copy.",
            input.digest,
            job.id
        )
    }

    pub fn original_path(&self, job: i64) -> Result<PathBuf> {
        let input = self
            .retained_input(&self.job(job)?)?
            .context("Job has no retained original")?;
        Ok(self.root.join("originals").join(input.original))
    }
    pub fn accepted(&self, job: i64, ordinal: u64) -> Result<Option<Segment>> {
        let raw: Option<String> = self
            .db
            .query_row(
                "SELECT payload FROM accepted WHERE job=? AND ordinal=?",
                params![job, i64::try_from(ordinal)?],
                |r| r.get(0),
            )
            .optional()?;
        raw.map(|s| serde_json::from_str(&s).map_err(Into::into))
            .transpose()
    }
    pub fn accept(&self, job: i64, ordinal: u64, segment: &Segment) -> Result<bool> {
        let changed = self.db.execute("INSERT OR REPLACE INTO accepted(job,ordinal,payload,needs_review) SELECT ?,?,?,? WHERE EXISTS(SELECT 1 FROM jobs WHERE id=? AND status='running')", params![job,i64::try_from(ordinal)?,serde_json::to_string(segment)?,!segment.findings.is_empty(),job])?;
        Ok(changed != 0)
    }
    pub fn cache(&self, key: &str, ttl_hours: u64) -> Result<Option<serde_json::Value>> {
        if ttl_hours == 0 {
            return Ok(None);
        }
        let raw: Option<String> = self
            .db
            .query_row(
                "SELECT payload FROM inference_cache WHERE key=? AND created>=?",
                params![
                    key,
                    now()
                        .saturating_sub(ttl_hours.saturating_mul(3600).min(i64::MAX as u64) as i64)
                ],
                |r| r.get(0),
            )
            .optional()?;
        raw.map(|s| serde_json::from_str(&s).map_err(Into::into))
            .transpose()
    }
    pub fn cache_put(&self, key: &str, payload: &serde_json::Value) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO inference_cache(key,payload,created) VALUES(?,?,?)",
            params![key, serde_json::to_string(payload)?, now()],
        )?;
        Ok(())
    }
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<serde_json::Value>> {
        let query = query.trim();
        let quoted = |s: &str| {
            let enclose = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
            let raw = enclose(s);
            let words = crate::passage::index_terms(s);
            if words == s {
                raw
            } else {
                format!("({raw} OR {})", enclose(&words))
            }
        };
        let query = if let Some(phrase) = query.strip_prefix('"').and_then(|s| s.strip_suffix('"'))
        {
            if phrase.trim().is_empty() {
                return Ok(vec![]);
            }
            quoted(phrase)
        } else {
            query
                .split_whitespace()
                .map(quoted)
                .collect::<Vec<_>>()
                .join(" AND ")
        };
        if query.is_empty() {
            return Ok(vec![]);
        }
        let mut statement = self.db.prepare(
            "SELECT job,ordinal,title,snippet(search_index,3,'','',' … ',32)
             FROM search_index WHERE search_index MATCH ? ORDER BY rank LIMIT ?",
        )?;
        let rows = statement.query_map(params![query, limit.min(1000) as i64], |row| {
            Ok(serde_json::json!({
                "schema": "librarian-search-hit-v1",
                "job": row.get::<_, i64>(0)?,
                "block": row.get::<_, i64>(1)?,
                "title": row.get::<_, String>(2)?,
                "snippet": row.get::<_, String>(3)?,
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
}

fn job_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Job> {
    Ok(Job {
        id: r.get(0)?,
        source: r.get(1)?,
        destination: r.get(2)?,
        status: r.get(3)?,
        stage: r.get(4)?,
        done: r.get(5)?,
        total: r.get(6)?,
        document: r.get(7)?,
        output: r.get(8)?,
        error: r.get(9)?,
        requests: r.get(10)?,
        cache_hits: r.get(11)?,
        input_tokens: r.get(12)?,
        output_tokens: r.get(13)?,
        cached_tokens: r.get(14)?,
        cost: r.get(15)?,
        created: r.get(16)?,
        updated: r.get(17)?,
    })
}
