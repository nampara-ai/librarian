//! Private operator status. Neither a decision nor an input to planning.
use super::{Project, ProjectError, review, review::ReviewSheet, storage};
use anyhow::{Context, Result, ensure};
use librarian_core::{
    layout::Exclusion,
    studio::{Block, SourceMap, clean::Unresolved, digest},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap},
    io::{ErrorKind, Read, Write},
    path::Path,
};
use tempfile::NamedTempFile;

const FILE: &str = "inspections.json";
const MAX_BYTES: u64 = 8 << 20;
const MAX_PAIRS: usize = 65_536;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    source_blake3: String,
    previous_blake3: String,
    reviewed: Vec<String>,
}

fn read(dir: &Path) -> Result<Option<Vec<u8>>> {
    storage::check_dir(dir)?;
    ensure!(cfg!(unix), "Cannot verify inspection file link count");
    let path = dir.join(FILE);
    match path.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
        Ok(meta) => ensure!(meta.is_file(), "Expected a regular inspections.json"),
    }
    let file = storage::regular(&path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(file.metadata()?.nlink() == 1, "Linked inspections.json");
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_BYTES,
        "Oversized inspections.json"
    );
    Ok(Some(bytes))
}

fn stamp(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

fn decode(bytes: &[u8], source: &str) -> Result<Saved> {
    let saved: Saved = serde_json::from_slice(bytes).context("Invalid inspections.json")?;
    ensure!(
        saved.source_blake3 == source && digest(&saved.previous_blake3),
        "Invalid inspection source or predecessor"
    );
    ensure!(
        saved.reviewed.len() <= MAX_PAIRS
            && saved.reviewed.iter().all(|id| digest(id))
            && saved.reviewed.windows(2).all(|w| w[0] < w[1]),
        "Invalid or duplicate inspection identities"
    );
    Ok(saved)
}

fn load(dir: &Path, source: &str) -> Result<(String, BTreeSet<String>)> {
    let Some(bytes) = read(dir)? else {
        return Ok((stamp(&[]), BTreeSet::new()));
    };
    let saved = decode(&bytes, source)?;
    Ok((stamp(&bytes), saved.reviewed.into_iter().collect()))
}

fn publish(dir: &Path, sheet: &ReviewSheet, saved: Saved) -> Result<String> {
    let bytes = serde_json::to_vec(&saved)?;
    ensure!(bytes.len() as u64 <= MAX_BYTES, "Too many inspections");
    let mut temp = NamedTempFile::new_in(dir)?;
    temp.write_all(&bytes)?;
    temp.as_file().sync_all()?;
    review::ensure_current(dir, &sheet.mark_revision)?;
    let current = read(dir)?;
    ensure!(
        stamp(current.as_deref().unwrap_or_default()) == saved.previous_blake3
            && current.as_ref().is_none_or(|data| !data.is_empty()),
        ProjectError::InspectionsChanged
    );
    if current.is_some() {
        temp.persist(dir.join(FILE))?;
    } else {
        temp.persist_noclobber(dir.join(FILE))?;
    }
    let next = stamp(&bytes);
    #[cfg(unix)]
    std::fs::File::open(dir)
        .and_then(|file| file.sync_all())
        .with_context(|| ProjectError::InspectionsPublished(next.clone()))?;
    Ok(next)
}

// Hash each owner's text and slot list once, not once per disagreement.
fn owner_key(block: &Block) -> Result<blake3::Hash> {
    let e = &block.element;
    let mut hash = blake3::Hasher::new_derive_key("Librarian Studio inspection owner v1");
    serde_json::to_writer(
        &mut hash,
        &(
            e.page,
            &e.id,
            &e.words,
            &e.text,
            block.visible(),
            block.layer,
            block.removed,
        ),
    )?;
    Ok(hash.finalize())
}

fn pair_key(map: &SourceMap, row: &Unresolved, owner: &blake3::Hash) -> Result<Option<String>> {
    let Some(page) = row
        .page
        .checked_sub(1)
        .and_then(|i| map.input.pages.get(i as usize))
    else {
        return Ok(None);
    };
    if page.number != row.page || row.words.is_empty() || row.other_words.is_empty() {
        return Ok(None);
    }
    let mut hash = blake3::Hasher::new_derive_key("Librarian Studio unaligned OCR inspection v1");
    hash.update(owner.as_bytes());
    serde_json::to_writer(
        &mut hash,
        &(
            &map.source.blake3,
            row.page,
            page.width,
            page.height,
            &row.words,
            &row.other_words,
        ),
    )?;
    for (slots, reading, displaced) in [
        (&row.words, &row.current, false),
        (&row.other_words, &row.alternative, true),
    ] {
        let mut texts = Vec::with_capacity(slots.len());
        for &slot in slots {
            let Some(word) = page.words.get(slot as usize) else {
                return Ok(None);
            };
            let valid = match word.excluded {
                None => !displaced,
                Some(Exclusion::OcrConflict(target)) => displaced && row.words.contains(&target),
                _ => false,
            };
            let rect = word.bbox;
            if !(valid && rect.finite() && rect.w > 0. && rect.h > 0.) {
                return Ok(None);
            }
            serde_json::to_writer(&mut hash, word)?;
            texts.push(word.text.as_str());
        }
        if reading.trim().is_empty() || texts.join(" ") != *reading {
            return Ok(None);
        }
        serde_json::to_writer(&mut hash, reading)?;
    }
    Ok(Some(hash.finalize().to_hex().to_string()))
}

fn eligible(map: &SourceMap, sheet: &ReviewSheet) -> Result<Vec<(usize, String)>> {
    // A manual edit can prevent automatic alignment even when the original
    // source pair and its owner are still uniquely identifiable.
    let rows = &sheet.unresolved;
    ensure!(rows.len() <= MAX_PAIRS, "Too many inspection candidates");
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    // Disagreement groups partition page slots. Reject both occurrences of
    // any overlap, including overlaps with otherwise ineligible rows.
    let mut slots = HashMap::new();
    let mut owners = HashMap::new();
    let mut candidates = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let Some(id) = row.block.as_deref().filter(|id| !id.is_empty()) else {
            continue;
        };
        // Same group limit as studio::disagreements.
        if row.words.len().saturating_add(row.other_words.len()) > 32 {
            continue;
        }
        candidates.push((i, row, id));
        owners.insert(id, None);
        for &slot in row.words.iter().chain(&row.other_words) {
            slots.insert((row.page, slot), (0u8, None));
        }
    }
    for row in rows {
        for &slot in row.words.iter().chain(&row.other_words) {
            if let Some((count, _)) = slots.get_mut(&(row.page, slot)) {
                *count = count.saturating_add(1);
            }
        }
    }
    // Prefer visible projections over evidence, as in clean::Index. Equal
    // priority claims are ambiguous even if they occur in the same block.
    let mut duplicates = BTreeSet::new();
    for block in &map.blocks {
        let id = block.element.id.as_str();
        if let Some(entry) = owners.get_mut(id) {
            if entry.is_some() {
                duplicates.insert(id);
            } else {
                *entry = Some((block.element.page, owner_key(block)?));
            }
        }
        let visible = block.visible();
        for &slot in &block.element.words {
            let Some((_, owner)) = slots.get_mut(&(block.element.page, slot)) else {
                continue;
            };
            match owner {
                Some((prior, name)) if *prior == visible => *name = None,
                Some((true, _)) => {}
                _ => *owner = Some((visible, Some(id))),
            }
        }
    }
    let mut pairs = Vec::new();
    for (i, row, id) in candidates {
        let Some(Some((page, key))) = owners.get(id) else {
            continue;
        };
        let location = |s: &u32| slots[&(row.page, *s)];
        if duplicates.contains(id)
            || *page != row.page
            || row
                .words
                .iter()
                .chain(&row.other_words)
                .any(|s| location(s).0 != 1)
            || row
                .words
                .iter()
                .any(|s| location(s).1.and_then(|(_, name)| name) != Some(id))
        {
            continue;
        }
        if let Some(pair) = pair_key(map, row, key)? {
            pairs.push((i, pair));
        }
    }
    Ok(pairs)
}

