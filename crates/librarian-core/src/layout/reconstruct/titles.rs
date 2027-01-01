//! Restore printed vertical axis titles to figures with linked data.
//! Rotated PDF text stays outside ordinary reading flow. Move it only
//! when the entire set belongs to one figure and each title lines up
//! with its own printed scale. The linked table retains all its cells.
use super::{Element, Font, Origin, PageInput, Rect, Role, Word, columns, totals, union_all};
use std::collections::{HashMap, HashSet};

fn plain_type(w: &Word, fonts: &[Font]) -> bool {
    w.origin == Origin::Native
        && !w.hidden
        && !w.leftward
        && w.excluded.is_none()
        && w.ink_font.is_none()
        && !w.hyphen
        && !w.has_glyph_readings()
        && w.marks.is_empty()
        && w.scripts.is_empty()
        && w.superscript_start.is_none()
        && !w.text.is_empty()
        && !w.text.chars().any(char::is_whitespace)
        && (3.0..=72.0).contains(&w.size)
        && fonts
            .get(w.font as usize)
            .is_some_and(|f| !f.italic && !f.bold && !f.mono)
}

// In displayed coordinates each line reads from bottom to top and the
// next line starts to its right. Verify the PDF order against this geometry.
fn title(page: &PageInput, words: &[u32], scale: Rect, em: f32) -> Option<Vec<u32>> {
    let word = |id: u32| &page.words[id as usize];
    let ids = words
        .iter()
        .copied()
        .filter(|&i| {
            let b = word(i).bbox;
            (0.0..=4.0 * em).contains(&(scale.x - b.cx())) && b.right() <= scale.x
        })
        .collect::<Vec<_>>();
    let first = word(*ids.first()?);
    if ids.len() < 2
        || ids
            .iter()
            .filter(|&&i| word(i).text.chars().any(char::is_alphabetic))
            .count()
            < 2
    {
        return None;
    }
    let area = union_all(ids.iter().map(|&id| word(id).bbox));
    if (area.cy() - scale.cy()).abs() > em
        || area.h < 2. * em
        || area.h > 1.65 * scale.h
        || scale.x - area.right() > 2. * em
        || page.fills.iter().any(|fill| {
            fill.intersection_area(&area) > 0.
                && (!totals::encloses(*fill, scale) || !totals::encloses(*fill, area))
        })
        || page.rules.iter().any(|r| {
            r.right() > area.x && r.x < area.right() && r.y < area.bottom() && r.bottom() > area.y
        })
    {
        return None;
    }
    for &i in &ids {
        let w = word(i);
        if w.font != first.font
            || (w.size - first.size).abs() > 0.1 * em
            || !(0.65..=1.5).contains(&(w.size / em))
            || w.bbox.w > 1.25 * w.size
        {
            return None;
        }
    }
    // Adjacent vertical lines of the same title must overlap in the
    // reading direction. A centered envelope can also enclose two
    // unrelated side notes on opposite ends of the scale.
    let mut previous: Option<Rect> = None;
    for run in ids.chunk_by(|a, b| word(*a).line == word(*b).line) {
        let line = union_all(run.iter().map(|&i| word(i).bbox));
        if previous.is_some_and(|p| p.overlap_y(&line) <= 0.) {
            return None;
        }
        previous = Some(line);
    }
    let mut lines = 1;
    for pair in ids.windows(2) {
        let a = word(pair[0]);
        let b = word(pair[1]);
        let dx = (b.bbox.cx() - a.bbox.cx()) / a.size;
        if a.line == b.line {
            let space = (a.bbox.y - b.bbox.bottom()) / a.size;
            if dx.abs() > 0.32 || !(-0.08..=1.0).contains(&space) || a.bbox.cy() <= b.bbox.cy() {
                return None;
            }
        } else {
            lines += 1;
            if lines > 3 || !(0.65..=1.65).contains(&dx) {
                return None;
            }
        }
    }
    Some(ids)
}

