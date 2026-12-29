//! Repeated labelled fields between two horizontal rules can look like a
//! single table row. Keep their already composed text and source references.
//! Run after margin, heading and continuation decisions so a page number
//! cannot hide adjacent fields and a trailing hyphen cannot join new prose.
use super::{Cell, Element, Evidence, Font, Origin, PageInput, Role, element, union_all};

fn label(page: &PageInput, fonts: &[Font], c: &Cell, key: bool) -> bool {
    if key
        && (!c.text.trim_end().ends_with([':', '#', '?'])
            || !c.text.chars().any(char::is_alphabetic))
    {
        return false;
    }
    c.words.iter().all(|id| {
        let w = &page.words[*id as usize];
        w.origin == Origin::Native
            && !w.leftward
            && !w.rotated
            && !w.hidden
            && !w.reread
            && w.excluded.is_none()
            && fonts.get(w.font as usize).is_some_and(|f| f.bold == key)
    })
}

fn matches(page: &PageInput, fonts: &[Font], t: &Element) -> bool {
    if t.evidence != Evidence::Ruling
        || t.continues
        || t.rows != 1
        || !(4..=24).contains(&t.cols)
        || t.cells.len() != t.cols as usize
        || t.bbox.bottom() > page.height * 0.25
        || t.cells.iter().enumerate().any(|(i, c)| {
            c.col as usize != i
                || c.colspan != 1
                || c.rowspan != 1
                || c.words.is_empty()
                || c.text.trim().is_empty()
                || !label(page, fonts, c, i % 2 == 0)
        })
        || page.rules.iter().any(|r| {
            r.w <= 1.5
                && r.cx() > t.bbox.x + 1.5
                && r.cx() < t.bbox.right() - 1.5
                && r.overlap_y(&t.bbox) > 0.5 * t.bbox.h
        })
    {
        return false;
    }
    // A trailing label may really have no value. Demand a visible gap
    // where the last column was trimmed and no loose words in that gap.
    if !t.cols.is_multiple_of(2) {
        let key = &t.cells[t.cells.len() - 1];
        let x = key.bbox.right();
        if t.bbox.right() - x < key.bbox.h
            || page
                .words
                .iter()
                .any(|w| w.bbox.cx() >= x && t.bbox.contains_center(&w.bbox))
        {
            return false;
        }
    }
    t.cells.chunks_exact(2).all(|pair| {
        let key = &page.words[pair[0].words[0] as usize];
        let value = &page.words[pair[1].words[0] as usize];
        key.bbox.right() <= value.bbox.x
            && (key.bbox.cy() - value.bbox.cy()).abs() <= key.size * 0.5
    })
}

fn compose(page: &PageInput, table: &Element, index: usize, cells: &[Cell]) -> Element {
    let bbox = union_all(
        cells
            .iter()
            .flat_map(|c| c.words.iter().map(|&id| page.words[id as usize].bbox)),
    );
    let mut e = element(table.page, Role::Paragraph, bbox);
    e.id = if index == 0 {
        table.id.clone()
    } else {
        format!("{}-field{}", table.id, index + 1)
    };
    e.confidence = table.confidence;
    e.evidence = table.evidence;
    e.font_size = page.words[cells[0].words[0] as usize].size;
    for cell in cells {
        if !e.text.is_empty() {
            e.text.push(' ')
        }
        let offset = e.text.len() as u32;
        e.text.push_str(&cell.text);
        e.words.extend_from_slice(&cell.words);
        e.spans.extend(cell.spans.iter().cloned().map(|mut s| {
            s.start += offset;
            s.end += offset;
            s
        }));
    }
    e
}

// A model can identify labelled rows at the same time as a larger
// table. Keep only pairs independently covered by that field region.
fn questions(page: &PageInput, t: &Element) -> bool {
    use super::super::tables::ledger;
    t.evidence == Evidence::Model
        && !t.continues
        && t.cols == 2
        && t.rows >= 2
        && t.cells.len() == 2 * t.rows as usize
        && t.cells.chunks_exact(2).all(|pair| {
            pair[0].col == 0
                && pair[1].col == 1
                && pair[0].row == pair[1].row
                && ledger::question(page, &pair[0].words, &pair[1].words)
                && pair
                    .iter()
                    .all(|c| !c.header && !c.words.is_empty() && c.rowspan == 1 && c.colspan == 1)
        })
        && !page
            .regions
            .iter()
            .flatten()
            .any(|r| r.bbox.intersection_area(&t.bbox) > 0.0 && r.spelled())
        && ledger::field_region(
            page,
            &union_all(
                t.cells
                    .iter()
                    .flat_map(|c| &c.words)
                    .map(|&id| page.words[id as usize].bbox),
            ),
        )
}

pub(super) fn separate(
    elements: &mut Vec<Element>,
    body: &[usize],
    pages: &[&PageInput],
    index: &std::collections::HashMap<u32, usize>,
    fonts: &[Font],
) {
    let mut fields = Vec::new();
    let mut continuation = false;
    for &i in body {
        let table = &elements[i];
        if !continuation
            && table.role == Role::Table
            && let Some(&p) = index.get(&table.page)
            && (matches(pages[p], fonts, table) || questions(pages[p], table))
        {
            fields.push((i, p));
        }
        continuation = table.continues;
    }
    if fields.is_empty() {
        return;
    }
    let mut iter = fields.into_iter().peekable();
    let mut restored = Vec::with_capacity(elements.len());
    for (i, table) in elements.drain(..).enumerate() {
        if let Some((_, p)) = iter.next_if(|&(k, _)| k == i) {
            restored.extend(
                table
                    .cells
                    .chunks(2)
                    .enumerate()
                    .map(|(n, pair)| compose(pages[p], &table, n, pair)),
            );
        } else {
            restored.push(table)
        }
    }
    *elements = restored;
}
