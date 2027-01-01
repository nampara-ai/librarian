//! Relate selected editorial text to source positions. Even an exact replay
//! can be a retyping. It never authorizes an edit or transfers a decision.
use super::{Block, ReadingRange, SourceMap, clean, reading::selection_ranges};
use crate::layout::{Cell, Origin, PageInput, Rect, Role, Word};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

const LOCATION: &str = "Select one visible block or the exact row and column of one table cell";
const TEXT: &str = "Cannot replay the entire reading from these original words";
const BOUNDS: &str = "Choose a nonempty range of complete words in UTF-8 bytes";
const AMBIGUOUS: &str = "A selected word has no unique visible owner";
const MISMATCH: &str = "The other project does not have the same source positions";
type Check<T> = Result<T, &'static str>;

#[derive(Serialize)]
pub struct SpanTrace {
    pub page: u32,
    pub words: Vec<Position>,
    pub current: Projection,
    pub against: Option<Projection>,
}

#[derive(Serialize)]
pub struct Position {
    pub slot: u32,
    pub text: String,
    pub bbox: Rect,
    pub origin: Origin,
    pub hidden: bool,
    pub confidence: f32,
}

#[derive(Serialize)]
pub struct Projection {
    /// Ordered by the original selection, even after a move.
    pub selections: Vec<Selection>,
    pub reading_page_blake3: String,
    /// Whole rendered bodies, in page order. A body can combine blocks.
    pub reading_bodies: Vec<ReadingRange>,
}

#[derive(Serialize)]
pub struct Selection {
    pub block: String,
    pub cell: Option<[u32; 2]>,
    pub edited: bool,
    pub bytes: [usize; 2],
    pub text: String,
    pub slots: Vec<u32>,
    /// Extent of the enclosing projection, to distinguish a reused ID
    /// which now owns a longer or shorter run of source positions.
    pub owner_slots: usize,
    pub first_slot: u32,
    pub last_slot: u32,
    /// Half-open offsets including escapes. Missing when the projection loses boundaries.
    pub reading_bytes: Option<[usize; 2]>,
}

fn page(map: &SourceMap, number: u32) -> Check<&PageInput> {
    map.input
        .pages
        .get(number.checked_sub(1).ok_or(LOCATION)? as usize)
        .filter(|p| p.number == number)
        .ok_or(LOCATION)
}
fn word(p: &PageInput, i: u32) -> Check<&Word> {
    p.words
        .get(i as usize)
        .filter(|w| {
            w.excluded.is_none()
                && !w.text.trim().is_empty()
                && w.bbox.finite()
                && w.bbox.w > 0.
                && w.bbox.h > 0.
        })
        .ok_or(TEXT)
}

#[derive(Clone, Copy)]
struct Owner<'a> {
    block: &'a Block,
    cell: Option<&'a Cell>,
}
impl<'a> Owner<'a> {
    fn text(self) -> &'a str {
        self.cell.map_or(&self.block.element.text, |c| &c.text)
    }
    fn ids(self) -> &'a [u32] {
        self.cell.map_or(&self.block.element.words, |c| &c.words)
    }
    fn address(self) -> Option<[u32; 2]> {
        self.cell.map(|c| [c.row, c.col])
    }
    fn offsets(self, map: &SourceMap) -> Check<Vec<Range<usize>>> {
        let Some(c) = self.cell else {
            return clean::ranges(map, self.block).ok_or(TEXT);
        };
        // Require literal tokens and one actual separator. Searching the
        // cell would silently select a later occurrence of the same value.
        let p = page(map, self.block.element.page)?;
        let mut at = 0;
        let mut spans = Vec::with_capacity(c.words.len());
        for &slot in &c.words {
            if at != 0 {
                if !c.text[at..].starts_with([' ', '\n']) {
                    return Err(TEXT);
                }
                at += 1;
            }
            let s = &word(p, slot)?.text;
            if s.trim() != s || !c.text[at..].starts_with(s) {
                return Err(TEXT);
            }
            spans.push(at..at + s.len());
            at += s.len();
        }
        if at != c.text.len() {
            return Err(TEXT);
        }
        Ok(spans)
    }
}

