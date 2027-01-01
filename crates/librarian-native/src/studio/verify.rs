//! Read-only edition inventory. Pins bind the exact receipt bytes. Project matching does not rerender pages or reproduce inference.
use super::{Project, review, storage};
use crate::export::stream_digest;
use anyhow::{Context, Result, bail, ensure};
use librarian_core::studio::{Change, Patch, TextEdit, digest};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{Read, Seek},
    path::Path,
};

const SCHEMA: &str = "librarian.edition.v1";
const MAX_FILES: usize = 100_000;
const MAX_TOTAL: u64 = 32 << 30;
const MAX_MEMBER: u64 = 512 << 20;
pub const PATCH_LIMIT: u64 = 16 << 20;

/// Counts of source observations. A matched inventory can include
/// readings that have never had a pixel check.
#[derive(Debug, Serialize)]
pub struct PrintSummary {
    pub pages: usize,
    pub math_signs: u64,
    pub ink_measured: u64,
    pub ink_unmeasured: u64,
    pub contrasting_ink: u64,
}

#[derive(Debug, Serialize)]
pub struct Verification {
    pub receipt_blake3: String,
    /// Totals exclude the receipt itself.
    pub files: usize,
    pub bytes: u64,
    pub pinned: bool,
    pub project_checked: bool,
    /// None means that the edition did not report the measurements.
    pub print_summary: Option<PrintSummary>,
    /// None on a receipt from before table amount checks were recorded.
    pub amount_review: Option<Vec<librarian_core::records::AmountReview>>,
    /// Derived from the matched project only. Receipt integrity is not release approval.
    pub project_publication_holds: Option<Vec<super::PublicationHold>>,
    pub proposal: bool,
    /// Number of readings, which can exceed the number of blocks changed.
    pub proposed_changes: u64,
    /// Only meaningful when matching a proposal to an open project.
    pub marks_current: Option<bool>,
    pub source_blake3: String,
    pub base_blake3: String,
    pub revision: String,
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Member {
    path: String,
    bytes: u64,
    blake3: String,
}

fn bounded(file: File, limit: u64) -> Result<Vec<u8>> {
    let size = file.metadata()?.len();
    ensure!(size <= limit, "Edition JSON exceeds the size limit");
    let mut data = Vec::with_capacity(size as usize);
    file.take(size + 1).read_to_end(&mut data)?;
    ensure!(
        data.len() as u64 == size,
        "Edition JSON changed while reading"
    );
    Ok(data)
}

// Value normally silently keeps the last duplicate key. Check the decoded
// keys before materializing the tree, and bound expansion of compact JSON.
const MAX_NODES: usize = 2_000_000;
struct Budget(usize, &'static str);

impl<'de> serde::de::DeserializeSeed<'de> for &mut Budget {
    type Value = ();

    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        self.0 = self.0.checked_sub(1).ok_or_else(|| {
            <D::Error as serde::de::Error>::custom(format_args!(
                "Edition {} has too many values",
                self.1
            ))
        })?;
        d.deserialize_any(self)
    }
}

impl<'de> serde::de::Visitor<'de> for &mut Budget {
    type Value = ();

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "a {} with unique object keys", self.1)
    }

    fn visit_map<M: serde::de::MapAccess<'de>>(self, mut map: M) -> Result<(), M::Error> {
        let mut keys = BTreeSet::new();
        while let Some(key) = map.next_key::<String>()? {
            if !keys.insert(key) {
                return Err(serde::de::Error::custom(format_args!(
                    "Duplicate {} key",
                    self.1
                )));
            }
            map.next_value_seed(&mut *self)?;
        }
        Ok(())
    }

    fn visit_seq<S: serde::de::SeqAccess<'de>>(self, mut seq: S) -> Result<(), S::Error> {
        while seq.next_element_seed(&mut *self)?.is_some() {}
        Ok(())
    }

    fn visit_str<E>(self, _: &str) -> Result<(), E> {
        Ok(())
    }
    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }
    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }
    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }
    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }
    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }
}

fn check_structure<'de>(d: impl serde::Deserializer<'de, Error = serde_json::Error>) -> Result<()> {
    serde::de::DeserializeSeed::deserialize(&mut Budget(MAX_NODES, "receipt"), d)?;
    Ok(())
}

