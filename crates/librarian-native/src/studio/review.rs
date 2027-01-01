//! Decisions are hints on a fresh plan. A saved edition never supplies
//! replacement text or target IDs for an edit to the source project.
use super::{Project, ScanEvidence, storage};
use anyhow::{Context, Result, ensure};
use librarian_core::studio::digest;
use librarian_core::studio::{
    Change, Patch, SourceMap,
    clean::{self, Question, Unresolved},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{ErrorKind, Read},
    path::Path,
};

/// Untrusted bookmarks, never instructions to select or apply a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    Keep,
    Later,
}

pub(super) const RECEIPT_LIMIT: u64 = 64 * 1024 * 1024;
pub(super) const REVIEW_LIMIT: u64 = 128 * 1024 * 1024;

const MARK_BYTES: u64 = 8 << 20;
const MARK_COUNT: usize = 65_536;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MarkFile {
    source_blake3: String,
    // Chain writes so even resetting the same bookmark invalidates old views.
    previous_blake3: String,
    marks: Vec<(String, Mark)>,
}

fn question_key(question: &Question) -> Result<String> {
    let mut hash = blake3::Hasher::new();
    serde_json::to_writer(&mut hash, question.identity())?;
    Ok(hash.finalize().to_hex().to_string())
}

/// Recheck only the replacements that match a current review question.
/// Earlier replacements in the same block can change every output offset.
pub(super) fn check_redo(
    map: &SourceMap,
    saved: &BTreeMap<String, Mark>,
    changes: &[Change],
) -> Result<()> {
    let mut ranges = BTreeMap::new();
    for change in changes {
        let Change::Text {
            id,
            before,
            after,
            edits: Some(edits),
        } = change
        else {
            continue;
        };
        let (mut old_at, mut new_at) = (0usize, 0usize);
        for edit in edits {
            let out = edit
                .start
                .checked_sub(old_at)
                .and_then(|gap| new_at.checked_add(gap))
                .context("Invalid redo offsets")?;
            let from = before
                .get(edit.start..edit.end)
                .context("Invalid redo input")?;
            let to = after
                .get(out..edit.new_end)
                .context("Invalid redo output")?;
            ranges.insert((id.as_str(), edit.start), (from, to));
            (old_at, new_at) = (edit.end, edit.new_end);
        }
    }
    for (i, q) in clean::plan(map).questions.iter().enumerate() {
        if ranges.get(&(q.block.as_str(), q.offset))
            == Some(&(q.current.as_str(), q.alternative.as_str()))
        {
            ensure!(
                !saved.contains_key(&question_key(q)?),
                "Clear the Keep or Later bookmark on question {} before redoing this correction.",
                i + 1
            );
        }
    }
    Ok(())
}

fn mark_bytes(dir: &Path) -> Result<Option<Vec<u8>>> {
    storage::check_dir(dir)?;
    let path = dir.join("marks.json");
    match path.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
        Ok(meta) => {
            ensure!(meta.is_file(), "Expected a regular marks.json file");
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                ensure!(meta.nlink() == 1, "Refusing a linked marks.json file");
            }
            Ok(Some(read(&path, MARK_BYTES)?))
        }
    }
}

fn mark_revision(bytes: Option<&[u8]>) -> String {
    blake3::hash(bytes.unwrap_or_default()).to_hex().to_string()
}

pub(super) fn ensure_current(dir: &Path, expected: &str) -> Result<()> {
    ensure!(
        mark_revision(mark_bytes(dir)?.as_deref()) == expected,
        super::ProjectError::MarksChanged
    );
    Ok(())
}

pub(super) fn check_locked(locked: &storage::LockedProject<'_>, expected: &str) -> Result<bool> {
    let current = locked.stamp("marks.json", MARK_BYTES)?;
    let empty = mark_revision(None);
    ensure!(
        current.as_deref().unwrap_or(&empty) == expected,
        super::ProjectError::MarksChanged
    );
    Ok(current.is_some())
}

fn publish_marks(
    locked: storage::LockedProject<'_>,
    revision: &str,
    expected: &str,
    file: &MarkFile,
) -> Result<String> {
    let bytes = serde_json::to_vec(file)?;
    ensure!(bytes.len() as u64 <= MARK_BYTES, "Too many bookmarks");
    let next = mark_revision(Some(&bytes));
    locked.publish(
        "marks.json",
        &bytes,
        revision,
        |lock| check_locked(lock, expected),
        super::ProjectError::MarksPublished(next.clone()),
    )?;
    Ok(next)
}

