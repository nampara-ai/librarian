//! Decimal labels belong to the editable text, not the swallowed bullet slot.
use super::{Block, Layer};
use crate::layout::{DocumentInput, Evidence, PageInput, Rect, Role, Word};
use std::collections::HashSet;

struct Item {
    index: usize,
    number: u16,
    left: Rect,
    body: Rect,
    // Byte positions in the original projection. With neither a period nor
    // an orphan we need a punctuated sibling in the same aligned sequence.
    digits: usize,
    period: Option<usize>,
    start: usize,
    orphan: Option<(usize, u32)>,
}

fn plain(b: &Block) -> bool {
    let e = &b.element;
    !b.edited
        && !b.removed
        && b.marker.is_none()
        && b.indent.is_none()
        && b.caption_id.is_none()
        && e.level.is_none()
        && e.cells.is_empty()
        && e.evidence == Evidence::Layout
        && !e.words.is_empty()
}

fn detached(w: &Word) -> bool {
    w.hidden
        && !w.rotated
        && w.excluded.is_none()
        && w.text.trim() == "."
        && w.bbox.y.abs() <= 1.0
        && w.bbox.w > 0.0
        && w.bbox.h >= 0.0
}

fn orphan_block(page: &PageInput, b: &Block) -> bool {
    let e = &b.element;
    if b.layer == Layer::Evidence {
        let [slot] = e.words.as_slice() else {
            return false;
        };
        return plain(b)
            && e.role == Role::Hidden
            && e.text.trim() == "."
            && !e.bold
            && e.spans.is_empty()
            && e.image_asset.is_none()
            && b.crop.is_none()
            && b.continuation.is_none()
            && !e.continues
            && !e.tight
            && page.words.get(*slot as usize).is_some_and(|w| {
                detached(w)
                    && w.origin == crate::layout::Origin::Native
                    && w.quarter_turns == 0
                    && w.bbox.y < 0.0
                    && w.bbox.h > 0.0
            });
    }
    plain(b)
        && matches!(b.layer, Layer::Content | Layer::Running)
        && (matches!(e.role, Role::Paragraph | Role::ListItem) || e.role.furniture())
        && e.spans.is_empty()
        && e.text
            .chars()
            .filter(|c| !c.is_whitespace())
            .eq(std::iter::repeat_n('.', e.words.len()))
        && e.words.iter().all(|&s| {
            page.words
                .get(s as usize)
                .is_some_and(|w| w.bbox.y >= 0.0 && detached(w))
        })
}