// Reviews allow twice the bytes of a receipt. Keep the same limit on
// nodes per MiB. Check the exact bytes whose digest was verified, before
// Value can discard a conflicting score or IgnoredAny skips its contents.
pub(super) fn check_review_structure(bytes: &[u8]) -> Result<()> {
    let mut budget = Budget(2 * MAX_NODES, "review");
    serde::de::DeserializeSeed::deserialize(
        &mut budget,
        &mut serde_json::Deserializer::from_slice(bytes),
    )?;
    Ok(())
}

fn checksum(value: &Value) -> Result<&str> {
    value
        .as_str()
        .filter(|s| digest(s))
        .context("Invalid edition digest")
}

fn block(id: &str) -> Result<&str> {
    ensure!(
        (1..=128).contains(&id.len())
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
        "Invalid asset block ID"
    );
    Ok(id)
}

// Only derive names for comparison. No string taken from JSON is opened.
fn images(r: &Value) -> Result<BTreeMap<String, Option<&str>>> {
    let mut names = BTreeMap::new();
    let illustrated = r.get("markdown_blake3").is_some();
    // Older receipts lack these advisories. Check only the page-number shape.
    for key in [
        "replacement_character_pages",
        "legacy_mark_pages",
        "uncertain_reference_pages",
        "form_widget_pages",
        "annotation_pages",
        "signature_field_pages",
        "redaction_annotation_pages",
        "incomplete_overlay_pages",
        "unexamined_overlay_pages",
    ] {
        if let Some(value) = r["coverage"].get(key) {
            let pages = value
                .as_array()
                .with_context(|| format!("Invalid coverage: {key}"))?;
            for page in pages {
                ensure!(
                    page.as_u64().is_some_and(|n| n > 0 && n <= u32::MAX as u64),
                    "Invalid page number in coverage: {key}"
                );
            }
        }
    }
    if let Some(review) = r["coverage"].get("recovery_pages") {
        let pages = |key: &str| -> Result<Vec<u32>> {
            let list: Vec<u32> = serde_json::from_value(review[key].clone())
                .with_context(|| format!("Invalid optical coverage list {key}"))?;
            ensure!(
                list.first() != Some(&0) && list.windows(2).all(|pair| pair[0] < pair[1]),
                "Optical coverage requires ordered unique PDF pages"
            );
            Ok(list)
        };
        let unmeasured = pages("unmeasured")?;
        for group in [pages("missing")?, pages("weak")?] {
            ensure!(
                group.iter().all(|p| unmeasured.binary_search(p).is_err()),
                "Unmeasured optical coverage cannot also be measured"
            );
        }
    }
    let pictures = r["coverage"]["pictures_omitted_from_text"]
        .as_array()
        .context("Missing picture coverage")?;
    let mut ids = BTreeSet::new();
    for item in pictures {
        let id = block(item.as_str().context("Invalid picture ID")?)?;
        ensure!(ids.insert(id), "Duplicate picture ID");
    }
    let mut blank = BTreeSet::new();
    for (id, crop) in r["source_crops"]
        .as_object()
        .context("Missing source crops")?
    {
        ensure!(
            illustrated && ids.contains(id.as_str()),
            "Unexpected source crop"
        );
        if crop["likely_blank"]
            .as_bool()
            .context("Invalid crop metadata")?
        {
            blank.insert(id.as_str());
        }
        names.insert(format!("{id}.png"), Some(checksum(&crop["png_blake3"])?));
    }
    for id in r["likely_blank_images_retained_in_assets"]
        .as_array()
        .context("Missing blank list")?
    {
        ensure!(
            blank.remove(id.as_str().context("Invalid blank ID")?),
            "Unexpected retained blank"
        );
    }
    ensure!(blank.is_empty(), "Incomplete retained blank list");
    if let Some(symbols) = r.get("table_symbols") {
        let symbols = symbols.as_array().context("Invalid table symbols")?;
        ensure!(
            illustrated && r["edition"] == "reading" && !symbols.is_empty(),
            "Unexpected table symbols"
        );
        for cell in symbols {
            let id = block(cell["block"].as_str().context("Missing table ID")?)?;
            let row = cell["row"].as_u64().context("Missing symbol row")?;
            let col = cell["col"].as_u64().context("Missing symbol column")?;
            let name = format!("{id}.cell.{row}.{col}.png");
            ensure!(
                !ids.contains(id)
                    && cell["path"] == format!("assets/{name}")
                    && names
                        .insert(name, Some(checksum(&cell["png_blake3"])?))
                        .is_none(),
                "Invalid or duplicate table symbol"
            );
        }
    }
    // Replacements have no source crop. Transcript coverage can also include
    // running matter, which the illustrated renderer does not publish.
    if illustrated {
        for id in ids {
            names.entry(format!("{id}.png")).or_insert(None);
        }
    }
    Ok(names)
}

