//! A sparse cover can contain several visually prominent labels. Keep
//! the text, but leave logo lettering, dates and report identifiers out
//! of the outline when the page already has a dominant central title.
use super::{Block, Layer};
use crate::layout::{Evidence, Origin, PageInput, Rect, Role};

fn centered(r: Rect, width: f32) -> bool {
    (r.cx() - width * 0.5).abs() <= width * 0.08 && r.w < width * 0.9
}

fn in_logo(rect: Rect, page: &PageInput) -> bool {
    page.images.iter().any(|r| {
        let pad = r.w.min(r.h) * 0.05;
        r.w <= page.width * 0.45
            && r.h <= page.height * 0.25
            && rect.x >= r.x - pad
            && rect.right() <= r.right() + pad
            && rect.y >= r.y - pad
            && rect.bottom() <= r.bottom() + pad
    })
}

fn publication_label(text: &str) -> bool {
    if text.len() > 56 {
        return false;
    }
    let date = text.split_whitespace().collect::<Vec<_>>();
    if let [name, year] = date.as_slice()
        && year.len() == 4
        && year.bytes().all(|c| c.is_ascii_digit())
        && matches!(
            name.trim_end_matches('.').to_ascii_lowercase().as_str(),
            "jan"
                | "january"
                | "feb"
                | "february"
                | "mar"
                | "march"
                | "apr"
                | "april"
                | "may"
                | "jun"
                | "june"
                | "jul"
                | "july"
                | "aug"
                | "august"
                | "sep"
                | "sept"
                | "september"
                | "oct"
                | "october"
                | "nov"
                | "november"
                | "dec"
                | "december"
        )
    {
        return true;
    }
    // A short prefix and an explicit identifier label followed by a code.
    let [labels @ .., number, code] = date.as_slice() else {
        return false;
    };
    labels.len() <= 3
        && matches!(
            number
                .trim_end_matches(['.', ':'])
                .to_ascii_lowercase()
                .as_str(),
            "no" | "number" | "id" | "#"
        )
        && code.bytes().filter(u8::is_ascii_digit).count() >= 4
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-/._".contains(&b))
}

