//! Project captioned scans into separate, editable image and caption blocks.
//! A text layer inside a screenshot remains addressable by its original slots.
use super::{Block, Layer, figures::Figure, from_words, piece};
use crate::layout::{Origin, PageInput, Role};
use std::collections::{HashMap, HashSet};

pub(super) fn project(
    page: &PageInput,
    blocks: &mut Vec<Block>,
    start: usize,
    figures: Vec<Figure>,
) {
    let mut used = HashSet::new();
    let mut plates = Vec::new();
    for f in figures {
        let ids = || f.words.iter().chain(&f.caption_words).copied();
        if f.caption_words.is_empty() || ids().any(|i| used.contains(&i)) {
            continue;
        }
        used.extend(ids());
        plates.push(f);
    }
    // Resolve table collisions against the *union* of the figures. A
    // parser may span several stacked diagrams in a single grid. Permit
    // prose or a folio outside the diagram only when it forms an isolated
    // edge of the proposed grid. The original cells stay in Evidence.
    loop {
        let mut reject = HashSet::new();
        for b in blocks[start..]
            .iter()
            .filter(|b| b.visible() && b.element.role == Role::Table)
        {
            let source = &b.element.words;
            let count = source.iter().filter(|id| used.contains(id)).count();
            if count == 0 || count == source.len() {
                continue;
            }
            let rect = |&id: &u32| page.words[id as usize].bbox;
            let inner = source
                .iter()
                .filter(|id| used.contains(id))
                .map(rect)
                .reduce(|a, b| a.union(&b))
                .unwrap_or_default();
            let rest: Vec<_> = source
                .iter()
                .filter(|id| !used.contains(id))
                .copied()
                .collect();
            let isolated = rest.iter().all(|id| {
                let r = rect(id);
                r.bottom() + r.h < inner.y || r.y > inner.bottom() + r.h
            });
            let folio =
                rest.len() <= 15 && rest.iter().all(|id| rect(id).cy() > page.height * 0.935);
            let prose = rest.len() >= 6
                && rest
                    .iter()
                    .filter(|&&id| page.words[id as usize].text.starts_with(char::is_lowercase))
                    .count()
                    * 2
                    >= rest.len();
            if count * 2 >= source.len() && isolated && (folio || prose) {
                continue;
            }
            reject.extend(source.iter().copied());
        }
        if reject.is_empty() {
            break;
        }
        let len = plates.len();
        plates.retain(|f| {
            !f.caption_words
                .iter()
                .chain(&f.words)
                .any(|id| reject.contains(id))
        });
        if len == plates.len() {
            break;
        }
        used.clear();
        for f in &plates {
            used.extend(f.words.iter().chain(&f.caption_words).copied());
        }
    }
    if plates.is_empty() {
        return;
    }
    let mut anchors = HashMap::new();
    let mut locations = vec![None; plates.len()];
    for (n, f) in plates.iter().enumerate() {
        for &id in f.caption_words.iter().chain(&f.words) {
            anchors.insert(id, n);
        }
    }
    // Position on the original reading path, including pictures above a caption.
    for (i, b) in blocks[start..].iter().enumerate() {
        if b.layer == Layer::Running || b.layer == Layer::Background {
            continue;
        }
        for (k, id) in b.element.words.iter().enumerate() {
            if let Some(&n) = anchors.get(id) {
                locations[n].get_or_insert((i, k));
            }
        }
    }
    let mut inserts = HashMap::new();
    for (n, (f, at)) in plates.into_iter().zip(locations).enumerate() {
        let Some(at) = at else {
            continue;
        };
        let mut graphic = piece(
            format!("p{}-f{n}", page.number),
            page.number,
            Role::Picture,
            f.bbox,
            if f.title.is_empty() { f.label } else { f.title },
        );
        graphic.words = f.words;
        graphic.origin = Origin::Native;
        let cap = from_words(
            page,
            format!("p{}-f{n}-caption", page.number),
            Role::Caption,
            f.caption_words,
        );
        let pair = if cap.bbox.y < graphic.bbox.y {
            [cap, graphic]
        } else {
            [graphic, cap]
        };
        inserts.insert(at, pair);
    }
    let old = blocks.split_off(start);
    for (i, mut b) in old.into_iter().enumerate() {
        if !b.element.words.iter().any(|id| used.contains(id))
            || matches!(b.layer, Layer::Background | Layer::Running)
        {
            blocks.push(b);
            continue;
        }
        let mut k = 0;
        let source = &b.element;
        while k < source.words.len() {
            if let Some(pair) = inserts.remove(&(i, k)) {
                let caption = pair
                    .iter()
                    .find(|e| e.role == Role::Caption)
                    .map(|e| e.id.clone());
                blocks.extend(pair.into_iter().map(|e| {
                    let mut block = Block::new(e, Layer::Content);
                    if block.element.role == Role::Picture {
                        block.caption_id = caption.clone();
                    }
                    block
                }));
            }
            if used.contains(&source.words[k]) {
                k += 1;
                continue;
            }
            let lo = k;
            while k < source.words.len() && !used.contains(&source.words[k]) {
                k += 1;
            }
            if b.visible() {
                let role = match source.role {
                    Role::ListItem | Role::Code => source.role,
                    _ => Role::Paragraph,
                };
                let mut fragment = from_words(
                    page,
                    format!("{}-s{lo}", source.id),
                    role,
                    source.words[lo..k].to_vec(),
                );
                fragment.continues = k == source.words.len() && source.continues;
                fragment.tight = fragment.continues && source.tight;
                let layer = if source.role == Role::Table
                    && fragment.words.len() <= 15
                    && fragment.bbox.cy() > page.height * 0.935
                    && fragment
                        .text
                        .split_whitespace()
                        .any(|t| t.chars().all(|c| c.is_ascii_digit()))
                {
                    fragment.role = Role::Footer;
                    Layer::Running
                } else {
                    Layer::Content
                };
                blocks.push(Block::new(fragment, layer));
            }
        }
        b.layer = Layer::Evidence;
        blocks.push(b);
    }
}