#[derive(Deserialize)]
struct Audit {
    schema: String,
    source_blake3: String,
    revision: String,
    mark_revision: String,
    applied_to_project: bool,
    proposal_blocks: usize,
    #[serde(default, deserialize_with = "present_selection")]
    range_blocks: Option<Vec<String>>,
    #[serde(default, deserialize_with = "present_selection")]
    selection_scope: Option<String>,
    page: Option<u32>,
    decisions: Vec<Assessment>,
}

// Missing indicates a historical review. A present null is invalid.
fn present_selection<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

/// Preserve patch order. No block text or proposed replacements enter the receipt.
pub(super) fn range_blocks(patch: &Patch) -> impl Iterator<Item = &str> {
    patch.changes.iter().filter_map(|c| match c {
        Change::Text {
            id, edits: Some(_), ..
        } => Some(id.as_str()),
        _ => None,
    })
}

type Assessment = review::Assessment<Span, serde::de::IgnoredAny>;

#[derive(Deserialize)]
struct Span {
    page: u32,
    review: bool,
    block: String,
    offset: usize,
    current: String,
    alternative: String,
}

// Match the recorded recommendations to the grouped text changes, without
// claiming that their input spans came from the current planner or model.
/// Validate the exact proposal being presented, without reopening the
/// project or hashing unrelated assets on each interactive refresh.
/// Only verify() checks the entire inventory and an external receipt pin.
pub(super) fn check_for_review(
    project: &Project,
    folder: &Path,
    receipt: &[u8],
    decisions: &[u8],
) -> Result<String> {
    check_structure(&mut serde_json::Deserializer::from_slice(receipt))?;
    let r: Value = serde_json::from_slice(receipt)?;
    ensure!(
        r.get("base_blake3")
            .is_none_or(|b| b.as_str() == Some(project.base_digest()))
            && r.get("sequence")
                .is_none_or(|s| *s == project.version.sequence)
            && r["base_revision"] == r["revision"]
            && r["applied_to_project"].as_bool() == Some(false),
        "Proposal does not match this project revision"
    );
    let bytes = bounded(
        storage::regular(&folder.join("changes.patch.json"))?,
        PATCH_LIMIT,
    )?;
    ensure!(
        blake3::hash(&bytes).to_hex().as_str() == checksum(&r["patch_blake3"])?,
        "changes.patch.json does not match the edition receipt"
    );
    let patch: Patch = serde_json::from_slice(&bytes)?;
    drop(bytes);
    // A fresh selection is emitted in project order. Compare the entire
    // input, including text outside the spans approved for replacement.
    let mut source = project.map.blocks.iter();
    for change in &patch.changes {
        if let Change::Text { id, before, .. } = change {
            ensure!(
                source
                    .find(|b| b.element.id == *id)
                    .is_some_and(|b| b.element.text == *before),
                "Proposed block differs from the project"
            );
        }
    }
    check_pair(&r, serde_json::from_slice(decisions)?, patch)?;
    Ok(checksum(&r["mark_revision"])?.to_owned())
}

