//! Two independent lists may be printed side by side beneath a common title.
//! Never infer that two amounts belong together just because their baselines
//! coincide. A repeated heading is a reason to inspect. A split also needs
//! independent physical tracks on the original page.
use super::{Element, Rect, Role, union_all};
use crate::layout::{Cell, Evidence, Origin, PageInput};

fn amount(c: &Cell) -> bool {
    c.colspan == 1
        && c.text
            .split_whitespace()
            .any(|s| s.chars().any(char::is_numeric) && super::numeric_field(s))
}

/// Structural screen shared by reconstruction, old captures and records.
/// No allocation based on a declared row count. Only consider complete rows.
pub(crate) fn headings(e: &Element) -> Option<[&Cell; 4]> {
    if e.role != Role::Table
        || !(6..=12).contains(&e.cols)
        || !e.cols.is_multiple_of(2)
        || e.rows < 7
    {
        return None;
    }
    let mid = e.cols / 2;
    let head = e.cells.get(..e.cols as usize)?;
    for (i, c) in head.iter().enumerate() {
        if c.row != 0
            || c.rowspan != 1
            || c.colspan != 1
            || c.col != i as u32
            || c.legend_col.is_some()
            || !c.header
        {
            return None;
        }
        if c.col.is_multiple_of(mid) {
            if !c.text.trim().is_empty() || !c.words.is_empty() {
                return None;
            }
        } else if !c.text.contains(char::is_alphabetic) || c.text.contains(char::is_numeric) {
            return None;
        }
    }
    let pair = |n: u32| (&head[n as usize - 2], &head[n as usize - 1]);
    let (a, b) = pair(mid);
    let (c, d) = pair(e.cols);
    if !b.text.trim().eq_ignore_ascii_case(d.text.trim())
        || a.text.trim().eq_ignore_ascii_case(b.text.trim())
        || c.text.trim().eq_ignore_ascii_case(d.text.trim())
    {
        return None;
    }

    let mut body = e.cells[e.cols as usize..].iter();
    let mut described = [0u32; 2];
    let mut active = [0u32; 2];
    let mut independent = [0u32; 2];
    let mut shared = 0;
    for row in 1..e.rows {
        let mut seen = [0; 2];
        let mut col = 0u32;
        while col < e.cols {
            let cell = body.next()?;
            let end = col.checked_add(cell.colspan)?;
            if cell.row != row
                || cell.col != col
                || cell.rowspan != 1
                || cell.colspan == 0
                || end > e.cols
                || (col < mid && end > mid)
                || cell.header
                || cell.legend_col.is_some()
            {
                return None;
            }
            let side = (col / mid) as usize;
            if col.is_multiple_of(mid) && cell.text.contains(char::is_alphabetic) {
                described[side] += 1;
            }
            if col % mid >= mid - 2 && amount(cell) {
                seen[side] += 1;
            }
            col = end;
        }
        if seen == [2, 2] {
            shared += 1;
        }
        for i in [0, 1] {
            if seen[i] == 2 {
                active[i] += 1;
                if seen[1 - i] == 0 {
                    independent[i] += 1;
                }
            }
        }
    }
    (body.next().is_none()
        && shared >= 2
        && (0..2).all(|i| described[i] >= 4 && active[i] >= 4 && independent[i] >= 2))
    .then_some([a, b, c, d])
}

fn ink(page: &PageInput, ids: &[u32]) -> Rect {
    union_all(ids.iter().map(|&slot| page.words[slot as usize].bbox))
}

/// One short stroke beneath the caption and a recurring right edge under
/// that stroke. A continuous line under a group cannot prove its tracks.
fn track(page: &PageInput, e: &Element, heading: &Cell) -> Option<Rect> {
    let em = e.font_size;
    let title = ink(page, &heading.words);
    let bar = *page.rules.iter().find(|r| {
        r.h <= em * 0.20
            && r.w > em
            && r.w <= heading.bbox.w + em
            && r.x <= title.cx()
            && r.right() >= title.cx()
            && r.y >= title.bottom() - 0.1 * em
            && r.y <= title.bottom() + em
    })?;
    let mut total = 0;
    let mut aligned = 0;
    for c in e
        .cells
        .iter()
        .filter(|c| c.row > 0 && c.col == heading.col && amount(c))
    {
        let b = ink(page, &c.words);
        total += 1;
        if b.cy() > bar.y && (b.right() - bar.right()).abs() <= em {
            aligned += 1;
        }
    }
    (aligned >= 4 && aligned * 4 >= total * 3).then_some(bar)
}

