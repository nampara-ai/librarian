//! Reserve small, isolated readings for visibly damaged index subjects.
//! The optical reader supplies the spelling. Text elsewhere can only
//! corroborate that spelling, never generate a candidate.
use super::{
    Block, Check, Layer, PageInput, PhraseProbe, ProbeKind, RasterStatus, Rect, Role, SourceMap,
    embedded, placed,
};
use crate::layout::{Exclusion, Origin};
use std::collections::{BTreeMap, HashMap};

const MAX_WORD: usize = 32;

fn damaged(s: &str) -> bool {
    if !(4..=MAX_WORD).contains(&s.len())
        || !s.as_bytes()[0].is_ascii_alphabetic()
        || !s
            .bytes()
            .all(|c| c.is_ascii_alphabetic() || matches!(c, b'/' | b'^'))
        || s.bytes().filter(u8::is_ascii_alphabetic).count() < 3
    {
        return false;
    }
    // A single slash between terms is legitimate index punctuation.
    s.contains('^')
        || (s.matches('/').count() == 2
            && s.split('/').any(|part| part.len() >= 3)
            && s.split('/').all(|part| !part.is_empty()))
}

fn region(page: &PageInput, b: &Block, slot: u32) -> Option<Rect> {
    let w = page.words.get(slot as usize)?;
    let r = w.bbox;
    let em = w.size;
    if !damaged(&w.text)
        || !embedded(w)
        || w.leftward
        || !placed(page, r)
        || !(3.0..=30.0).contains(&em)
        || !b
            .element
            .text
            .strip_prefix(&w.text)?
            .starts_with(char::is_whitespace)
        || !crate::studio::index::separated_locator(&b.element.text)
        || page.images.len() > 32
        || page.raster_regions.len() > 1024
        || !page.images.iter().any(|img| {
            img.finite()
                && img.area() >= 0.4 * page.width * page.height
                && img.intersection_area(&r) >= 0.95 * r.area()
        })
        || page
            .raster_regions
            .iter()
            .any(|box_| box_.status != RasterStatus::Unread && box_.bbox.contains_center(&r))
    {
        return None;
    }
    // Include a small margin above ascenders. Keep the following
    // locator, a neighboring column and other printed lines outside.
    let mut x = (r.x - 0.6 * em).max(0.);
    let mut right = (r.right() + 0.6 * em).min(page.width);
    let mut y = (r.y - 0.72 * em).max(0.);
    let mut bottom = (r.bottom() + 0.48 * em).min(page.height);
    for (i, other) in page.words.iter().enumerate() {
        if i == slot as usize {
            continue;
        }
        if other.excluded == Some(Exclusion::OcrConflict(slot)) {
            return None;
        }
        let z = other.bbox;
        if !placed(page, z) || other.excluded.is_some() {
            continue;
        }
        if r.overlap_y(&z) > 0. {
            if z.right() <= r.x {
                x = x.max((z.right() + r.x) * 0.5);
            } else if z.x >= r.right() {
                right = right.min((z.x + r.right()) * 0.5);
            } else {
                return None;
            }
        }
        if r.overlap_x(&z) > 0. {
            if z.bottom() <= r.y {
                y = y.max((2. * z.bottom() + r.y) / 3.);
            }
            if z.y >= r.bottom() {
                bottom = bottom.min((z.y + r.bottom()) * 0.5);
            }
        }
    }
    let bbox = Rect::from_edges(x, y, right, bottom);
    (placed(page, bbox)
        && bbox.w <= 20. * em
        && bbox.h <= 3. * em
        && x + 0.15 * em <= r.x
        && right - 0.15 * em >= r.right()
        && y + 0.25 * em <= r.y
        && bottom - 0.15 * em >= r.bottom())
    .then_some(bbox)
}

