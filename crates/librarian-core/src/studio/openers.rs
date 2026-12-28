//! Group display lines that form one chapter heading. Keep each original
//! parser element in the evidence layer, including a stray page number.
use super::{Block, Layer, from_words};
use crate::layout::{Element, Evidence, PageInput, Role};
use std::collections::HashSet;

fn marker(label: &str, number: &str) -> bool {
    let number = number.trim_matches(['.', ':', '-', '–']);
    matches!(
        label.to_ascii_lowercase().as_str(),
        "chapter" | "appendix" | "part" | "book" | "section"
    ) && !number.is_empty()
        && number.len() <= 8
        && ((number.len() == 1 && number.chars().all(|c| c.is_ascii_uppercase()))
            || number.chars().all(|c| c.is_ascii_digit())
            || number.chars().all(|c| "IVXLCDM".contains(c)))
}

// Only infer a missing marker on a closed sheet: one label, one detached
// ordinal and one display line. Parser order need not be reading order.
fn detached_ordinal(page: &PageInput, blocks: &[Block]) -> Option<(usize, u32)> {
    let [label, a, b] = blocks else {
        return None;
    };
    let [first] = label.element.words.as_slice() else {
        return None;
    };
    let (offset, ordinal, title) = if a.layer == Layer::Evidence {
        (1, a, b)
    } else {
        (2, b, a)
    };
    let [id] = ordinal.element.words.as_slice() else {
        return None;
    };
    let line = &title.element.words;
    if label.layer != Layer::Content
        || ordinal.layer != Layer::Evidence
        || ordinal.element.role != Role::Hidden
        || title.layer != Layer::Content
        || !matches!(
            title.element.role,
            Role::Paragraph | Role::Heading | Role::Title
        )
        || line.is_empty()
        || line.len() > 8
        || page.words.len() != line.len() + 2
    {
        return None;
    }
    let label = page.words.get(*first as usize)?;
    let token = page.words.get(*id as usize)?;
    let number = token.text.trim();
    let head = label.bbox;
    let n = token.bbox;
    let gap = n.x - (head.x + head.w);
    if token.excluded.is_some()
        || token.rotated
        || !marker(label.text.trim(), number)
        || number.contains(['.', ':', '-', '–'])
        || (number.len() > 3 && number.bytes().all(|c| c.is_ascii_digit()))
        || !(0.0..=2.0 * head.h).contains(&gap)
        || n.w <= 0.0
        || n.h <= 0.0
        || n.h > head.h * 1.5
        || !(head.y..=head.bottom()).contains(&(n.y + n.h * 0.5))
    {
        return None;
    }
    // Require a separate, compact line below the marker, not a second
    // possible number, a prose paragraph or a trailing folio.
    let top = page.words.get(line[0] as usize)?;
    let last = page.words.get(*line.last()? as usize)?;
    if top.bbox.y < head.union(&n).bottom()
        || !top.text.trim().starts_with(char::is_uppercase)
        || (title.element.role == Role::Paragraph
            && !last.text.trim().starts_with(char::is_uppercase))
    {
        return None;
    }
    for &i in line {
        let w = page.words.get(i as usize)?;
        if marker(label.text.trim(), w.text.trim())
            || !w.text.chars().any(char::is_alphabetic)
            || w.text.ends_with(['.', ',', ';', ':', '!', '?'])
            || (w.bbox.y - top.bbox.y).abs() > top.bbox.h * 0.5
        {
            return None;
        }
    }
    Some((offset, *id))
}

