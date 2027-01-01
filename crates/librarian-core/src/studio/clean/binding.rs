//! Hold optical disagreements at a damaged leading edge for a person.
//! This only withholds authority. It never chooses or changes a reading.
use super::{Candidate, Index, SourceKind, SourceMap};
use crate::layout::{Exclusion, Origin};
use std::collections::HashSet;

struct Start {
    page: u32,
    slot: u32,
    left: f32,
    y: f32,
    h: f32,
}

fn tail(s: &str) -> &str {
    let mut chars = s.chars();
    chars.next();
    chars.as_str()
}

// The readings differ by one initial character, added, lost or replaced.
fn initial_only(a: &str, b: &str) -> bool {
    let (x, y) = (tail(a), tail(b));
    let shared = if x == b || x == y {
        x
    } else if y == a {
        y
    } else {
        return false;
    };
    a != b && shared.chars().filter(|c| c.is_alphabetic()).take(2).count() == 2
}

fn start(map: &SourceMap, index: &Index, c: &Candidate) -> Option<Start> {
    let ([slot], [other]) = (c.slots.as_slice(), c.other_words.as_slice()) else {
        return None;
    };
    if c.source != SourceKind::AlternativeOcr
        || !c.located
        || !initial_only(&c.current, &c.alternative)
    {
        return None;
    }
    let page = map.input.pages.get(c.page.checked_sub(1)? as usize)?;
    let word = page.words.get(*slot as usize)?;
    let rival = page.words.get(*other as usize)?;
    if !(word.hidden || word.origin == Origin::OcrLayer)
        || word.corroborated
        || rival.origin != Origin::Ocr
        || rival.excluded != Some(Exclusion::OcrConflict(*slot))
    {
        return None;
    }
    // The block's preceding slot must not be further left on the same row.
    let (block, at) = index.owner(c.page, &c.slots)?;
    if let Some(i) = at.checked_sub(1) {
        let id = *map.blocks[block].element.words.get(i)?;
        let before = page.words.get(id as usize)?.bbox;
        if before.x < word.bbox.x && before.overlap_y(&word.bbox) > 0. {
            return None;
        }
    }
    Some(Start {
        page: c.page,
        slot: *slot,
        // The engine that lost the initial starts too far right.
        left: word.bbox.x.min(rival.bbox.x),
        y: word.bbox.cy(),
        // Hidden text often boxes only lower-case ink. OCR boxes are fuller.
        h: rival.bbox.h,
    })
}

/// Page and word slots that need manual review. Three such starts must agree
/// on an edge within a few rows, so every member has two other witnesses.
pub(super) fn obscured(
    map: &SourceMap,
    index: &Index,
    candidates: &[Candidate],
) -> HashSet<(u32, u32)> {
    let mut starts: Vec<_> = candidates
        .iter()
        .filter_map(|c| start(map, index, c))
        .collect();
    starts.sort_by(|a, b| a.page.cmp(&b.page).then_with(|| a.y.total_cmp(&b.y)));
    let mut held = HashSet::new();
    // A start in the other column can be interleaved between two good
    // witnesses. Check nearby triples, including consecutive ones. Cap the
    // lookahead even for a page with thousands of coincident glyphs.
    const LOOKAHEAD: usize = 32;
    for (i, first) in starts.iter().enumerate() {
        let rest = &starts[i + 1..];
        for (j, last) in rest.iter().take(LOOKAHEAD).enumerate().skip(1) {
            let span = last.y - first.y;
            if first.page != last.page || span > 6. * first.h {
                break;
            }
            let outer = first.h.min(last.h);
            if span > 6. * outer || (last.left - first.left).abs() > 0.35 * outer {
                continue;
            }
            for middle in &rest[..j] {
                let h = outer.min(middle.h);
                let min = first.left.min(middle.left).min(last.left);
                let max = first.left.max(middle.left).max(last.left);
                if span <= 6. * h
                    && middle.y - first.y >= 0.5 * h
                    && last.y - middle.y >= 0.5 * h
                    && max - min <= 0.35 * h
                {
                    held.extend([first, middle, last].map(|s| (s.page, s.slot)));
                }
            }
        }
    }
    held
}