impl Project {
    /// Call beside copy_marks under the parent's publication lock. Keep dormant
    /// identities for undo and redo. The child's fresh sheet determines which
    /// pairs still qualify and match a saved identity.
    pub(super) fn copy_inspections(&self, target: &Path) -> Result<()> {
        // Reread needs no link count when the sidecar is absent. Keep read()
        // strict for interactive use, including creation of the first file.
        #[cfg(not(unix))]
        {
            storage::check_dir(&self.dir)?;
            match self.dir.join(FILE).symlink_metadata() {
                Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
                Err(e) => return Err(e.into()),
                Ok(_) => {}
            }
        }
        let snapshot = read(&self.dir)?;
        if let Some(bytes) = snapshot.as_deref() {
            decode(bytes, &self.version.source_blake3)
                .map_err(|_| anyhow::anyhow!("Cannot copy invalid inspections.json"))?;
            storage::check_dir(target)?;
            storage::write(&target.join(FILE), bytes)?;
        }
        // Compare presence as well as bytes. An empty file is invalid.
        ensure!(
            read(&self.dir)? == snapshot,
            ProjectError::InspectionsChanged
        );
        Ok(())
    }

    fn inspection_pairs(&self, sheet: &ReviewSheet) -> Result<Vec<(usize, String)>> {
        ensure!(
            sheet.source_blake3 == self.version.source_blake3
                && sheet.source_blake3 == self.map.source.blake3
                && sheet.revision == self.version.revision,
            ProjectError::InspectionsChanged
        );
        self.check_readings()?;
        eligible(&self.map, sheet)
    }

