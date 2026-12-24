//! Separate slide panels whose headings and slogans were read straight across
//! the gutters. A separate panel to the right must repeat the same typography.
//! The merged originals stay in the evidence layer.
use super::{Block, Layer, from_words};
use crate::layout::{Element, Evidence, Origin, PageInput, Rect, Role};

struct Plan {
    /// Merged heading and slogan.
    source: [usize; 2],
    /// Insertion index, heading words and slogan words of each merged panel.
    panels: Vec<(usize, Vec<u32>, Vec<u32>)>,
    /// Slogans of the panels that were already separate.
    slogans: Vec<usize>,
}

fn bounds(page: &PageInput, ids: &[u32]) -> Rect {
    ids.iter()
        .map(|&i| page.words[i as usize].bbox)
        .reduce(|a, b| a.union(&b))
        .unwrap_or_default()
}

// Uniform native display type whose text is exactly its source words.
fn display(page: &PageInput, b: &Block) -> bool {
    let e = &b.element;
    if !(1..=48).contains(&e.words.len()) {
        return false;
    }
    let mut text = String::new();
    let native = e.words.iter().all(|&i| {
        page.words.get(i as usize).is_some_and(|w| {
            text.extend(w.text.split_whitespace());
            w.origin == Origin::Native
                && w.excluded.is_none()
                && !(w.hidden || w.rotated || w.hyphen)
                && w.quarter_turns == 0
                && w.superscript_start.is_none()
                && w.bbox.finite()
                && w.bbox.area() > 0.
                && (w.size - e.font_size).abs() <= 0.08 * e.font_size
        })
    });
    let plain = match e.spans.as_slice() {
        [] => true,
        [s] => {
            s.start == 0
                && s.end as usize == e.text.len()
                && !(s.code || s.superscript)
                && s.link.is_none()
        }
        _ => false,
    };
    native
        && plain
        && b.layer == Layer::Content
        && !(b.removed || b.edited || e.continues)
        && b.marker.is_none()
        && b.caption_id.is_none()
        && matches!(e.role, Role::Heading | Role::Paragraph)
        && e.evidence == Evidence::Layout
        && e.font_size >= 0.018 * page.height
        && text == e.text.split_whitespace().collect::<String>()
}

fn alike(a: &Element, b: &Element) -> bool {
    a.bold == b.bold
        && (a.font_size - b.font_size).abs() <= 0.08 * b.font_size
        && (a.bbox.y - b.bbox.y).abs() <= 0.4 * b.font_size
}

// Left edges on the first row, wherever a gap is far wider than a space.
fn origins(page: &PageInput, e: &Element) -> Vec<f32> {
    let rect = |i: u32| page.words[i as usize].bbox;
    let first = rect(e.words[0]);
    let mut starts = vec![first.x];
    for pair in e.words.windows(2) {
        let (a, b) = (rect(pair[0]), rect(pair[1]));
        if (b.cy() - first.cy()).abs() <= 0.35 * e.font_size && b.x - a.right() >= 1.5 * e.font_size
        {
            starts.push(b.x);
        }
    }
    starts
}

// Give every word to one panel. Each panel must read as left-aligned rows
// from a shared first row, with an open gutter before the next panel.
fn split(page: &PageInput, e: &Element, starts: &[f32]) -> Option<Vec<Vec<u32>>> {
    let em = e.font_size;
    let rect = |i: u32| page.words[i as usize].bbox;
    let mut panels = vec![Vec::new(); starts.len()];
    for &id in &e.words {
        let r = rect(id);
        let k = starts.iter().rposition(|x| r.x >= x - 0.4 * em)?;
        let edge = (r.x - starts[k]).abs() <= 0.4 * em;
        let fits = match panels[k].last() {
            None => edge && (r.cy() - rect(e.words[0]).cy()).abs() <= 0.35 * em,
            Some(&last) => {
                let a = rect(last);
                let drop = r.cy() - a.cy();
                if drop.abs() <= 0.35 * em {
                    (-0.1 * em..=0.6 * em).contains(&(r.x - a.right()))
                } else {
                    edge && (0.8 * em..=1.8 * em).contains(&drop)
                }
            }
        };
        if !fits || starts.get(k + 1).is_some_and(|x| r.right() > x - 0.6 * em) {
            return None;
        }
        panels[k].push(id);
    }
    Some(panels)
}

