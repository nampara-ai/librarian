//! Narrow recovery of stacked statistical headers in a scanned grid.
//! The model can put a group and its sample size in one cell. A second
//! common pattern has percentages over a repeated measure. Neither a
//! line break by itself nor a number in a heading establishes a new row.
use super::{Ctx, TableCell, TableNode};
use crate::layout::{Origin, Word};

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn percent(s: &str) -> bool {
    s.strip_suffix('%').is_some_and(digits)
}

fn count(s: &str) -> bool {
    s.strip_prefix("n=")
        .or_else(|| s.strip_prefix("N="))
        .is_some_and(digits)
}

fn clean(w: &Word) -> bool {
    w.origin == Origin::Ocr
        && !w.hidden
        && w.excluded.is_none()
        && !w.rotated
        && !w.leftward
        && !w.hyphen
        && w.bbox.h > 0.
        && w.text.len() <= 64
        && !w.text.is_empty()
}

fn division(ctx: &Ctx, t: &TableNode, row: u32) -> Option<(f32, f32)> {
    if row + 3 >= t.rows
        || t.cells.iter().any(|c| {
            c.row < row && c.row + c.rowspan > row
                || c.row <= row && !c.header
                || c.row == row + 1 && c.rowspan != 1
                || c.row > row + 1 && c.header
        })
    {
        return None;
    }
    let mut groups = 0;
    let mut pattern = None;
    let mut measures = None;
    let mut labels = std::collections::HashSet::new();
    let mut upper = f32::NEG_INFINITY;
    let mut lower = f32::INFINITY;
    let mut foot = f32::NEG_INFINITY;
    let leaf = |col| t.cells.iter().find(|c| c.row == row + 1 && c.col == col);
    for c in t.cells.iter().filter(|c| c.row == row) {
        if c.colspan == 1 {
            if c.words.is_empty() && c.rowspan == 1 {
                continue;
            }
            // A spanning neighbor can belong entirely to the leaf row.
            // Only move it when its ink is on that baseline.
            if c.rowspan == 2 && !c.words.is_empty() {
                continue;
            }
            return None;
        }
        if c.rowspan != 1 || c.colspan != 2 {
            return None;
        }
        let &[a, b] = c.words.as_slice() else {
            return None;
        };
        let (a, b) = (ctx.word(a), ctx.word(b));
        let letters = |s: &str| s.chars().all(char::is_alphabetic);
        let sample = count(&b.text) && letters(&a.text);
        if !(sample || percent(&a.text) && letters(&b.text)) {
            return None;
        }
        let key = if sample { None } else { Some(b.text.as_str()) };
        if *pattern.get_or_insert(key) != key {
            return None;
        }
        if !sample && !labels.insert(a.text.as_str()) {
            return None;
        }
        let mut pair = [""; 2];
        for (index, label) in pair.iter_mut().enumerate() {
            let child = leaf(c.col + index as u32)?;
            let &[id] = child.words.as_slice() else {
                return None;
            };
            let w = ctx.word(id);
            if child.rowspan != 1
                || child.colspan != 1
                || !clean(w)
                || !child.rect.contains_center(&w.bbox)
                || (sample && !w.text.chars().any(char::is_alphabetic))
                || (!sample && !percent(&w.text))
            {
                return None;
            }
            *label = &w.text;
            foot = foot.max(w.bbox.bottom());
        }
        if pair[0] == pair[1] || (!sample && *measures.get_or_insert(pair) != pair) {
            return None;
        }
        if [a, b].iter().any(|w| {
            !clean(w)
                || !c.rect.contains_center(&w.bbox)
                || (w.bbox.cx() - c.rect.cx()).abs() > c.rect.w * 0.12
        }) || b.bbox.y - a.bbox.bottom() < 0.6 * a.bbox.h.min(b.bbox.h)
        {
            return None;
        }
        groups += 1;
        upper = upper.max(a.bbox.bottom());
        lower = lower.min(b.bbox.y);
    }
    if groups < 3 || lower <= upper {
        return None;
    }
    let cut = (upper + lower) * 0.5;
    let band = t.cells.iter().find(|c| c.row == row + 1)?.rect;
    let end = band.bottom();
    for c in t.cells.iter().filter(|c| c.row == row || c.row == row + 1) {
        if c.row == row
            && (!(c.rect.y < cut && cut < band.y)
                || (c.rowspan == 1 && (c.rect.bottom() - band.y).abs() > 0.25))
        {
            return None;
        }
        if c.row == row + 1 || c.rowspan == 2 {
            let end = c.rect.bottom();
            if (end - band.bottom()).abs() > 0.25
                || (c.row == row + 1 && (c.rect.y - band.y).abs() > 0.25)
                || c.words.iter().any(|&i| {
                    let w = ctx.word(i);
                    !clean(w)
                        || !c.rect.contains_center(&w.bbox)
                        || w.bbox.cy() <= band.y
                        || (w.bbox.cy() - foot).abs() > w.bbox.h * 1.1
                })
            {
                return None;
            }
        }
    }
    ctx.page
        .rules
        .iter()
        .any(|r| {
            r.h <= 1.5
                && (r.cy() - end).abs() <= 1.5
                && r.overlap_x(&t.bbox) >= t.bbox.w * 0.9
                && r.cy() >= foot - 0.25
        })
        .then_some((cut, band.y))
}

pub(super) fn separate(ctx: &Ctx, t: &mut TableNode) {
    if !(6..=64).contains(&t.cols) || t.cells.len() > 8192 || ctx.page.rules.len() > 8192 {
        return;
    }
    let Some((row, (cut, leaf_top))) = (0..=4).find_map(|r| division(ctx, t, r).map(|y| (r, y)))
    else {
        return;
    };
    // Only the accepted group band is partitioned. Words move by
    // ownership. Leaves and records keep their original positions.
    let mut cells = Vec::with_capacity(t.cells.len() + t.cols as usize);
    for mut c in std::mem::take(&mut t.cells) {
        if c.row == row {
            let old = c.rect;
            let mut next = TableCell {
                words: Vec::new(),
                row: row + 1,
                rowspan: 1,
                rect: old,
                header: true,
                col: c.col,
                colspan: c.colspan,
            };
            c.rowspan = 1;
            c.rect.h = cut - old.y;
            next.rect.y = cut;
            next.rect.h = leaf_top - cut;
            if c.colspan == 2 {
                next.words = c.words.split_off(1);
            } else if !c.words.is_empty() {
                let mut leaf = next.clone();
                leaf.row = row + 2;
                leaf.words = std::mem::take(&mut c.words);
                leaf.rect.y = leaf_top;
                leaf.rect.h = old.bottom() - leaf_top;
                cells.push(leaf);
            }
            cells.push(next);
        } else if c.row > row {
            c.row += 1;
            if c.row == row + 2 {
                c.header = true;
            }
        }
        cells.push(c);
    }
    cells.sort_by_key(|c| (c.row, c.col));
    t.cells = cells;
    t.rows += 1;
}