    /// Publish status only to a client explicitly requesting private evidence.
    /// A damaged sidecar cannot suppress or authorize any reading.
    pub fn private_plan(&self, sheet: &ReviewSheet) -> Result<Value> {
        let mut plan = sheet.plan_json(true)?;
        plan["inspections"] = self.inspections(sheet).unwrap_or_else(|_| {
            json!({"error": "Reopen the project and check inspections.json. All evidence is still shown."})
        });
        Ok(plan)
    }

    pub fn inspection_sheet(
        &self,
        edition: Option<&Path>,
        plan_id: &str,
        marks: &str,
    ) -> Result<ReviewSheet> {
        let sheet = self.review(edition)?;
        ensure!(sheet.plan_id == plan_id, ProjectError::InspectionsChanged);
        ensure!(sheet.mark_revision == marks, ProjectError::MarksChanged);
        Ok(sheet)
    }

    /// Call only for the private alignment view of a freshly derived sheet.
    pub fn inspections(&self, sheet: &ReviewSheet) -> Result<Value> {
        let pairs = self.inspection_pairs(sheet)?;
        let (stamp, saved) = self.with_current(false, || {
            review::ensure_current(&self.dir, &sheet.mark_revision)?;
            load(&self.dir, &sheet.source_blake3)
        })?;
        let entries: Vec<_> = pairs
            .into_iter()
            .map(|(i, id)| {
                json!({
                    "unresolved_index": i,
                    "pair_id": id,
                    "reviewed": saved.contains(&id),
                })
            })
            .collect();
        Ok(json!({ "stamp": stamp, "entries": entries }))
    }

    /// The caller revalidates the plan and any attached edition first.
    pub fn set_inspection(
        &self,
        sheet: &ReviewSheet,
        stamp: &str,
        pair_id: &str,
        reviewed: bool,
    ) -> Result<String> {
        ensure!(
            digest(stamp)
                && digest(pair_id)
                && self
                    .inspection_pairs(sheet)?
                    .iter()
                    .any(|(_, id)| id == pair_id),
            ProjectError::InspectionsChanged
        );
        self.with_current(true, || {
            review::ensure_current(&self.dir, &sheet.mark_revision)?;
            let (previous_blake3, mut ids) = load(&self.dir, &sheet.source_blake3)?;
            ensure!(previous_blake3 == stamp, ProjectError::InspectionsChanged);
            if reviewed {
                ids.insert(pair_id.to_owned());
            } else {
                ids.remove(pair_id);
            }
            ensure!(ids.len() <= MAX_PAIRS, "Too many saved inspections");
            publish(
                &self.dir,
                sheet,
                Saved {
                    source_blake3: sheet.source_blake3.clone(),
                    previous_blake3,
                    reviewed: ids.into_iter().collect(),
                },
            )
        })
    }
}
