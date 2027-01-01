//! The same optimistic, all-or-nothing edit contract for CLI and GUI clients.
use super::{
    Block, Footprint, Layer, SourceMap,
    origins::{Origins, Run},
    piece, renumber,
};
use crate::layout::{Rect, Role};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;

/// Upper bound for one all-or-nothing revision, including saved journal entries.
pub const MAX_CHANGES: usize = 16_384;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema)]
pub enum PatchFormat {
    #[serde(rename = "librarian.patch.v1")]
    V1,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Patch {
    pub schema: PatchFormat,
    /// Digest of the immutable PDF.
    pub source_blake3: String,
    /// Opaque token of the specific base projection and its history.
    pub revision: String,
    /// Review-generated patches also depend on the operator decisions at selection time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark_revision: Option<String>,
    pub changes: Vec<Change>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    Text {
        id: String,
        before: String,
        after: String,
        /// Ordered replacements required on marked text. Omitted by legacy journals.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        edits: Option<Vec<TextEdit>>,
    },
    /// Keep the prefix under id. Offset counts UTF-8 bytes in the exact before text.
    Split {
        id: String,
        new_id: String,
        offset: usize,
        before: String,
    },
    /// Absorb the next visible paragraph on this page, reserving its ID for history.
    Join {
        id: String,
        next: String,
        before: String,
        next_before: String,
    },
    /// Zero-based top-left address of the cell, including merged cells.
    Cell {
        id: String,
        row: u32,
        col: u32,
        before: String,
        after: String,
        /// Ordered replacements required on marked text. Omitted by legacy journals.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        edits: Option<Vec<TextEdit>>,
    },
    /// Restore the first extracted text and spans of one edited cell. The
    /// address is zero-based. No replacement text or formatting is accepted.
    RestoreCell {
        id: String,
        row: u32,
        col: u32,
        before: String,
    },
    /// Move or resize the block. Its evidence remains anchored on the source.
    Place {
        id: String,
        bbox: Rect,
    },
    /// Read from this area of the original page instead of the existing image.
    Crop {
        id: String,
        bbox: Rect,
    },
    /// Digest returned by importing the local image, never a filesystem path.
    ReplaceImage {
        id: String,
        asset: String,
    },
    /// Update the alternative text of a picture.
    Alt {
        id: String,
        text: String,
    },
    /// Use 'heading' and a level from 1 through 6 for a section.
    Structure {
        id: String,
        role: Role,
        level: Option<u8>,
    },
    /// Put the block after another block on this page, or first if null.
    Reorder {
        id: String,
        after: Option<String>,
    },
    Remove {
        id: String,
    },
    InsertText {
        id: String,
        page: u32,
        bbox: Rect,
        text: String,
    },
    /// Add a picture of a rectangle of the original PDF. Its initial placement
    /// and source coincide. A later Place moves the picture independently.
    InsertCrop {
        id: String,
        page: u32,
        bbox: Rect,
        alt: String,
    },
    InsertImage {
        id: String,
        page: u32,
        bbox: Rect,
        asset: String,
        alt: String,
    },
}

#[derive(Debug, Error)]
#[error("{0}")]
pub struct EditError(pub String);
type Result<T> = std::result::Result<T, EditError>;

impl Change {
    pub fn id(&self) -> &str {
        match self {
            Self::Split { id, .. }
            | Self::Join { id, .. }
            | Self::Text { id, .. }
            | Self::Cell { id, .. }
            | Self::RestoreCell { id, .. }
            | Self::Place { id, .. }
            | Self::Crop { id, .. }
            | Self::ReplaceImage { id, .. }
            | Self::Alt { id, .. }
            | Self::Structure { id, .. }
            | Self::Reorder { id, .. }
            | Self::Remove { id }
            | Self::InsertText { id, .. }
            | Self::InsertImage { id, .. }
            | Self::InsertCrop { id, .. } => id,
        }
    }
    pub fn asset(&self) -> Option<&str> {
        match self {
            Self::ReplaceImage { asset, .. } | Self::InsertImage { asset, .. } => Some(asset),
            _ => None,
        }
    }
}

pub fn digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn box_in(map: &SourceMap, page: u32, b: Rect) -> Result<()> {
    let within = map
        .input
        .pages
        .get(page.wrapping_sub(1) as usize)
        .is_some_and(|p| {
            b.finite()
                && b.x >= 0.
                && b.y >= 0.
                && b.w > 0.
                && b.h > 0.
                && b.right() <= p.width + 0.001
                && b.bottom() <= p.height + 0.001
        });
    if !within {
        return Err(EditError(format!(
            "Use a positive rectangle inside page {page}"
        )));
    }
    Ok(())
}

fn text(s: &str) -> Result<String> {
    if s.len() > 1_048_576 || s.contains('\0') {
        return Err(EditError(
            "The replacement contains NUL or exceeds 1 MiB".into(),
        ));
    }
    Ok(s.to_owned())
}

/// One half-open replacement in UTF-8 byte offsets. Start and end address
/// the original string. New end addresses the entire resulting string.
/// All bytes between replacements must agree in the two strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TextEdit {
    pub start: usize,
    pub end: usize,
    pub new_end: usize,
}