fn check_pair(r: &Value, audit: Audit, patch: Patch) -> Result<()> {
    ensure!(
        audit.schema == "librarian.review.v1"
            && !audit.applied_to_project
            && audit.source_blake3 == patch.source_blake3
            && r["source_blake3"] == audit.source_blake3
            && audit.revision == patch.revision
            && r["revision"] == audit.revision
            && patch.mark_revision.as_deref() == Some(audit.mark_revision.as_str())
            && checksum(&r["mark_revision"])? == audit.mark_revision
            && audit.proposal_blocks == patch.changes.len()
            && audit.page != Some(0)
            && r.get("model_page") == Some(&json!(audit.page)),
        "Review or patch identity differs from the edition"
    );
    match (r.get("selection_scope"), audit.selection_scope.as_deref()) {
        (None, None) => {}
        (Some(Value::String(scope)), Some("all")) if scope == "all" => ensure!(
            audit
                .range_blocks
                .as_ref()
                .is_some_and(|ids| ids.len() == patch.changes.len()),
            "Every proposed correction must include its selected ranges"
        ),
        _ => bail!("Review selection scope is invalid or inconsistent"),
    }
    match (r.get("review_ranges"), audit.range_blocks) {
        (None, None) => {}
        (Some(Value::Bool(true)), Some(expected)) => ensure!(
            expected.iter().map(String::as_str).eq(range_blocks(&patch)),
            "Patch selection list differs from the review"
        ),
        _ => bail!("Missing or invalid review selection list"),
    }
    let mut groups = BTreeMap::<String, Vec<Span>>::new();
    let mut count = 0usize;
    let empty = audit.mark_revision == blake3::hash(&[]).to_hex().as_str();
    for entry in audit.decisions {
        let q = &entry.question;
        ensure!(
            !empty || entry.human_mark.is_none(),
            "A saved bookmark requires a bookmark file at publication"
        );
        ensure!(
            q.page > 0 && audit.page.is_none_or(|p| p == q.page),
            "Review scope mismatch"
        );
        entry.check_controls(q.review)?;
        if entry.decision == review::Disposition::Recommend {
            count += 1;
            groups
                .entry(q.block.clone())
                .or_default()
                .push(entry.question);
        }
    }
    ensure!(
        r["proposed_changes"] == count && groups.len() == patch.changes.len(),
        "Proposal count mismatch"
    );
    for change in patch.changes {
        let Change::Text {
            id,
            before,
            after,
            edits,
        } = change
        else {
            bail!("Unexpected proposal operation")
        };
        let mut spans = groups.remove(&id).context("Unexpected proposal block")?;
        spans.sort_unstable_by_key(|q| q.offset);
        let mut expected = String::new();
        let mut at = 0;
        let mut ranges = Vec::new();
        for q in spans {
            expected.push_str(
                before
                    .get(at..q.offset)
                    .context("Invalid proposal offset")?,
            );
            ensure!(
                !q.current.trim().is_empty()
                    && !q.alternative.trim().is_empty()
                    && q.current != q.alternative
                    && before[q.offset..].starts_with(&q.current),
                "Proposal span mismatch"
            );
            expected.push_str(&q.alternative);
            at = q.offset + q.current.len();
            ranges.push(TextEdit {
                start: q.offset,
                end: at,
                new_end: expected.len(),
            });
        }
        ensure!(
            edits.is_none_or(|v| v == ranges),
            "Patch edits differ from the reviewed ranges"
        );
        expected.push_str(&before[at..]);
        ensure!(
            expected == after,
            "Patch differs from review recommendations"
        );
    }
    Ok(())
}

