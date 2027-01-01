//! Never search for an excerpt to recover its position. Carry UTF-8 offsets
//! through alignment and restrict source claims to recorded word membership.
use super::{Block, Comparison, Kind, Origin, Passage, Rect, SourceMap, WordRef, sequence};
use crate::{
    layout::{Cell, Role, Word},
    studio::clean,
};
use std::ops::Range;

pub(super) fn optical(b: &Block) -> bool {
    matches!(b.element.origin, Origin::OcrLayer | Origin::Ocr)
}

fn word(map: &SourceMap, page: u32, index: u32) -> Option<&Word> {
    let p = map.input.pages.get(page.checked_sub(1)? as usize)?;
    (p.number == page).then_some(())?;
    p.words.get(index as usize)
}

fn locate(
    map: &SourceMap,
    b: &Block,
    cell: Option<&Cell>,
    range: Range<usize>,
    ids: &[u32],
) -> Passage {
    let e = &b.element;
    let text = cell.map_or(e.text.as_str(), |c| c.text.as_str());
    let excerpt = &text[range.clone()];
    let cut = excerpt
        .char_indices()
        .nth(320)
        .map_or(excerpt.len(), |(i, _)| i);
    let mut bbox: Option<Rect> = None;
    let mut words = Vec::with_capacity(ids.len().min(48));
    for &id in ids {
        if let Some(w) = word(map, e.page, id) {
            bbox = Some(bbox.map_or(w.bbox, |r| r.union(&w.bbox)));
            if words.len() < 48 {
                words.push(WordRef {
                    index: id,
                    bbox: w.bbox,
                    origin: w.origin,
                    hidden: w.hidden,
                    corroborated: w.corroborated,
                    confidence: w.recorded_confidence(),
                });
            }
        }
    }
    Passage {
        page: e.page,
        block_id: e.id.clone(),
        role: e.role,
        layer: b.layer,
        edited: b.edited,
        cell: cell.map(|c| [c.row, c.col]),
        bytes: [range.start, range.end],
        marks: None,
        excerpt: excerpt[..cut].to_owned(),
        clipped: cut < excerpt.len(),
        placement: e.bbox,
        source_bbox: cell.map(|c| c.bbox).or(bbox).or(b.crop),
        more_words: ids.len() - words.len(),
        hidden_overlap: None,
        words,
    }
}

pub(super) fn whole(map: &SourceMap, b: &Block) -> Passage {
    // Whole-block findings also include placement, spacing and unmatched
    // passages. After an edit the old slots cannot vouch for that text.
    let ids = if b.edited {
        &[][..]
    } else {
        &b.element.words[..]
    };
    locate(map, b, None, 0..b.element.text.len(), ids)
}
/// Index only words explicitly excluded as invisible. Hidden transcripts
/// over scans may be legitimate readings and already have cell membership.
pub(super) struct Hidden<'a>(std::collections::BTreeMap<u32, Vec<(u32, &'a Word)>>);

impl<'a> Hidden<'a> {
    pub(super) fn new(map: &'a SourceMap) -> Self {
        let mut pages = std::collections::BTreeMap::new();
        for page in &map.input.pages {
            let mut slots = Vec::new();
            for (id, w) in page.words.iter().enumerate() {
                if w.excluded == Some(crate::layout::Exclusion::Invisible)
                    && w.bbox.finite()
                    && w.bbox.w > 0.0
                    && w.bbox.h > 0.0
                    && let Ok(i) = u32::try_from(id)
                {
                    slots.push((i, w));
                }
            }
            if !slots.is_empty() {
                slots.sort_unstable_by(|(i, a), (j, b)| {
                    a.bbox.cy().total_cmp(&b.bbox.cy()).then(i.cmp(j))
                });
                pages.insert(page.number, slots);
            }
        }
        Self(pages)
    }