pub(super) fn trimmed_edit(old: &str, new: &str, base: usize, new_base: usize) -> TextEdit {
    let prefix: usize = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let suffix: usize = old[prefix..]
        .chars()
        .rev()
        .zip(new[prefix..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    TextEdit {
        start: base + prefix,
        end: base + old.len() - suffix,
        new_end: new_base + new.len() - suffix,
    }
}

fn anchor_words(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut rest = text;
    std::iter::from_fn(move || {
        rest = rest.trim_start_matches(|c: char| !c.is_alphanumeric());
        if rest.is_empty() {
            return None;
        }
        let at = text.len() - rest.len();
        let len = rest
            .find(|c: char| !c.is_alphanumeric())
            .unwrap_or(rest.len());
        let (word, tail) = rest.split_at(len);
        rest = tail;
        Some((at, word))
    })
}

fn unique_words(text: &str) -> HashMap<&str, Option<usize>> {
    let mut words = HashMap::new();
    for (at, word) in anchor_words(text) {
        words
            .entry(word)
            .and_modify(|v| *v = None)
            .or_insert(Some(at));
    }
    words
}

/// A block patch has no operator offsets. Split only on whole words unique in
/// both versions, in source order. Never pick a subsequence of crossed matches.
fn local_edits(old: &str, new: &str, outer: &TextEdit) -> Option<Vec<TextEdit>> {
    const MAX_INDEX_BYTES: usize = 64 * 1024;
    const MAX_CHANGE_BYTES: usize = 64;
    if old.len().max(new.len()) > MAX_INDEX_BYTES
        || outer.start == outer.end
        || outer.start == outer.new_end
    {
        return None;
    }
    let before = unique_words(old);
    let after = unique_words(new);
    let mut edits = Vec::new();
    let (mut left, mut right) = (outer.start, outer.start);
    for (at, word) in anchor_words(old) {
        if at < outer.start || at + word.len() > outer.end || before[word].is_none() {
            continue;
        }
        let Some(&Some(to)) = after.get(word) else {
            continue;
        };
        if to < right || to + word.len() > outer.new_end {
            return None;
        }
        if old[left..at] != new[right..to] {
            edits.push(trimmed_edit(&old[left..at], &new[right..to], left, right));
        }
        left = at + word.len();
        right = to + word.len();
    }
    if edits.is_empty() {
        return None;
    }
    edits.push(trimmed_edit(
        &old[left..outer.end],
        &new[right..outer.new_end],
        left,
        right,
    ));
    // The unchanged bytes between edits have identical lengths on both sides.
    let (mut prev, mut new_prev) = (0, 0);
    for edit in &edits {
        let new_start = new_prev + (edit.start - prev);
        if (edit.end - edit.start).max(edit.new_end - new_start) > MAX_CHANGE_BYTES {
            return None;
        }
        (prev, new_prev) = (edit.end, edit.new_end);
    }
    Some(edits)
}

/// A boundary inside a replacement is ambiguous. Enclosing styles inherit
/// the replacement; insertions exactly at either edge stay outside the style.
fn style_boundary(edits: &[TextEdit], pos: usize, is_start: bool) -> Option<usize> {
    let count = edits.partition_point(|e| e.start < pos || (is_start && e.end == pos));
    let Some(edit) = edits[..count].last() else {
        return Some(pos);
    };
    Some(edit.new_end + pos.checked_sub(edit.end)?)
}

// A cut is expressed in the original and resulting UTF-8 strings. Verify the
// unchanged bytes, including both tails, before applying any style offsets.
fn surviving_bytes(old: &str, new: &str, edits: &[TextEdit]) -> Result<Vec<Run>> {
    let invalid = || {
        EditError(
            "Edit ranges must describe the exact before and after text at ordered UTF-8 boundaries"
                .into(),
        )
    };
    if edits.is_empty() || edits.len() > MAX_CHANGES {
        return Err(invalid());
    }
    let (mut left, mut right) = (0, 0usize);
    let mut kept = Vec::with_capacity(edits.len() + 1);
    for edit in edits {
        let gap = old.get(left..edit.start).ok_or_else(invalid)?;
        let dst = right.checked_add(gap.len()).ok_or_else(invalid)?;
        // Retyping a letter is a replacement even when the new glyph
        // matches the old one. Only an empty cut plus empty insert is inert.
        let cut = old.get(edit.start..edit.end).ok_or_else(invalid)?;
        let insert = new.get(dst..edit.new_end).ok_or_else(invalid)?;
        if new.get(right..dst) != Some(gap) || (cut.is_empty() && insert.is_empty()) {
            return Err(invalid());
        }
        if !gap.is_empty() {
            kept.push((left, edit.start, right));
        }
        (left, right) = (edit.end, edit.new_end);
    }
    if old[left..] != new[right..] {
        return Err(invalid());
    }
    if left < old.len() {
        kept.push((left, old.len(), right));
    }
    Ok(kept)
}

/// True for visible revision, emphasis or baseline marks measured on the source.
pub fn is_printed_mark(span: &crate::layout::Span) -> bool {
    span.strikeout
        || span.underline
        || span.highlight
        || span.bold
        || span.italic
        || span.superscript
        || span.subscript
}

// Measured ink belongs to surviving source bytes only. Inserting new text
// inside a deletion must split the stroke instead of extending it.
fn carry_print(
    old: &str,
    spans: &[crate::layout::Span],
    kept: &[Run],
) -> Result<Vec<crate::layout::Span>> {
    let mut out = Vec::new();
    let mut links = 0usize;
    for span in spans {
        let (a, b) = (span.start as usize, span.end as usize);
        if b <= a || old.get(a..b).is_none() {
            continue;
        }
        let first = kept.partition_point(|&(_, end, _)| end <= a);
        for &(start, end, at) in &kept[first..] {
            if start >= b {
                break;
            }
            links = links.saturating_add(span.link.as_ref().map_or(0, String::len));
            if out.len() >= spans.len().saturating_add(MAX_CHANGES) || links > 16 * 1024 * 1024 {
                return Err(EditError(
                    "Too many retained style fragments. Apply a smaller edit.".into(),
                ));
            }
            let mut part = span.clone();
            part.start = (at + (a.max(start) - start)) as u32;
            part.end = (at + (b.min(end) - start)) as u32;
            out.push(part);
        }
    }
    if !out.is_sorted_by_key(|s| s.start) {
        out.sort_by_key(|s| s.start);
    }
    Ok(out)
}

fn has_ink(spans: &[crate::layout::Span]) -> bool {
    spans
        .iter()
        .any(|s| s.strikeout || s.underline || s.highlight)
}

// Paragraph and cell spans both address UTF-8 bytes in the current reading.
// Keep the old text for the journal without changing the source word anchors.
fn replace_styled(
    current: &mut String,
    spans: &mut Vec<crate::layout::Span>,
    after: &str,
    exact: Option<&[TextEdit]>,
    fresh: bool,
) -> Result<(String, Option<Vec<Run>>)> {
    let value = text(after)?;
    let mut survivors = None;
    if let Some(edits) = exact {
        let kept = surviving_bytes(current, &value, edits)?;
        *spans = carry_print(current, spans, &kept)?;
        survivors = Some(kept);
    } else if fresh && spans.iter().any(is_printed_mark) {
        // Identical strings can hide a replacement, just as a pasted
        // suffix can hide which of two adjacent letters survived.
        return Err(EditError("Text with a printed mark requires exact UTF-8 replacements in edits. Use the block editor or supply the selected ranges.".into()));
    } else if !spans.is_empty() && value != *current {
        // Infer only for legacy journals or unmarked text.
        let old = current.as_str();
        let outer = trimmed_edit(old, &value, 0, 0);
        let local = local_edits(old, &value, &outer);
        let edits = local.as_deref().unwrap_or(std::slice::from_ref(&outer));
        spans.retain_mut(|span| {
            let (a, b) = (span.start as usize, span.end as usize);
            if b <= a || old.get(a..b).is_none() {
                return false;
            }
            let Some(start) = style_boundary(edits, a, true) else {
                return false;
            };
            let Some(end) = style_boundary(edits, b, false) else {
                return false;
            };
            span.start = start as u32;
            span.end = end as u32;
            end > start
        });
    }
    Ok((std::mem::replace(current, value), survivors))
}

fn rebuild_table(e: &mut crate::layout::Element) {
    let mut table = String::new();
    let mut previous = None;
    for v in &e.cells {
        if let Some(last) = previous {
            table.push_str(if last == v.row { " | " } else { "\n" });
        }
        table.push_str(&v.text);
        previous = Some(v.row);
    }
    e.text = table;
    e.spans.clear();
}

fn positions(blocks: &[Block]) -> HashMap<String, usize> {
    blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (b.element.id.clone(), i))
        .collect()
}

fn unused_id(pos: &HashMap<String, usize>, id: &str) -> Result<()> {
    if !id.starts_with("user-")
        || !(6..=96).contains(&id.len())
        || pos.contains_key(id)
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(EditError(
            "Choose an unused user- ID with letters, digits, _ or -".into(),
        ));
    }
    Ok(())
}