fn question_numbers(indices: &[usize], count: usize) -> Result<BTreeSet<usize>> {
    ensure!(
        !indices.is_empty() && indices.len() <= count,
        "Choose at least one valid question, each only once"
    );
    let selected = indices.iter().copied().collect::<BTreeSet<_>>();
    ensure!(indices.len() == selected.len(), "Choose each question once");
    ensure!(
        selected.iter().all(|n| (1..=count).contains(n)),
        "Question numbers are one-based and must be in the current plan"
    );
    Ok(selected)
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Disposition {
    Recommend,
    Keep,
    Review,
}

impl Disposition {
    // Both an exported pair and a live replay must honor the controls
    // actually recorded at decision time, independent of current marks.
    fn agrees(self, manual: bool, mark: Option<Mark>, held: bool) -> bool {
        if manual || mark == Some(Mark::Later) {
            return self == Self::Review;
        }
        let allowed = mark.is_none() || self == Self::Keep;
        allowed && (!held || self == Self::Review)
    }
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GuidanceKind {
    Manual,
    InspectSource,
    HumanMark,
    Abstain,
    InvalidAnswer,
    Votes,
    Likelihood,
    Unknown,
}

/// Additional gate for selecting saved recommendations as a group. It
/// never changes the historical proposal, the user's marks or manual edits.
#[derive(Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BatchEvidence {
    Supported,
    Insufficient,
    Contested,
}

#[derive(Clone, Copy, Serialize)]
pub struct Guidance {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batch: Option<BatchEvidence>,
    pub kind: GuidanceKind,
    /// At cleanup time. Older editions may have only aggregate counts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cached: Option<bool>,
    pub mark_then: Option<Mark>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held: Option<Disposition>,
    /// Current plan, independent of the mark in force at cleanup. A mark
    /// can be cleared in place without reloading the assessment.
    pub both_require_review: bool,
}

impl Guidance {
    /// Historical holds and current two-way conflicts need a source check
    /// when unmarked. Only a historical model hold carries a preference.
    pub fn needs_source_check(self) -> bool {
        self.both_require_review
            || self.held.is_some()
            || matches!(self.kind, GuidanceKind::InspectSource)
    }
}

// A failed alignment can involve hidden text. Preserve positions for
// inspection without copying either transcription into an edition.
#[derive(Serialize)]
pub(super) struct InspectionNotice {
    page: u32,
    reason: &'static str,
}

pub(super) fn notices(rows: &[Unresolved]) -> Vec<InspectionNotice> {
    rows.iter()
        .map(|u| InspectionNotice {
            page: u.page,
            reason: u.reason,
        })
        .collect()
}

fn inspection_notices<S: serde::Serializer>(rows: &[Unresolved], s: S) -> Result<S::Ok, S::Error> {
    notices(rows).serialize(s)
}

#[derive(Serialize)]
pub struct ReviewSheet {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub optical_evidence: Option<ScanEvidence>,
    /// Indexed by question. Missing when no assessment is attached.
    pub origins: Vec<Option<Guidance>>,
    /// Per question, independent of bookmarks. Includes current two-way
    /// conflicts outside the scope of any attached historical review.
    pub source_checks: Vec<bool>,
    pub plan_id: String,
    pub revision: String,
    pub source_blake3: String,
    pub questions: Vec<Question>,
    pub decisions: Vec<Option<Disposition>>,
    pub marks: Vec<Option<Mark>>,
    pub mark_revision: String,
    pub settled: Vec<clean::Settled>,
    #[serde(serialize_with = "inspection_notices")]
    pub unresolved: Vec<Unresolved>,
    pub unaligned: usize,
    /// For the private review UI only. Neither the standard report nor an
    /// inference request carries these additional source readings.
    #[serde(skip)]
    pub alignment: clean::AlignmentDiagnostics,
    pub protected_blocks: usize,
    pub conflicts: usize,
}

/// Only identities and pins survive a resident plan request. The keys carry
/// no candidate text and cannot be used to accept a correction.
pub struct BookmarkPlan {
    source: String,
    revision: String,
    plan_id: String,
    stamp: String,
    keys: Vec<String>,
}

impl BookmarkPlan {
    pub fn matches(&self, plan_id: &str, stamp: &str) -> bool {
        self.plan_id == plan_id && self.stamp == stamp
    }
}

impl ReviewSheet {
    /// Only an explicit private request includes the original readings.
    pub fn plan_json(&self, include_alignment: bool) -> Result<Value> {
        let mut payload = serde_json::to_value(self)?;
        if include_alignment {
            payload["unresolved"] = serde_json::to_value(&self.unresolved)?;
            let mut extra = Vec::with_capacity(self.alignment.non_ocr.len());
            for failure in &self.alignment.non_ocr {
                let mut row = serde_json::to_value(failure.review_row())?;
                row["source"] = serde_json::to_value(failure.source)?;
                extra.push(row);
            }
            payload["alignment"] = serde_json::json!({
                "unresolved_indices": self.alignment.unresolved_indices,
                "non_ocr": extra,
            });
        }
        Ok(payload)
    }
}

fn read(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    storage::regular(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= limit,
        "Review artifact exceeds the supported size"
    );
    Ok(bytes)
}

#[derive(Deserialize)]
struct Receipt {
    source_blake3: String,
    revision: String,
    #[serde(default, deserialize_with = "markdown_digest")]
    markdown_blake3: Option<String>,
    text_blake3: String,
    patch_blake3: String,
    review_blake3: String,
}

// Text-only exports omit this field. A present but null claim is not an omission.
fn markdown_digest<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    String::deserialize(deserializer).map(Some)
}