fn choose<'a>(map: &'a SourceMap, n: u32, id: &str, address: Option<[u32; 2]>) -> Check<Owner<'a>> {
    let mut blocks = map
        .blocks
        .iter()
        .filter(|b| b.element.page == n && b.element.id == id);
    let b = blocks.next().filter(|b| b.visible()).ok_or(LOCATION)?;
    if blocks.next().is_some() || id.trim().is_empty() {
        return Err(LOCATION);
    }
    let cell = match (b.element.role, address) {
        (Role::Table, Some(where_)) => {
            let mut cells = b.element.cells.iter().filter(|c| [c.row, c.col] == where_);
            let c = cells.next().ok_or(LOCATION)?;
            if cells.next().is_some() {
                return Err(LOCATION);
            }
            Some(c)
        }
        (Role::Table, None) | (_, Some(_)) | (Role::Picture, None) => return Err(LOCATION),
        (_, None) => None,
    };
    Ok(Owner { block: b, cell })
}

struct Link<'a> {
    owner: Owner<'a>,
    index: usize,
    range: Range<usize>,
}

// Index only the requested slots. Table-wide evidence duplicates its cells,
// and a list marker can also occur in the block's own word sequence.
fn links<'a>(map: &'a SourceMap, n: u32, want: &BTreeSet<u32>) -> Check<BTreeMap<u32, Link<'a>>> {
    let mut result = BTreeMap::new();
    let mut claimed = BTreeSet::new();
    let mut names = BTreeSet::new();
    for block in map
        .blocks
        .iter()
        .filter(|b| b.visible() && b.element.page == n)
    {
        if !names.insert(&block.element.id) {
            return Err(AMBIGUOUS);
        }
        let matched: BTreeSet<_> = block
            .source_slots()
            .filter(|id| want.contains(id))
            .collect();
        if matched.is_empty() {
            continue;
        }
        if !claimed.is_disjoint(&matched) || block.marker.is_some_and(|i| want.contains(&i)) {
            return Err(AMBIGUOUS);
        }
        claimed.extend(matched);
        let mut index = |owner: Owner<'a>| -> Check<()> {
            if !owner.ids().iter().any(|i| want.contains(i)) {
                return Ok(());
            }
            let offsets = owner.offsets(map)?;
            for (index, (&id, range)) in owner.ids().iter().zip(offsets).enumerate() {
                if want.contains(&id)
                    && (range.is_empty()
                        || result
                            .insert(
                                id,
                                Link {
                                    owner,
                                    index,
                                    range,
                                },
                            )
                            .is_some())
                {
                    return Err(AMBIGUOUS);
                }
            }
            Ok(())
        };
        match block.element.role {
            Role::Table => {
                let mut seen = BTreeSet::new();
                for c in &block.element.cells {
                    if !seen.insert((c.row, c.col)) {
                        return Err(AMBIGUOUS);
                    }
                    index(Owner {
                        block,
                        cell: Some(c),
                    })?;
                }
            }
            Role::Picture => return Err(AMBIGUOUS),
            _ => index(Owner { block, cell: None })?,
        }
    }
    if result.len() != want.len() {
        return Err(AMBIGUOUS);
    }
    Ok(result)
}