pub(super) fn positive(r: Rect) -> bool {
    r.finite()
        && r.w > 0.
        && r.h > 0.
        && r.right().is_finite()
        && r.bottom().is_finite()
        && r.right() > r.x
        && r.bottom() > r.y
}

// Clip only derived placements. Source rectangles can straddle the PDF CropBox.
fn placement(page: &crate::layout::PageInput, r: Rect) -> Result<Rect> {
    let clipped = Rect::from_edges(
        r.x.max(0.),
        r.y.max(0.),
        r.right().min(page.width),
        r.bottom().min(page.height),
    );
    if !positive(r) || !positive(clipped) {
        return Err(EditError(format!(
            "No usable placement on page {}",
            page.number
        )));
    }
    Ok(clipped)
}

// Lists have marker slots and nesting; captions can be linked even after a role edit.
// Never clone or consume either relationship as ordinary paragraph text.
fn paragraph<'a>(
    map: &'a SourceMap,
    blocks: &[Block],
    index: usize,
    before: &str,
    seen: &mut std::collections::HashSet<u32>,
) -> Result<&'a crate::layout::PageInput> {
    let b = &blocks[index];
    let e = &b.element;
    let fail = |why: &str| EditError(format!("Block {} · {why}", e.id));
    if e.text != before {
        return Err(fail("Text changed since selection. Refresh and retry"));
    }
    if !b.visible()
        || b.layer != Layer::Content
        || e.role != Role::Paragraph
        || e.level.is_some()
        || b.marker.is_some()
        || b.indent.is_some()
        || b.crop.is_some()
        || b.caption_id.is_some()
        || !e.cells.is_empty()
        || e.rows != 0
        || e.cols != 0
        || e.image_asset.is_some()
        || blocks
            .iter()
            .any(|other| other.caption_id.as_deref() == Some(e.id.as_str()))
    {
        return Err(fail("Select an unlinked content paragraph"));
    }
    if e.id.trim().is_empty()
        || e.text.trim().is_empty()
        || e.text.contains('\0')
        || e.text.len() > 1_048_576
        || blocks
            .iter()
            .filter(|other| other.element.id == e.id)
            .count()
            != 1
    {
        return Err(fail(
            "Expected a unique block ID and nonblank text of at most 1 MiB without NUL",
        ));
    }
    if e.spans
        .iter()
        .any(|s| s.start >= s.end || e.text.get(s.start as usize..s.end as usize).is_none())
    {
        return Err(fail("Invalid UTF-8 style range"));
    }
    if (e.tight && !e.continues)
        || (e.continues
            && !blocks[index + 1..]
                .iter()
                .find(|b| b.visible())
                .is_some_and(|b| {
                    b.element.role == Role::Paragraph && !b.element.text.trim().is_empty()
                }))
    {
        return Err(fail("Invalid paragraph continuation"));
    }
    let page = map
        .input
        .pages
        .get(e.page.wrapping_sub(1) as usize)
        .filter(|p| {
            e.page != 0
                && p.number == e.page
                && p.width.is_finite()
                && p.width > 0.
                && p.height.is_finite()
                && p.height > 0.
        })
        .ok_or_else(|| fail("Invalid page"))?;
    placement(page, e.bbox)?;
    for &id in &e.words {
        if !seen.insert(id)
            || !page
                .words
                .get(id as usize)
                .is_some_and(|w| w.excluded.is_none() && positive(w.bbox))
        {
            return Err(fail("Invalid or repeated source word"));
        }
    }
    Ok(page)
}