fn plan(page: &PageInput, blocks: &[Block], start: usize, a: usize) -> Option<Plan> {
    let heading = |i: usize| blocks[i].element.role == Role::Heading && display(page, &blocks[i]);
    let mut rest = (a + 1..blocks.len()).filter(|&i| blocks[i].visible());
    let b = rest.next()?;
    if !heading(a) || !heading(b) {
        return None;
    }
    let (top, low) = (&blocks[a].element, &blocks[b].element);
    let em = top.font_size;
    let titled = blocks[start..a].iter().any(|t| {
        let e = &t.element;
        t.visible()
            && matches!(e.role, Role::Title | Role::Heading)
            && e.origin == Origin::Native
            && e.font_size >= 1.1 * em
            && e.bbox.y <= 0.3 * page.height
            && e.bbox.bottom() <= top.bbox.y
    });
    let mut starts = origins(page, top);
    let merged = starts.len();
    if !titled || merged < 2 || !(1.05 * em..=3. * em).contains(&low.font_size) {
        return None;
    }
    let rest: Vec<_> = rest.collect();
    let mut peers = Vec::new();
    for pair in rest.windows(2) {
        let e = &blocks[pair[0]].element;
        if heading(pair[0]) && alike(e, top) && e.bbox.x > starts[starts.len() - 1] + em {
            starts.push(e.bbox.x);
            peers.push([pair[0], pair[1]]);
        }
    }
    let first_peer = peers.first()?[0];
    let pitch = starts[1] - starts[0];
    if starts.len() > 5
        || pitch < 0.12 * page.width
        || starts.windows(2).any(|s| (s[1] - s[0] - pitch).abs() > em)
    {
        return None;
    }
    let mut heads = split(page, top, &starts)?;
    let mut bodies = split(page, low, &starts)?;
    for (k, &[h, s]) in (merged..).zip(&peers) {
        let slogan = &blocks[s].element;
        if !display(page, &blocks[s]) || !alike(slogan, low) {
            return None;
        }
        // The merged pair must not reach into a panel that is already separate.
        for (all, e) in [(&mut heads, &blocks[h].element), (&mut bodies, slogan)] {
            let own = split(page, e, &starts)?.swap_remove(k);
            if !all[k].is_empty() || own.len() != e.words.len() {
                return None;
            }
            all[k] = own;
        }
    }
    let mut cards = Vec::new();
    for (head, body) in heads.iter().zip(&bodies) {
        let (h, s) = (bounds(page, head), bounds(page, body));
        let lettered = |&&i: &&u32| page.words[i as usize].text.contains(char::is_alphabetic);
        if head.is_empty()
            || body.iter().filter(lettered).count() < 2
            || !(-0.25 * em..=3. * low.font_size).contains(&(s.y - h.bottom()))
        {
            return None;
        }
        cards.push(h.union(&s));
    }
    let hit = |r: &Rect| !r.finite() || cards.iter().any(|c| c.intersection_area(r) > 0.);
    let mut floor = cards.iter().map(Rect::bottom).fold(0., f32::max);
    let art = page.images.iter().chain(&page.drawings);
    if art
        .chain(page.raster_regions.iter().map(|r| &r.bbox))
        .any(|r| hit(r) && r.area() < 0.72 * page.width * page.height)
        || page.overlays.iter().flat_map(|o| &o.items).any(|o| {
            !o.hidden && o.bbox.as_ref().is_none_or(&hit)
        })
        // A line across the gutters suggests a table.
        || page
            .rules
            .iter()
            .any(|r| r.w > pitch && r.y >= top.bbox.y && r.y <= floor)
    {
        return None;
    }
    // Later panels go before their own content, never ahead of an earlier one.
    let mut cuts = vec![first_peer; merged];
    cuts[0] = b + 1;
    let mut panel = 0;
    for (i, block) in blocks.iter().enumerate().skip(start) {
        if !block.visible() || [a, b].contains(&i) || peers.iter().any(|p| p.contains(&i)) {
            continue;
        }
        let r = block.element.bbox;
        if hit(&r) {
            return None;
        }
        if i < a {
            continue;
        }
        if i < first_peer {
            let k = starts.iter().rposition(|x| r.x >= x - em)?;
            if k < panel || k >= merged || r.right() > starts[k + 1] || r.y < cards[k].y {
                return None;
            }
            cuts[panel + 1..=k].fill(i);
            panel = k;
        } else if r.x < starts[merged] - em && r.y < floor {
            return None;
        }
        floor = floor.max(r.bottom());
    }
    let panels = cuts.into_iter().zip(heads).zip(bodies);
    Some(Plan {
        source: [a, b],
        panels: panels.map(|((at, h), s)| (at, h, s)).collect(),
        slogans: peers.iter().map(|p| p[1]).collect(),
    })
}

pub(super) fn refine(page: &PageInput, blocks: &mut Vec<Block>, start: usize) {
    if !(page.height > 0. && page.width > page.height && page.width.is_finite())
        || blocks.len() - start > 128
        || page.words.len() > 512
        || blocks[start..]
            .iter()
            .any(|b| b.visible() && b.element.role == Role::Table)
    {
        return;
    }
    let view = &blocks[..];
    let Some(plan) = (start..view.len())
        .filter(|&i| view[i].visible())
        .find_map(|a| plan(page, view, start, a))
    else {
        return;
    };
    let [top, low] = plan.source.map(|i| blocks[i].element.clone());
    let make = |source: &Element, k: usize, role, words| {
        let id = format!("{}-panel{}", source.id, k + 1);
        let mut e = from_words(page, id, role, words);
        e.level = source.level.filter(|_| role == Role::Heading);
        e.bold = source.bold;
        e.spans = source.spans.clone();
        for span in &mut e.spans {
            span.end = e.text.len() as u32;
        }
        Block::new(e, Layer::Content)
    };
    // Change blocks in place before insertion shifts their indices.
    for i in plan.source {
        blocks[i].layer = Layer::Evidence;
    }
    for i in plan.slogans {
        blocks[i].element.role = Role::Paragraph;
        blocks[i].element.level = None;
    }
    for (k, (at, head, body)) in plan.panels.into_iter().enumerate().rev() {
        let pair = [
            make(&top, k, Role::Heading, head),
            make(&low, k, Role::Paragraph, body),
        ];
        blocks.splice(at..at, pair);
    }
}
