//! Recover line-end evidence. Exports revise only copies of the saved layout.
use super::super::{clean, spelling};
use super::{Block, Edition, Element, Layer, Plan, Role, SourceMap};
use crate::layout::{PageInput, Word};

/// Original page slot and UTF-8 offset in the unprojected block. The left
/// offset locates the mark (or insertion point), the right starts the tail.
#[derive(serde::Serialize)]
pub struct JoinSide<'a> {
    pub block: &'a str,
    pub page: u32,
    pub word: u32,
    pub byte_offset: usize,
}

/// None means absent. Only changes from saved layout to output are logged.
#[derive(serde::Serialize)]
pub struct HyphenChange<'a> {
    pub left: JoinSide<'a>,
    pub right: JoinSide<'a>,
    pub printed: char,
    pub original: Option<char>,
    pub output: Option<char>,
}

fn word<'a>(map: &'a SourceMap, e: &Element, id: u32) -> Option<&'a Word> {
    let page = map.input.pages.get(e.page.checked_sub(1)? as usize)?;
    page_word(page, e, id)
}

fn page_word<'a>(page: &'a PageInput, e: &Element, id: u32) -> Option<&'a Word> {
    let w = page.words.get(id as usize)?;
    (page.number == e.page && !w.rotated && w.quarter_turns == 0 && w.excluded.is_none())
        .then_some(w)
}

fn eligible(b: &Block) -> bool {
    b.layer == Layer::Content && !b.edited && !b.removed && !b.element.spans.iter().any(|s| s.code)
}

fn compound(head: &str, tail: &str) -> bool {
    // recognized's suffix rules operate on ASCII byte indices.
    let (a, b) = (head.to_ascii_lowercase(), tail.to_ascii_lowercase());
    spelling::recognized(&a)
        && spelling::recognized(&b)
        && !spelling::recognized(&format!("{a}{b}"))
}

struct Edge<'a> {
    element: &'a Element,
    id: u32,
    source: &'a Word,
    text: &'a str,
    start: usize,
}

impl<'a> Edge<'a> {
    fn side(&self, offset: usize) -> JoinSide<'a> {
        JoinSide {
            block: &self.element.id,
            page: self.element.page,
            word: self.id,
            byte_offset: self.start + offset,
        }
    }
}

fn decide<'a>(left: Edge<'a>, right: Edge<'a>, separated: bool) -> Option<HyphenChange<'a>> {
    let raw = left.source.text.as_str();
    let mark = raw.chars().next_back()?;
    if !matches!(mark, '-' | '‐' | '\u{ad}' | '‑') || right.text != right.source.text {
        return None;
    }
    let stem = raw.strip_suffix(mark)?;
    let original = if left.text == raw {
        Some(mark)
    } else if left.text == stem {
        None
    } else {
        return None;
    };
    // A single embedded OCR box can cover a full line. Check the complete
    // box above, but pass only the two touching tokens to the dictionary.
    let head = stem
        .rsplit(char::is_whitespace)
        .next()?
        .trim_start_matches(['“', '‘', '"', '\'', '(', '[', '«']);
    let tail = right
        .text
        .split(char::is_whitespace)
        .next()?
        .trim_end_matches([
            ',', '.', ';', ':', '!', '?', ')', ']', '”', '’', '"', '\'', '»', '…',
        ]);
    if head.is_empty()
        || tail.is_empty()
        || !head.chars().chain(tail.chars()).all(char::is_alphabetic)
    {
        return None;
    }
    let output = if separated {
        // A transcript page break or an excluded successor cannot complete a word.
        Some(mark)
    } else if mark == '\u{ad}' {
        None
    } else if original.is_some() {
        if mark == '‑' || !spelling::split_word(head, tail) {
            return None;
        }
        None
    } else {
        if head.len() > 32
            || tail.len() > 32
            || !head.is_ascii()
            || !tail.is_ascii()
            || !compound(head, tail)
        {
            return None;
        }
        Some(mark)
    };
    (original != output).then(|| HyphenChange {
        left: left.side(stem.len()),
        right: right.side(0),
        printed: mark,
        original,
        output,
    })
}