    pub(super) fn inside(
        &self,
        page: u32,
        rect: Rect,
    ) -> impl Iterator<Item = (u32, &'a Word)> + Clone + '_ {
        let words = self.0.get(&page).map(Vec::as_slice).unwrap_or_default();
        let first = words.partition_point(|(_, w)| w.bbox.cy() < rect.y);
        words[first..]
            .iter()
            .copied()
            .take_while(move |(_, w)| w.bbox.cy() < rect.bottom())
            .filter(move |(_, w)| (rect.x..rect.right()).contains(&w.bbox.cx()))
    }
}

/// A replayed table tracks edits by source slot. Without that history,
/// conservatively withhold original word provenance for the edited table.
pub(super) fn replaced(b: &Block, c: &Cell) -> bool {
    b.cell_replaced(c)
}

pub(super) fn cell<'a>(
    map: &SourceMap,
    b: &Block,
    c: &Cell,
    hidden: impl Iterator<Item = (u32, &'a Word)>,
) -> Passage {
    let edited = replaced(b, c);
    let ids = if edited { &[][..] } else { &c.words[..] };
    let mut p = locate(map, b, Some(c), 0..c.text.len(), ids);
    p.edited = edited;
    let mut overlaps = super::HiddenOverlap {
        total: 0,
        slots: Vec::new(),
    };
    for (slot, _) in hidden {
        overlaps.total += 1;
        if overlaps.slots.len() < 48 {
            overlaps.slots.push(slot);
        }
    }
    p.hidden_overlap = (overlaps.total > 0).then_some(overlaps);
    p
}

/// Compare the origin of each recorded word at its own cell address.
/// Native-only token splitting is not an OCR discrepancy.
pub(super) fn cell_evidence<'a>(
    map: &'a SourceMap,
    b: &'a Block,
    c: &'a Cell,
) -> impl Iterator<Item = (Origin, bool)> + Clone + 'a {
    c.words
        .iter()
        .filter_map(move |&id| word(map, b.element.page, id).map(|w| (w.origin, w.hidden)))
        .chain(
            (c.words.is_empty() && !c.text.is_empty() && optical(b))
                .then_some((b.element.origin, false)),
        )
}
pub(super) fn has_optical(mut evidence: impl Iterator<Item = (Origin, bool)>) -> bool {
    evidence.any(|(origin, hidden)| hidden || matches!(origin, Origin::OcrLayer | Origin::Ocr))
}

struct Reading<'a> {
    map: &'a SourceMap,
    block: &'a Block,
    tokens: Vec<&'a str>,
    bytes: Vec<Range<usize>>,
    slots: Option<Vec<Range<usize>>>,
}

impl<'a> Reading<'a> {
    fn new(map: &'a SourceMap, block: &'a Block) -> Self {
        let mut tokens = Vec::new();
        let mut bytes = Vec::new();
        let text = &block.element.text;
        let mut at = 0;
        for token in text.split_whitespace() {
            at += text[at..].find(token).expect("token belongs to this text");
            tokens.push(token);
            bytes.push(at..at + token.len());
            at += token.len();
        }
        let slots = (!block.edited).then(|| clean::ranges(map, block)).flatten();
        Self {
            map,
            block,
            tokens,
            bytes,
            slots,
        }
    }
    fn span(&self, start: usize, end: usize) -> Range<usize> {
        let at = self
            .bytes
            .get(start)
            .map_or(self.block.element.text.len(), |r| r.start);
        at..if end == start {
            at
        } else {
            self.bytes[end - 1].end
        }
    }
    fn ids(&self, span: &Range<usize>) -> Option<&[u32]> {
        if span.is_empty() {
            return Some(&[]);
        }
        let slots = self.slots.as_ref()?;
        let start = slots.partition_point(|s| s.end <= span.start);
        let end = slots.partition_point(|s| s.start < span.end);
        self.block.element.words.get(start..end)
    }
    fn unsupported(&self, span: &Range<usize>) -> bool {
        !span.is_empty() && !self.block.edited && self.ids(span).is_none_or(|ids| ids.is_empty())
    }
    fn optical(&self, span: &Range<usize>) -> bool {
        if span.is_empty() {
            return false;
        }
        if let Some(ids) = self.ids(span)
            && !ids.is_empty()
        {
            return ids.iter().any(|&id| {
                word(self.map, self.block.element.page, id)
                    .is_some_and(|w| w.hidden || matches!(w.origin, Origin::OcrLayer | Origin::Ocr))
            });
        }
        optical(self.block)
    }
    fn at(&self, span: Range<usize>) -> Passage {
        let ids = self.ids(&span).unwrap_or_default();
        locate(self.map, self.block, None, span, ids)
    }
    fn evidence(&self, span: &Range<usize>) -> Option<impl Iterator<Item = (Origin, bool)> + '_> {
        Some(self.ids(span)?.iter().filter_map(|&id| {
            word(self.map, self.block.element.page, id).map(|w| (w.origin, w.hidden))
        }))
    }
}

