//! Narrow, read-only selections inside physical regions. Each run is
//! established from source identities. Geometry never joins fragments.
use super::{Document, INVALID, Page, PageInput, Rect, Role, clip};
use schemars::JsonSchema;
use serde::Serialize;

/// One complete reading element or source cell inside a single physical block.
/// The indices are valid only within this exact layout and report.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Run {
    /// Index in the full document.elements array.
    pub element: u32,
    /// Index in that element's cells, or null for a non-table element.
    pub cell: Option<u32>,
    /// Index in this page's location blocks.
    pub block: u32,
    /// Start in blocks[block].words and word_boxes[block], inclusive.
    pub start: u32,
    /// End in both arrays, exclusive.
    pub end: u32,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct TargetPage {
    pub number: u32,
    /// One clipped, registration-corrected box for every visible word in
    /// each block. Use the same block index and word offset as the report.
    pub word_boxes: Vec<Vec<Rect>>,
    /// In document reading order. No entry expands to a parent on a miss.
    pub runs: Vec<Run>,
    /// Visible slots without a complete selectable unit.
    pub ungrouped_words: u32,
    #[serde(skip)]
    stopped: bool,
    #[serde(skip)]
    edge_slop: f64,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Hit {
    /// Use runs[run] on this page. Offset is relative to that run's start.
    Word { run: u32, offset: u32 },
    /// No visible word contains the point.
    Miss,
    /// An edge (including transform roundoff) or overlapping words preclude a unique reading.
    Ambiguous,
    /// A page stop precludes selection.
    Stopped,
    /// The visible word belongs to an incomplete or divided unit.
    Ungrouped,
}

impl TargetPage {
    /// Select a single open word interior. Count even words that cannot
    /// become runs, so a second box can never silently win a collision.
    pub fn hit(&self, x: f64, y: f64) -> Hit {
        if self.stopped {
            return Hit::Stopped;
        }
        let e = self.edge_slop;
        let mut selected = None;
        for (b, row) in self.word_boxes.iter().enumerate() {
            for (i, rect) in row.iter().enumerate() {
                let left = f64::from(rect.x);
                let top = f64::from(rect.y);
                let right = left + f64::from(rect.w);
                let bottom = top + f64::from(rect.h);
                if x >= left - e && x <= right + e && y >= top - e && y <= bottom + e {
                    if x <= left + e
                        || x >= right - e
                        || y <= top + e
                        || y >= bottom - e
                        || selected.is_some()
                    {
                        return Hit::Ambiguous;
                    }
                    selected = Some((b as u32, i as u32));
                }
            }
        }
        let Some((block, i)) = selected else {
            return Hit::Miss;
        };
        match self
            .runs
            .iter()
            .enumerate()
            .find(|(_, r)| r.block == block && (r.start..r.end).contains(&i))
        {
            Some((n, r)) => Hit::Word {
                run: n as u32,
                offset: i - r.start,
            },
            None => Hit::Ungrouped,
        }
    }

    pub(super) fn build(
        p: &PageInput,
        doc: &Document,
        elements: &[u32],
        page: &Page,
    ) -> Result<Self, &'static str> {
        let mut address = vec![None; p.words.len()];
        let mut word_boxes = Vec::with_capacity(page.blocks.len());
        let mut total = 0u32;
        for (block, parent) in page.blocks.iter().enumerate() {
            let mut boxes = Vec::with_capacity(parent.words.len());
            for (offset, &id) in parent.words.iter().enumerate() {
                let i = id as usize;
                let slot = address.get_mut(i).ok_or(INVALID)?;
                if slot.replace((block, offset)).is_some() {
                    return Err(INVALID);
                }
                let bbox = match page.word_positions.binary_search_by_key(&id, |w| w.word) {
                    Ok(j) => page.word_positions[j].bbox,
                    Err(_) => clip(p.words[i].bbox, p).ok_or(INVALID)?,
                };
                boxes.push(bbox);
                total += 1;
            }
            word_boxes.push(boxes);
        }
        if total as usize + page.withheld.len() != p.words.len() {
            return Err(INVALID);
        }
        // Zoom and sidebar offsets can return an exact visible edge a few
        // double-precision steps inside its box. Never let that pick a side.
        let edge_slop = 16.0 * f64::EPSILON * f64::from(p.width.max(p.height).max(1.0));
        let mut result = Self {
            number: page.number,
            word_boxes,
            edge_slop,
            runs: Vec::new(),
            ungrouped_words: total,
            stopped: !page.stops.is_empty(),
        };
        if result.stopped {
            return Ok(result);
        }
        // Page::slots has already checked that no slot occurs twice and
        // that a table's flattened word order agrees with its source cells.
        let mut keep = |element, cell, words: &[u32]| {
            let Some((b, start)) = words.first().and_then(|&i| address[i as usize]) else {
                return;
            };
            let end = start + words.len();
            if page.blocks[b].words.get(start..end) == Some(words) {
                result.ungrouped_words -= words.len() as u32;
                result.runs.push(Run {
                    element,
                    cell,
                    block: b as u32,
                    start: start as u32,
                    end: end as u32,
                });
            }
        };
        for &element in elements {
            let e = &doc.elements[element as usize];
            if e.role == Role::Table {
                // Never substitute an entire grid for a missing cell.
                for (j, c) in e.cells.iter().enumerate() {
                    if !c.words.is_empty() {
                        keep(element, Some(j as u32), &c.words);
                    }
                }
            } else {
                keep(element, None, &e.words);
            }
        }
        Ok(result)
    }
}