fn check_member(folder: &Path, name: &'static str, expected: &str) -> Result<()> {
    let mut file = storage::regular(&folder.join(name))?;
    ensure!(
        crate::export::stream_digest(&mut file)? == expected,
        "{name} does not match the edition receipt"
    );
    Ok(())
}

#[derive(Deserialize)]
struct Audit {
    schema: String,
    revision: String,
    source_blake3: String,
    page: Option<u32>,
    decisions: Vec<Assessment>,
    profile: Option<Value>,
    protocol: Option<Value>,
    vote_order: Option<Value>,
    delta_direction: Option<Value>,
    backend: Option<Value>,
    submitted_calls: Option<Value>,
    reused_pairs: Option<Value>,
    coverage: Option<Value>,
}

// Review needs the recorded comparisons. Standalone verification keeps
// only their presence and the exact input spans required by the patch.
#[derive(Deserialize)]
pub(super) struct Assessment<Q = Value, E = Value> {
    pub(super) question: Q,
    unscored: Option<Value>,
    readings: Option<E>,
    alternative_mean_log_odds: Option<E>,
    cached: Option<E>,
    disposition: Option<super::proof::Abstention>,
    pub(super) decision: Disposition,
    pub(super) human_mark: Option<Mark>,
    votes: Option<E>,
    likelihood: Option<E>,
    first_only: Option<E>,
    held: Option<E>,
}

impl<Q, E> Assessment<Q, E> {
    fn skipped_source_check(&self) -> bool {
        self.unscored.as_ref().and_then(Value::as_str) == Some("both_require_review")
    }

    pub(super) fn check_controls(&self, manual: bool) -> Result<()> {
        ensure!(
            self.decision.agrees(
                manual,
                self.human_mark,
                self.disposition.is_some() || self.unscored.is_some() || self.held.is_some()
            ),
            "Recorded decision contradicts a manual check, bookmark or withheld comparison"
        );
        if self.skipped_source_check() {
            ensure!(
                !manual
                    && self.human_mark.is_none()
                    && self.cached.is_none()
                    && self.disposition.is_none()
                    && self.votes.is_none()
                    && self.likelihood.is_none()
                    && self.held.is_none()
                    && self.readings.is_none()
                    && self.alternative_mean_log_odds.is_none()
                    && self.first_only.is_none(),
                "Conflicting evidence in a skipped source check. Run cleanup again."
            );
        }
        Ok(())
    }
}

impl Assessment {
    fn held(&self, kind: GuidanceKind) -> Option<Disposition> {
        let held = self.held.as_ref()?;
        if self.decision != Disposition::Review
            || !matches!(kind, GuidanceKind::Votes | GuidanceKind::Likelihood)
            || held.get("reason")?.as_str()? != "plausible_readings"
        {
            return None;
        }
        match held.get("model_decision")?.as_str()? {
            "keep" => Some(Disposition::Keep),
            "recommend" => Some(Disposition::Recommend),
            _ => None,
        }
    }

