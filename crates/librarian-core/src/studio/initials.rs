//! Restore a drop capital whose height made layout interleave the lines beside
//! it. The original paragraphs stay in the evidence layer.
use super::{Block, Layer};
use crate::layout::{
    Element, Evidence, Origin, PageInput, Role, Span, Word, ends_with_break_hyphen,
};
use std::ops::Range;

/// A source word and its bytes in the element that layout composed.
type Piece<'a> = (u32, &'a Element, Range<usize>);

pub(super) fn refine(page: &PageInput, blocks: &mut Vec<Block>, start: usize) {
    let mut i = start;
    while i + 1 < blocks.len() {
        if let Some(e) = restore(page, &blocks[i], &blocks[i + 1]) {
            blocks[i].layer = Layer::Evidence;
            blocks[i + 1].layer = Layer::Evidence;
            blocks.insert(i, Block::new(e, Layer::Content));
            i += 2;
        }
        i += 1;
    }
}

fn prose(b: &Block) -> bool {
    let e = &b.element;
    b.layer == Layer::Content
        && !b.edited
        && !b.removed
        && e.role == Role::Paragraph
        && e.evidence == Evidence::Layout
        && e.level.is_none()
        && e.cells.is_empty()
}

fn word(page: &PageInput, id: u32) -> Option<&Word> {
    page.words.get(id as usize).filter(|w| {
        w.origin == Origin::Native
            && !w.hidden
            && !w.rotated
            && w.quarter_turns == 0
            && w.excluded.is_none()
            && w.bbox.finite()
            && w.bbox.w > 0.
            && w.bbox.h > 0.
    })
}

fn hyphen(c: char) -> bool {
    matches!(c, '-' | '\u{ad}' | '‐' | '‑')
}

// Layout may have dropped a hyphen where it saw a line end.
fn locate<'a>(page: &PageInput, e: &'a Element, ids: &[u32]) -> Option<Vec<Piece<'a>>> {
    let mut at = 0;
    ids.iter()
        .map(|&id| {
            let token = word(page, id)?.text.trim();
            let rest = e.text[at..].trim_start();
            let start = e.text.len() - rest.len();
            let found = if rest.starts_with(token) {
                token
            } else {
                token
                    .strip_suffix(hyphen)
                    .filter(|stem| rest.starts_with(stem))?
            };
            at = start + found.len();
            Some((id, e, start..at))
        })
        .collect()
}

// Copy text together with the styles and links that cover it.
fn copy(out: &mut Element, source: &Element, range: Range<usize>) {
    let at = out.text.len();
    out.text.push_str(&source.text[range.clone()]);
    for s in &source.spans {
        let start = range.start.max(s.start as usize);
        let end = range.end.min(s.end as usize);
        if start >= end {
            continue;
        }
        let span = Span {
            start: (at + start - range.start) as u32,
            end: (at + end - range.start) as u32,
            ..s.clone()
        };
        // Close the gaps between words of one run, as layout does.
        if let Some(last) = out.spans.last_mut()
            && !span.superscript
            && *last
                == (Span {
                    start: last.start,
                    end: last.end,
                    ..span.clone()
                })
            && out
                .text
                .get(last.end as usize..span.start as usize)
                .is_some_and(|gap| gap.trim().is_empty())
        {
            last.end = span.end;
        } else {
            out.spans.push(span);
        }
    }
}

// A drop capital can also be the whole opening word. For ambiguous
// initials require an independent native occurrence of the joined word.
fn standalone(page: &PageInput, letter: &str, fragment: &str) -> bool {
    let core = |s: &str| {
        s.trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
    };
    let tail = core(fragment);
    let joined = format!("{}{tail}", letter.to_lowercase());
    matches!(letter, "A" | "I" | "O")
        && !page.words.iter().any(|w| {
            w.origin == Origin::Native
                && !w.hidden
                && w.excluded.is_none()
                && core(&w.text) == joined
        })
}