/// For identical readings, compare printed marks independently of
/// provenance. The changed range belongs to the projection. Its exact
/// source word membership can be unknowable after a retype.
pub(super) fn marks(
    out: &mut Comparison,
    left: &SourceMap,
    x: &Block,
    right: &SourceMap,
    y: &Block,
    cells: Option<(&Cell, &Cell)>,
) {
    let (u, v) = cells.unzip();
    let text = u.map_or(&x.element.text, |c| &c.text);
    let a = u.map_or(&x.element.spans, |c| &c.spans);
    let b = v.map_or(&y.element.spans, |c| &c.spans);
    if a == b {
        return;
    }
    for (range, before, after) in super::marks::differences(text, a, b) {
        out.record(Kind::TextMarks, true, || {
            let at = |map, block: &Block, cell: Option<&Cell>, style| {
                let mut p = locate(map, block, cell, range.clone(), &[]);
                p.edited = cell.map_or(block.edited, |c| replaced(block, c));
                p.source_bbox = None;
                p.marks = Some(super::TextMarks::from_style(style));
                Some(p)
            };
            (at(left, x, u, before), at(right, y, v, after))
        });
    }
}

pub(super) fn diff(
    out: &mut Comparison,
    left: &SourceMap,
    x: &Block,
    right: &SourceMap,
    y: &Block,
    uncertain: bool,
) {
    let (e, f) = (&x.element, &y.element);
    let identical = e.text == f.text;
    if identical {
        marks(out, left, x, right, y, None);
    }
    if identical
        && x.edited != y.edited
        && !e.text.is_empty()
        && e.role != Role::Picture
        && f.role != Role::Picture
    {
        out.record(Kind::SourceEvidence, true, || {
            (Some(whole(left, x)), Some(whole(right, y)))
        });
        return;
    }
    // An edited block can have an original word list with the old spelling.
    // Do not assign a fresh OCR provenance to an operator's replacement.
    if identical
        && (x.edited
            || y.edited
            || (e.words.len() == f.words.len()
                && e.words.iter().zip(&f.words).all(|(&i, &j)| {
                    word(left, e.page, i).map(|w| (w.origin, w.hidden, &w.text))
                        == word(right, f.page, j).map(|w| (w.origin, w.hidden, &w.text))
                })))
    {
        return;
    }
    let (a, b) = (Reading::new(left, x), Reading::new(right, y));
    if a.tokens == b.tokens && !identical {
        out.record(Kind::Spacing, uncertain, || {
            (Some(whole(left, x)), Some(whole(right, y)))
        });
    }
    let (mut l, mut r) = (0, 0);
    let mut evidence: Option<(usize, usize)> = None;
    let mut precise = true;
    let flush = |out: &mut Comparison, start: (usize, usize), i: usize, j: usize| {
        out.record(Kind::OcrEvidence, true, || {
            (
                Some(a.at(a.span(start.0, i))),
                Some(b.at(b.span(start.1, j))),
            )
        });
    };
    for (i, j) in sequence::word_pairs(&a.tokens, &b.tokens)
        .into_iter()
        .chain([(a.tokens.len(), b.tokens.len())])
    {
        if i != l || j != r {
            if let Some(start) = evidence.take() {
                flush(out, start, l, r);
            }
            let (u, v) = (a.span(l, i), b.span(r, j));
            let ocr = (!x.edited && a.optical(&u)) || (!y.edited && b.optical(&v));
            out.record(
                if ocr { Kind::OcrReading } else { Kind::Rewrite },
                uncertain || ocr || a.unsupported(&u) || b.unsupported(&v),
                || (Some(a.at(u)), Some(b.at(v))),
            );
        }
        if i == a.tokens.len() {
            if let Some(start) = evidence.take() {
                flush(out, start, i, j);
            }
            break;
        }
        let different = match (a.evidence(&a.bytes[i]), b.evidence(&b.bytes[j])) {
            (Some(u), Some(v)) => u.ne(v),
            _ => {
                precise = false;
                false
            }
        };
        if different {
            evidence.get_or_insert((i, j));
        } else if let Some(start) = evidence.take() {
            flush(out, start, i, j);
        }
        l = i + 1;
        r = j + 1;
    }
    if !precise && identical && (optical(x) || optical(y)) {
        out.record(Kind::OcrEvidence, true, || {
            (Some(whole(left, x)), Some(whole(right, y)))
        });
    }
}
