//! The fast pipeline's editor. The document becomes a pad of numbered lines,
//! cut into sections along its outline. Sections are surveyed side by side and
//! the surveys are merged into one brief. Then every section runs its own
//! rhythm, side by side with the others: an edit round, and check rounds
//! until the model confirms the section or the rounds run out. A round is one
//! request whose orientation card is rendered from the ledger, and every
//! command it returns is applied by the harness and recorded. A stopped job
//! resumes at the next round of every unfinished section.
use crate::{
    config::Config,
    pipeline::job_segment,
    provider::{ModelClient, OutputLimit, Request},
    store::{Library, now},
};
use anyhow::{Context, Result, bail};
use librarian_core::{
    clean::{self, Ledger},
    corpus::{Content, Segment},
    editor::{self, Brief, Card, Kind, Line, Outcome, Reply, Section},
};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// The pad and its sections, fixed when the job is planned.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Document {
    #[serde(default)]
    editor_version: Option<String>,
    lines: Vec<Line>,
    sections: Vec<Section>,
}

/// One round of one section, as recorded.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Step {
    pub round: usize,
    /// edit or check.
    pub kind: String,
    pub outcomes: Vec<Outcome>,
    pub done: bool,
    pub note: String,
    /// Why the round produced no usable reply, if it did not.
    pub problem: String,
}

/// The ledger row of one section.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct State {
    lines: Vec<Line>,
    allowed: Vec<u32>,
    next_id: u32,
    steps: Vec<Step>,
    finished: bool,
    confirmed: bool,
}

/// A reply that could not be read as commands.
#[derive(Debug)]
struct Unreadable(String);
impl std::fmt::Display for Unreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Unreadable {}

/// Build the pad and its sections, and plan one row per section. The plan is
/// a function of the extracted blocks and the section size, so a resumed job
/// plans the same rows.
pub fn plan(
    library: &Library,
    job: i64,
    blocks: Vec<Segment>,
    target: usize,
    transcript: bool,
) -> Result<u64> {
    // The transaction below commits both the original pad and its planned rows.
    // Reuse it on retry so earlier edits still address the same numbered lines
    // and a reader upgrade cannot change the evidence under a settled section.
    let existing: Option<i64> = library
        .db
        .query_row(
            "SELECT (SELECT count(*) FROM planned WHERE job=?1) FROM editor_documents WHERE job=?1",
            [job],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(count) = existing {
        return Ok(count as u64);
    }
    let mut findings: Vec<String> = Vec::new();
    for block in &blocks {
        for finding in &block.findings {
            if !findings.contains(finding) {
                findings.push(finding.clone());
            }
        }
    }
    let editor::SourcePad { lines, sources } =
        editor::pad_with_sources(&blocks).map_err(anyhow::Error::msg)?;
    let sections = editor::sections(&lines, target);
    let transaction = library.db.unchecked_transaction()?;
    library.db.execute(
        "INSERT OR REPLACE INTO editor_documents(job,payload) VALUES(?,?)",
        params![
            job,
            serde_json::to_string(&Document {
                editor_version: Some(
                    if transcript {
                        editor::VERSION
                    } else {
                        "editor-v1"
                    }
                    .to_owned()
                ),
                lines: lines.clone(),
                sections: sections.clone(),
            })?
        ],
    )?;
    for (n, section) in sections.iter().enumerate() {
        let first = sources.partition_point(|(_, span)| span.end <= section.start);
        let evidence = sources[first..]
            .iter()
            .take_while(|(_, span)| span.start < section.end)
            .flat_map(|(index, span)| {
                let pad_lines = Some([
                    lines[span.start.max(section.start)].id,
                    lines[span.end.min(section.end) - 1].id,
                ]);
                blocks[*index].evidence.iter().cloned().map(move |mut e| {
                    e.pad_lines = pad_lines;
                    e
                })
            })
            .collect();
        let segment = Segment {
            id: format!("section-{}", n + 1),
            content: Content::MarkdownProse {
                text: editor::render(&lines[section.start..section.end]),
            },
            evidence,
            findings: if n == 0 { findings.clone() } else { vec![] },
            continuation: lines[section.start].joined,
            tight_join: false,
            logical_part: None,
        };
        library.db.execute(
            "INSERT OR REPLACE INTO planned(job,ordinal,payload) VALUES(?,?,?)",
            params![job, n as i64, serde_json::to_string(&segment)?],
        )?;
    }
    library.db.execute(
        "DELETE FROM planned WHERE job=? AND ordinal>=?",
        params![job, sections.len() as i64],
    )?;
    transaction.commit()?;
    Ok(sections.len() as u64)
}

/// Everything a round needs, shared by every section of a job.
struct Run<'a> {
    library: &'a Library,
    job: i64,
    client: &'a ModelClient,
    config: &'a Config,
    document: Document,
    name: String,
    brief: Option<Brief>,
    glossary: Vec<(String, String)>,
    rounds: usize,
    stop: &'a AtomicBool,
    edited: AtomicUsize,
    finished: AtomicUsize,
    use_full_reply_budget: AtomicBool,
}

