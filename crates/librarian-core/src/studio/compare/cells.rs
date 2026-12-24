//! A repeated value is identified by its address, never by searching the table text.
use crate::layout::{Cell, Element, Role};
use std::collections::BTreeMap;

type Grid<'a> = BTreeMap<(u32, u32), &'a Cell>;

fn grid(e: &Element) -> Option<Grid<'_>> {
    if e.role != Role::Table
        || e.cells.is_empty()
        || e.cells.len() > 4096
        || e.rows == 0
        || e.cols == 0
        || e.rows.checked_mul(e.cols)? > 16_384
    {
        return None;
    }
    let mut used = vec![false; (e.rows * e.cols) as usize];
    let mut grid = Grid::new();
    for c in &e.cells {
        let end_row = c.row.checked_add(c.rowspan)?;
        let end_col = c.col.checked_add(c.colspan)?;
        if c.rowspan == 0 || c.colspan == 0 || end_row > e.rows || end_col > e.cols {
            return None;
        }
        for i in c.row..end_row {
            for j in c.col..end_col {
                if std::mem::replace(&mut used[(i * e.cols + j) as usize], true) {
                    return None;
                }
            }
        }
        grid.insert((c.row, c.col), c);
    }
    used.into_iter().all(|v| v).then_some(grid)
}

// A displaced complete row/column, first-column label or column heading
// could turn a reorder into several convincing but spurious price changes.
fn shifted(a: &Grid<'_>, b: &Grid<'_>, transpose: bool) -> bool {
    fn signatures<'a>(g: &Grid<'a>, transpose: bool) -> BTreeMap<u32, Vec<(u32, &'a str)>> {
        let mut lines = BTreeMap::<_, Vec<_>>::new();
        for (&(r, c), cell) in g {
            let (i, j) = if transpose { (c, r) } else { (r, c) };
            let text = cell.text.trim();
            if !text.is_empty() {
                lines.entry(i).or_default().push((j, text));
            }
        }
        lines
    }
    // Retain only unambiguous keys. A repeated amount is not a row ID.
    fn unique<K: Ord>(pairs: impl Iterator<Item = (K, u32)>) -> BTreeMap<K, Option<u32>> {
        let mut out = BTreeMap::new();
        for (key, idx) in pairs {
            out.entry(key)
                .and_modify(|slot| *slot = None)
                .or_insert(Some(idx));
        }
        out
    }
    fn moved<K: Ord>(a: BTreeMap<K, Option<u32>>, b: BTreeMap<K, Option<u32>>) -> bool {
        a.into_iter().any(|(k, i)| {
            i.zip(b.get(&k).copied().flatten())
                .is_some_and(|(l, r)| l != r)
        })
    }
    let lines = |g| unique(signatures(g, transpose).into_iter().map(|(i, s)| (s, i)));
    // Any text unique within its own column (or row, transposed) is also a key.
    // Moving one changes two addresses, so a lone edit can never trip this.
    let entries = |g| {
        unique(
            signatures(g, transpose)
                .into_iter()
                .flat_map(|(i, s)| s.into_iter().map(move |key| (key, i))),
        )
    };
    moved(lines(a), lines(b)) || moved(entries(a), entries(b))
}

/// A missing result means the caller must present the whole grid for review.
pub(super) fn paired<'a>(
    left: &'a Element,
    right: &'a Element,
) -> Option<Vec<(&'a Cell, &'a Cell)>> {
    if (left.rows, left.cols) != (right.rows, right.cols) || left.cells.len() != right.cells.len() {
        return None;
    }
    let (a, b) = (grid(left)?, grid(right)?);
    let mut pairs = Vec::with_capacity(a.len());
    for (pos, &lc) in &a {
        let &rc = b.get(pos)?;
        if (lc.rowspan, lc.colspan, lc.header) != (rc.rowspan, rc.colspan, rc.header) {
            return None;
        }
        pairs.push((lc, rc));
    }
    if pairs.iter().any(|(l, r)| l.text != r.text)
        && (shifted(&a, &b, false) || shifted(&a, &b, true))
    {
        return None;
    }
    Some(pairs)
}