fn restore(page: &PageInput, lead: &Block, body: &Block) -> Option<Element> {
    if !prose(lead)
        || !prose(body)
        || lead.element.continues
        || lead.marker.is_some()
        || body.marker.is_some()
        || lead.element.words.len() > 64
    {
        return None;
    }
    let (lead, body) = (&lead.element, &body.element);
    let (&first, rest) = body.words.split_first()?;
    let initial = word(page, first)?;
    let letter = initial.text.trim();
    let cap = initial.bbox;
    let em = lead.font_size;
    let mut chars = letter.chars();
    if !chars.next()?.is_uppercase()
        || chars.next().is_some()
        || !em.is_finite()
        || em <= 0.
        || cap.h < 1.6 * em
    {
        return None;
    }

    // Everything beside the capital is reordered. Everything below is kept.
    let beside = |id: u32| {
        word(page, id).is_some_and(|w| {
            let r = w.bbox;
            r.x >= cap.right() - 0.25 * em && r.overlap_y(&cap) >= 0.5 * r.h
        })
    };
    let split = rest.iter().position(|&id| !beside(id))?;
    let tail = &rest[split..];
    if split == 0 || !lead.words.iter().all(|&id| beside(id)) || tail.iter().any(|&id| beside(id)) {
        return None;
    }
    let mut pieces = locate(page, lead, &lead.words)?;
    if pieces.last()?.2.end != lead.text.trim_end().len() {
        return None;
    }
    pieces.extend(locate(page, body, &body.words[..=split + 1])?);
    let (_, _, below) = pieces.pop()?;
    pieces.sort_unstable_by_key(|p| p.0);
    // Source order must be complete: capital, short lines, first full line.
    if !pieces.iter().map(|p| p.0).eq(first..tail[0]) {
        return None;
    }

    let opening = word(page, pieces.get(1)?.0)?;
    let margin = opening.bbox.x;
    if !opening.text.trim().starts_with(char::is_lowercase)
        || !(-0.25 * em..=1.5 * em).contains(&(margin - cap.right()))
        || standalone(page, letter, &opening.text)
    {
        return None;
    }

    let mut e = body.clone();
    e.id = format!("{}-initial", body.id);
    e.text.clear();
    e.spans.clear();
    e.font_size = em;
    e.bbox = lead.bbox.union(&body.bbox);
    e.confidence = lead.confidence.min(body.confidence);
    e.words = pieces
        .iter()
        .map(|p| p.0)
        .chain(tail.iter().copied())
        .collect();

    // The same order must read left to right on evenly descending lines.
    let step = 0.5 * em..=2.5 * em;
    let mut rows = 1;
    let mut last = opening;
    for (i, (id, source, range)) in pieces.iter().enumerate() {
        let w = word(page, *id)?;
        if i > 1 {
            let (a, r) = (last.bbox, w.bbox);
            let wrapped = r.overlap_y(&a) < 0.5 * r.h.min(a.h);
            if wrapped {
                if (r.x - margin).abs() > 0.5 * em || !step.contains(&(r.cy() - a.cy())) {
                    return None;
                }
                rows += 1;
            } else if !(-0.25 * em..=3. * em).contains(&(r.x - a.right())) {
                return None;
            }
            if !(wrapped && ends_with_break_hyphen(last.text.trim())) {
                e.text.push(' ');
            }
            last = w;
        }
        copy(&mut e, source, range.clone());
        // Keep layout's dehyphenation for neighbours that stayed together.
        // A changed neighbour invalidates that decision. Restore the source mark.
        let (next, at) = pieces
            .get(i + 1)
            .map_or((body, below.start), |(_, element, span)| {
                (*element, span.start)
            });
        if !std::ptr::eq(*source, next) || range.end != at {
            e.text.push_str(&w.text.trim()[range.len()..]);
        }
    }
    let next = word(page, tail[0])?.bbox;
    if rows < 2
        || (next.x - cap.x).abs() > 0.5 * em
        || next.cy() <= cap.bottom()
        || !step.contains(&(next.cy() - last.bbox.cy()))
    {
        return None;
    }
    if !ends_with_break_hyphen(last.text.trim()) {
        e.text.push(' ');
    }
    copy(&mut e, body, below.start..body.text.len());
    Some(e)
}
