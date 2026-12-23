//! Manual directory questions. Join by printed folio, never by PDF page index.
use super::{
    HashMap, Layer, MAX_ASSESSED, MAX_RECOVERIES, Recovery, Role, SourceMap, endpoint, scan,
};
use crate::{layout::Origin, studio::Block};

// Use the complete projection, not edited text or a subset of readable slots.
fn tokens<'a>(map: &'a SourceMap, b: &Block) -> Option<Vec<&'a str>> {
    let e = &b.element;
    if b.edited || b.removed || e.text.len() > 512 || !(1..=48).contains(&e.words.len()) {
        return None;
    }
    let page = map.input.pages.get(e.page.checked_sub(1)? as usize)?;
    if page.number != e.page {
        return None;
    }
    let mut parts = Vec::with_capacity(e.words.len());
    for (i, &slot) in e.words.iter().enumerate() {
        let w = page.words.get(slot as usize)?;
        if w.origin == Origin::Model
            || w.excluded.is_some()
            || w.rotated
            || w.quarter_turns != 0
            || w.text.len() > 128
            || w.text.is_empty()
            || w.text.contains(char::is_whitespace)
            || e.words[..i].contains(&slot)
        {
            return None;
        }
        parts.push(w.text.as_str());
    }
    e.text
        .split_whitespace()
        .eq(parts.iter().copied())
        .then_some(parts)
}

fn title(parts: &[&str]) -> Option<String> {
    let text = parts.join(" ");
    let words: Vec<_> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();
    text.contains(char::is_alphabetic)
        .then(|| words.join(" ").to_lowercase())
}

fn clean(s: &str) -> Option<u32> {
    let (n, change) = endpoint(s)?;
    change.is_none().then_some(n)
}

fn identifier(s: &str) -> &str {
    s.strip_suffix(['.', ':']).unwrap_or(s)
}

struct Candidate {
    folio: u32,
    title: String,
    label: Option<String>,
    question: Recovery,
}

fn candidate(map: &SourceMap, b: &Block) -> Option<Candidate> {
    let e = &b.element;
    let parts = tokens(map, b)?;
    let (last, row) = parts.split_last()?;
    let tail = last.trim_start_matches(['.', '·', '…', '‥']);
    let (folio, change) = endpoint(tail)?;
    let (i, glyph, label, body) = if let Some(c) = change {
        if tail.starts_with(c) {
            return None;
        }
        (row.len(), c, None, row)
    } else {
        let [kind, raw, rest @ ..] = row else {
            return None;
        };
        if !kind.eq_ignore_ascii_case("figure") && !kind.eq_ignore_ascii_case("table") {
            return None;
        }
        let id = identifier(raw);
        let number = if let Some((prefix, number)) = id.split_once(['-', '–', '.']) {
            clean(prefix)?;
            number
        } else {
            id
        };
        let (_, Some(c)) = endpoint(number)? else {
            return None;
        };
        if number.starts_with(c) {
            return None;
        }
        (1, c, Some(kind.to_ascii_lowercase()), rest)
    };
    let slot = e.words[i];
    let w = &map.input.pages[e.page as usize - 1].words[slot as usize];
    if !scan(w) {
        return None;
    }
    let digit = if matches!(glyph, 'l' | 'I') { "1" } else { "0" };
    let reason = if label.is_some() {
        "A caption matches the proposed identifier and title at the listed folio. Check both scans."
    } else {
        "The full title matches at the proposed printed folio. Check both scans."
    };
    Some(Candidate {
        folio,
        title: title(body)?,
        label,
        question: Recovery {
            page: e.page,
            words: vec![slot],
            current: w.text.clone(),
            rival: w.text.replacen(glyph, digit, 1),
            support: 1,
            reason,
        },
    })
}

// A second caption with the same label and title but another number (or the
// same number and another title) is a conflict, not additional support.
fn unique(map: &SourceMap, blocks: &[&Block], edge: u32, c: &Candidate) -> bool {
    let mut found = false;
    for b in blocks {
        let e = &b.element;
        if c.label.is_some() && e.role != Role::Caption {
            continue;
        }
        let Some(parts) = tokens(map, b) else {
            continue;
        };
        if let Some(label) = &c.label {
            let [kind, id, rest @ ..] = parts.as_slice() else {
                continue;
            };
            if !kind.eq_ignore_ascii_case(label) {
                continue;
            }
            let same_id = identifier(id) == identifier(&c.question.rival);
            let same_title = title(rest).as_ref() == Some(&c.title);
            if same_id != same_title {
                return false;
            }
            if !same_id {
                continue;
            }
        } else if title(&parts).as_ref() != Some(&c.title) {
            continue;
        }
        if found
            || e.words.contains(&edge)
            || (e.role == Role::Paragraph
                && (parts.len() > 14
                    || e.continues
                    || e.tight
                    || b.indent.is_some()
                    || e.text.contains(['\n', '\t'])
                    || e.text.trim_end().ends_with(['.', ';', ','])))
        {
            return false;
        }
        found = true;
    }
    found
}

pub(super) fn collect(map: &SourceMap, out: &mut Vec<Recovery>) {
    let mut pending = Vec::new();
    for b in &map.blocks {
        if b.layer == Layer::Contents
            && b.element.role == Role::ListItem
            && let Some(c) = candidate(map, b)
        {
            pending.push(c);
            if pending.len() > MAX_ASSESSED {
                return;
            }
        }
    }
    if pending.is_empty() {
        return;
    }
    pending.sort_by_key(|c| (c.question.page, c.question.words[0]));
    // Complete the margin census before answering any question. Reject both
    // reused folios and pages with competing edge numbers, in either order.
    let mut folios = HashMap::new();
    let mut pages = HashMap::new();
    for b in &map.blocks {
        let e = &b.element;
        if b.layer != Layer::Running
            || !matches!(e.role, Role::Header | Role::Footer | Role::PageNumber)
        {
            continue;
        }
        let Some(parts) = tokens(map, b) else {
            continue;
        };
        for (i, part) in parts.iter().enumerate() {
            if (i == 0 || i + 1 == parts.len())
                && let Some(n) = clean(part)
            {
                folios
                    .entry(n)
                    .and_modify(|v| *v = None)
                    .or_insert(Some((e.page, e.words[i])));
                *pages.entry(e.page).or_insert(0usize) += 1;
            }
        }
    }
    let mut targets = HashMap::<u32, Vec<&Block>>::new();
    for b in &map.blocks {
        let e = &b.element;
        if b.layer == Layer::Content
            && b.visible()
            && pages.get(&e.page) == Some(&1)
            && matches!(e.role, Role::Heading | Role::Caption | Role::Paragraph)
        {
            targets.entry(e.page).or_default().push(b);
        }
    }
    let mut remaining = MAX_RECOVERIES;
    let mut budget = MAX_ASSESSED;
    for c in pending {
        let Some(&Some((page, edge))) = folios.get(&c.folio) else {
            continue;
        };
        let Some(blocks) = targets.get(&page) else {
            continue;
        };
        if page <= c.question.page || blocks.len() > budget {
            continue;
        }
        budget -= blocks.len();
        if unique(map, blocks, edge, &c) {
            out.push(c.question);
            remaining -= 1;
            if remaining == 0 {
                break;
            }
        }
    }
}