fn scan(dir: &Path, r: &Value, sealed: bool) -> Result<Vec<Member>> {
    storage::check_dir(dir)?;
    checksum(&r["source_blake3"])?;
    checksum(&r["revision"])?;
    let reading = r["edition"] == "reading";
    let illustrated = r.get("markdown_blake3").is_some();
    let proposal = r.get("review_blake3").is_some();
    ensure!(
        proposal || (r.get("review_ranges").is_none() && r.get("selection_scope").is_none()),
        "Unexpected review selection list"
    );
    let joins = r.get("line_end_hyphens_removed");
    ensure!(
        (reading || r["edition"] == "transcript")
            && r["sequence"].is_u64()
            && r["hyphen_changes"].is_array()
            && joins.is_some() == reading
            && joins.is_none_or(Value::is_array),
        "Invalid edition receipt"
    );
    for key in [
        "patch_blake3",
        "base_revision",
        "mark_revision",
        "model_page",
        "proposed_changes",
        "applied_to_project",
    ] {
        ensure!(
            r.get(key).is_some() == proposal,
            "Incomplete proposal receipt"
        );
    }
    if let Some(parent) = r.get("parent_revision") {
        ensure!(proposal, "Unexpected parent revision");
        checksum(parent)?;
    }
    let mut required = BTreeMap::from([("text.md", checksum(&r["text_blake3"])?)]);
    if illustrated {
        required.insert("edition.md", checksum(&r["markdown_blake3"])?);
    }
    if proposal {
        ensure!(
            reading
                && illustrated
                && r["base_revision"] == r["revision"]
                && r["applied_to_project"].as_bool() == Some(false),
            "Invalid proposal base"
        );
        required.insert("review.json", checksum(&r["review_blake3"])?);
        required.insert("changes.patch.json", checksum(&r["patch_blake3"])?);
    }
    let mut assets = images(r)?;
    let mut files = Vec::new();
    let mut total = 0;
    let mut audit = None;
    let mut patch = None;
    let mut add = |name: String, mut file: File, expected: Option<&str>| -> Result<()> {
        let bytes = file.metadata()?.len();
        ensure!(
            files.len() < MAX_FILES && bytes <= MAX_MEMBER && bytes <= MAX_TOTAL - total,
            "Edition exceeds inventory limits"
        );
        total += bytes;
        let hash = match name.as_str() {
            "review.json" | "changes.patch.json" => {
                let review = name == "review.json";
                let data = bounded(
                    file,
                    if review {
                        review::REVIEW_LIMIT
                    } else {
                        PATCH_LIMIT
                    },
                )?;
                ensure!(data.len() as u64 == bytes, "Proposal size changed");
                let hash = blake3::hash(&data).to_hex().to_string();
                ensure!(expected == Some(hash.as_str()), "Proposal digest mismatch");
                if review {
                    check_review_structure(&data)?;
                    audit = Some(serde_json::from_slice::<Audit>(&data)?);
                } else {
                    patch = Some(serde_json::from_slice::<Patch>(&data)?);
                }
                hash
            }
            _ => {
                if name.ends_with(".png") {
                    let mut header = [0; 8];
                    file.read_exact(&mut header)?;
                    ensure!(&header == b"\x89PNG\r\n\x1a\n", "Invalid PNG signature");
                    file.rewind()?;
                }
                let hash = stream_digest(&mut file)?;
                ensure!(
                    file.stream_position()? == bytes && file.metadata()?.len() == bytes,
                    "Member size changed"
                );
                hash
            }
        };
        ensure!(
            expected.is_none_or(|s| s == hash),
            "Edition digest mismatch: {name}"
        );
        files.push(Member {
            path: name,
            bytes,
            blake3: hash,
        });
        Ok(())
    };
    let mut receipt = false;
    let mut directory = false;
    let mut count = 0usize;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .ok()
            .context("Invalid edition filename")?;
        match name.as_str() {
            "receipt.json" if sealed && !receipt => receipt = true,
            "assets" if illustrated && !directory => {
                directory = true;
                storage::check_dir(&entry.path())?;
                for image in fs::read_dir(entry.path())? {
                    let image = image?;
                    let name = image
                        .file_name()
                        .into_string()
                        .ok()
                        .context("Invalid asset name")?;
                    let expected = assets
                        .remove(&name)
                        .with_context(|| format!("Unexpected edition asset {name:?}"))?;
                    add(
                        format!("assets/{name}"),
                        storage::regular(&image.path())?,
                        expected,
                    )?;
                    count += 1;
                }
            }
            _ => {
                let expected = required
                    .remove(name.as_str())
                    .with_context(|| format!("Unexpected edition member {name:?}"))?;
                add(name, storage::regular(&entry.path())?, Some(expected))?;
            }
        }
    }
    ensure!(
        receipt == sealed && required.is_empty(),
        "Missing edition member"
    );
    ensure!(
        r["images"] == count && assets.values().all(|v| !reading && v.is_none()),
        "Missing image or incorrect image count"
    );
    if proposal {
        check_pair(
            r,
            audit.context("Missing review")?,
            patch.context("Missing patch")?,
        )?;
    }
    files.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

pub(super) fn inventory(dir: &Path, receipt: &mut Value, base_blake3: &str) -> Result<()> {
    ensure!(digest(base_blake3), "Invalid block map digest");
    let files = scan(dir, receipt, false)?;
    receipt["schema"] = SCHEMA.into();
    receipt["base_blake3"] = base_blake3.into();
    receipt["producer"] = json!({"version": env!("CARGO_PKG_VERSION")});
    receipt["members"] = serde_json::to_value(files)?;
    check_structure(&*receipt)
}

