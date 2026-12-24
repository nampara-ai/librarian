//! Recover display type from scans. Another sheet supplies a comparison key,
//! never replacement copy. Run while blocks are still grouped by page.
use super::{Block, Layer, from_words, visual_rows as rows};
use crate::layout::{DocumentInput, Origin, PageInput, Rect, Role};

const FRONT: usize = 6;
const BACK: usize = 3;

struct Display {
    ids: Vec<u32>,
    key: String,
    height: f32,
}

fn bounds(p: &PageInput, ids: &[u32]) -> Rect {
    ids.iter()
        .map(|&i| p.words[i as usize].bbox)
        .reduce(|a, b| a.union(&b))
        .unwrap_or_default()
}

fn displays(p: &PageInput, blocks: &[Block]) -> Vec<Display> {
    let candidate = (4..=512).contains(&p.words.len()) && p.width > 0. && p.height > 0.;
    if !candidate
        || !p.rules.is_empty()
        || p.raster_regions.iter().any(|r| r.ruled)
        || blocks.iter().any(|b| {
            b.edited
                || b.removed
                || b.marker.is_some()
                || matches!(b.layer, Layer::Index | Layer::Contents | Layer::Divider)
                || (b.visible()
                    && !matches!(
                        b.element.role,
                        Role::Title | Role::Heading | Role::Paragraph
                    ))
        })
    {
        return vec![];
    }
    let mut top = Vec::new();
    let mut labels = 0;
    let mut numbers = 0;
    for (i, w) in p.words.iter().enumerate() {
        if w.excluded.is_some() {
            continue;
        }
        let r = w.bbox;
        let text = w.text.trim();
        if (w.origin == Origin::Native && !w.hidden)
            || w.rotated
            || !r.finite()
            || r.h <= 0.
            || r.w <= 0.
            || text.len() > 256
            || text.contains("___")
            || text.contains("....")
            || text.contains(['☐', '☑', '□'])
        {
            return vec![];
        }
        labels += usize::from(text.ends_with(':'));
        numbers += usize::from(r.cx() > p.width * 0.7 && text.chars().all(|c| c.is_numeric()));
        if r.cy() < p.height * 0.35
            && r.h >= p.height * 0.012
            && text.contains(char::is_alphanumeric)
        {
            top.push(i as u32);
        }
    }
    if labels >= 3 || numbers >= 3 || top.len() < 4 {
        return vec![];
    }
    // A single tall OCR box is not a type scale.
    let h = |i: u32| p.words[i as usize].bbox.h;
    top.sort_by(|&a, &b| h(b).total_cmp(&h(a)));
    let height = h(top[2]);
    if height < p.height * 0.017 {
        return vec![];
    }
    top.retain(|&i| h(i) >= height * 0.61 && h(i) <= height * 1.8);
    let mut result = Vec::new();
    let mut ids = Vec::new();
    let mut bottom = None;
    for mut line in rows(p, top).into_iter().take(4) {
        let area = bounds(p, &line);
        if bottom.map_or(area.y > p.height * 0.22, |y: f32| area.y - y > height * 2.5) {
            break;
        }
        bottom = Some(area.bottom());
        // Keep detached punctuation and marks with their local type, but
        // don't take a small neighboring column into the comparison key.
        for (i, w) in p.words.iter().enumerate() {
            let r = w.bbox;
            if w.excluded.is_none()
                && !w.text.contains(char::is_alphanumeric)
                && r.cy() >= area.y
                && r.cy() <= area.bottom()
                && r.x <= area.right() + height
                && r.right() >= area.x - height
                && !ids.contains(&(i as u32))
            {
                line.push(i as u32);
            }
        }
        line.sort_by(|&a, &b| {
            p.words[a as usize]
                .bbox
                .x
                .total_cmp(&p.words[b as usize].bbox.x)
        });
        ids.extend(line);
        if ids.len() > 32 {
            break;
        }
        let tokens: Vec<_> = ids
            .iter()
            .map(|&i| {
                p.words[i as usize]
                    .text
                    .chars()
                    .filter(|c| c.is_alphanumeric())
                    .flat_map(char::to_lowercase)
                    .collect::<String>()
            })
            .filter(|s| !s.is_empty())
            .collect();
        let key = tokens.join(" ");
        if tokens.len() >= 4
            && key.chars().filter(|c| c.is_alphabetic()).count() >= 14
            && bounds(p, &ids).w >= p.width * 0.35
        {
            result.push(Display {
                ids: ids.clone(),
                key,
                height,
            });
        }
    }
    result
}