// A bare ordinal has no marker word to vouch for it. Require a dominant,
// left-aligned heading pair at the head of the page with prose directly below.
fn numbered_band(page: &PageInput, blocks: &[Block], start: usize) -> Option<[usize; 2]> {
    let mut flow = blocks
        .iter()
        .enumerate()
        .skip(start)
        .filter(|(_, b)| !matches!(b.layer, Layer::Running | Layer::Background));
    let (a, first) = flow.next()?;
    let (b, second) = flow.next()?;
    let rest: Vec<_> = flow
        .map(|(_, b)| b)
        .filter(|b| b.layer == Layer::Content)
        .collect();
    let (n, t) = (&first.element, &second.element);
    let [id] = n.words.as_slice() else {
        return None;
    };
    let number = page.words.get(*id as usize)?.text.trim();
    // Two digits at most, so a year is never an ordinal.
    if !(1..=2).contains(&number.len())
        || !number.bytes().all(|c| c.is_ascii_digit())
        || number.parse::<u8>().ok()? == 0
        || !(1..=12).contains(&t.words.len())
        || !t.text.trim().starts_with(char::is_uppercase)
        || t.text.trim().ends_with(['.', ',', ';', ':'])
        || [first, second].iter().any(|b| {
            b.layer != Layer::Content
                || b.edited
                || b.removed
                || b.marker.is_some()
                || b.indent.is_some()
                || b.caption_id.is_some()
                || !matches!(b.element.role, Role::Heading | Role::Title)
                || !b.element.bold
        })
        || n.words.iter().chain(&t.words).any(|&i| {
            let w = &page.words[i as usize];
            w.excluded.is_some() || w.rotated
        })
        || page
            .overlays
            .as_ref()
            .is_some_and(|o| o.items.iter().any(|i| i.kind.is_field()))
    {
        return None;
    }
    let prose = |b: &Block| {
        let e = &b.element;
        e.role == Role::Paragraph && !e.bold && e.words.len() >= 12 && e.bbox.h > e.font_size * 2.
    };
    let body: Vec<_> = rest.iter().filter(|b| prose(b)).collect();
    let size = body.iter().map(|b| b.element.font_size).fold(0., f32::max);
    let gap = t.bbox.y - n.bbox.bottom();
    let em = t.font_size;
    let valid = prose(rest.first()?)
        && body.iter().map(|b| b.element.words.len()).sum::<usize>() >= 40
        && size > 0.
        && n.font_size.min(em) >= size * 1.4
        && n.font_size >= em * 0.8
        && n.bbox.y <= page.height * 0.25
        && t.bbox.bottom() <= page.height * 0.38
        && t.bbox.h <= em * 3.
        && (n.bbox.x - t.bbox.x).abs() <= em * 0.5
        && (-0.25 * em..=2.5 * em).contains(&gap)
        // Nothing beside or above the band, no grid, and no peer heading.
        && rest.iter().all(|b| {
            let e = &b.element;
            e.bbox.y >= t.bbox.bottom() - em * 0.25
                && e.cells.is_empty()
                && (!matches!(e.role, Role::Heading | Role::Title) || e.font_size < em * 0.95)
        });
    valid.then_some([a, b])
}