// Match the entire ordered evidence stream, allowing layout whitespace only.
// Never guess a slot by text length or search ahead through repeated words.
fn split_geometry(
    page: &crate::layout::PageInput,
    e: &crate::layout::Element,
    offset: usize,
) -> Result<(usize, Rect, Rect)> {
    if e.words.is_empty() {
        // No evidence for a spatial cut. Keep the placement for both editable pieces.
        let r = placement(page, e.bbox)?;
        return Ok((0, r, r));
    }
    let ambiguous = || {
        EditError(format!(
            "Block {} · Cannot align this split to whole source words",
            e.id
        ))
    };
    let mut tail = e.text.as_str();
    let mut cut = 0;
    for &id in &e.words {
        let token = page.words[id as usize].text.trim();
        if token.is_empty() {
            return Err(ambiguous());
        }
        tail = tail.trim_start();
        let start = e.text.len() - tail.len();
        tail = tail.strip_prefix(token).ok_or_else(ambiguous)?;
        if e.text.len() - tail.len() <= offset {
            cut += 1;
        } else if start < offset {
            return Err(ambiguous());
        }
    }
    if !tail.trim().is_empty() {
        return Err(ambiguous());
    }
    let bounds = |ids: &[u32]| {
        ids.iter()
            .map(|&i| page.words[i as usize].bbox)
            .reduce(|a, b| a.union(&b))
            .ok_or_else(ambiguous)
    };
    let left = bounds(&e.words[..cut])?;
    let right = bounds(&e.words[cut..])?;
    let source = left.union(&right);
    if !positive(source) {
        return Err(ambiguous());
    }
    // Respect Place edits: carry each word union into the current destination frame.
    let dest = e.bbox;
    let project = |r: Rect| {
        if dest == source {
            return placement(page, r);
        }
        let x = |v: f32| dest.x + (v - source.x) / source.w * dest.w;
        let y = |v: f32| dest.y + (v - source.y) / source.h * dest.h;
        placement(
            page,
            Rect::from_edges(x(r.x), y(r.y), x(r.right()), y(r.bottom())),
        )
    };
    Ok((cut, project(left)?, project(right)?))
}