fn candidate(page: &PageInput, owners: &[Option<usize>], index: usize, b: &Block) -> Option<Item> {
    let e = &b.element;
    if b.layer != Layer::Content
        || !plain(b)
        || !matches!(e.role, Role::Paragraph | Role::ListItem)
        || e.bold
        || e.text.len() >= u32::MAX as usize - 2
    {
        return None;
    }
    let word = |i: usize| {
        let slot = *e.words.get(i)? as usize;
        let w = page.words.get(slot)?;
        (owners[slot] == Some(index) && !w.rotated && w.excluded.is_none()).then_some(w)
    };
    let first = word(0)?;
    let token = first.text.trim();
    let label = token.strip_suffix('.').unwrap_or(token);
    if !(1..=3).contains(&label.len())
        || label.starts_with('0')
        || !label.bytes().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let digits = label.len();
    let tail = e.text.strip_prefix(label)?.trim_start();
    let mut orphan = None;
    let mut dot = None;
    let mut inferred = false;
    let body_index = if token.ends_with('.') {
        1
    } else if word(1)?.text.trim() == "." {
        dot = Some(word(1)?);
        2
    } else {
        let slot = e.words[0].checked_add(1)?;
        if slot.checked_add(1)? != *e.words.get(1)? || !first.hidden || !word(1)?.hidden {
            return None;
        }
        let w = page.words.get(slot as usize)?;
        if w.line == first.line || w.line == word(1)?.line {
            return None;
        }
        if w.excluded == Some(crate::layout::Exclusion::Invisible)
            && w.hidden
            && !w.rotated
            && w.bbox.y < 0.
            && w.bbox.h > 0.
            && w.bbox.bottom() <= 0.01
        {
            // A misplaced box in the label gap is private evidence. Only use
            // its geometry. No word or text from it will enter the list.
            inferred = true;
        } else {
            let owner = owners[slot as usize]?;
            if owner == index || !detached(w) {
                return None;
            }
            orphan = Some((owner, slot));
        }
        dot = Some(w);
        1
    };
    let period = (orphan.is_none() && !inferred).then_some(e.text.len() - tail.len());
    let rest = if period.is_some() {
        tail.strip_prefix('.')?
    } else {
        &e.text[digits..]
    };
    let text = rest.trim_start();
    let body_word = word(body_index)?;
    if text.len() == rest.len()
        || body_word.text.trim().is_empty()
        || !text.starts_with(body_word.text.trim())
        || !text.starts_with(char::is_alphabetic)
        || text.contains([':', '\t'])
        || text.contains("..")
        || text.contains("__")
        || text.contains('…')
        || text.trim_end().ends_with(char::is_numeric)
        || !text.chars().any(char::is_lowercase)
    {
        return None;
    }
    let left = first.bbox;
    let body = body_word.bbox;
    let h = left.h.max(body.h);
    let end = dot.map_or(left.right(), |w| w.bbox.right());
    if !(h.is_finite() && h > 0.0 && body.w > 0.0 && left.w > 0.0)
        || left.h.min(body.h) < 0.45 * h
        || (left.cy() - body.cy()).abs() > 0.5 * h
        || !(1.0..=5.0).contains(&((body.x - left.x) / h))
        || !(0.25..=3.5).contains(&((body.x - end) / h))
    {
        return None;
    }
    if let Some(w) = dot {
        let r = w.bbox;
        if !(0.0..=0.65).contains(&(r.w / h))
            || !(-0.1..=1.0).contains(&((r.x - left.right()) / h))
            || r.x <= left.x
            || (period.is_none() && (r.h > 0.65 * h || left.y <= r.bottom() + h))
            || (period.is_some() && (r.cy() - left.cy()).abs() > 0.7 * h)
        {
            return None;
        }
    }
    Some(Item {
        index,
        number: label.parse().ok()?,
        left,
        body,
        digits,
        period,
        start: e.text.len() - text.len(),
        orphan,
    })
}

impl Item {
    fn aligned(&self, other: &Self) -> bool {
        let h = self.body.h.max(self.left.h);
        (0.7..=1.45).contains(&(other.body.h.max(other.left.h) / h))
            && (self.left.x - other.left.x).abs() <= 0.4 * h
            && (self.body.x - other.body.x).abs() <= 0.4 * h
    }

    fn continuation(&self, b: &Block) -> bool {
        let e = &b.element;
        b.layer == Layer::Content
            && plain(b)
            && e.role == Role::Paragraph
            && !e.bold
            && e.bbox.x >= self.body.x - 0.4 * self.left.h
            && !e.text.trim_start().starts_with(char::is_numeric)
    }

    fn project(&self, b: &mut Block) {
        let e = &mut b.element;
        e.role = Role::ListItem;
        if let Some((_, slot)) = self.orphan {
            e.words.insert(1, slot);
        }
        // Map boundaries, not characters. A span ending on the number must
        // not grow over a restored period; body offsets move as a unit.
        let offset = |byte: u32| {
            let p = byte as usize;
            if p <= self.digits {
                byte
            } else if p >= self.start {
                (self.digits + 2 + (p - self.start)) as u32
            } else {
                (self.digits + usize::from(self.period.is_some_and(|dot| p > dot))) as u32
            }
        };
        for span in &mut e.spans {
            span.start = offset(span.start);
            span.end = offset(span.end);
        }
        e.spans.retain(|s| s.start < s.end);
        e.text.replace_range(self.digits..self.start, ". ");
    }
}