pub(super) fn project(page: &PageInput, blocks: &mut Vec<Block>, start: usize) {
    let word = |i: u32| &page.words[i as usize];
    if let Some([a, b]) = numbered_band(page, blocks, start) {
        let Some(mut title) = prepend_number(&blocks[a].element, &blocks[b].element) else {
            return;
        };
        if title.text.len() > 200
            || title.words.iter().collect::<HashSet<_>>().len() != title.words.len()
        {
            return;
        }
        title.id = format!("p{}-opener", page.number);
        title.role = Role::Heading;
        title.level = Some(1);
        blocks[a].layer = Layer::Evidence;
        blocks[b].layer = Layer::Evidence;
        blocks.insert(a, Block::new(title, Layer::Content));
        return;
    }
    let mut selected = Vec::new();
    let mut ids = Vec::new();
    let mut folio = None;
    let mut edge = None;
    let label_start = start
        + blocks[start..]
            .iter()
            .take_while(|b| b.layer == Layer::Background)
            .count();
    let detached = blocks
        .get(label_start..)
        .and_then(|slice| detached_ordinal(page, slice));
    for (index, b) in blocks.iter().enumerate().skip(start) {
        if detached.is_some_and(|(offset, _)| index == label_start + offset) {
            continue; // Already evidence; its word travels with the label.
        }
        let e = &b.element;
        // A sheet kept visible for incomplete OCR can still carry a legible
        // division heading. The original image remains available for inspection.
        if b.layer == Layer::Running
            || b.layer == Layer::Background
            || (e.role == Role::Picture && e.bbox.area() >= 0.72 * page.width * page.height)
        {
            continue;
        }
        if !matches!(
            e.role,
            Role::Heading | Role::Title | Role::Paragraph | Role::Hidden
        ) || e.words.is_empty()
            || selected.len() == 4
            || e.words.len() + ids.len() > 24
            || e.words
                .iter()
                .any(|&id| word(id).excluded.is_some() || word(id).rotated)
        {
            break;
        }
        // Run the existing opener checks on the full marker's geometry.
        let pair;
        let mut tail = match detached {
            Some((_, id)) if index == label_start => {
                pair = [e.words[0], id];
                &pair[..]
            }
            _ => &e.words[..],
        };
        let last = *tail.last().unwrap();
        let end = word(last);
        let number_at_foot = end.bbox.y > page.height * 0.86
            && end.text.chars().all(|c| c.is_ascii_digit())
            && end.text.len() <= 5;
        if number_at_foot {
            tail = &tail[..tail.len() - 1];
        }
        if tail.is_empty() {
            break;
        }
        let area = tail
            .iter()
            .map(|&i| word(i).bbox)
            .reduce(|a, b| a.union(&b))
            .unwrap();
        if area.bottom() > page.height * 0.38 || area.w > page.width * 0.94 {
            break;
        }
        if let Some((x, cx, bottom, h)) = edge {
            let near_left: f32 = area.x - x;
            let near_center: f32 = area.cx() - cx;
            if area.y - bottom > h * 4.2
                || near_left.abs().min(near_center.abs()) > h * 1.65
                || !matches!(e.role, Role::Heading | Role::Title) && area.h < h * 0.73
                || tail
                    .last()
                    .is_some_and(|&id| word(id).text.ends_with(['.', ',', ';']))
            {
                break;
            }
        } else {
            if tail.len() < 2
                || area.y > page.height * 0.155
                || !marker(word(tail[0]).text.trim(), word(tail[1]).text.trim())
                || !(matches!(e.role, Role::Heading | Role::Title)
                    || word(tail[0]).bbox.h > page.height * 0.016)
            {
                return;
            }
        }
        if number_at_foot {
            folio = Some(last);
        }
        edge = Some((
            area.x,
            area.cx(),
            area.bottom(),
            word(tail[0]).bbox.h.max(5.),
        ));
        selected.push(index);
        ids.extend_from_slice(tail);
    }
    // A chapter and its first subsection can share one display band.
    // Keep both source headings and their independently declared levels.
    if selected
        .iter()
        .filter(|&&i| blocks[i].element.evidence == Evidence::Declared)
        .nth(1)
        .is_some()
    {
        return;
    }
    if ids.len() < 3 || selected.len() == 1 && folio.is_none() {
        return;
    }
    if ids.iter().collect::<HashSet<_>>().len() != ids.len() {
        return;
    }
    let mut e = from_words(page, format!("p{}-opener", page.number), Role::Heading, ids);
    if e.text.len() > 200 || e.text.ends_with(['.', ',', ';']) {
        return;
    }
    e.level = Some(1);
    let position = selected[0];
    for i in selected {
        blocks[i].layer = Layer::Evidence;
    }
    blocks.insert(position, Block::new(e, Layer::Content));
    if let Some(id) = folio {
        let e = from_words(
            page,
            format!("p{}-folio", page.number),
            Role::PageNumber,
            vec![id],
        );
        blocks.push(Block::new(e, Layer::Running));
    }
}

