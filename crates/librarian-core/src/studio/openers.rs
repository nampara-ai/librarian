//! Group display lines that form one chapter heading. Keep each original
//! parser element in the evidence layer, including a stray page number.
use super::{Block, Layer, from_words};
use crate::layout::{PageInput, Role};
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

pub(super) fn project(page: &PageInput, blocks: &mut Vec<Block>, start: usize) {
    let word = |i: u32| &page.words[i as usize];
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