fn recover_page(page: &PageInput, blocks: &[Block]) -> (Vec<Item>, Vec<bool>) {
    // Duplicate projected ownership makes a slot unusable, even if two
    // claims happen to come from the same block. Ignore archival copies.
    let mut owners = vec![None; page.words.len()];
    for (i, b) in blocks.iter().enumerate() {
        if b.removed || b.layer == Layer::Evidence {
            continue;
        }
        for &slot in &b.element.words {
            if let Some(owner) = owners.get_mut(slot as usize) {
                *owner = Some(if owner.is_some() { usize::MAX } else { i });
            }
        }
    }
    let mut dots: Vec<_> = blocks.iter().map(|b| orphan_block(page, b)).collect();
    // Borrow an off-page dot only if its hidden block is the sole reference,
    // including archival copies, deleted blocks, markers and table cells.
    let mut hidden = blocks
        .iter()
        .enumerate()
        .filter(|(i, b)| dots[*i] && b.layer == Layer::Evidence)
        .map(|(i, b)| (i, b.element.words[0] as usize))
        .peekable();
    if hidden.peek().is_some() {
        let mut references = vec![0u8; page.words.len()];
        for b in blocks {
            let cells = b.element.cells.iter().flat_map(|c| &c.words);
            for &slot in b.element.words.iter().chain(&b.marker).chain(cells) {
                if let Some(count) = references.get_mut(slot as usize) {
                    *count = count.saturating_add(1);
                }
            }
        }
        for (i, slot) in hidden {
            if references[slot] == 1 {
                owners[slot] = Some(i);
            }
        }
    }
    let mut runs: Vec<Vec<Item>> = Vec::new();
    let mut current: Vec<Item> = Vec::new();
    let mut bottom = 0.0;
    for (i, b) in blocks.iter().enumerate() {
        if !b.visible() || dots[i] {
            continue;
        }
        let next = candidate(page, &owners, i, b).filter(|item| {
            item.orphan
                .is_none_or(|(owner, _)| dots.get(owner) == Some(&true))
        });
        if let Some(last) = current.last() {
            let h = last.left.h.max(last.body.h);
            let y = next.as_ref().map_or(b.element.bbox.y, |item| item.left.y);
            let follows = (-0.5..=5.0).contains(&((y - bottom) / h))
                && next.as_ref().map_or_else(
                    || last.continuation(b),
                    |item| item.number == last.number + 1 && current[0].aligned(item),
                );
            if !follows {
                runs.push(std::mem::take(&mut current));
            }
        }
        if let Some(item) = next {
            current.push(item);
        }
        bottom = b.element.bbox.bottom();
    }
    runs.push(current);

    // Format an otherwise bare decimal only when its aligned, consecutive
    // neighbours establish the punctuation. Never adopt an excluded slot.
    runs.retain(|run| {
        let missing = run
            .iter()
            .filter(|item| item.period.is_none() && item.orphan.is_none())
            .count();
        missing == 0 || (missing == 1 && run.iter().any(|item| item.period.is_some()))
    });

    // A grouped orphan can serve several runs. Reject incomplete groups
    // transitively, visiting each run and each claim at most twice. Each
    // claim requires a unique preceding number slot, so counts suffice.
    let mut claims = vec![Vec::new(); blocks.len()];
    for (r, run) in runs.iter().enumerate() {
        if run.len() >= 2 {
            for item in run {
                if let Some((owner, _)) = item.orphan {
                    claims[owner].push(r);
                }
            }
        }
    }
    let mut pending = Vec::new();
    for (i, group) in claims.iter().enumerate() {
        if dots[i] && group.len() != blocks[i].element.words.len() {
            pending.push(i);
        }
    }
    while let Some(i) = pending.pop() {
        if !std::mem::take(&mut dots[i]) {
            continue;
        }
        for &r in &claims[i] {
            for item in runs[r].drain(..) {
                if let Some((owner, _)) = item.orphan {
                    pending.push(owner);
                }
            }
        }
    }
    let items = runs
        .into_iter()
        .filter(|run| run.len() >= 2)
        .flatten()
        .collect();
    (items, dots)
}

pub(super) fn recover(input: &DocumentInput, blocks: &mut Vec<Block>) {
    let mut ids: HashSet<_> = blocks.iter().map(|b| b.element.id.clone()).collect();
    let mut evidence = Vec::new();
    let mut base = 0;
    for page in &input.pages {
        let count = blocks[base..]
            .iter()
            .take_while(|b| b.element.page == page.number)
            .count();
        let slice = &mut blocks[base..base + count];
        let (items, dots) = recover_page(page, slice);
        for (b, consumed) in slice.iter_mut().zip(dots) {
            if consumed {
                b.layer = Layer::Evidence;
            }
        }
        for item in items {
            let b = &mut slice[item.index];
            if item.orphan.is_some() || &b.element.text[item.digits..item.start] != ". " {
                let original = super::lists::preserve_source(b, "-numbered", &mut ids);
                evidence.push((base + item.index, original));
            }
            item.project(b);
        }
        base += count;
    }
    if !evidence.is_empty() {
        let mut originals = evidence.into_iter().peekable();
        for (i, b) in std::mem::take(blocks).into_iter().enumerate() {
            if let Some((_, original)) = originals.next_if(|(index, _)| *index == i) {
                blocks.push(original);
            }
            blocks.push(b);
        }
    }
}
