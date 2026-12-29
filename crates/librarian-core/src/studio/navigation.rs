//! Revision-local navigation. No PDF reads, inference, or changes to the sealed map.
use super::{Block, Layer, SourceMap};
use crate::layout::{Element, Evidence, Role};
use schemars::JsonSchema;
use serde::Serialize;

/// Use the same heading depth in the reading copy and the navigator.
pub(super) fn heading_level(e: &Element) -> u8 {
    if e.role == Role::Title {
        1
    } else {
        e.level.unwrap_or(2).clamp(1, 6)
    }
}

/// One visible heading and its inclusive span in the current projection.
/// Block IDs refer to this revision. Several sections may occupy the same page.
#[derive(Serialize, JsonSchema)]
pub struct Section<'a> {
    /// One-based position in the unfiltered heading list for this revision.
    pub ordinal: usize,
    pub block_id: &'a str,
    pub parent_id: Option<&'a str>,
    pub page: u32,
    pub last_block_id: &'a str,
    pub last_page: u32,
    /// Current heading text, which can differ from the original.
    pub title: &'a str,
    pub layer: Layer,
    pub level: u8,
    pub edited: bool,
    /// Evidence attached to the heading block, independent of user edits.
    pub evidence: Evidence,
    #[serde(skip)]
    first: usize,
    #[serde(skip)]
    last: usize,
}

impl Section<'_> {
    /// The caller must supply an index of a visible block from the same map.
    pub fn contains(&self, index: usize) -> bool {
        (self.first..=self.last).contains(&index)
    }
}

/// Only blocks visible in the current reading copy may be navigation targets.
pub fn navigable(block: &Block) -> bool {
    block.visible() && block.element.role != Role::Hidden
}

fn stream(layer: Layer) -> Layer {
    match layer {
        Layer::Divider => Layer::Index,
        other => other,
    }
}

/// Array order is the live reading order, even after the operator moves a block.
pub fn sections(map: &SourceMap) -> Vec<Section<'_>> {
    let mut entries: Vec<Section<'_>> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for (index, b) in map.blocks.iter().enumerate().filter(|(_, b)| navigable(b)) {
        let e = &b.element;
        if open
            .last()
            .is_some_and(|&at| stream(b.layer) != stream(entries[at].layer))
        {
            open.clear();
        }
        if matches!(e.role, Role::Title | Role::Heading) && !e.text.trim().is_empty() {
            let level = heading_level(e);
            while open.last().is_some_and(|&at| entries[at].level >= level) {
                open.pop();
            }
            let parent_id = open.last().map(|&i| entries[i].block_id);
            open.push(entries.len());
            entries.push(Section {
                ordinal: entries.len() + 1,
                block_id: &e.id,
                parent_id,
                page: e.page,
                last_block_id: &e.id,
                last_page: e.page,
                title: &e.text,
                layer: b.layer,
                level,
                edited: b.edited,
                evidence: e.evidence,
                first: index,
                last: index,
            });
        }
        // At most six live ancestors. Advance only on visible blocks.
        for &at in &open {
            let s = &mut entries[at];
            s.last = index;
            s.last_page = e.page;
            s.last_block_id = &e.id;
        }
    }
    entries
}