fn boundary<'a>(
    map: &'a SourceMap,
    b: &'a Block,
    next: &'a Block,
    separated: bool,
) -> Option<HyphenChange<'a>> {
    let (a, z) = (&b.element, &next.element);
    if !eligible(next)
        || z.role != Role::Paragraph
        || b.continuation.as_deref().is_some_and(|id| id != z.id)
    {
        return None;
    }
    let (i, j) = (*a.words.last()?, *z.words.first()?);
    let (l, r) = (word(map, a, i)?, word(map, z, j)?);
    let end = a.text.trim_end();
    let start = z.text.trim_start();
    let raw = l.text.as_str();
    let token = if end.ends_with(raw) {
        raw
    } else {
        raw.strip_suffix(raw.chars().next_back()?)?
    };
    let prefix = end.strip_suffix(token)?;
    let suffix = start.strip_prefix(r.text.as_str())?;
    if !(prefix.is_empty() || prefix.ends_with(char::is_whitespace))
        || !(suffix.is_empty() || suffix.starts_with(char::is_whitespace))
    {
        return None;
    }
    decide(
        Edge {
            element: a,
            id: i,
            source: l,
            text: token,
            start: prefix.len(),
        },
        Edge {
            element: z,
            id: j,
            source: r,
            text: &r.text,
            start: z.text.len() - start.len(),
        },
        separated,
    )
}

fn internal<'a>(map: &'a SourceMap, b: &'a Block, changes: &mut Vec<HyphenChange<'a>>) {
    let e = &b.element;
    // A legacy tight continuation can also have lost the final mark of
    // this block. Reconstruct it only for alignment, never as a decision
    // about the output. All earlier byte offsets are unchanged.
    if !e
        .words
        .iter()
        .take(e.words.len().saturating_sub(1))
        .any(|&id| word(map, e, id).is_some_and(|w| w.text.ends_with(['-', '‐', '\u{ad}', '‑'])))
    {
        return;
    }
    let ranges = clean::ranges(map, b).or_else(|| {
        if !e.continues || !e.tight {
            return None;
        }
        let last = &word(map, e, *e.words.last()?)?.text;
        let mark = last.chars().next_back()?;
        if !matches!(mark, '-' | '‐' | '\u{ad}' | '‑') {
            return None;
        }
        let mut aligned = b.clone();
        aligned.element.text.push(mark);
        let mut ranges = clean::ranges(map, &aligned)?;
        ranges.last_mut()?.end = e.text.len();
        Some(ranges)
    });
    let Some(ranges) = ranges else { return };
    for (ids, at) in e.words.windows(2).zip(ranges.windows(2)) {
        if at[0].end != at[1].start || at[0].is_empty() {
            continue;
        }
        let (Some(l), Some(r)) = (word(map, e, ids[0]), word(map, e, ids[1])) else {
            continue;
        };
        let (a, z) = (l.bbox, r.bbox);
        let h = a.h.max(z.h);
        if !a.finite()
            || !z.finite()
            || h <= 0.0
            || z.x >= a.x
            || !(0.7..=3.2).contains(&((z.cy() - a.cy()) / h))
        {
            continue;
        }
        let edge = |i: usize, source: &'a Word| Edge {
            element: e,
            id: ids[i],
            source,
            text: &e.text[at[i].clone()],
            start: at[i].start,
        };
        if let Some(change) = decide(edge(0, l), edge(1, r), false) {
            changes.push(change);
        }
    }
}

impl Block {
    // Once a reread severs a tight link the transcript can no longer
    // restore a missing mark from the pair. Require the exact printed stem.
    pub(in crate::studio) fn detach_continuation(&mut self, page: &PageInput) {
        let e = &self.element;
        if e.tight
            && matches!(e.role, Role::Paragraph | Role::ListItem)
            && eligible(self)
            && let Some(&id) = e.words.last()
            && let Some(w) = page_word(page, e, id)
            && !w.lacks_visible_support()
            && let Some(mark @ ('-' | '‐' | '\u{ad}' | '‑')) = w.text.chars().next_back()
            && let Some(stem) = w.text.strip_suffix(mark)
            && stem.ends_with(char::is_alphabetic)
            && let Some(prefix) = e.text.trim_end().strip_suffix(stem)
            && (prefix.is_empty() || prefix.ends_with(char::is_whitespace))
        {
            let at = e.text.trim_end().len();
            insert_mark(&mut self.element, at, mark, w);
        }
        self.continuation = None;
        self.element.continues = false;
        self.element.tight = false;
    }
}