impl Run<'_> {
    /// Whether the provider enforces the schema, so that every field must be named.
    fn strict(&self) -> bool {
        self.config.provider.structured_output == "schema"
    }

    fn check_stop(&self) -> Result<()> {
        if self.stop.load(Ordering::Relaxed) || !self.library.active(self.job)? {
            bail!("Processing stopped; committed work is retained");
        }
        Ok(())
    }

    fn progress(&self) -> Result<()> {
        let total = self.document.sections.len();
        let edited = self.edited.load(Ordering::Relaxed);
        let finished = self.finished.load(Ordering::Relaxed);
        if edited < total {
            self.library
                .progress(self.job, "editing", edited as u64, total as u64)
        } else {
            self.library
                .progress(self.job, "checking", finished as u64, total as u64)
        }
    }

    fn original(&self, index: usize) -> &[Line] {
        let s = &self.document.sections[index];
        &self.document.lines[s.start..s.end]
    }

    fn card(&self, index: usize, round: usize, brief: bool) -> String {
        let count = self.document.sections.len();
        let before = if index > 0 {
            editor::edge(self.original(index - 1), 40, true)
        } else {
            String::new()
        };
        let after = if index + 1 < count {
            editor::edge(self.original(index + 1), 40, false)
        } else {
            String::new()
        };
        Card {
            document: &self.name,
            position: (index + 1, count),
            path: &self.document.sections[index].path,
            brief: if brief { self.brief.as_ref() } else { None },
            house_style: &self.config.processing.house_style,
            glossary: &self.glossary,
            before: &before,
            after: &after,
            round,
            rounds: self.rounds,
        }
        .render()
    }

    /// Ceiling on generated tokens for a section's reply: room for every line
    /// to be set anew, and no more than the configured maximum.
    fn cap(&self, index: usize) -> usize {
        (self.document.sections[index].words * 2 + 1024).min(self.config.provider.max_output_tokens)
    }

    async fn ask<T: serde::de::DeserializeOwned>(
        &self,
        task: &str,
        instructions: &str,
        input: Value,
        schema: Value,
        cap: usize,
    ) -> Result<std::result::Result<T, String>> {
        // A reasoning model may spend the short-section allowance before it
        // emits a single edit. Let the next request use the owner's configured
        // ceiling. Both attempts go through the usual budget and usage ledger.
        let maximum = self.config.provider.max_output_tokens;
        let mut limit = if self.use_full_reply_budget.load(Ordering::Relaxed) {
            maximum
        } else {
            cap.min(maximum)
        };
        let outcome = loop {
            let result = self
                .client
                .request_bounded(
                    self.library,
                    self.job,
                    Request {
                        task,
                        instructions,
                        context: None,
                        input: input.clone(),
                        schema: schema.clone(),
                        image: None,
                        validate: &|value| {
                            serde_json::from_value::<T>(value.clone())
                                .map(|_| ())
                                .map_err(|error| Unreadable(error.to_string()).into())
                        },
                    },
                    Some(limit),
                )
                .await;
            if limit < maximum
                && result
                    .as_ref()
                    .is_err_and(|e| e.downcast_ref::<OutputLimit>().is_some())
            {
                self.check_stop()?;
                self.use_full_reply_budget.store(true, Ordering::Relaxed);
                self.library.event(self.job, "info", &format!(
                    "The {task} reply reached its {limit}-token allowance. Retrying with the configured ceiling of {maximum}."
                ))?;
                limit = maximum;
                continue;
            }
            break result;
        };
        match outcome {
            Ok(value) => Ok(serde_json::from_value::<T>(value)
                .map_err(|error| format!("the reply did not match the schema: {error}"))),
            Err(error) if error.downcast_ref::<OutputLimit>().is_some() => Ok(Err(
                "the reply was cut off at the output limit. Send fewer commands, the most important first; the rest can follow in the next round".into(),
            )),
            Err(error) if error.downcast_ref::<Unreadable>().is_some() => Ok(Err(format!(
                "the reply did not match the schema: {error}"
            ))),
            // The reply came, but not in the shape asked for. The next round is
            // told so; the section is not given up.
            Err(error)
                if {
                    let text = format!("{error:#}");
                    text.contains("did not match the required JSON")
                        || text.starts_with("Provider JSON")
                } =>
            {
                Ok(Err(format!("the reply did not match the schema: {error:#}")))
            }
            Err(error) => Err(error),
        }
    }

    /// Survey every section and merge the surveys into the brief. Used when a
    /// document has more than one section; saved, so it is made once.
    async fn brief(&mut self) -> Result<()> {
        let saved: Option<String> = self
            .library
            .db
            .query_row(
                "SELECT payload FROM editor_briefs WHERE job=?",
                [self.job],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(saved) = saved {
            self.brief = Some(serde_json::from_str(&saved)?);
            return Ok(());
        }
        let total = self.document.sections.len();
        self.library
            .progress(self.job, "surveying", 0, total as u64)?;
        let surveyed = AtomicUsize::new(0);
        let this = &*self;
        let survey = |index: usize| {
            let surveyed = &surveyed;
            async move {
                this.check_stop()?;
                let input = Value::String(format!(
                    "{}\nPAD\n{}",
                    this.card(index, 0, false),
                    editor::show(this.original(index))
                ));
                let reply = this
                    .ask::<Brief>(
                        "editor_survey",
                        editor::SURVEY,
                        input,
                        editor::brief_schema(this.strict()),
                        1500,
                    )
                    .await?;
                let n = surveyed.fetch_add(1, Ordering::Relaxed) + 1;
                this.library
                    .progress(this.job, "surveying", n as u64, total as u64)?;
                anyhow::Ok(reply.ok())
            }
        };
        use futures::StreamExt;
        let surveys: Vec<Brief> = futures::stream::iter(0..total)
            .map(survey)
            .buffered(self.config.provider.concurrency)
            .collect::<Vec<_>>()
            .await
            .into_iter()
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .flatten()
            .collect();
        if surveys.is_empty() {
            self.library.event(
                self.job,
                "warning",
                "No section could be surveyed; editing without a brief",
            )?;
            return Ok(());
        }
        let merged = self
            .ask::<Brief>(
                "editor_brief",
                editor::BRIEF,
                json!({"document": self.name, "owner_terms": self.glossary, "notes": surveys}),
                editor::brief_schema(self.strict()),
                3000,
            )
            .await?;
        let brief = merged.unwrap_or_else(|_| {
            // The merge failed: take the surveys as they are.
            let mut brief = Brief {
                summary: surveys[0].summary.clone(),
                voice: surveys[0].voice.clone(),
                ..Default::default()
            };
            for survey in &surveys {
                for term in &survey.terms {
                    if !brief.terms.iter().any(|t| t.term == term.term) {
                        brief.terms.push(term.clone());
                    }
                }
                for pattern in &survey.patterns {
                    if !brief.patterns.contains(pattern) {
                        brief.patterns.push(pattern.clone());
                    }
                }
            }
            brief
        });
        self.library.db.execute(
            "INSERT OR REPLACE INTO editor_briefs(job,payload) VALUES(?,?)",
            params![self.job, serde_json::to_string(&brief)?],
        )?;
        self.library.event(
            self.job,
            "info",
            &format!(
                "Surveyed {}: {} and {} in the brief",
                plural(surveys.len(), "section"),
                plural(brief.terms.len(), "spelling"),
                plural(brief.patterns.len(), "error pattern")
            ),
        )?;
        self.brief = Some(brief);
        Ok(())
    }

    fn save(&self, index: usize, state: &State) -> Result<()> {
        self.library.db.execute(
            "INSERT OR REPLACE INTO editor_sections(job,section,state,round,payload,updated) VALUES(?,?,?,?,?,?)",
            params![
                self.job,
                index as i64,
                if state.finished { "done" } else { "open" },
                state.steps.len() as i64,
                serde_json::to_string(state)?,
                now()
            ],
        )?;
        Ok(())
    }

    /// The rhythm of one section: edit, then check and repair until the model
    /// confirms it or the rounds run out.
    async fn section(&self, index: usize) -> Result<()> {
        if self.library.accepted(self.job, index as u64)?.is_some() {
            self.edited.fetch_add(1, Ordering::Relaxed);
            self.finished.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        }
        let original = self.original(index).to_vec();
        let saved: Option<String> = self
            .library
            .db
            .query_row(
                "SELECT payload FROM editor_sections WHERE job=? AND section=?",
                params![self.job, index as i64],
                |r| r.get(0),
            )
            .optional()?;
        let mut state: State = match saved {
            Some(saved) => serde_json::from_str(&saved)?,
            None => State {
                lines: original.clone(),
                allowed: original.iter().map(|l| l.id).collect(),
                next_id: self.document.lines.len() as u32 + 1 + index as u32 * 100_000,
                ..Default::default()
            },
        };
        let editable = original.iter().any(|l| {
            !matches!(l.kind, Kind::Locked { .. }) && l.text.chars().any(char::is_alphanumeric)
        });
        if !editable {
            state.finished = true;
            state.confirmed = true;
        }
        if !state.steps.is_empty() {
            self.edited.fetch_add(1, Ordering::Relaxed);
        }
        while !state.finished {
            self.check_stop()?;
            let round = state.steps.len() + 1;
            let first = round == 1;
            let mut input = format!(
                "{}\nPAD\n{}",
                self.card(index, round, true),
                editor::show(&state.lines)
            );
            if !first {
                let hints = editor::hints(&original, &state.lines);
                input.push_str("\nCHANGES SO FAR\n");
                if hints.is_empty() {
                    input.push_str("none\n");
                }
                for hint in hints {
                    input.push_str(&hint);
                    input.push('\n');
                }
                if let Some(last) = state.steps.last() {
                    let failed: Vec<String> = last
                        .outcomes
                        .iter()
                        .filter(|o| !o.failed.is_empty())
                        .map(|o| format!("{} {}: {}", o.op.op, o.op.line, o.failed))
                        .collect();
                    if !failed.is_empty() || !last.problem.is_empty() {
                        input.push_str("\nLAST ROUND\n");
                        if !last.problem.is_empty() {
                            input.push_str(&last.problem);
                            input.push('\n');
                        }
                        for line in failed {
                            input.push_str(&line);
                            input.push('\n');
                        }
                    }
                }
            }
            let reply = self
                .ask::<Reply>(
                    if first { "editor_edit" } else { "editor_check" },
                    match (self.document.editor_version.as_deref(), first) {
                        (None | Some("editor-v1"), true) => editor::EDIT_V1,
                        (None | Some("editor-v1"), false) => editor::CHECK_V1,
                        (Some("editor-v2"), true) => editor::EDIT,
                        (Some("editor-v2"), false) => editor::CHECK,
                        (Some(version), _) => bail!("Unknown saved editing contract {version}"),
                    },
                    Value::String(input),
                    editor::reply_schema(self.strict()),
                    self.cap(index),
                )
                .await?;
            let before = state.lines.clone();
            let step = match reply {
                Ok(reply) => {
                    let outcomes = editor::apply(
                        &mut state.lines,
                        &original,
                        &mut state.allowed,
                        &mut state.next_id,
                        &reply.ops,
                    );
                    Step {
                        round,
                        kind: if first { "edit" } else { "check" }.into(),
                        outcomes,
                        done: reply.done,
                        note: reply.note,
                        problem: String::new(),
                    }
                }
                Err(problem) => Step {
                    round,
                    kind: if first { "edit" } else { "check" }.into(),
                    problem,
                    ..Default::default()
                },
            };
            let failed = step
                .outcomes
                .iter()
                .filter(|o| !o.failed.is_empty())
                .count();
            let changed = state.lines != before;
            // Settled when nothing is left failing and either the model says
            // the section is done or a round changed nothing, so that another
            // round cannot improve it. Edits are always checked once.
            let settled = step.problem.is_empty()
                && failed == 0
                && (step.done || !changed)
                && (!changed || !first);
            state.steps.push(step);
            if first {
                self.edited.fetch_add(1, Ordering::Relaxed);
            }
            if settled || round >= self.rounds {
                state.finished = true;
                state.confirmed = settled;
            }
            self.save(index, &state)?;
            self.progress()?;
        }
        self.finish(index, &original, &state)?;
        self.finished.fetch_add(1, Ordering::Relaxed);
        self.progress()?;
        Ok(())
    }

    /// Commit a finished section as the accepted text of its row.
    fn finish(&self, index: usize, original: &[Line], state: &State) -> Result<()> {
        let mut accepted = job_segment(self.library, self.job, index as u64)?
            .context("Missing planned section")?;
        let markdown = editor::render_with_sources(&state.lines, |line, bytes| {
            let evidence = &mut accepted.evidence;
            let range = [bytes.start as u64, bytes.end as u64];
            for source_line in line.original_lines() {
                let first =
                    evidence.partition_point(|e| e.pad_lines.is_some_and(|r| r[1] < source_line));
                for e in evidence[first..]
                    .iter_mut()
                    .take_while(|e| e.pad_lines.is_some_and(|r| r[0] <= source_line))
                {
                    if let Some(last) = e.edition_bytes.last_mut().filter(|r| r[1] >= range[0]) {
                        last[1] = range[1];
                    } else {
                        e.edition_bytes.push(range);
                    }
                }
            }
        });
        accepted.content = Content::MarkdownProse { text: markdown };
        let editable = original
            .iter()
            .any(|l| !matches!(l.kind, Kind::Locked { .. }));
        if editable && !state.confirmed {
            accepted.findings.push(format!(
                "The check rounds did not confirm section {} after {} rounds; read it",
                index + 1,
                state.steps.len()
            ));
        }
        let before = editor::render(original);
        let after = editor::render(&state.lines);
        let mut ledger = clean::account(&before, &after);
        if !ledger.measured {
            // Too large to align whole: account line by line.
            ledger = Ledger::default();
            for line in &state.lines {
                let first = original.iter().find(|o| o.id == line.id);
                let was = first.map(|o| o.text.as_str()).unwrap_or_default();
                let now = if line.deleted { "" } else { line.text.as_str() };
                ledger.add(&clean::account(was, now));
            }
        }
        let record = Record {
            section: index + 1,
            path: self.document.sections[index].path.clone(),
            words: self.document.sections[index].words,
            rounds: state.steps.len(),
            confirmed: state.confirmed || !editable,
            applied: state
                .steps
                .iter()
                .flat_map(|s| &s.outcomes)
                .filter(|o| o.failed.is_empty())
                .count(),
            failed: state
                .steps
                .iter()
                .flat_map(|s| &s.outcomes)
                .filter(|o| !o.failed.is_empty())
                .count(),
            notes: state
                .steps
                .iter()
                .flat_map(|s| [s.note.clone(), s.problem.clone()])
                .filter(|n| !n.trim().is_empty())
                .collect(),
            ledger,
        };
        let transaction = self.library.db.unchecked_transaction()?;
        if self.library.accept(self.job, index as u64, &accepted)? {
            self.library.db.execute(
                "INSERT OR REPLACE INTO clean_ledger(job,ordinal,payload,created) VALUES(?,?,?,?)",
                params![
                    self.job,
                    index as i64,
                    serde_json::to_string(&record)?,
                    now()
                ],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }
}

/// "1 section", "2 sections".
fn plural(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

/// What the editor did to one section, as stored.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    pub section: usize,
    pub path: Vec<String>,
    pub words: usize,
    pub rounds: usize,
    pub confirmed: bool,
    pub applied: usize,
    pub failed: usize,
    pub notes: Vec<String>,
    pub ledger: Ledger,
}

/// Edit every planned section. Finished sections are committed one by one,
/// so a stopped job resumes with the remainder, each at its next round.
pub async fn clean(
    library: &Library,
    job: i64,
    client: &ModelClient,
    config: &Config,
    count: u64,
    stop: &AtomicBool,
) -> Result<()> {
    let payload: String = library.db.query_row(
        "SELECT payload FROM editor_documents WHERE job=?",
        [job],
        |r| r.get(0),
    )?;
    let document: Document = serde_json::from_str(&payload)?;
    if document.sections.len() as u64 != count {
        bail!("The planned sections do not match the document; run the job again");
    }
    let state = library.job(job)?;
    let name = std::path::Path::new(&state.source)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut run = Run {
        library,
        job,
        client,
        config,
        document,
        name,
        brief: None,
        glossary: config
            .processing
            .glossary
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        rounds: 1 + config.processing.edit_rounds,
        stop,
        edited: AtomicUsize::new(0),
        finished: AtomicUsize::new(0),
        use_full_reply_budget: AtomicBool::new(false),
    };
    if !config.processing.edit {
        for index in 0..count {
            if library.accepted(job, index)?.is_none() {
                let segment =
                    job_segment(library, job, index)?.context("Missing planned section")?;
                library.accept(job, index, &segment)?;
            }
        }
        return Ok(());
    }
    let started = std::time::Instant::now();
    if run.document.sections.len() > 1 {
        run.brief().await?;
    }
    let run = &run;
    run.progress()?;
    use futures::StreamExt;
    let mut sections = futures::stream::iter(0..count as usize)
        .map(|index| run.section(index))
        .buffer_unordered(config.provider.concurrency);
    while let Some(result) = sections.next().await {
        result?;
    }
    drop(sections);
    let report = report(library, job)?;
    library.event(
        job,
        "info",
        &format!(
            "Edited {} in {:.1} s: {} applied, {} not applied, {} in all; {} confirmed by a check. Of {} source words, {} kept, {} repaired, {} removed as debris or filler, {} otherwise removed; {} added.",
            plural(report.sections as usize, "section"),
            started.elapsed().as_secs_f64(),
            plural(report.applied as usize, "command"),
            report.failed,
            plural(report.rounds as usize, "round"),
            report.sections - report.unconfirmed,
            report.totals.source_words,
            report.totals.kept,
            report.totals.respelled + report.totals.joined + report.totals.replaced,
            report.totals.fillers_removed + report.totals.repeats_removed,
            report.totals.removed,
            report.totals.inserted
        ),
    )?;
    Ok(())
}

/// The account of a job: totals, and what changed section by section.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Report {
    pub sections: u64,
    pub rounds: u64,
    pub applied: u64,
    pub failed: u64,
    pub unconfirmed: u64,
    pub totals: Ledger,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Item {
    pub section: u64,
    pub path: Vec<String>,
    pub rounds: u64,
    pub confirmed: bool,
    pub notes: Vec<String>,
    pub changes: Vec<clean::Change>,
}

pub fn report(library: &Library, job: i64) -> Result<Report> {
    let mut query = library
        .db
        .prepare("SELECT ordinal,payload FROM clean_ledger WHERE job=? ORDER BY ordinal")?;
    let rows = query.query_map([job], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let mut report = Report::default();
    for row in rows {
        let (ordinal, payload) = row?;
        let record: Record = serde_json::from_str(&payload)?;
        report.sections += 1;
        report.rounds += record.rounds as u64;
        report.applied += record.applied as u64;
        report.failed += record.failed as u64;
        report.unconfirmed += u64::from(!record.confirmed);
        report.totals.add(&record.ledger);
        report.items.push(Item {
            section: ordinal as u64 + 1,
            path: record.path,
            rounds: record.rounds as u64,
            confirmed: record.confirmed,
            notes: record.notes,
            changes: record.ledger.changes,
        });
    }
    Ok(report)
}

/// The report as plain text, for the command line and the reading screen.
pub fn report_text(report: &Report) -> String {
    let t = &report.totals;
    if report.sections == 0 {
        return "No editing record is kept for this job. Records are kept by the fast pipeline."
            .into();
    }
    let mut text = format!(
        "Sections edited: {}\nRounds: {}\nCommands applied: {}\nCommands not applied: {}\nSections not confirmed by a check: {}\n\n\
         Source words: {}\nWords in the result: {}\nKept unchanged: {}\nSpelling repaired: {}\n\
         Split or joined words repaired: {}\nReplaced by a different word: {}\n\
         Fillers and stutters removed: {}\nRepeated runs removed: {}\nOther words removed: {}\nWords added: {}\n",
        report.sections,
        report.rounds,
        report.applied,
        report.failed,
        report.unconfirmed,
        t.source_words,
        t.output_words,
        t.kept,
        t.respelled,
        t.joined,
        t.replaced,
        t.fillers_removed,
        t.repeats_removed,
        t.removed,
        t.inserted,
    );
    for item in &report.items {
        text.push_str(&format!(
            "\nSection {}{} · {} round{}{}\n",
            item.section,
            if item.path.is_empty() {
                String::new()
            } else {
                format!(" · {}", item.path.join(" › "))
            },
            item.rounds,
            if item.rounds == 1 { "" } else { "s" },
            if item.confirmed {
                ""
            } else {
                " · not confirmed"
            }
        ));
        for note in &item.notes {
            text.push_str(&format!("  note: {note}\n"));
        }
        for change in &item.changes {
            match change.kind.as_str() {
                "replaced" | "respelled" | "joined" => text.push_str(&format!(
                    "  \"{}\" became \"{}\"\n",
                    change.before, change.after
                )),
                "removed" => text.push_str(&format!("  removed \"{}\"\n", change.before)),
                _ => text.push_str(&format!("  added \"{}\"\n", change.after)),
            }
        }
    }
    text
}