fn check_new_edit(blocks: &[Block], idx: usize, change: &Change) -> Result<()> {
    let block = &blocks[idx];
    let fail = |why: &str| EditError(format!("Block {} · {why}", block.element.id));
    match change {
        Change::Alt { .. } if !block.visible() => {
            return Err(fail(
                "Crop or replace the hidden image before adding a description",
            ));
        }
        Change::Text { .. } | Change::Cell { .. }
            if matches!(block.layer, Layer::Evidence | Layer::Background) =>
        {
            return Err(fail(
                "Select the visible text or table instead of its hidden original",
            ));
        }
        Change::Structure { .. } if !block.visible() && block.element.role != Role::Picture => {
            // Inspect the current candidate: an earlier change may have released or claimed slots.
            let claimed: std::collections::HashSet<_> = block.source_slots().collect();
            if !claimed.is_empty()
                && blocks
                    .iter()
                    .enumerate()
                    // Transcript also prints running headers and footers. A
                    // role change may reclaim itself, never a sibling's text.
                    .filter(|(i, b)| {
                        *i != idx
                            && b.element.page == block.element.page
                            && (b.visible() || (!b.removed && b.layer == Layer::Running))
                    })
                    .flat_map(|(_, b)| b.source_slots())
                    .any(|slot| claimed.contains(&slot))
            {
                return Err(fail(
                    "Another block on this page already prints some of these words",
                ));
            }
        }
        _ => {}
    }
    Ok(())
}

impl SourceMap {
    /// The caller verifies the revision token under the project write lock.
    /// Discard the private candidate in full on the first invalid operation.
    pub fn changed(&self, changes: &[Change]) -> Result<Vec<Block>> {
        self.replay_with(std::iter::empty(), changes)
    }