// A slide can split one display line where the columns below it divide.
// Rejoin only adjacent pieces in matching type above detected plots.
pub(super) fn chart_titles(page: &PageInput, blocks: &mut Vec<Block>, start: usize, top: f32) {
    if page.width <= page.height {
        return;
    }
    let mut heads: Vec<_> = (start..blocks.len())
        .filter(|&i| {
            let b = &blocks[i];
            let e = &b.element;
            b.layer == Layer::Content
                && !b.removed
                && !b.edited
                && b.marker.is_none()
                && b.indent.is_none()
                && b.caption_id.is_none()
                && e.role == Role::Heading
                && e.evidence == Evidence::Layout
                && e.origin == Origin::Native
                && e.bbox.bottom() <= top
                && e.font_size > 0.
                && e.bbox.h < e.font_size * 1.55
                && !e.continues
                && !e.words.is_empty()
                && e.words.iter().all(|&j| {
                    page.words.get(j as usize).is_some_and(|w| {
                        w.excluded.is_none()
                            && !w.rotated
                            && !w.hidden
                            && w.origin == Origin::Native
                    })
                })
        })
        .collect();
    if !(3..=24).contains(&heads.len()) {
        return;
    }
    heads.sort_unstable_by(|&a, &b| {
        blocks[a]
            .element
            .bbox
            .y
            .total_cmp(&blocks[b].element.bbox.y)
    });
    for line in heads.chunk_by_mut(|&a, &b| {
        let (e, f) = (&blocks[a].element, &blocks[b].element);
        (e.bbox.cy() - f.bbox.cy()).abs() < 0.35 * e.font_size.min(f.font_size)
    }) {
        line.sort_unstable_by(|&a, &b| {
            blocks[a]
                .element
                .bbox
                .x
                .total_cmp(&blocks[b].element.bbox.x)
        });
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for i in heads {
        let e = &blocks[i].element;
        let size = e.font_size;
        let mut selected = None;
        for (g, group) in groups.iter().enumerate() {
            let left = &blocks[group[0]].element;
            let last = &blocks[*group.last().unwrap()].element;
            if e.level != left.level
                || e.bold != left.bold
                || (size - left.font_size).abs() > size * 0.04
            {
                continue;
            }
            let gap = e.bbox.x - last.bbox.right();
            let same_row = (e.bbox.cy() - last.bbox.cy()).abs() < size * 0.35
                && (-0.05 * size..0.85 * size).contains(&gap);
            let wrap = (e.bbox.x - left.bbox.x).abs() <= 0.35 * size
                && (0.95 * size..2.3 * size).contains(&(e.bbox.cy() - last.bbox.cy()))
                && e.text.starts_with(char::is_lowercase)
                && e.bbox.w < left.bbox.w
                && !last.text.ends_with(['.', '!', '?']);
            if same_row || wrap {
                if selected.is_some() {
                    return;
                }
                selected = Some(g);
            }
        }
        match selected {
            Some(g) => groups[g].push(i),
            None => groups.push(vec![i]),
        }
    }
    let mut insertions = Vec::new();
    for group in groups.into_iter().filter(|g| g.len() > 1) {
        // Read in visual order, insert at the earliest affected flow position.
        let first = *group.iter().min().unwrap();
        let mut joined = blocks[group[0]].element.clone();
        joined.id.push_str("-joined");
        for &i in &group[1..] {
            let other = &blocks[i].element;
            let shift = (joined.text.len() + 1) as u32;
            joined.text.push(' ');
            joined.text.push_str(&other.text);
            joined
                .spans
                .extend(other.spans.iter().cloned().map(|mut span| {
                    span.start += shift;
                    span.end += shift;
                    span
                }));
            joined.words.extend_from_slice(&other.words);
            joined.bbox = joined.bbox.union(&other.bbox);
            joined.confidence = joined.confidence.min(other.confidence);
        }
        if joined.text.len() > 280
            || joined
                .words
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len()
                != joined.words.len()
        {
            continue;
        }
        // A smaller label attached to the title is a kicker.
        if joined.level == Some(1)
            && let Some(prev) = blocks[start..first].iter_mut().rev().find(|b| b.visible())
        {
            let label = &mut prev.element;
            if label.role == Role::Heading
                && label.evidence == Evidence::Layout
                && label.origin == Origin::Native
                && label.font_size < joined.font_size * 0.8
                && label.bbox.w < joined.bbox.w * 0.5
                && (label.bbox.x - joined.bbox.x).abs() < joined.font_size * 0.3
                && (0.0..joined.font_size).contains(&(joined.bbox.y - label.bbox.bottom()))
            {
                label.role = Role::Paragraph;
                label.level = None;
            }
        }
        for i in group {
            blocks[i].layer = Layer::Evidence
        }
        insertions.push((first, Block::new(joined, Layer::Content)));
    }
    insertions.sort_unstable_by_key(|row| row.0);
    for (i, title) in insertions.into_iter().rev() {
        blocks.insert(i, title);
    }
}

// Bold authors can be mistaken for a section between a paper's title
// and its affiliations. Require a centered name list and contact line.
fn byline(page: &PageInput, blocks: &mut [Block]) {
    let mut text = blocks
        .iter_mut()
        .filter(|b| b.visible() && !b.element.text.is_empty())
        .map(|b| &mut b.element);
    let (Some(title), Some(names)) = (text.next(), text.next()) else {
        return;
    };
    let c = |r: Rect| (r.cx() - page.width * 0.5).abs() <= 0.06 * page.width;
    if !matches!(title.role, Role::Title | Role::Heading)
        || (title.role == Role::Heading && title.level != Some(1))
        || title.bbox.y > page.height * 0.25
        || !c(title.bbox)
        || names.role != Role::Heading
        || names.evidence != Evidence::Layout
        || names.origin != Origin::Native
        || !names.bold
        || names.font_size >= title.font_size
        || !c(names.bbox)
        || names.bbox.y < title.bbox.bottom()
        || names.bbox.y - title.bbox.bottom() > names.font_size * 1.5
    {
        return;
    }
    let mut people = names.text.split(',');
    if people.clone().nth(2).is_none()
        || !people.all(|name| {
            let n = name.split_whitespace().count();
            (2..=5).contains(&n) && name.trim_start().starts_with(char::is_uppercase)
        })
    {
        return;
    }
    if text
        .take(3)
        .take_while(|e| {
            e.role == Role::Paragraph
                && c(e.bbox)
                && e.bbox.y >= names.bbox.bottom()
                && e.bbox.y - names.bbox.bottom() < 8.0 * names.font_size
        })
        .any(|e| {
            e.text.split_whitespace().any(|s| {
                s.split_once('@')
                    .is_some_and(|(user, host)| !user.is_empty() && host.contains('.'))
            })
        })
    {
        names.role = Role::Paragraph;
        names.level = None;
    }
}

pub(super) fn refine(page: &PageInput, blocks: &mut [Block]) {
    byline(page, blocks);
    if page.images.len() > 16
        || page.words.len() > 120
        || page.words.is_empty()
        || page.width <= 0.0
        || page.height <= 0.0
    {
        return;
    }
    let mut title = None;
    let mut rival = 0_f32;
    for block in blocks.iter().filter(|b| b.visible()) {
        let e = &block.element;
        if block.layer != Layer::Content || !e.cells.is_empty() {
            return;
        }
        if e.role == Role::Picture || in_logo(e.bbox, page) {
            continue;
        }
        if e.role == Role::Paragraph && e.words.len() >= 24 {
            return;
        }
        let display = matches!(e.role, Role::Title | Role::Heading)
            && e.origin == Origin::Native
            && e.bold
            && centered(e.bbox, page.width)
            && e.bbox.w > 0.35 * page.width
            && (3..=24).contains(&e.words.len())
            && e.bbox.cy() < 0.72 * page.height
            && !publication_label(&e.text);
        if display {
            if title.replace(e.font_size).is_some() {
                return;
            }
        } else {
            rival = rival.max(e.font_size);
        }
    }
    let Some(size) = title else {
        return;
    };
    if rival <= 0.0 || size < 1.25 * rival {
        return;
    }
    for block in blocks {
        let e = &mut block.element;
        if block.layer == Layer::Content
            && e.role == Role::Heading
            && e.evidence == Evidence::Layout
            && (in_logo(e.bbox, page)
                || (e.font_size < size
                    && centered(e.bbox, page.width)
                    && publication_label(&e.text)))
        {
            e.role = Role::Paragraph;
            e.level = None;
        }
    }
}