/// A hidden scan layer can give a raised mark its own row. Require the
/// consecutive host, mark and next word to agree with a tight raised position.
/// Never change the glyph here, even when it looks like a stray digit.
pub(super) fn raised_after(page: &PageInput, host: u32) -> Option<u32> {
    let i = host as usize;
    let words = &page.words;
    if words.len() > 512 {
        return None;
    }
    let [base, mark, next, ..] = words.get(i..)? else {
        return None;
    };
    let s = mark.text.trim();
    if !(s == "*" || (s.len() == 1 && s.as_bytes()[0].is_ascii_digit()))
        || base.hyphen
        || base.superscript_start.is_some()
        || !base.text.starts_with(char::is_uppercase)
        || base.text.chars().count() < 4
        || !base.text.chars().all(char::is_alphabetic)
        || !next.text.contains(char::is_alphabetic)
        || [base, mark, next].iter().any(|w| {
            w.excluded.is_some()
                || !w.hidden
                || !matches!(w.origin, Origin::Native | Origin::OcrLayer)
                || w.rotated
                || w.quarter_turns != 0
                || !w.bbox.finite()
                || w.bbox.x < 0.
                || w.bbox.y < 0.
                || w.bbox.right() > page.width
                || w.bbox.bottom() > page.height
                || w.bbox.h <= 0.
                || w.bbox.w <= 0.
        })
    {
        return None;
    }
    let (r, m, n) = (base.bbox, mark.bbox, next.bbox);
    let gap = m.x - r.right();
    let side = 0.35 * r.h;
    if m.h > 1.1 * r.h
        || m.w > r.h
        || !(0. ..=side).contains(&gap)
        || m.cy() >= r.y
        || r.y - m.bottom() > 0.25 * r.h
        || n.x - m.right() <= gap
        || r.overlap_y(&n) < 0.6 * r.h.min(n.h)
        || n.x - r.right() > 3. * r.h
    {
        return None;
    }
    // A mark touching other text could belong to the preceding row.
    let contested = words.iter().enumerate().any(|(j, w)| {
        if w.excluded.is_some() || j == i || j == i + 1 {
            return false;
        }
        let b = w.bbox;
        let beside = (m.x - b.right()).abs() <= side || (b.x - m.right()).abs() <= side;
        m.intersection_area(&b) > 0.
            || (beside && (b.y - m.bottom()).max(m.y - b.bottom()) <= 0.25 * r.h)
    });
    if contested {
        return None;
    }
    host.checked_add(1)
}

fn sidebar(p: &PageInput, title: &Display, rest: &[u32]) -> Vec<u32> {
    let area = bounds(p, &title.ids);
    let h = title.height;
    let near: Vec<_> = rest
        .iter()
        .copied()
        .filter(|&i| {
            let r = p.words[i as usize].bbox;
            r.cy() >= area.y - h && r.cy() <= area.bottom() + 4. * h && r.h < h * 0.6
        })
        .collect();
    let side = bounds(p, &near);
    if !(3..=24).contains(&near.len())
        || side.w > p.width * 0.32
        || (side.right() > p.width * 0.4 && side.x < p.width * 0.6)
        || side.y > area.bottom() + h
        || title.ids.iter().any(|&i| {
            let r = p.words[i as usize].bbox;
            r.bottom() > side.y && r.y < side.bottom() && r.right() > side.x && r.x < side.right()
        })
    {
        return vec![];
    }
    let mut lines = rows(p, near);
    if !(2..=6).contains(&lines.len()) {
        return vec![];
    }
    // Only change the order of rows in this projection. Each slot survives.
    for k in (0..lines.len() - 1).rev() {
        let &[mark] = lines[k].as_slice() else {
            continue;
        };
        let Some(pos) = lines[k + 1].windows(2).position(|pair| {
            pair[0].checked_add(1) == Some(mark)
                && mark.checked_add(1) == Some(pair[1])
                && raised_after(p, pair[0]) == Some(mark)
        }) else {
            continue;
        };
        let raised = lines.remove(k);
        lines[k].splice(pos + 1..pos + 1, raised);
    }
    lines.into_iter().flatten().collect()
}