    // Describe the recorded evidence, not a fresh call or a replay of adjudication.
    // Unrecognized optional evidence must not break older editions.
    fn origin(&self, manual: bool, comparisons_possible: bool) -> GuidanceKind {
        use super::proof::{Abstention, Vote};
        if manual {
            return GuidanceKind::Manual;
        }
        if self.human_mark.is_some() {
            return GuidanceKind::HumanMark;
        }
        if self.unscored.is_some() {
            return if self.skipped_source_check() {
                GuidanceKind::InspectSource
            } else {
                GuidanceKind::Unknown
            };
        }
        match self.disposition {
            Some(Abstention::InvalidAnswer) => return GuidanceKind::InvalidAnswer,
            Some(Abstention::Abstain) => return GuidanceKind::Abstain,
            None => {}
        }
        if !comparisons_possible || self.first_only.is_some() {
            return GuidanceKind::Unknown;
        }
        match (&self.votes, &self.likelihood) {
            (Some(pair), None) if <[Vote; 2]>::deserialize(pair).is_ok() => {
                if (0usize..2).all(|i| matches!(pair[i]["answer"].as_str(), Some("a" | "b"))) {
                    GuidanceKind::Votes
                } else {
                    GuidanceKind::Unknown
                }
            }
            (None, Some(score))
                if score.is_object()
                    && super::rank::Score::deserialize(score).is_ok_and(|s| s.valid()) =>
            {
                GuidanceKind::Likelihood
            }
            _ => GuidanceKind::Unknown,
        }
    }
}

// Treat the new fields as optional evidence. An older or inconsistent report
// still supplies its decisions, but aggregate reuse cannot identify a row.
fn check_cache_labels(
    origins: &mut [Option<Guidance>],
    coverage: Option<&Value>,
    calls: Option<u64>,
    reused: Option<u64>,
) {
    let (mut fresh, mut cached, mut minimum_calls) = (0u64, 0u64, 0u64);
    let mut complete = true;
    let mut unlabeled = 0u64;
    let mut unlabeled_votes = 0u64;
    for g in origins.iter().flatten() {
        let cost = match g.kind {
            GuidanceKind::Votes => 2,
            GuidanceKind::Likelihood => 1,
            _ => {
                complete &= g.cached.is_none();
                continue;
            }
        };
        match g.cached {
            Some(true) => cached += 1,
            Some(false) => {
                fresh += 1;
                minimum_calls += cost;
            }
            None => {
                complete = false;
                unlabeled += 1;
                unlabeled_votes += u64::from(cost == 2);
            }
        }
    }
    let reported = |key: &str| coverage.and_then(|c| c.get(key)?.as_u64());
    let fresh_count = reported("fresh_comparisons");
    let cached_count = reported("cached_comparisons");
    if complete
        && reused == Some(cached)
        && calls.is_some_and(|n| n >= minimum_calls)
        && fresh_count == Some(fresh)
        && cached_count == Some(cached)
    {
        return;
    }
    // Missing legacy labels do not discredit a recommendation. Explicit
    // totals must still make the evidenced comparisons possible. Give
    // unlabeled two-call votes first claim on available cache hits.
    let hits = cached_count.into_iter().chain(reused).min();
    let available = hits.map_or(unlabeled, |n| n.saturating_sub(cached));
    let required_fresh = unlabeled.saturating_sub(available);
    let required_calls = minimum_calls + required_fresh + unlabeled_votes.saturating_sub(available);
    let inconsistent = hits.is_some_and(|n| n < cached)
        || calls.is_some_and(|n| n < required_calls)
        || fresh_count.is_some_and(|n| n < fresh + required_fresh)
        || fresh_count.zip(calls).is_some_and(|(n, sent)| n > sent)
        || cached_count.zip(reused).is_some_and(|(n, used)| n != used)
        || (complete
            && (fresh_count.is_some_and(|n| n != fresh) || hits.is_some_and(|n| n != cached)));
    for g in origins.iter_mut().flatten() {
        g.cached = None;
        if inconsistent && g.batch == Some(BatchEvidence::Supported) {
            g.batch = Some(BatchEvidence::Insufficient);
        }
    }
}