pub(super) fn append(
    map: &SourceMap,
    selected: &impl Fn(u32) -> bool,
    out: &mut BTreeMap<u32, Vec<Check>>,
    mut spare: usize,
) -> usize {
    // Existing word, locator, margin and raised-mark checks go first.
    let mut remaining = 96;
    for b in &map.blocks {
        if spare == 0 || remaining == 0 {
            break;
        }
        let e = &b.element;
        if b.layer != Layer::Index
            || e.role != Role::ListItem
            || !b.visible()
            || b.edited
            || b.marker.is_some()
            || !(2..=64).contains(&e.words.len())
            || !selected(e.page)
        {
            continue;
        }
        let Some(page) = e
            .page
            .checked_sub(1)
            .and_then(|n| map.input.pages.get(n as usize))
        else {
            continue;
        };
        let id = e.words[0];
        if !page
            .words
            .get(id as usize)
            .is_some_and(|w| damaged(&w.text))
        {
            continue;
        }
        remaining -= 1;
        let current = out.get(&e.page).map(Vec::as_slice).unwrap_or_default();
        if current.len() >= super::MAX_GROUPS {
            continue;
        }
        let Some(bbox) = region(page, b, id) else {
            continue;
        };
        if !current
            .iter()
            .any(|old| old.bbox.intersection_area(&bbox) > 0.)
        {
            out.entry(e.page).or_default().push(Check {
                bbox,
                probe: Some(PhraseProbe {
                    slot: id,
                    kind: ProbeKind::Subject,
                }),
            });
            spare -= 1;
        }
    }
    spare
}

/// A candidate must already occur elsewhere as a whole alphabetic word.
/// Keep one page number per form and zero for multiple distinct pages.
#[derive(Default)]
pub struct SubjectWords(HashMap<String, u32>);

impl SubjectWords {
    pub fn collect(map: &SourceMap, allowed: impl Fn(u32) -> bool) -> Self {
        let mut words = HashMap::new();
        for b in &map.blocks {
            let e = &b.element;
            if b.layer != Layer::Content
                || !b.visible()
                || b.edited
                || !allowed(e.page)
                || !matches!(e.role, Role::Paragraph | Role::Heading | Role::ListItem)
            {
                continue;
            }
            let Some(p) = e
                .page
                .checked_sub(1)
                .and_then(|n| map.input.pages.get(n as usize))
            else {
                continue;
            };
            // Reconstruct the visible words. A fragment on either side of
            // a joined line or a drop capital is not independent evidence.
            let Some(spans) = crate::studio::clean::ranges(map, b) else {
                continue;
            };
            for (i, id) in e.words.iter().enumerate() {
                let span = &spans[i];
                let Some(w) = p.words.get(*id as usize) else {
                    continue;
                };
                if w.excluded.is_some()
                    || w.origin == Origin::Model
                    || e.text.get(span.clone()) != Some(w.text.as_str())
                    || (i > 0 && !spans[i - 1].is_empty() && spans[i - 1].end == span.start)
                    || spans.get(i + 1).is_some_and(|next| span.end == next.start)
                    || w.rotated
                    || w.leftward
                    || w.quarter_turns != 0
                    || w.text.len() > MAX_WORD + 4
                    || !placed(p, w.bbox)
                {
                    continue;
                }
                let text = w
                    .text
                    .trim_matches(['.', ',', ';', ':', '(', ')', '"', '“', '”']);
                if (3..=MAX_WORD).contains(&text.len())
                    && text.bytes().all(|c| c.is_ascii_alphabetic())
                {
                    if words.len() >= 65_536 {
                        return Self(words);
                    }
                    words
                        .entry(text.to_ascii_lowercase())
                        .and_modify(|n| {
                            if *n != e.page {
                                *n = 0
                            }
                        })
                        .or_insert(e.page);
                }
            }
        }
        Self(words)
    }

    pub fn supports(&self, page: u32, damaged_word: &str, reading: &str) -> bool {
        if !damaged(damaged_word)
            || !(3..=MAX_WORD).contains(&reading.len())
            || !reading.bytes().all(|c| c.is_ascii_alphabetic())
            || self
                .0
                .get(&reading.to_ascii_lowercase())
                .is_none_or(|&n| n == page)
        {
            return false;
        }
        let letters: String = damaged_word
            .chars()
            .filter(char::is_ascii_alphabetic)
            .collect();
        if letters.eq_ignore_ascii_case(reading) || letters.len().abs_diff(reading.len()) > 3 {
            return false;
        }
        // Require a common ordered core. The suspect marks can stand for
        // several strokes, so comparing a fixed prefix would reject initials.
        let mut common = [0usize; MAX_WORD + 1];
        for a in letters.bytes() {
            let mut previous = 0;
            for (j, b) in reading.bytes().enumerate() {
                let old = common[j + 1];
                common[j + 1] = if a.eq_ignore_ascii_case(&b) {
                    previous + 1
                } else {
                    old.max(common[j])
                };
                previous = old;
            }
        }
        let matched = common[reading.len()];
        matched >= 3 && 5 * matched >= 3 * reading.len().max(letters.len())
    }
}