// A balancing ledger can have independent activity but finish at the
// same amount. Parallel translations can wrap differently even where
// both sides carry the same numbers in the same sequence.
fn coupled(e: &Element, half: u32) -> bool {
    let track = |end| {
        e.cells
            .iter()
            .filter(move |c| c.row > 0 && c.col + 1 == end && amount(c))
            .map(|c| c.text.split_whitespace().collect::<String>())
    };
    let values: std::collections::HashSet<_> = track(half).collect();
    let mut matches = 0;
    let mut count = 0;
    for value in track(e.cols) {
        matches += usize::from(values.contains(&value));
        count += 1;
    }
    matches * 2 >= count || track(half).next_back() == track(e.cols).next_back()
}

fn separate_ink(page: &PageInput, e: &Element) -> Option<f32> {
    if e.evidence != Evidence::Model || e.font_size <= 0.0 {
        return None;
    }
    let labels = headings(e)?;
    let mut limits = [None::<Rect>; 2];
    let half = e.cols / 2;
    if coupled(e, half) {
        return None;
    }
    for c in &e.cells {
        if c.words.is_empty() {
            if !c.text.trim().is_empty() {
                return None;
            }
            continue;
        }
        let side = (c.col / half) as usize;
        for &id in &c.words {
            let w = page.words.get(id as usize)?;
            if w.origin != Origin::Native
                || w.hidden
                || w.rotated
                || w.leftward
                || w.quarter_turns != 0
                || w.excluded.is_some()
            {
                return None;
            }
            limits[side] = Some(limits[side].map_or(w.bbox, |b| b.union(&w.bbox)));
        }
    }
    let (left, right) = (limits[0]?, limits[1]?);
    let em = e.font_size;
    if right.x - left.right() < em || labels.iter().any(|c| c.words.is_empty()) {
        return None;
    }
    let seam = (labels[1].bbox.right() + e.cells[half as usize].bbox.x) / 2.;
    if seam <= left.right() || seam >= right.x || seam <= e.bbox.x || seam >= e.bbox.right() {
        return None;
    }
    let area = left.union(&right);
    if page
        .rules
        .iter()
        .any(|r| r.y >= area.y && r.y <= area.bottom() && r.x < seam && r.right() > seam)
    {
        return None;
    }
    let [a, b, c, d] = labels.map(|h| track(page, e, h));
    let (a, b, c, d) = (a?, b?, c?, d?);
    if a.right() > b.x + 0.1 * em
        || c.right() > d.x + 0.1 * em
        || (a.y - b.y).abs() > 0.25 * em
        || (c.y - d.y).abs() > 0.25 * em
        || b.right() > seam
        || c.x < seam
        || ((c.right() - a.right()) - (d.right() - b.right())).abs() > em
    {
        return None;
    }
    Some(seam)
}

/// Called during reconstruction before assigning IDs or continuation links.
/// Preserve even the empty cells, all source slots, original coordinates,
/// spans and row indices. Never infer rows within either resulting schedule.
pub(in crate::layout) fn separate(page: &PageInput, e: &mut Element) -> Option<Element> {
    let seam = separate_ink(page, e)?;
    let cells = std::mem::take(&mut e.cells);
    e.words.clear();
    e.text.clear();
    e.cols /= 2;
    let mut right = e.clone();
    let old = e.bbox;
    e.bbox = Rect::from_edges(old.x, old.y, seam, old.bottom());
    right.bbox = Rect::from_edges(seam, old.y, old.right(), old.bottom());
    for mut c in cells {
        let panel = if c.col < e.cols {
            &mut *e
        } else {
            c.col -= e.cols;
            &mut right
        };
        panel.words.extend(&c.words);
        panel.cells.push(c);
    }
    for panel in [e, &mut right] {
        panel.text = super::super::overprint::table_text(&panel.cells);
    }
    Some(right)
}