// A measured prefix never includes the last source character. Preserve
// the other faces and keep any strike on the following word independent.
fn insert_mark(e: &mut Element, at: usize, mark: char, source: &Word) {
    let live = matches!(
        source.marks.strike_shape,
        Some(crate::layout::StrikeShape::Prefix { .. })
    );
    let width = mark.len_utf8() as u32;
    e.text.insert(at, mark);
    let at = at as u32;
    let mut split = false;
    for s in &mut e.spans {
        if s.start >= at {
            s.start += width;
            s.end += width;
        } else if s.end >= at {
            split |= live && s.strikeout;
            s.end += width;
        }
    }
    if split {
        let spans = std::mem::take(&mut e.spans);
        e.spans.reserve(spans.len());
        for s in spans {
            if !s.strikeout || s.start >= at || s.end <= at {
                e.spans.push(s);
                continue;
            }
            let mut before = s.clone();
            before.end = at;
            e.spans.push(before);
            let mut hyphen = s.clone();
            hyphen.start = at;
            hyphen.end = at + width;
            hyphen.strikeout = false;
            hyphen.overprint = false;
            if hyphen
                != (crate::layout::Span {
                    start: at,
                    end: at + width,
                    ..Default::default()
                })
            {
                e.spans.push(hyphen);
            }
            if s.end > at + width {
                e.spans.push(crate::layout::Span {
                    start: at + width,
                    ..s
                });
            }
        }
    }
}

// Apply from right to left.
fn revise(map: &SourceMap, e: &mut Element, change: &HyphenChange<'_>) {
    let at = change.left.byte_offset;
    if let Some(mark) = change.output {
        if let Some(w) = word(map, e, change.left.word) {
            insert_mark(e, at, mark, w);
        }
    } else {
        let width = change.printed.len_utf8() as u32;
        e.text.remove(at);
        for s in &mut e.spans {
            for pos in [&mut s.start, &mut s.end] {
                if *pos as usize > at {
                    *pos = pos.saturating_sub(width).max(at as u32);
                }
            }
        }
    }
}

pub(super) fn apply<'a>(map: &'a SourceMap, edition: Edition, plan: &mut Plan<'a>) {
    for (i, b) in map.blocks.iter().enumerate() {
        let e = &b.element;
        if !plan.included[i] || !eligible(b) || !matches!(e.role, Role::Paragraph | Role::ListItem)
        {
            continue;
        }
        let first = plan.changes.len();
        if edition == Edition::Reading {
            internal(map, b, &mut plan.changes);
        }
        // Find the actual successor before applying the export filter. Only
        // a bridge accepted by the renderer can skip a visible footnote.
        let link = plan.joins.get(&i).unwrap_or(e);
        // A column break in a list can fall between whole words.
        // Keep the two physical boxes in the transcript. In Reading,
        // share one marker and one passage with both block IDs.
        if link.continues
            && (link.tight || e.role == Role::ListItem)
            && let Some(j) = (i + 1..map.blocks.len())
                .find(|j| map.blocks[*j].visible() && !plan.moved.contains(j))
        {
            let next = &map.blocks[j];
            let mut separate = edition == Edition::Transcript || !plan.included[j];
            if e.role == Role::ListItem && !separate {
                // A single continued item across columns must keep its
                // marker and both source IDs. Never consume an edited,
                // redirected or independently continuing paragraph.
                let tail = plan.joins.get(&j).unwrap_or(&next.element);
                if e.page == tail.page
                    && tail.role == Role::Paragraph
                    && !tail.continues
                    && !tail.text.trim().is_empty()
                    && eligible(next)
                    && b.continuation.as_deref().is_none_or(|id| id == tail.id)
                    && !plan.deferred.contains_key(&i)
                    && !plan.deferred.contains_key(&j)
                {
                    plan.list_tails.insert(i, j);
                } else {
                    separate = true;
                }
            }
            if link.tight
                && let Some(change) = boundary(map, b, next, separate)
            {
                plan.changes.push(change);
            }
        }
        if first != plan.changes.len() {
            let copy = plan.joins.entry(i).or_insert_with(|| e.clone());
            for change in plan.changes[first..].iter().rev() {
                revise(map, copy, change);
            }
        }
    }
}