fn project(map: &SourceMap, n: u32, ids: &[u32], want: &BTreeSet<u32>) -> Check<Projection> {
    let found = links(map, n, want)?;
    let mut selections = Vec::new();
    let mut start = 0;
    while start < ids.len() {
        let first = &found[&ids[start]];
        let o = first.owner;
        let all = o.ids();
        let mut next = start + 1;
        while next < ids.len() {
            let link = &found[&ids[next]];
            if !std::ptr::eq(o.block, link.owner.block)
                || link.owner.address() != o.address()
                || link.index != first.index + (next - start)
            {
                break;
            }
            next += 1;
        }
        let a = first.range.start;
        let b = found[&ids[next - 1]].range.end;
        let id = &o.block.element.id;
        selections.push(Selection {
            block: id.clone(),
            cell: o.address(),
            edited: o.cell.map_or(o.block.edited, |c| o.block.cell_replaced(c)),
            bytes: [a, b],
            text: o.text().get(a..b).ok_or(TEXT)?.to_owned(),
            slots: ids[start..next].to_vec(),
            owner_slots: all.len(),
            first_slot: all[0],
            last_slot: all[all.len() - 1],
            reading_bytes: None,
        });
        start = next;
    }
    let (md, reading_bodies) = selection_ranges(map, n, &mut selections);
    Ok(Projection {
        selections,
        reading_page_blake3: blake3::hash(md.as_bytes()).to_hex().to_string(),
        reading_bodies,
    })
}

/// Byte offsets are local to the saved block or the selected physical cell.
/// Cross-project correspondence requires the same PDF, view and words. Never
/// infer a destination from a block ID, a similar reading or a nearby box.
pub fn trace_span(
    map: &SourceMap,
    n: u32,
    block: &str,
    cell: Option<[u32; 2]>,
    [a, b]: [usize; 2],
    against: Option<&SourceMap>,
) -> Check<SpanTrace> {
    let p = page(map, n)?;
    let owner = choose(map, n, block, cell)?;
    let selected = owner
        .text()
        .get(a..b)
        .filter(|s| !s.trim().is_empty())
        .ok_or(BOUNDS)?;
    let offsets = owner.offsets(map)?;
    let start = offsets
        .iter()
        .position(|r| !r.is_empty() && r.start == a)
        .ok_or(BOUNDS)?;
    let end = offsets
        .iter()
        .position(|r| !r.is_empty() && r.end == b)
        .ok_or(BOUNDS)?;
    let ids = owner
        .ids()
        .get(start..=end)
        .filter(|ids| !ids.is_empty())
        .ok_or(BOUNDS)?;
    let want = ids.iter().copied().collect::<BTreeSet<_>>();
    if want.len() != ids.len() {
        return Err(AMBIGUOUS);
    }
    let current = project(map, n, ids, &want)?;
    let [segment] = current.selections.as_slice() else {
        return Err(AMBIGUOUS);
    };
    if segment.block != block
        || segment.cell != cell
        || segment.bytes != [a, b]
        || segment.text != selected
    {
        return Err(AMBIGUOUS);
    }
    let mut words = Vec::with_capacity(ids.len());
    for &slot in ids {
        let w = word(p, slot)?;
        words.push(Position {
            slot,
            text: w.text.clone(),
            bbox: w.bbox,
            origin: w.origin,
            hidden: w.hidden,
            confidence: w.confidence,
        });
    }
    let against = if let Some(other) = against {
        let q = page(other, n)?;
        if map.source.blake3.is_empty()
            || map.source.blake3 != other.source.blake3
            || map.source.bytes != other.source.bytes
            || (p.width, p.height, p.pdf_to_view) != (q.width, q.height, q.pdf_to_view)
        {
            return Err(MISMATCH);
        }
        for &i in ids {
            let (x, y) = (word(p, i)?, word(q, i)?);
            if x.text != y.text
                || x.bbox != y.bbox
                || x.origin != y.origin
                || x.font != y.font
                || x.hidden != y.hidden
                || x.leftward != y.leftward
                || x.rotated != y.rotated
                || x.quarter_turns != y.quarter_turns
            {
                return Err(MISMATCH);
            }
        }
        Some(project(other, n, ids, &want)?)
    } else {
        None
    };
    Ok(SpanTrace {
        page: n,
        words,
        current,
        against,
    })
}