fn attach(
    page: &PageInput,
    fonts: &[Font],
    pic: &Element,
    rotated: &[u32],
) -> Option<(String, Vec<u32>)> {
    if pic.bold
        || !pic.spans.is_empty()
        || !pic.cells.is_empty()
        || pic.origin != Origin::Native
        || !(4..=256).contains(&pic.words.len())
        || page
            .images
            .iter()
            .any(|r| r.intersection_area(&pic.bbox) > 0.)
    {
        return None;
    }
    let word = |id: u32| &page.words[id as usize];
    for &i in rotated.iter().chain(&pic.words) {
        let w = page.words.get(i as usize)?;
        if !plain_type(w, fonts)
            || !w.bbox.finite()
            || !totals::encloses(pic.bbox.grow(0.5), w.bbox)
        {
            return None;
        }
    }
    if rotated.iter().any(|&i| word(i).quarter_turns != 3)
        || pic.words.iter().any(|&i| word(i).rotated)
        || pic
            .text
            .split_whitespace()
            .ne(pic.words.iter().map(|&i| word(i).text.as_str()))
    {
        return None;
    }
    let mut words = Vec::new();
    let mut lines = Vec::new();
    let text = |ids: &[u32]| {
        ids.iter()
            .map(|&i| word(i).text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut rest = &pic.words[..];
    let mut claimed = HashSet::new();
    while let Some(&id) = rest.first() {
        let zero = word(id);
        if !matches!(zero.text.as_str(), "0" | "0%") {
            break;
        }
        let ticks = totals::ruled_ticks(page, &pic.words, zero)?;
        rest = rest.strip_prefix(ticks.as_slice())?;
        let scale = union_all(ticks.iter().map(|&i| word(i).bbox));
        let ids = title(page, rotated, scale, zero.size)?;
        if ids.iter().any(|&i| !claimed.insert(i)) {
            return None;
        }
        lines.push(text(&ids));
        lines.push(text(&ticks));
        words.extend(ids);
        words.extend(ticks);
    }
    if claimed.len() != rotated.len() {
        return None;
    }
    if !rest.is_empty() {
        // Preserve the original key, including internal line breaks.
        let mut tail = pic.text.as_str();
        for _ in 0..(pic.words.len() - rest.len()) {
            tail = tail.trim_start().split_once(char::is_whitespace)?.1;
        }
        lines.push(tail.trim_start().to_owned());
        words.extend_from_slice(rest);
    }
    Some((lines.join("\n"), words))
}

pub(super) fn expand(
    elements: &mut Vec<Element>,
    pages: &[PageInput],
    index: &HashMap<u32, usize>,
    fonts: &[Font],
) {
    if !elements.iter().any(|e| e.source_figure.is_some()) {
        return;
    }
    let remaining = columns::available(pages, index, elements, |p| {
        (5..=1024).contains(&p.rules.len()) && p.fills.len() <= 512
    });
    if remaining.is_empty() {
        return;
    }
    let mut moved = HashSet::new();
    for i in 0..elements.len().saturating_sub(1) {
        let pic = &elements[i];
        let table = &elements[i + 1];
        if pic.role != Role::Picture
            || table.role != Role::Table
            || table.page != pic.page
            || table.source_figure.as_deref() != Some(pic.id.as_str())
        {
            continue;
        }
        let Some(at) = remaining.get(&pic.page).and_then(|r| r.single_owner()) else {
            continue;
        };
        if moved.contains(&at) {
            continue;
        }
        let page = &pages[index[&pic.page]];
        if let Some((text, words)) = attach(page, fonts, pic, &elements[at].words) {
            elements[i].text = text;
            elements[i].words = words;
            moved.insert(at);
        }
    }
    if !moved.is_empty() {
        let mut at = 0;
        elements.retain(|_| {
            let keep = !moved.contains(&at);
            at += 1;
            keep
        });
    }
}