// Some typeset section numbers are separate text boxes on the same
// baseline as the heading. Join them only in the editable projection.
fn numeric_prefix(text: &str) -> bool {
    let Some(core) = text.strip_suffix('.') else {
        return false;
    };
    if core.is_empty() || core.len() > 8 {
        return false;
    }
    core.split('.')
        .all(|part| (1..=3).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit()))
}

fn numbered_heading(
    page: &PageInput,
    prefix: &Block,
    heading: &Block,
) -> Option<crate::layout::Element> {
    let (p, h) = (&prefix.element, &heading.element);
    if p.role != Role::Paragraph
        || h.role != Role::Heading
        || !numeric_prefix(&p.text)
        || [prefix, heading].iter().any(|b| {
            b.layer != Layer::Content
                || b.removed
                || b.edited
                || b.marker.is_some()
                || b.indent.is_some()
                || b.caption_id.is_some()
                || b.element.evidence != crate::layout::Evidence::Layout
                || b.element.continues
                || b.element.tight
                || !b.element.cells.is_empty()
        })
    {
        return None;
    }
    let [num] = p.words.as_slice() else {
        return None;
    };
    let a = page.words.get(*num as usize)?;
    let b = page.words.get(*h.words.first()? as usize)?;
    let em = h.font_size;
    if !(em > 0. && em.is_finite())
        || a.text.trim() != p.text
        || !b.text.contains(char::is_alphabetic)
        || a.font != b.font
        || a.origin != b.origin
        || a.hidden != b.hidden
        || p.bold != h.bold
        || p.origin != h.origin
        || a.rotated
        || b.rotated
        || a.excluded.is_some()
        || b.excluded.is_some()
        || h.words.contains(num)
        || (a.size - b.size).abs() > em * 0.05
        || (p.font_size - em).abs() > em * 0.05
        || !a.bbox.finite()
        || !b.bbox.finite()
        || (a.baseline - b.baseline).abs() > em * 0.15
        || (a.bbox.bottom() - b.bbox.bottom()).abs() > em * 0.2
        || !(0.0..=2.5 * em).contains(&(b.bbox.x - a.bbox.right()))
        || a.bbox.right() > h.bbox.x
        || a.bbox.overlap_y(&b.bbox) < 0.5 * a.bbox.h.min(b.bbox.h)
        || page
            .list_markers
            .iter()
            .any(|m| m.first == *num || m.body == *num)
    {
        return None;
    }
    prepend_number(p, h)
}

// Keep layout's line joins and inline links. Span offsets count UTF-8 bytes.
fn prepend_number(p: &Element, h: &Element) -> Option<Element> {
    if p.evidence == Evidence::Declared && h.evidence == Evidence::Declared {
        return None;
    }
    let [num] = p.words.as_slice() else {
        return None;
    };
    let mut e = h.clone();
    e.id = format!("{}-numbered", h.id);
    let offset = u32::try_from(p.text.len()).ok()?.checked_add(1)?;
    e.text = format!("{} {}", p.text, h.text);
    e.bbox = p.bbox.union(&h.bbox);
    e.confidence = p.confidence.min(h.confidence);
    e.words.insert(0, *num);
    for s in &mut e.spans {
        s.start = s.start.checked_add(offset)?;
        s.end = s.end.checked_add(offset)?;
    }
    e.spans.splice(..0, p.spans.iter().cloned());
    Some(e)
}

pub(super) fn inline(page: &PageInput, blocks: &mut Vec<Block>, start: usize) {
    for i in (start..blocks.len().saturating_sub(1)).rev() {
        if let Some(e) = numbered_heading(page, &blocks[i], &blocks[i + 1]) {
            blocks[i].layer = Layer::Evidence;
            blocks[i + 1].layer = Layer::Evidence;
            blocks.insert(i, Block::new(e, Layer::Content));
        }
    }
}
