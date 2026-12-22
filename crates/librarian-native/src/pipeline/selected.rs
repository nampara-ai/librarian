mod source;
pub use source::Source;

use crate::{
    budget,
    config::Config,
    profile::{self, Ai, Location},
    store::{Job, Library, WorkerLock, now},
};
use anyhow::{Result, bail, ensure};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::atomic::AtomicBool};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Extract,
    Clean,
}

impl Mode {
    pub fn of(config: &Config) -> Self {
        let p = &config.processing;
        if p.edit || p.classify || p.vision {
            Self::Clean
        } else {
            Self::Extract
        }
    }

    pub fn check(self, location: &Location, config: &Config) -> Result<()> {
        config.validate()?;
        ensure!(
            !config.processing.prepare_only,
            "Use the CLI to run a page preparation job"
        );
        ensure!(
            self == Self::of(config),
            "Select only documents that match this processing mode"
        );
        if self == Self::Clean {
            let active = Config::load(&location.config)?;
            ensure!(
                profile::provider_fingerprint(&active) == profile::provider_fingerprint(config)
                    && serde_json::json!(active.provider.credential)
                        == serde_json::json!(config.provider.credential),
                "This job does not match the current provider. Retry with the verified settings."
            );
            ensure!(
                profile::ai_state(location, config) == Ai::Ready,
                "This job needs a verified provider and an available key. Open Librarian Setup for this workspace."
            );
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    pub id: i64,
    pub revision: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    review: Option<Source>,
}

impl Reference {
    pub fn new(library: &Library, job: &Job, config: &Config) -> Result<Self> {
        Self::build(library, job, config, None)
    }

    pub fn review(library: &Library, job: &Job, config: &Config) -> Result<Self> {
        let source = Source::for_job(library, job, config)?;
        Self::build(library, job, config, Some(source))
    }

    pub fn source(&self) -> Option<&Source> {
        self.review.as_ref()
    }

    pub fn source_changed(&self, library: &Library) -> Result<bool> {
        let prior = Source::load(library, self.id)?;
        Ok(
            matches!((&self.review, prior), (Some(current), Some(original)) if !current.is_retained() && *current != original),
        )
    }

    fn build(
        library: &Library,
        job: &Job,
        config: &Config,
        review: Option<Source>,
    ) -> Result<Self> {
        let retained: Option<(String, String, String)> = library
            .db
            .query_row(
                "SELECT digest,original,format FROM job_inputs WHERE job=?",
                [job.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let content = serde_json::to_vec(&(
            &library.root,
            job.id,
            job.created,
            &job.status,
            &job.source,
            &job.destination,
            &job.document,
            retained,
            Source::load(library, job.id)?,
            &review,
            config,
        ))?;
        Ok(Self {
            id: job.id,
            revision: blake3::hash(&content).to_hex().to_string(),
            review,
        })
    }

    pub fn verify(&self, library: &Library, job: &Job, config: &Config) -> Result<()> {
        ensure!(
            *self == Self::build(library, job, config, self.review.clone())?,
            "Job {} changed. Refresh it and review the current settings.",
            self.id
        );
        Ok(())
    }
}

fn check_paths(library: &Library, job: &Job) -> Result<()> {
    let destination = Path::new(&job.destination);
    ensure!(
        destination.is_absolute()
            && destination.is_dir()
            && destination.canonicalize()? == destination
            && ["originals", "engines", "assets", ".librarian-work"]
                .iter()
                .all(|name| !destination.starts_with(library.root.join(name))),
        "The selected destination changed or points inside managed storage"
    );
    let retained: bool = library.db.query_row(
        "SELECT EXISTS(SELECT 1 FROM job_inputs WHERE job=?)",
        [job.id],
        |r| r.get(0),
    )?;
    if !retained && job.document.is_none() {
        let source = Path::new(&job.source);
        ensure!(
            source.is_absolute()
                && source.symlink_metadata()?.is_file()
                && source.canonicalize()? == source,
            "The selected source is missing, linked or no longer a regular file"
        );
    }
    let prior: Option<String> = library
        .db
        .query_row("SELECT path FROM publications WHERE job=?", [job.id], |r| {
            r.get(0)
        })
        .optional()?;
    if let Some(prior) = prior {
        let output = Path::new(&prior);
        ensure!(
            output.parent() == Some(destination)
                && output
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("md"))
                && (!output.try_exists()? || output.symlink_metadata()?.is_file()),
            "Unexpected publication path. Review the existing edition before retrying."
        );
    }
    Ok(())
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub jobs: Vec<Reference>,
    pub mode: Mode,
    #[serde(default)]
    pub resume: bool,
    #[serde(default)]
    pub authorize_ai: bool,
}

pub struct Batch<'a> {
    _guard: WorkerLock,
    library: &'a Library,
    location: &'a Location,
    jobs: Vec<Reference>,
    mode: Mode,
}

impl Selection {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            (1..=1000).contains(&self.jobs.len()),
            "Select 1 to 1,000 jobs"
        );
        ensure!(
            self.mode != Mode::Clean || self.authorize_ai,
            "Processing with a model needs explicit billing authorization"
        );
        let mut seen = std::collections::HashSet::new();
        for job in &self.jobs {
            ensure!(
                (1..=9_007_199_254_740_991).contains(&job.id)
                    && seen.insert(job.id)
                    && job.revision.len() == 64,
                "Select distinct, valid job references"
            );
        }
        Ok(())
    }

