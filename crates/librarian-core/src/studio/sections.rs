//! Reconcile scanned section starts with the projected contents, not with
//! arbitrary lines ending in numbers. Printed and physical pagination may differ.
use super::{Block, Layer};
use crate::layout::{DocumentInput, Evidence, Origin, PageInput, Role};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
struct Entry {
    level: u8,
    source: u32,
    row: usize,
}

// A collision on the same printed page cannot be resolved by pagination.
type ByPage<T> = BTreeMap<u32, Option<T>>;

// Keep word boundaries and digits. Never match a substring of a body block.
fn key(text: &str) -> String {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn destination(text: &str) -> Option<(&str, u32)> {
    let leader = |c: char| c.is_whitespace() || ".·…‥".contains(c);
    let (label, tail) = text.trim().rsplit_once(leader)?;
    Some((label.trim_end_matches(leader), tail.parse().ok()?))
}

fn directory(blocks: &[Block]) -> BTreeMap<String, ByPage<Entry>> {
    let mut entries = BTreeMap::<String, ByPage<Entry>>::new();
    let mut first_page = None;
    let mut active = false;
    let mut previous = None;
    for (row, b) in blocks
        .iter()
        .enumerate()
        .filter(|(_, b)| b.visible() && b.layer == Layer::Contents)
    {
        let e = &b.element;
        if previous.is_some_and(|p| e.page.saturating_sub(p) > 1) {
            active = false;
        }
        previous = Some(e.page);
        if e.role == Role::Heading {
            // Illustration lists use the same layer and list-item role.
            let name: String = e.text.chars().filter(char::is_ascii_alphabetic).collect();
            let name = name.to_ascii_lowercase();
            active = matches!(
                name.strip_suffix("continued").unwrap_or(&name),
                "contents" | "tableofcontents"
            );
            continue;
        }
        if !active || e.role != Role::ListItem || b.edited {
            continue;
        }
        let Some((label, folio)) = destination(&e.text) else {
            continue;
        };
        if folio == 0 || label.len() > 512 || !label.contains(char::is_alphabetic) {
            continue;
        }
        // A continuation scan may reset its leftmost visible column to zero.
        // That alone does not establish another chapter boundary.
        let continuation = *first_page.get_or_insert(e.page) != e.page;
        let entry = Entry {
            level: b.indent.unwrap_or(0).clamp(u8::from(continuation), 5) + 1,
            source: e.page,
            row,
        };
        let mut insert = |title: &str| {
            entries
                .entry(key(title))
                .or_default()
                .entry(folio)
                .and_modify(|v| *v = None)
                .or_insert(Some(entry));
        };
        insert(label);
        // A chapter number may be printed separately above the body title.
        if let Some((prefix, rest)) = label.split_once(char::is_whitespace) {
            let numbered = |s: &str| s.trim_end_matches(['.', ':']).parse::<u16>().is_ok();
            if numbered(prefix) {
                insert(rest);
            } else if matches!(
                prefix.to_ascii_lowercase().as_str(),
                "chapter" | "part" | "book"
            ) && let Some((id, title)) = rest.trim_start().split_once(char::is_whitespace)
            {
                let id = id.trim_end_matches(['.', ':']);
                if numbered(id) || (!id.is_empty() && id.chars().all(|c| "IVXLivxl".contains(c))) {
                    insert(title);
                }
            }
        }
    }
    entries
}

// Only ask a reader to inspect the ink. This inferred folio never supplies
// replacement text. Even an apparently unique title can be a second heading
// with an OCR blemish on the first occurrence.
pub(super) fn backward_rows(blocks: &[Block]) -> Vec<(usize, u32)> {
    // A nearby line of the same contents page on either side must
    // bracket this row. Don't infer across pages or a numbering reset.
    let candidates: Vec<_> = blocks
        .windows(3)
        .enumerate()
        .filter_map(|(i, group)| {
            let [a, b, c] = group else {
                return None;
            };
            if !group.iter().all(|t| {
                t.element.text.len() <= 512
                    && t.layer == Layer::Contents
                    && t.element.role == Role::ListItem
                    && !t.edited
                    && t.visible()
                    && t.element.page == b.element.page
            }) {
                return None;
            }
            let (before, low) = destination(&a.element.text)?;
            let (label, seen) = destination(&b.element.text)?;
            let (after, high) = destination(&c.element.text)?;
            if seen == 0 || seen >= low || low > high || high > 99_999 {
                return None;
            }
            Some((
                i + 1,
                b.element.page,
                [(before, low), (label, seen), (after, high)],
            ))
        })
        .take(96)
        .collect();
    if candidates.is_empty() {
        return vec![];
    }
    let entries = directory(blocks);
    let mut wanted = BTreeMap::new();
    for (_, _, pairs) in &candidates {
        for (label, _) in pairs {
            wanted.insert(key(label), None);
        }
        // One part of a split page number can be on the label side.
        if let Some((label, _)) = destination(pairs[1].0) {
            wanted.insert(key(label), None);
        }
    }
    for b in blocks {
        let e = &b.element;
        if b.layer != Layer::Content
            || !b.visible()
            || e.text.len() > 512
            || !matches!(
                e.role,
                Role::Paragraph | Role::Heading | Role::Title | Role::ListItem
            )
        {
            continue;
        }
        if let Some(page) = wanted.get_mut(&key(&e.text)) {
            // Any other occurrence, even as an ordinary line, vetoes the title.
            *page = Some(
                if page.is_none() && !b.edited && e.role == Role::Heading && !e.words.is_empty() {
                    e.page
                } else {
                    0
                },
            );
        }
    }
    candidates
        .into_iter()
        .filter_map(|(row, source, pairs)| {
            for (i, (name, n)) in pairs.iter().enumerate() {
                let rows = entries.get(&key(name))?;
                if rows.len() != 1 || rows.get(n)?.as_ref()?.row != row - 1 + i {
                    return None;
                }
            }
            let page = |name: &str| {
                let k = key(name);
                let p = (*wanted.get(&k)?)?;
                (p > source && plausible(name, &k)).then_some(p)
            };
            let [(before, low), (label, seen), (after, high)] = pairs;
            let offset = i64::from(page(before)?) - i64::from(low);
            if i64::from(page(after)?) - i64::from(high) != offset {
                return None;
            }
            let (title, part) = if let Some((title, head)) = destination(label) {
                (title, Some(head))
            } else {
                (label, None)
            };
            let number = u32::try_from(i64::from(page(title)?) - offset).ok()?;
            let text = number.to_string();
            let tail = seen.to_string();
            let preserved = match part {
                Some(head) => format!("{head}{tail}") == text,
                None => text.starts_with(&tail) || text.ends_with(&tail),
            };
            if !(low..=high).contains(&number) || text.len() != tail.len() + 1 || !preserved {
                return None;
            }
            Some((row, number))
        })
        .collect()
}

fn plausible(text: &str, name: &str) -> bool {
    let Some(first) = text.chars().next() else {
        return false;
    };
    if !first.is_alphabetic()
        || first.is_lowercase()
        || text.ends_with(['.', ',', ';', '-', '…'])
        || text.contains(['\n', '\t', '•', '|', '@', '=', '→'])
        || name.split_whitespace().count() > 14
        || name.chars().filter(|c| c.is_alphabetic()).count() < 5
    {
        return false;
    }
    let mut tokens = name.split_whitespace();
    let first = tokens.next().unwrap_or_default();
    !matches!(
        first,
        "see" | "cf" | "refer" | "fig" | "figure" | "table" | "plate" | "page" | "pp"
    ) && !matches!(text.chars().nth(1), Some('.' | ')'))
        && name
            .split_whitespace()
            .next_back()
            .is_none_or(|s| s.parse::<u32>().is_err())
}

fn isolated(page: &PageInput, blocks: &[Block], index: usize) -> bool {
    let e = &blocks[index].element;
    let r = e.bbox;
    if e.words.is_empty()
        || e.words.len() > 24
        || e.continues
        || e.tight
        || !(r.w > 0.0
            && r.h > 0.0
            && r.x >= 0.0
            && r.right() <= page.width
            && r.y >= 0.0
            && r.bottom() <= page.height * 0.9)
    {
        return false;
    }
    // Hidden OCR is readable on the scan. Excluded or rotated fragments are not.
    for &id in &e.words {
        let Some(w) = page.words.get(id as usize) else {
            return false;
        };
        if w.rotated
            || w.excluded.is_some()
            || !(w.hidden || matches!(w.origin, Origin::Ocr | Origin::OcrLayer))
            || (w.bbox.cy() - r.cy()).abs() > r.h * 0.35
        {
            return false;
        }
    }
    // Demand a clear line and real body text below it. Ignore the full-page
    // scan backing the OCR, but never interpret text inside a projected figure.
    let mut above = f32::INFINITY;
    let mut below = f32::INFINITY;
    let mut follows = false;
    for (i, b) in blocks.iter().enumerate() {
        if i == index || !b.visible() {
            continue;
        }
        let other = &b.element;
        let q = other.bbox;
        if q.bottom() <= r.y {
            above = above.min(r.y - q.bottom());
        } else if q.y >= r.bottom() {
            let gap = q.y - r.bottom();
            if gap < below {
                below = gap;
                follows = i > index
                    && other.role == Role::Paragraph
                    && other.words.len() >= 5
                    && r.cx() >= q.x - r.h
                    && r.cx() <= q.right() + r.h;
            }
        } else {
            return false;
        }
    }
    follows
        && (r.y >= page.height * 0.06 || above == f32::INFINITY)
        && above >= r.h * 0.65
        && below >= r.h * 0.25
        && below <= r.h * 10.0
}

pub(super) fn promote(input: &DocumentInput, blocks: &mut [Block], anchored: &BTreeSet<String>) {
    let entries = directory(blocks);
    if entries.is_empty() {
        return;
    }
    // A heading above a short instruction is still a heading. Keep those
    // candidates out of paragraph detection and its pagination votes.
    let mut headings = BTreeMap::<String, ByPage<usize>>::new();
    let mut hits = BTreeMap::<String, ByPage<usize>>::new();
    let mut start = 0;
    for page in &input.pages {
        let count = blocks[start..]
            .iter()
            .take_while(|b| b.element.page == page.number)
            .count();
        let group = &blocks[start..start + count];
        for (i, b) in group.iter().enumerate() {
            let e = &b.element;
            if b.removed
                || b.layer != Layer::Content
                || b.edited
                || b.indent.is_some()
                || !matches!(e.role, Role::Paragraph | Role::Heading)
                || e.evidence == Evidence::Declared
                || e.text.len() > 512
            {
                continue;
            }
            let text = e.text.trim();
            let name = key(text);
            if !entries.contains_key(&name) {
                continue;
            }
            if !anchored.is_empty() && e.role == Role::Heading {
                headings
                    .entry(name.clone())
                    .or_default()
                    .entry(page.number)
                    .and_modify(|hit| *hit = None)
                    .or_insert(Some(start + i));
            }
            if !plausible(text, &name) {
                continue;
            }
            // Count even poorly spaced repetitions, but never promote them.
            hits.entry(name)
                .or_default()
                .entry(page.number)
                .and_modify(|hit| *hit = None)
                .or_insert_with(|| isolated(page, group, i).then_some(start + i));
        }
        start += count;
    }

    // Only titles unique on both sides can vote. Several titles on one
    // printed page still constitute just one independent observation.
    let mut support = BTreeMap::<i64, BTreeSet<u32>>::new();
    for (name, pages) in &hits {
        let labels = &entries[name];
        if labels.len() == 1
            && pages.len() == 1
            && let Some((&folio, Some(entry))) = labels.first_key_value()
            && let Some((&page, Some(_))) = pages.first_key_value()
            && page > entry.source
        {
            let offset = i64::from(page) - i64::from(folio);
            support.entry(offset).or_default().insert(folio);
        }
    }
    // A second corroborated offset can mean pagination restarted. Do not
    // extrapolate across it, or let isolated outliers outweigh the consensus.
    let mut offsets = support.iter().filter(|(_, pages)| pages.len() >= 2);
    let Some((&offset, votes)) = offsets.next() else {
        return;
    };
    // With no second corroborated offset, every other key is a single vote.
    if offsets.next().is_some() || votes.len() < support.len() {
        return;
    }

    match_rows(&entries, hits, offset, |i, entry| {
        let e = &mut blocks[i].element;
        if e.role == Role::Paragraph {
            e.role = Role::Heading;
            e.level = Some(entry.level);
        }
    });

    if votes.len() >= 3 {
        match_rows(&entries, headings, offset, |i, entry| {
            let row = &blocks[entry.row].element;
            let e = &blocks[i].element;
            // A chapter alias or punctuation-insensitive key can establish a
            // page match. Only the full printed title may change the level.
            if e.text.starts_with(char::is_alphabetic)
                && !e.text.contains(char::is_numeric)
                && e.level.is_some_and(|level| level > 1)
                && matches!(e.origin, Origin::OcrLayer | Origin::Ocr)
                && anchored.contains(&row.id)
                && destination(&row.text).is_some_and(|(label, _)| {
                    label.split_whitespace().eq(e.text.split_whitespace())
                })
            {
                blocks[i].element.level = Some(entry.level);
            }
        });
    }
}

fn match_rows(
    entries: &BTreeMap<String, ByPage<Entry>>,
    hits: BTreeMap<String, ByPage<usize>>,
    offset: i64,
    mut matched: impl FnMut(usize, Entry),
) {
    for (name, pages) in hits {
        let labels = &entries[&name];
        let lookup = |page: u32| {
            let folio = u32::try_from(i64::from(page) - offset).ok()?;
            labels.get(&folio)?.filter(|entry| page > entry.source)
        };
        // A running head can also occur on the predicted page. Require
        // every occurrence to be accounted for by a distinct contents row.
        if pages.keys().any(|&page| lookup(page).is_none()) {
            continue;
        }
        for (page, hit) in pages {
            if let (Some(i), Some(entry)) = (hit, lookup(page)) {
                matched(i, entry);
            }
        }
    }
}