    /// Apply one proposed revision after the active journal. Always start
    /// from the source. Projecting captions or continuations halfway through
    /// can leave the saved view different from reopening that same revision.
    pub fn replay_with<'a>(
        &self,
        committed: impl IntoIterator<Item = &'a Change>,
        changes: &'a [Change],
    ) -> Result<Vec<Block>> {
        if changes.is_empty() || changes.len() > MAX_CHANGES {
            return Err(EditError(
                "Choose between 1 and 16,384 changes per revision".into(),
            ));
        }
        self.apply_changes(
            committed
                .into_iter()
                .map(|c| (c, false))
                .chain(changes.iter().map(|c| (c, true))),
        )
    }

    /// Replay already committed revisions on the original map in one pass.
    pub fn replayed<'a>(
        &self,
        changes: impl IntoIterator<Item = &'a Change>,
    ) -> Result<Vec<Block>> {
        self.apply_changes(changes.into_iter().map(|c| (c, false)))
    }

    fn apply_changes<'a>(
        &self,
        changes: impl IntoIterator<Item = (&'a Change, bool)>,
    ) -> Result<Vec<Block>> {
        let mut blocks = self.blocks.clone();
        // Bind before the first mutation. A projected map may already carry a
        // severed edge; never infer its target again from the changed order.
        let mut next_visible = "";
        for (index, (original, block)) in self.blocks.iter().zip(&mut blocks).enumerate().rev() {
            block.source_position.bind(index);
            if block.element.role == Role::Picture && !block.edited {
                block.automatic_crop = block.uses_automatic_crop();
                block.inherited_alt = block.automatic_crop && block.caption_id.is_some();
            }
            if original.element.continues && block.continuation.is_none() {
                block.continuation = Some(next_visible.to_owned());
            }
            if original.visible() {
                next_visible = &original.element.id;
            }
        }
        let mut pos = positions(&blocks);
        for (c, new_edits) in changes {
            let id = c.id();
            let fail = |msg: &str| EditError(format!("Block {id} · {msg}"));
            if c.asset().is_some_and(|s| !digest(s)) {
                return Err(fail("Expected an imported image digest"));
            }
            if let Change::InsertText { page, bbox, .. }
            | Change::InsertImage { page, bbox, .. }
            | Change::InsertCrop { page, bbox, .. } = c
            {
                unused_id(&pos, id)?;
                box_in(self, *page, *bbox)?;
                let mut e = match c {
                    Change::InsertText { text: t, .. } => {
                        piece(id.to_string(), *page, Role::Paragraph, *bbox, text(t)?)
                    }
                    Change::InsertImage { alt, .. } | Change::InsertCrop { alt, .. } => {
                        piece(id.to_string(), *page, Role::Picture, *bbox, text(alt)?)
                    }
                    _ => unreachable!(),
                };
                e.image_asset = c.asset().map(str::to_owned);
                let mut block = Block::new(e, Layer::Content);
                block.footprint = Footprint::Inserted;
                block.edited = block.element.role == Role::Picture;
                if block.element.image_asset.is_some() {
                    block.crop = None;
                }
                let dest = blocks.partition_point(|b| b.element.page <= *page);
                blocks.insert(dest, block);
                pos = positions(&blocks);
                continue;
            }
            let Some(&idx) = pos.get(id) else {
                return Err(fail("Unknown ID"));
            };
            if blocks[idx].removed {
                return Err(fail("Already removed"));
            }
            // A second painting has different slot numbers, so a test
            // for another block claiming the same slots cannot catch it.
            // Removal of the keeper never turns those samples into text.
            let selected = &blocks[idx];
            if matches!(c, Change::Structure { .. })
                && let Some(page) = self
                    .input
                    .pages
                    .get(selected.element.page.wrapping_sub(1) as usize)
                && selected.source_slots().any(|slot| {
                    page.words
                        .get(slot as usize)
                        .is_some_and(crate::layout::Word::repeated_paint)
                })
            {
                return Err(fail(
                    "This block contains repeated print. Edit the visible reading or insert new text.",
                ));
            }
            if new_edits {
                check_new_edit(&blocks, idx, c)?;
            }
            // Recheck on replay too. Neither equal text nor a deserialized
            // edited block proves which source bytes carried a mark.
            if let Change::RestoreCell { row, col, .. } = c
                && blocks[idx].original_cell(*row, *col).is_none()
            {
                return Err(fail("No recorded original for this visible cell"));
            }
            let block = &mut blocks[idx];
            if let Change::Text { before, after, .. } = c {
                block.source_position.revise(before, after);
            } else {
                block.source_position = super::flow::Position::Changed;
            }
            let e = &mut block.element;
            match c {
                Change::Split {
                    new_id,
                    offset,
                    before,
                    ..
                } => {
                    unused_id(&pos, new_id)?;
                    if blocks.iter().any(|b| b.caption_id.as_ref() == Some(new_id)) {
                        return Err(fail("The new ID is reserved by a caption link"));
                    }
                    let page = paragraph(self, &blocks, idx, before, &mut Default::default())?;
                    let (prefix, suffix) = before
                        .split_at_checked(*offset)
                        .ok_or_else(|| fail("Choose a UTF-8 byte boundary within the paragraph"))?;
                    if prefix.trim().is_empty() || suffix.trim().is_empty() {
                        return Err(fail("Both parts must contain non-whitespace text"));
                    }
                    let left = &mut blocks[idx];
                    let trusted = left.element.words.is_empty() || left.origins.intact(before);
                    if new_edits && !trusted {
                        return Err(fail(
                            "Cannot assign the edited letters to their original source words. Undo the text edits before splitting.",
                        ));
                    }
                    let (cut, a, b) = split_geometry(page, &left.element, *offset)?;
                    // Legacy splits still replay. Never revive a lost binding
                    // on either side by assigning a new block ID.
                    left.origins = if trusted {
                        Origins::Original
                    } else {
                        Origins::Unknown
                    };
                    left.edited = true;
                    let mut right = left.clone();
                    left.continuation = None;
                    let (l, r) = (&mut left.element, &mut right.element);
                    r.id.clone_from(new_id);
                    l.text.truncate(*offset);
                    r.text = suffix.to_owned();
                    l.words.truncate(cut);
                    r.words.drain(..cut);
                    // The two destinations have already been projected through any Place edits.
                    // A subsequent role change must still see the source words of each half.
                    let bounds = |ids: &[u32]| {
                        ids.iter()
                            .map(|&i| page.words[i as usize].bbox)
                            .reduce(|a, b| a.union(&b))
                    };
                    if let Some(rect) = bounds(&l.words) {
                        left.footprint = Footprint::Fixed(rect);
                    }
                    if let Some(rect) = bounds(&r.words) {
                        right.footprint = Footprint::Fixed(rect);
                    }
                    l.bbox = a;
                    r.bbox = b;
                    // The old outgoing edge belongs to the suffix, not the new break.
                    l.continues = false;
                    l.tight = false;
                    let at = *offset as u32; // validated 1 MiB maximum
                    l.spans.retain_mut(|s| {
                        s.end = s.end.min(at);
                        s.start < s.end
                    });
                    r.spans.retain_mut(|s| {
                        s.start = s.start.saturating_sub(at);
                        s.end = s.end.saturating_sub(at);
                        s.start < s.end
                    });
                    blocks.insert(idx + 1, right);
                    pos = positions(&blocks);
                }
                Change::Join {
                    next,
                    before,
                    next_before,
                    ..
                } => {
                    let mut seen = std::collections::HashSet::new();
                    let page = paragraph(self, &blocks, idx, before, &mut seen)?;
                    let j = (idx + 1..blocks.len())
                        .find(|&i| blocks[i].visible())
                        .filter(|&i| {
                            blocks[i].element.page == page.number && &blocks[i].element.id == next
                        })
                        .ok_or_else(|| fail("Select the next visible paragraph on this page"))?;
                    paragraph(self, &blocks, j, next_before, &mut seen)?;
                    if new_edits {
                        // Check both the edge consumed by the join and the one it inherits.
                        for i in [idx, j] {
                            let part = &blocks[i];
                            if part.element.continues
                                && !blocks[i + 1..]
                                    .iter()
                                    .find(|b| b.visible())
                                    .is_some_and(|b| {
                                        part.continuation.as_ref() == Some(&b.element.id)
                                    })
                            {
                                return Err(fail(
                                    "Restore the original paragraph continuation before joining",
                                ));
                            }
                        }
                    }
                    let (head, tail) = blocks.split_at_mut(j);
                    let (left, right) = (&mut head[idx], &mut tail[0]);
                    left.legacy_ink |= right.legacy_ink;
                    left.footprint = left
                        .source_bbox()
                        .into_iter()
                        .chain(right.source_bbox())
                        .reduce(|a, b| a.union(&b))
                        .map_or(Footprint::Inserted, Footprint::Fixed);
                    left.origins =
                        if left.origins.intact(before) && right.origins.intact(next_before) {
                            Origins::Original
                        } else {
                            Origins::Unknown
                        };
                    let (l, r) = (&mut left.element, &mut right.element);
                    if l.origin != r.origin || l.evidence != r.evidence || l.bold != r.bold {
                        return Err(fail("Incompatible paragraph provenance or emphasis"));
                    }
                    let space = !l.tight
                        && !l.text.ends_with(char::is_whitespace)
                        && !r.text.starts_with(char::is_whitespace);
                    let shift = l.text.len() + usize::from(space);
                    if shift + r.text.len() > 1_048_576 {
                        return Err(fail("Joined paragraph exceeds 1 MiB"));
                    }
                    l.bbox = placement(page, l.bbox.union(&r.bbox))?;
                    if space {
                        l.text.push(' ');
                    }
                    l.text.push_str(&r.text);
                    l.spans.extend(r.spans.iter().cloned().map(|mut s| {
                        s.start += shift as u32;
                        s.end += shift as u32;
                        s
                    }));
                    // Keep a tombstone with the old ID, placement, text and styles.
                    // Transfer ownership of each page slot exactly once.
                    l.words.append(&mut r.words);
                    left.continuation = right.continuation.take();
                    l.continues = r.continues;
                    l.tight = r.tight;
                    r.continues = false;
                    r.tight = false;
                    left.edited = true;
                    right.removed = true;
                }
                Change::Text {
                    before,
                    after,
                    edits,
                    ..
                } => {
                    if matches!(e.role, Role::Table | Role::Picture) {
                        return Err(fail("Use cell or image operations here"));
                    }
                    if &e.text != before {
                        return Err(fail("Text changed since selection. Refresh and retry"));
                    }
                    block.legacy_ink |= !new_edits && edits.is_none() && has_ink(&e.spans);
                    let (old, kept) = replace_styled(
                        &mut e.text,
                        &mut e.spans,
                        after,
                        edits.as_deref(),
                        new_edits,
                    )?;
                    if !e.words.is_empty() {
                        block.origins.replace(old, &e.text, kept);
                    }
                    block.edited = true;
                }
                Change::Cell {
                    row,
                    col,
                    before,
                    after,
                    edits,
                    ..
                } => {
                    if e.role != Role::Table {
                        return Err(fail("Expected a table"));
                    }
                    e.legend_owners().map_err(fail)?;
                    // Rebuilding e.text below must not erase evidence of a malformed
                    // source grid or infer missing history on a deserialized edit.
                    let track = if block.edited {
                        !block.original_cells.is_empty()
                    } else {
                        super::table_art::grid_text_matches(e)
                    };
                    let cell = e
                        .cells
                        .iter_mut()
                        .find(|v| v.row == *row && v.col == *col)
                        .ok_or_else(|| fail("Select the top-left address of a cell"))?;
                    if cell.legend_col.is_some() {
                        return Err(fail("Edit the shared key at its printed column"));
                    }
                    if &cell.text != before {
                        return Err(fail("Cell changed since selection. Refresh and retry"));
                    }
                    let legacy_ink = !new_edits && edits.is_none() && has_ink(&cell.spans);
                    let spans = if track && !block.original_cells.contains_key(&(*row, *col)) {
                        cell.spans.clone()
                    } else {
                        Vec::new()
                    };
                    let (original, kept) = replace_styled(
                        &mut cell.text,
                        &mut cell.spans,
                        after,
                        edits.as_deref(),
                        new_edits,
                    )?;
                    if track {
                        if block.original_cells.is_empty() {
                            block.original_table_spans = std::mem::take(&mut e.spans);
                        }
                        super::origins::CellSource::record(
                            block.original_cells.entry((*row, *col)),
                            original,
                            spans,
                            legacy_ink,
                            kept,
                        );
                    } else {
                        block.legacy_ink |= legacy_ink;
                    }
                    block.edited = true;
                    rebuild_table(e);
                }
                Change::RestoreCell {
                    row, col, before, ..
                } => {
                    e.legend_owners().map_err(fail)?;
                    let mut cells = e
                        .cells
                        .iter_mut()
                        .filter(|v| v.row == *row && v.col == *col);
                    let cell = cells
                        .next()
                        .ok_or_else(|| fail("Select the top-left address of a cell"))?;
                    if cells.next().is_some() || cell.legend_col.is_some() {
                        return Err(fail("The selected address must identify one original cell"));
                    }
                    if &cell.text != before {
                        return Err(fail("Cell changed since selection. Refresh and retry"));
                    }
                    let original = block
                        .original_cells
                        .remove(&(*row, *col))
                        .ok_or_else(|| fail("No recorded original for this cell"))?;
                    cell.text = original.text;
                    cell.spans = original.spans;
                    rebuild_table(e);
                    if block.original_cells.is_empty() {
                        block.edited = false;
                        e.spans = std::mem::take(&mut block.original_table_spans);
                    }
                }
                Change::Place { bbox, .. } => {
                    box_in(self, e.page, *bbox)?;
                    if matches!(block.footprint, Footprint::InPlace) {
                        block.footprint = Footprint::Fixed(e.bbox);
                    }
                    e.bbox = *bbox;
                }
                Change::Alt { text: t, .. } => {
                    if e.role != Role::Picture {
                        return Err(fail("Expected an image"));
                    }
                    e.text = text(t)?;
                    // A supplied description belongs to the operator even if it matches the caption.
                    block.inherited_alt = false;
                    block.edited = true;
                }
                Change::Crop { bbox, .. } => {
                    if e.role != Role::Picture {
                        return Err(fail("Expected an image"));
                    }
                    box_in(self, e.page, *bbox)?;
                    block.crop = Some(*bbox);
                    block.automatic_crop = false;
                    block.edited = true;
                    e.image_asset = None;
                    block.layer = Layer::Content;
                }
                Change::ReplaceImage { asset, .. } => {
                    if e.role != Role::Picture {
                        return Err(fail("Expected an image"));
                    }
                    if block.inherited_alt {
                        e.text.clear();
                        block.inherited_alt = false;
                    }
                    e.image_asset = Some(asset.clone());
                    block.edited = true;
                    block.crop = None;
                    block.automatic_crop = false;
                    block.layer = Layer::Content;
                }
                Change::Structure { role, level, .. } => {
                    if matches!(e.role, Role::Table | Role::Picture)
                        || matches!(role, Role::Table | Role::Picture | Role::Hidden)
                    {
                        return Err(fail("Choose a text block and a visible text role"));
                    }
                    if (*role == Role::Heading && !matches!(level, Some(1..=6)))
                        || (*role != Role::Heading && level.is_some())
                    {
                        return Err(fail("Only a heading takes a level from 1 through 6"));
                    }
                    block.layer = if role.furniture() {
                        Layer::Running
                    } else {
                        Layer::Content
                    };
                    e.level = *level;
                    e.role = *role;
                    block.continuation = None;
                    e.continues = false;
                    e.tight = false;
                }
                Change::Reorder { after, .. } => {
                    let page = e.page;
                    let dest = if let Some(anchor) = after {
                        let Some(&n) = pos.get(anchor) else {
                            return Err(fail("Unknown anchor"));
                        };
                        if n == idx || blocks[n].element.page != page || blocks[n].removed {
                            return Err(fail("Select another live block on the same page"));
                        }
                        n + 1
                    } else {
                        blocks.partition_point(|b| b.element.page < page)
                    };
                    let item = blocks.remove(idx);
                    blocks.insert(dest - usize::from(idx < dest), item);
                    pos = positions(&blocks);
                }
                Change::Remove { .. } => block.removed = true,
                Change::InsertText { .. }
                | Change::InsertImage { .. }
                | Change::InsertCrop { .. } => unreachable!(),
            }
        }
        // Resolve links after the entire transaction. A supplied Alt (even one
        // matching the old title) or replacement has already broken inheritance.
        for i in 0..blocks.len() {
            let image = &blocks[i];
            if !image.inherited_alt {
                continue;
            }
            let caption = image
                .caption_id
                .as_ref()
                .and_then(|id| pos.get(id))
                .map(|&j| &blocks[j]);
            let description = match caption {
                Some(c)
                    if c.visible()
                        && c.element.role == Role::Caption
                        && c.element.page == image.element.page =>
                {
                    if !c.edited {
                        continue;
                    }
                    super::figures::caption_parts(&c.element.text)
                        .map(|(label, title)| if title.is_empty() { label } else { title })
                        .filter(|title| title.len() <= 300)
                        .unwrap_or_default()
                }
                _ => "",
            };
            blocks[i].element.text = description.to_owned();
        }
        renumber(&mut blocks);
        Ok(blocks)
    }
}