// No pixels are available here. Require an empty field around a fragmented
// island of local OCR. Keep coherent lines and the imprint at the foot as text.
fn artwork(p: &PageInput, title: &Display, rest: &[u32]) -> Option<(Rect, Vec<u32>)> {
    if p.words.len() > 48
        || !p
            .images
            .iter()
            .any(|r| r.area() >= 0.72 * p.width * p.height)
    {
        return None;
    }
    let mut upper = bounds(p, &title.ids).bottom();
    let mut lower = p.height;
    let mut island = Vec::new();
    let mut weak = 0;
    for &id in rest {
        let w = &p.words[id as usize];
        let r = w.bbox;
        if r.cy() < p.height * 0.35 {
            upper = upper.max(r.bottom());
        } else if r.cy() > p.height * 0.86 {
            lower = lower.min(r.y);
        } else {
            if w.origin != Origin::Ocr || r.h > title.height * 1.35 {
                return None;
            }
            weak += usize::from(
                w.confidence < 0.65 || w.text.chars().filter(|c| c.is_alphanumeric()).count() <= 2,
            );
            island.push(id);
        }
    }
    // The first page has the same display title as an interior title
    // page. A large scanned area below the branding is itself an asset
    // even when the text layer has no labels there.
    if island.is_empty() && lower - upper > 0.52 * p.height && title.ids.len() >= 5 {
        return Some((
            Rect::from_edges(0., upper + title.height * 0.4, p.width, lower),
            island,
        ));
    }
    let r = bounds(p, &island);
    let narrow = r.w <= p.width * 0.18 && r.h >= p.height * 0.11 && island.len() >= 6 && weak >= 2;
    if !(3..=20).contains(&island.len())
        || (!narrow && weak * 2 < island.len())
        || r.w > p.width * 0.32
        || r.h > p.height * 0.3
        || r.h < 3. * title.height
        || r.x < p.width * 0.1
        || r.right() > p.width * 0.9
        || r.y - upper < p.height * 0.12
        || lower - r.bottom() < p.height * 0.06
    {
        return None;
    }
    let lines = rows(p, island.clone());
    if lines.len() < 3
        || lines.iter().any(|line| line.len() >= 4)
        || lines.iter().filter(|line| line.len() == 1).count() * 2 < lines.len()
    {
        return None;
    }
    Some((
        Rect::from_edges(0., upper + title.height * 0.4, p.width, lower),
        island,
    ))
}

fn recover(
    p: &PageInput,
    blocks: &mut [Block],
    title: &Display,
    first: bool,
) -> Option<Vec<Block>> {
    let rest: Vec<_> = p
        .words
        .iter()
        .enumerate()
        .filter(|(i, w)| w.excluded.is_none() && !title.ids.contains(&(*i as u32)))
        .map(|(i, _)| i as u32)
        .collect();
    let side = sidebar(p, title, &rest);
    // Include the sidebar when locating the upper crop boundary. A repeated
    // masthead over a populated body is not a title page.
    let art = if first {
        artwork(p, title, &rest)
    } else {
        None
    };
    let middle = rest
        .iter()
        .filter(|&&i| {
            let y = p.words[i as usize].bbox.cy() / p.height;
            (0.35..0.8).contains(&y) && !side.contains(&i)
        })
        .count();
    if art.is_none() && middle > 12 {
        return None;
    }
    if let Some((_, ids)) = &art
        && ids.iter().any(|id| side.contains(id))
    {
        return None;
    }
    let mut used = title.ids.clone();
    used.extend_from_slice(&side);
    if let Some((_, ids)) = &art {
        used.extend_from_slice(ids);
    }
    // Only replace whole source blocks. Never flatten a partial paragraph,
    // steal a cell, or publish a slot already represented by another block.
    let mut affected = Vec::new();
    for (i, b) in blocks.iter().enumerate() {
        let e = &b.element;
        if b.layer == Layer::Evidence || !e.words.iter().any(|id| used.contains(id)) {
            continue;
        }
        if !matches!(b.layer, Layer::Content | Layer::Running)
            || !e.cells.is_empty()
            || !e.words.iter().all(|id| used.contains(id))
        {
            return None;
        }
        affected.push(i);
    }
    let make = |suffix: &str, role, ids| {
        let e = from_words(p, format!("p{}-cover-{suffix}", p.number), role, ids);
        Block::new(e, Layer::Content)
    };
    let mut result = vec![make("title", Role::Title, title.ids.clone())];
    if !side.is_empty() {
        result.push(make("side", Role::Paragraph, side));
    }
    if let Some((crop, ids)) = art {
        let mut picture = make("art", Role::Picture, ids);
        picture.element.text.clear();
        picture.element.bbox = crop;
        picture.crop = Some(crop);
        result.push(picture);
    }
    for i in affected {
        blocks[i].layer = Layer::Evidence;
    }
    Some(result)
}

pub(super) fn project(input: &DocumentInput, blocks: &mut Vec<Block>) {
    let pages = &input.pages;
    let range = |blocks: &[Block], n: u32| {
        blocks.partition_point(|b| b.element.page < n)
            ..blocks.partition_point(|b| b.element.page <= n)
    };
    let front = pages.len().min(FRONT);
    let candidates: Vec<_> = pages[..front]
        .iter()
        .chain(&pages[front.max(pages.len().saturating_sub(BACK))..])
        .map(|p| (p, displays(p, &blocks[range(blocks, p.number)])))
        .collect();
    for (i, &(p, ref options)) in candidates[..front].iter().enumerate().rev() {
        if p.words.len() > 80 {
            continue;
        }
        let Some(title) = options.iter().rev().find(|t| {
            candidates.iter().any(|(other, keys)| {
                other.number != p.number && keys.iter().any(|k| k.key == t.key)
            })
        }) else {
            continue;
        };
        let span = range(blocks, p.number);
        let start = span.start;
        if let Some(new) = recover(p, &mut blocks[span], title, i == 0) {
            blocks.splice(start..start, new);
        }
    }
}