    pub fn reserve<'a>(
        mut self,
        library: &'a Library,
        location: &'a Location,
    ) -> Result<Batch<'a>> {
        self.validate()?;
        ensure!(library.root == location.root, "Workspace changed");
        self.jobs.sort_by_key(|r| r.id);
        let guard = library.reserve_worker()?;
        let tx = Transaction::new_unchecked(&library.db, TransactionBehavior::Immediate)?;
        for reference in &mut self.jobs {
            let id = reference.id;
            let mut job = library.job(id)?;
            let config = library.config(id)?;
            reference.verify(library, &job, &config)?;
            check_paths(library, &job)?;
            self.mode.check(location, &config)?;
            match job.status.as_str() {
                "queued" => {}
                "running" => {
                    tx.execute(
                        "UPDATE jobs SET status='queued',stage='recovering',updated=? WHERE id=? AND status='running'",
                        params![now(), id],
                    )?;
                }
                "paused" | "cancelled" | "failed" | "budget_exhausted" if self.resume => {
                    let result = budget::resume(library, Some(id))?;
                    if let Some(state) = result.blocked.first() {
                        bail!("Job {id}. {}", budget::explain(state));
                    }
                    ensure!(result.resumed == 1, "Job {id} could not resume");
                }
                _ => bail!("Job {id} is {}. Refresh before starting.", job.status),
            }
            if let Some(review) = reference.source() {
                review.save(library, id)?;
            }
            ensure!(
                self.mode == Mode::Extract || Source::load(library, id)?.is_some(),
                "Review this source before starting an AI job"
            );
            job.status = "queued".into();
            *reference = Reference::new(library, &job, &config)?;
        }
        tx.commit()?;
        Ok(Batch {
            _guard: guard,
            library,
            location,
            jobs: self.jobs,
            mode: self.mode,
        })
    }
}

impl Batch<'_> {
    pub fn ids(&self) -> Vec<i64> {
        self.jobs.iter().map(|r| r.id).collect()
    }

    fn claim(&self, reference: &Reference) -> Result<Option<Config>> {
        let id = reference.id;
        let tx = Transaction::new_unchecked(&self.library.db, TransactionBehavior::Immediate)?;
        let job = self.library.job(id)?;
        if job.status != "queued" {
            return Ok(None);
        }
        let config = self.library.config(id)?;
        let allowed = reference
            .verify(self.library, &job, &config)
            .and_then(|()| check_paths(self.library, &job))
            .and_then(|()| self.mode.check(self.location, &config));
        if let Err(error) = allowed {
            let message = error.to_string();
            tx.execute(
                "UPDATE jobs SET status='paused',error=?,updated=? WHERE id=? AND status='queued'",
                params![message, now(), id],
            )?;
            self.library.event(id, "warning", &message)?;
            tx.commit()?;
            return Ok(None);
        }
        self.library.start(id)?;
        tx.commit()?;
        Ok(Some(config))
    }

    pub async fn run(self) -> Result<()> {
        let stop = AtomicBool::new(false);
        let mut ocr = None;
        for reference in &self.jobs {
            if let Some(config) = self.claim(reference)? {
                super::run_job(
                    self.library,
                    reference.id,
                    &stop,
                    &mut ocr,
                    Some((config, self.mode)),
                )
                .await?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn local_selection_leaves_other_jobs_and_interrupted_model_work_untouched() -> Result<()>
    {
        let temp = tempfile::tempdir()?;
        let library = Library::open_for_gui(temp.path(), false)?;
        let location = Location::for_root(library.root.clone());
        let source = library.root.join("text.txt");
        std::fs::write(&source, "Only this local edition should be indexed.")?;
        let config = Config::default();
        let earlier = library.enqueue(&source, &library.root, &config)?;
        let interrupted = library.enqueue(&source, &library.root, &config)?;
        library.start(interrupted)?;
        let mut local = config.clone();
        local.processing.edit = false;
        local.processing.classify = false;
        local.processing.vision = false;
        let id = library.enqueue(&source, &library.root, &local)?;
        let reference = Reference::new(&library, &library.job(id)?, &local)?;
        let selection = |jobs| Selection {
            jobs,
            mode: Mode::Extract,
            resume: true,
            authorize_ai: false,
        };
        let paid = Reference::new(&library, &library.job(earlier)?, &config)?;
        assert!(
            selection(vec![reference.clone(), paid])
                .reserve(&library, &location)
                .is_err()
        );
        let batch = selection(vec![reference]).reserve(&library, &location)?;
        let later = library.enqueue(&source, &library.root, &config)?;
        batch.run().await?;
        assert_eq!(library.job(id)?.status, "complete");
        assert_eq!(library.job(id)?.requests, 0);
        assert_eq!(library.job(earlier)?.status, "queued");
        assert_eq!(library.job(interrupted)?.status, "running");
        assert_eq!(library.job(later)?.status, "queued");
        assert_eq!(library.search("indexed", 10)?.len(), 1);
        Ok(())
    }
}