fn plan_id(revision: &str, questions: &[Question]) -> Result<String> {
    let mut hash = blake3::Hasher::new();
    serde_json::to_writer(&mut hash, &(revision, questions))?;
    Ok(hash.finalize().to_hex().to_string())
}

/// The covered questions at publication. A scoped edition can omit
/// questions on other pages, and an absent mark is itself meaningful.
pub(super) struct PublishedMarks {
    revision: String,
    covered: Vec<(String, Option<Mark>)>,
}

impl PublishedMarks {
    /// Called inside the final project lock, using the same read for the
    /// revision check and the individual choices.
    pub(super) fn current(&self, dir: &Path, source: &str) -> Result<bool> {
        let (saved, revision) = saved_marks(dir, source)?;
        if self.revision != revision {
            return Ok(false);
        }
        ensure!(
            self.covered
                .iter()
                .all(|(key, mark)| saved.get(key).copied() == *mark),
            "The saved review disagrees with the matching project bookmarks"
        );
        Ok(true)
    }
}

struct RecordedReview {
    publication: Option<String>,
    decisions: Vec<Option<Disposition>>,
    history: Vec<Option<Mark>>,
    origins: Vec<Option<Guidance>>,
    usage: Option<clean::Usage>,
}

/// Keep the entire source's history: undo can restore an absent question.
pub(super) fn saved_marks(dir: &Path, source: &str) -> Result<(BTreeMap<String, Mark>, String)> {
    let bytes = mark_bytes(dir)?;
    let revision = mark_revision(bytes.as_deref());
    let mut saved = BTreeMap::new();
    let Some(bytes) = bytes else {
        return Ok((saved, revision));
    };
    let file: MarkFile = serde_json::from_slice(&bytes).context("Invalid marks.json")?;
    ensure!(
        digest(&file.source_blake3)
            && digest(&file.previous_blake3)
            && file.marks.len() <= MARK_COUNT,
        "Invalid bookmark header or count"
    );
    for (key, mark) in file.marks {
        ensure!(
            digest(&key) && saved.insert(key, mark).is_none(),
            "Invalid or duplicate bookmark"
        );
    }
    if file.source_blake3 != source {
        saved.clear();
    }
    Ok((saved, revision))
}

impl Project {
    /// Attach bookmarks to a plan from this source, independently of edition decisions.
    pub fn marks_for(&self, questions: &[Question]) -> Result<(Vec<Option<Mark>>, String)> {
        let (saved, revision) = saved_marks(&self.dir, &self.version.source_blake3)?;
        let mut marks = vec![None; questions.len()];
        if !saved.is_empty() {
            for (question, slot) in questions.iter().zip(&mut marks) {
                *slot = saved.get(&question_key(question)?).copied();
            }
        }
        Ok((marks, revision))
    }

    /// Change only the operator's bookmarks. Numbers refer to the full review sheet.
    pub fn mark(
        &self,
        plan_id: &str,
        expected_marks: &str,
        indices: &[usize],
        mark: Option<Mark>,
    ) -> Result<String> {
        let sheet = self.review(None)?;
        ensure!(
            sheet.plan_id == plan_id,
            "Question list changed. Reload the review."
        );
        ensure!(
            sheet.mark_revision == expected_marks,
            super::ProjectError::MarksChanged
        );
        self.mark_sheet(&sheet, indices, mark)
    }

    /// For an interactive client already holding an exact plan. A supplied
    /// bookmark can never change text, grant approval or select an edit.
    pub fn mark_sheet(
        &self,
        sheet: &ReviewSheet,
        indices: &[usize],
        mark: Option<Mark>,
    ) -> Result<String> {
        self.mark_prepared(&mut self.prepare_marks(sheet)?, indices, mark)
    }

    pub(super) fn check_sheet(&self, sheet: &ReviewSheet) -> Result<()> {
        ensure!(
            sheet.source_blake3 == self.version.source_blake3
                && sheet.revision == self.version.revision
                && sheet.plan_id == plan_id(&sheet.revision, &sheet.questions)?,
            "Question list changed. Reload the review."
        );
        Ok(())
    }