pub fn verify(
    dir: &Path,
    expected_receipt: Option<&str>,
    project: Option<&Path>,
) -> Result<Verification> {
    storage::check_dir(dir)?;
    let data = bounded(
        storage::regular(&dir.join("receipt.json"))?,
        review::RECEIPT_LIMIT,
    )?;
    let receipt_blake3 = blake3::hash(&data).to_hex().to_string();
    ensure!(
        expected_receipt.is_none_or(|pin| pin == receipt_blake3),
        "Receipt pin mismatch"
    );
    check_structure(&mut serde_json::Deserializer::from_slice(&data))?;
    let mut r: Value = serde_json::from_slice(&data)?;
    drop(data);
    ensure!(
        r["schema"] == SCHEMA,
        "Expected a librarian.edition.v1 receipt"
    );
    ensure!(
        r["producer"]["version"].as_str().is_some_and(|v| {
            !v.is_empty()
                && v.len() <= 128
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-+".contains(&b))
        }),
        "Invalid producer version"
    );
    let members = r
        .get_mut("members")
        .and_then(Value::as_array_mut)
        .context("Missing inventory")?;
    ensure!(
        members.len() <= MAX_FILES && members.iter().all(Value::is_object),
        "Invalid inventory entries or count"
    );
    let mut expected: Vec<Member> = serde_json::from_value(Value::Array(std::mem::take(members)))?;
    expected.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    ensure!(
        expected.windows(2).all(|pair| pair[0].path != pair[1].path)
            && expected
                .iter()
                .all(|m| m.path.len() <= 192 && m.bytes <= MAX_MEMBER && digest(&m.blake3)),
        "Duplicate or invalid inventory member"
    );
    let base = checksum(&r["base_blake3"])?;
    // Earlier receipts have no ink measurements. When present, check the
    // counts here and match them against the source map below if available.
    let checks = r["coverage"]
        .get("print_checks")
        .map(Vec::<librarian_core::layout::PrintCheck>::deserialize)
        .transpose()
        .context("Invalid source print checks")?;
    if let Some(rows) = &checks {
        let mut previous = 0;
        for row in rows {
            ensure!(
                row.page > previous
                    && row.contrasting_ink <= row.ink_measured
                    && (row.math_signs > 0 || row.ink_measured > 0 || row.ink_unmeasured > 0)
                    && [row.math_signs, row.ink_measured, row.ink_unmeasured]
                        .iter()
                        .all(|&n| u32::try_from(n).is_ok()),
                "Inconsistent source print checks"
            );
            previous = row.page;
        }
    }
    // Validated u32 counts on bounded receipt rows fit in u64.
    let print_summary = checks.as_ref().map(|rows| PrintSummary {
        pages: rows.len(),
        math_signs: rows.iter().map(|r| r.math_signs as u64).sum(),
        ink_measured: rows.iter().map(|r| r.ink_measured as u64).sum(),
        ink_unmeasured: rows.iter().map(|r| r.ink_unmeasured as u64).sum(),
        contrasting_ink: rows.iter().map(|r| r.contrasting_ink as u64).sum(),
    });
    let amount_review = r["coverage"]
        .get("amount_review")
        .map(Vec::<librarian_core::records::AmountReview>::deserialize)
        .transpose()
        .context("Invalid table amount review")?;
    if let Some(rows) = &amount_review {
        let mut previous = 0;
        for row in rows {
            ensure!(
                row.page > previous
                    && row.incomplete == row.words.is_empty()
                    && row.words.windows(2).all(|pair| pair[0] < pair[1]),
                "Inconsistent table amount review"
            );
            previous = row.page;
        }
    }
    let mut checkpoint = None;
    let mut expected_marks = None;
    let mut project_publication_holds = None;
    if let Some(path) = project {
        let mut p = Project::open_archive(path)?;
        ensure!(
            p.base_digest() == base
                && r["source_blake3"] == p.version.source_blake3
                && r["revision"] == p.version.revision
                && r["sequence"] == p.version.sequence,
            "Edition does not match this project revision"
        );
        if let Some(rows) = checks {
            ensure!(
                rows == p.map.input.print_checks(),
                "Source print checks do not match this project revision"
            );
        }
        project_publication_holds = Some(p.publication_holds());
        if r.get("review_blake3").is_some() {
            // Replay the exact questions and the marks as they stood at publication.
            // A later bookmark can prevent acceptance without invalidating the evidence.
            let mut patch = p.template();
            let marks = checksum(&r["mark_revision"])?;
            expected_marks = Some(p.replay_proposal(dir, &receipt_blake3, marks, &mut patch)?);
            patch.mark_revision = Some(marks.to_string());
            if r.get("selection_scope").is_none() {
                // Before all corrections carried ranges, only these three
                // marks required them. Reconstruct that historical policy
                // from the project, never from IDs supplied by the review.
                let marked: BTreeSet<_> = p
                    .map
                    .blocks
                    .iter()
                    .filter(|b| {
                        b.element
                            .spans
                            .iter()
                            .any(|s| s.underline || s.strikeout || s.highlight)
                    })
                    .map(|b| b.element.id.as_str())
                    .collect();
                for change in &mut patch.changes {
                    if let Change::Text { id, edits, .. } = change
                        && !marked.contains(id.as_str())
                    {
                        *edits = None;
                    }
                }
            }
            let pinned = checksum(&r["patch_blake3"])?;
            let matches = |p: &Patch| -> Result<bool> {
                Ok(blake3::hash(&serde_json::to_vec_pretty(p)?)
                    .to_hex()
                    .as_str()
                    == pinned)
            };
            if !matches(&patch)? {
                ensure!(
                    r.get("review_ranges").is_none(),
                    "Project selections do not reproduce this patch"
                );
                // Older receipts cover the identical proposal without any
                // byte ranges. Accept only the exact legacy serialization.
                let mut legacy = false;
                for c in &mut patch.changes {
                    if let Change::Text { edits, .. } = c {
                        legacy |= edits.take().is_some();
                    }
                }
                ensure!(
                    legacy && matches(&patch)?,
                    "Project readings do not reproduce this patch"
                );
            }
            // A proposal covers the projected cells. The matching on-disk
            // revision is its parent and remains unchanged.
            if amount_review.is_some() && !patch.changes.is_empty() {
                p.map.blocks = p.map.changed(&patch.changes)?;
            }
        }
        if let Some(rows) = &amount_review {
            ensure!(
                *rows == p.amount_review(),
                "Table amount review differs from the project reading"
            );
        }
        checkpoint = Some(p.into_clean_parent());
    }
    // Replay reads only bounded, pinned proposal files. Walk the whole
    // inventory afterwards so replacing an image or adding a member while
    // the project opens cannot pass on a stale digest. Hash large assets once.
    let files = scan(dir, &r, true)?;
    ensure!(
        files == expected,
        "Edition paths, sizes or checksums differ from inventory"
    );
    // A large image set may take time to read. Reopen the small mutable
    // files by path so a replaced Markdown or proposal file is noticed.
    storage::check_dir(dir)?;
    if project.is_some() {
        for m in files.iter().filter(|m| !m.path.starts_with("assets/")) {
            let mut file = storage::regular(&dir.join(&m.path))?;
            ensure!(
                file.metadata()?.len() == m.bytes && stream_digest(&mut file)? == m.blake3,
                "Edition member changed during verification: {}",
                m.path
            );
        }
    }
    let mut receipt = storage::regular(&dir.join("receipt.json"))?;
    ensure!(
        receipt.metadata()?.len() <= review::RECEIPT_LIMIT
            && stream_digest(&mut receipt)? == receipt_blake3,
        "Edition receipt changed during verification"
    );
    let marks_current = match checkpoint {
        Some(current) => current.verification_status(expected_marks)?,
        None => None,
    };
    Ok(Verification {
        receipt_blake3,
        files: files.len(),
        bytes: files.iter().map(|m| m.bytes).sum(),
        pinned: expected_receipt.is_some(),
        project_checked: project.is_some(),
        print_summary,
        amount_review,
        project_publication_holds,
        marks_current,
        proposed_changes: r["proposed_changes"].as_u64().unwrap_or(0),
        proposal: r.get("review_blake3").is_some(),
        source_blake3: checksum(&r["source_blake3"])?.into(),
        base_blake3: base.into(),
        revision: checksum(&r["revision"])?.into(),
    })
}