    /// Hash the sheet once, before taking the write lock. Neither the
    /// renderer nor the on-disk bookmarks get to supply the key order.
    pub fn prepare_marks(&self, sheet: &ReviewSheet) -> Result<BookmarkPlan> {
        self.check_sheet(sheet)?;
        let keys = sheet
            .questions
            .iter()
            .map(question_key)
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            keys.iter().collect::<BTreeSet<_>>().len() == keys.len(),
            "Cannot bookmark indistinguishable questions"
        );
        Ok(BookmarkPlan {
            source: sheet.source_blake3.clone(),
            revision: sheet.revision.clone(),
            plan_id: sheet.plan_id.clone(),
            stamp: sheet.mark_revision.clone(),
            keys,
        })
    }

    pub fn mark_prepared(
        &self,
        plan: &mut BookmarkPlan,
        indices: &[usize],
        mark: Option<Mark>,
    ) -> Result<String> {
        self.check_readings()?;
        ensure!(
            plan.source == self.version.source_blake3 && plan.revision == self.version.revision,
            super::ProjectError::Stale
        );
        let stamp = self.with_writer(|locked| {
            let (mut saved, revision) = saved_marks(&self.dir, &self.version.source_blake3)?;
            ensure!(revision == plan.stamp, super::ProjectError::MarksChanged);
            for number in question_numbers(indices, plan.keys.len())? {
                let key = &plan.keys[number - 1];
                if let Some(value) = mark {
                    saved.insert(key.clone(), value);
                    ensure!(saved.len() <= MARK_COUNT, "Too many bookmarks");
                } else {
                    saved.remove(key);
                }
            }
            let file = MarkFile {
                source_blake3: plan.source.clone(),
                previous_blake3: revision.clone(),
                marks: saved.into_iter().collect(),
            };
            publish_marks(locked, &self.version.revision, &revision, &file)
        })?;
        plan.stamp.clone_from(&stamp);
        Ok(stamp)
    }

    /// Called while publication holds the parent read lock. An unchanged
    /// question keeps its mark. New evidence invalidates its digest.
    pub(super) fn copy_marks(&self, target: &Path) -> Result<()> {
        if let Some(data) = mark_bytes(&self.dir)? {
            let (_, revision) = self.marks_for(&[])?;
            ensure!(
                revision == mark_revision(Some(&data)),
                "Bookmarks changed during copy"
            );
            storage::write(&target.join("marks.json"), &data)?;
        }
        Ok(())
    }

    /// Rebuild the current candidate set. Only match a report that covers
    /// the same revision and exactly the same questions for its stated scope.
    pub fn review(&self, edition: Option<&Path>) -> Result<ReviewSheet> {
        let (mut sheet, _) = self.review_with_history(edition)?;
        // Preserve the existing session projection, including suppression of
        // recommendations under live bookmarks.
        for (decision, mark) in sheet.decisions.iter_mut().zip(&sheet.marks) {
            if mark.is_some() && *decision == Some(Disposition::Recommend) {
                *decision = None;
            }
        }
        Ok(sheet)
    }

    /// Return the validated audit decisions before live bookmark suppression,
    /// plus the human marks at cleanup time in the same plan order.
    pub fn review_with_history(
        &self,
        edition: Option<&Path>,
    ) -> Result<(ReviewSheet, Vec<Option<Mark>>)> {
        self.check_readings()?;
        let (plan, alignment) = clean::plan_with_diagnostics(&self.map);
        let RecordedReview {
            decisions,
            history,
            origins,
            mut usage,
            publication,
        } = self.recorded_review(edition, None, &plan)?;
        // An edition may cover only one page. Keep its recorded votes
        // separate from the checks that still apply on every other page.
        let source_checks = plan
            .questions
            .iter()
            .zip(&origins)
            .map(|(q, origin)| match origin {
                Some(g) => g.needs_source_check(),
                None => {
                    !q.review
                        && usage
                            .get_or_insert_with(|| {
                                clean::Usage::with_questions(&self.map, &plan.questions)
                            })
                            .both_require_review(q)
                }
            })
            .collect();
        let (marks, mark_revision) = self.marks_for(&plan.questions)?;
        if publication.as_ref() == Some(&mark_revision) {
            ensure!(
                decisions
                    .iter()
                    .zip(&history)
                    .zip(&marks)
                    .all(|((d, old), now)| d.is_none() || old == now),
                "The saved review disagrees with the matching project bookmarks"
            );
        }
        let sheet = ReviewSheet {
            optical_evidence: None,
            origins,
            source_checks,
            marks,
            mark_revision,
            plan_id: plan_id(&self.version.revision, &plan.questions)?,
            revision: self.version.revision.clone(),
            source_blake3: self.version.source_blake3.clone(),
            questions: plan.questions,
            settled: plan.settled,
            unresolved: plan.unresolved,
            conflicts: plan.conflicts,
            protected_blocks: plan.protected_blocks,
            unaligned: plan.unaligned,
            alignment,
            decisions,
        };
        Ok((sheet, history))
    }

    /// Verify the recorded choices against a single immutable source plan.
    /// Live bookmarks affect the status, never the historical selection.
    pub(super) fn replay_proposal(
        &self,
        edition: &Path,
        pin: &str,
        mark_revision: &str,
        patch: &mut Patch,
    ) -> Result<PublishedMarks> {
        self.check_readings()?;
        let prepared = clean::prepare(&self.map);
        let plan = prepared.plan();
        let RecordedReview {
            decisions, history, ..
        } = self.recorded_review(Some(edition), Some(pin), plan)?;
        let mut covered = Vec::new();
        for ((q, decision), mark) in plan.questions.iter().zip(&decisions).zip(history) {
            if decision.is_some() {
                covered.push((question_key(q)?, mark));
            }
        }
        let selected = plan
            .questions
            .iter()
            .zip(decisions)
            .filter_map(|(q, d)| (d == Some(Disposition::Recommend)).then_some(q));
        patch.changes = prepared.changes(selected)?;
        Ok(PublishedMarks {
            revision: mark_revision.to_owned(),
            covered,
        })
    }

    fn recorded_review(
        &self,
        edition: Option<&Path>,
        pin: Option<&str>,
        plan: &clean::Plan,
    ) -> Result<RecordedReview> {
        let mut decisions = vec![None; plan.questions.len()];
        let mut history = vec![None; plan.questions.len()];
        let mut origins = vec![None; plan.questions.len()];
        let mut usage = None;
        let mut publication = None;
        if let Some(folder) = edition {
            storage::check_dir(folder)?;
            let bytes = read(&folder.join("receipt.json"), RECEIPT_LIMIT)?;
            ensure!(
                pin.is_none_or(|pin| blake3::hash(&bytes).to_hex().as_str() == pin),
                "Edition receipt changed before replay"
            );
            let receipt: Receipt = serde_json::from_slice(&bytes)
                .context("Select the folder created by Clean with AI")?;
            let receipt_bytes = bytes;
            ensure!(
                receipt.source_blake3 == self.version.source_blake3
                    && receipt.revision == self.version.revision,
                "This edition belongs to a different source or revision. Reopen the right project or run cleanup again."
            );
            if let Some(expected) = &receipt.markdown_blake3 {
                check_member(folder, "edition.md", expected)?;
            }
            check_member(folder, "text.md", &receipt.text_blake3)?;
            // Pinned replay checks the pair in the full inventory scan.
            if pin.is_some() {
                check_member(folder, "changes.patch.json", &receipt.patch_blake3)?;
            }
            // Hash the exact bounded bytes we parse, not a separate read of the audit.
            let bytes = read(&folder.join("review.json"), REVIEW_LIMIT)?;
            ensure!(
                blake3::hash(&bytes).to_hex().as_str() == receipt.review_blake3,
                "The saved review has changed"
            );
            super::verify::check_review_structure(&bytes)?;
            if pin.is_none() {
                publication = Some(super::verify::check_for_review(
                    self,
                    folder,
                    &receipt_bytes,
                    &bytes,
                )?);
            }
            drop(receipt_bytes);
            let audit: Audit =
                serde_json::from_slice(&bytes).context("Cannot read this edition's decisions")?;
            ensure!(
                audit.schema == "librarian.review.v1"
                    && audit.source_blake3 == receipt.source_blake3
                    && audit.revision == receipt.revision
                    && audit
                        .page
                        .is_none_or(|n| n != 0 && n as usize <= self.map.input.pages.len()),
                "Review identity does not match the receipt"
            );
            // A cached comparison can be present even with zero new calls.
            let comparisons_possible = audit.backend.as_ref().and_then(Value::as_str)
                != Some("unused")
                && !(audit.submitted_calls.as_ref().and_then(Value::as_u64) == Some(0)
                    && audit.reused_pairs.as_ref().and_then(Value::as_u64) == Some(0));
            // A saved proposal and a current operator shortcut answer
            // different questions. Re-use the live decision gates without
            // modifying the proposal used for historical verification.
            let profile = super::proof::Profile::recorded(
                audit.profile.as_ref(),
                audit.protocol.as_ref().and_then(Value::as_str),
                audit.vote_order.as_ref(),
                audit.delta_direction.as_ref().and_then(Value::as_str),
            );
            let mut recorded = audit.decisions.into_iter();
            for (i, q) in plan.questions.iter().enumerate() {
                if audit.page.is_some_and(|p| p != q.page) {
                    continue;
                }
                let entry = recorded
                    .next()
                    .context("Incomplete review. Run cleanup again.")?;
                ensure!(
                    entry.question == serde_json::to_value(q)?,
                    "The saved review differs from this version of the plan. Run cleanup again."
                );
                entry.check_controls(q.review)?;
                let kind = entry.origin(q.review, comparisons_possible);
                decisions[i] = Some(entry.decision);
                history[i] = entry.human_mark;
                let both_require_review = !q.review
                    && usage
                        .get_or_insert_with(|| {
                            clean::Usage::with_questions(&self.map, &plan.questions)
                        })
                        .both_require_review(q);
                let batch = (entry.decision == Disposition::Recommend).then(|| {
                    if !matches!(kind, GuidanceKind::Votes | GuidanceKind::Likelihood)
                        || entry.held.is_some()
                        || !profile.is_some_and(|p| {
                            p.recommends(entry.votes.as_ref(), entry.likelihood.as_ref())
                        })
                    {
                        BatchEvidence::Insufficient
                    } else if usage
                        .get_or_insert_with(|| {
                            clean::Usage::with_questions(&self.map, &plan.questions)
                        })
                        .contested(q, true)
                    {
                        BatchEvidence::Contested
                    } else {
                        BatchEvidence::Supported
                    }
                });
                origins[i] = Some(Guidance {
                    batch,
                    kind,
                    cached: entry.cached.as_ref().and_then(Value::as_bool),
                    held: entry.held(kind),
                    both_require_review,
                    mark_then: entry.human_mark,
                });
            }
            ensure!(
                recorded.next().is_none(),
                "The saved review has extra questions"
            );
            check_cache_labels(
                &mut origins,
                audit.coverage.as_ref(),
                audit.submitted_calls.as_ref().and_then(Value::as_u64),
                audit.reused_pairs.as_ref().and_then(Value::as_u64),
            );
        }
        Ok(RecordedReview {
            publication,
            decisions,
            history,
            origins,
            usage,
        })
    }

    /// Use only positions the operator saw on the matching revision. Re-plan
    /// here so that an untrusted selection cannot supply edits or offsets.
    pub fn select(
        &self,
        expected_plan: &str,
        expected_marks: &str,
        indices: &[usize],
    ) -> Result<Patch> {
        self.check_readings()?;
        let prepared = clean::prepare(&self.map);
        let plan = prepared.plan();
        ensure!(
            plan_id(&self.version.revision, &plan.questions)? == expected_plan,
            "The project or question list changed. Review the current choices before selecting."
        );
        let selected = question_numbers(indices, plan.questions.len())?;
        let (marks, stamp) = self.marks_for(&plan.questions)?;
        ensure!(stamp == expected_marks, super::ProjectError::MarksChanged);
        for &n in &selected {
            ensure!(
                marks[n - 1].is_none(),
                "Clear the Keep or Later mark on question {n} before selecting it."
            );
        }
        let mut patch = self.template();
        patch.mark_revision = Some(stamp);
        patch.changes = prepared.changes(selected.into_iter().map(|n| &plan.questions[n - 1]))?;
        Ok(patch)
    }
    /// Commit exactly the displayed choices if both the text and bookmarks still match.
    pub fn accept(&self, plan_id: &str, marks: &str, indices: &[usize]) -> Result<super::Revision> {
        let patch = self.select(plan_id, marks, indices)?;
        Ok(self.save_patch(patch)?.version)
    }
}
