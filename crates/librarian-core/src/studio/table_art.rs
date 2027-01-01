//! Display-only source crops. A cell's OCR box may describe just one stroke.
use super::{Block, Layer};
use crate::layout::{Cell, Element, Origin, PageInput, Rect, Role};

const MAX_CELLS: usize = 65_536;

pub(super) fn grid_text_matches(e: &Element) -> bool {
    walk_grid(e, |_| {})
}

fn walk_grid(e: &Element, mut cell_at: impl FnMut(usize)) -> bool {
    if e.cells.len() > MAX_CELLS {
        return false;
    }
    let mut text = e.text.as_str();
    for (i, c) in e.cells.iter().enumerate() {
        if i > 0 {
            // A row-spanning label may already own column zero on this row.
            let sep = if e.cells[i - 1].row != c.row {
                "\n"
            } else {
                " | "
            };
            let Some(rest) = text.strip_prefix(sep) else {
                return false;
            };
            text = rest;
        }
        cell_at(e.text.len() - text.len());
        let Some(rest) = text.strip_prefix(c.text.as_str()) else {
            return false;
        };
        text = rest;
    }
    text.is_empty()
}

impl Block {
    /// Byte offset of each cell in the compact table text, in storage order.
    /// A missing or stale grid has no trustworthy offsets. Do not use string
    /// search to guess them when different cells contain identical values.
    pub fn cell_text_offsets(&self) -> Option<Vec<usize>> {
        let e = &self.element;
        if e.role != Role::Table || e.cells.is_empty() || e.cells.len() > MAX_CELLS {
            return None;
        }
        let mut offsets = Vec::with_capacity(e.cells.len());
        walk_grid(e, |at| offsets.push(at)).then_some(offsets)
    }

    pub(crate) fn source_reading<'a>(&'a self, cell: &'a Cell) -> &'a str {
        self.original_cells
            .get(&(cell.row, cell.col))
            .map(|source| &source.text)
            .unwrap_or(&cell.text)
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct Symbol {
    pub row: u32,
    pub col: u32,
    pub crop: Rect,
}

/// Return zero-based source slots, not replacements for the recorded text.
pub fn symbols(page: &PageInput, b: &Block) -> Vec<Symbol> {
    select(page, b).unwrap_or_default()
}

fn inside(r: Rect, bounds: Rect) -> bool {
    r.finite()
        && r.w > 0.0
        && r.h > 0.0
        && bounds.contains_point(r.x, r.y)
        && bounds.contains_point(r.right(), r.bottom())
}

fn prose(text: &str) -> bool {
    let mut letters = 0;
    let mut digits = 0;
    for c in text.chars() {
        letters += usize::from(c.is_alphabetic());
        digits += usize::from(c.is_numeric());
    }
    letters >= 2 && letters > digits
}

// Require varied non-word readings, including both bare marks and clusters.
// A column of single letters, repeated check marks or signed numbers is weak
// evidence, even when the spacing happens to look like an illustration key.
fn distinctive<'a>(b: &'a Block, cells: impl Iterator<Item = &'a Cell>) -> bool {
    let mut seen = Vec::new();
    let (mut filled, mut marked, mut bare, mut clusters, mut blanks) = (0, 0, 0, 0, 0);
    for cell in cells {
        let s = b.source_reading(cell).trim();
        if s.is_empty() {
            blanks += 1;
            continue;
        }
        let mut marks = 0;
        let mut plain = 0;
        for c in s.chars() {
            if c.is_control() || c.is_whitespace() || marks + plain >= 4 {
                return false;
            }
            if c.is_alphanumeric() {
                plain += 1;
            } else {
                marks += 1;
            }
        }
        if plain > 1 || (marks == 0 && s.contains(char::is_numeric)) {
            return false;
        }
        filled += 1;
        if marks > 0 {
            marked += 1;
            if plain == 0 {
                bare += 1;
            }
            if marks + plain > 1 {
                clusters += 1;
            }
            if seen.len() < 4 && !seen.contains(&s) {
                seen.push(s);
            }
        }
    }
    filled >= 5
        && blanks * 4 <= filled
        && marked * 4 >= filled * 3
        && bare >= 2
        && clusters >= 2
        && seen.len() == 4
}

fn median(mut values: Vec<f32>) -> f32 {
    let mid = values.len() / 2;
    *values.select_nth_unstable_by(mid, f32::total_cmp).1
}

fn select(page: &PageInput, b: &Block) -> Option<Vec<Symbol>> {
    let e = &b.element;
    let sheet = Rect::new(0.0, 0.0, page.width, page.height);
    let source = b.source_bbox()?;
    let cols = e.cols as usize;
    if b.removed
        || b.layer != Layer::Content
        || b.crop.is_some()
        || e.role != Role::Table
        || e.page != page.number
        || !matches!(e.origin, Origin::Ocr | Origin::OcrLayer)
        || !sheet.finite()
        || !inside(e.bbox, sheet)
        || !inside(source, sheet)
        || e.rows < 6
        || cols < 2
        || (b.edited && b.original_cells.is_empty())
        || (e.rows as usize).checked_mul(cols)? != e.cells.len()
        || !grid_text_matches(e)
    {
        return None;
    }

    // Reconstruction emits a dense row-major map, including empty slots.
    // Do not guess missing indices, flatten spans or reinterpret header bands.
    let mut words = e.words.iter();
    for (i, c) in e.cells.iter().enumerate() {
        if c.row as usize != i / cols
            || c.col as usize != i % cols
            || c.rowspan != 1
            || c.colspan != 1
            || (c.header && c.row != 0)
            || b.source_reading(c).trim().is_empty() != c.words.is_empty()
            || (!c.words.is_empty() && !inside(c.bbox, source.grow(1.0)))
        {
            return None;
        }
        for id in &c.words {
            let w = page.words.get(*id as usize)?;
            if words.next() != Some(id)
                || !(matches!(w.origin, Origin::Ocr | Origin::OcrLayer)
                    || (w.hidden && w.origin == Origin::Native))
                || w.excluded.is_some()
                || w.rotated
                || w.quarter_turns != 0
                || !inside(w.bbox, c.bbox.grow(1.0))
            {
                return None;
            }
        }
    }
    if words.next().is_some() {
        return None;
    }
    let (head, body) = e.cells.split_at(cols);
    let rows = || body.chunks_exact(cols);
    let mut candidates = (0..cols).filter(|&j| {
        prose(b.source_reading(&head[j])) && distinctive(b, rows().map(|row| &row[j]))
    });
    let col = candidates.next()?;
    if candidates.next().is_some() {
        return None;
    }

    // Use the narrower adjacent prose column for vertical registration. Long
    // descriptions can wrap; they need not have the same top as the label.
    let anchor = [col.checked_sub(1), (col + 1 < cols).then_some(col + 1)]
        .into_iter()
        .flatten()
        .filter(|&j| rows().all(|row| prose(b.source_reading(&row[j]))))
        .min_by(|&a, &b| {
            let height = |j: usize| median(rows().map(|r| r[j].bbox.h).collect());
            height(a).total_cmp(&height(b))
        })?;
    let ys: Vec<_> = rows().map(|r| r[anchor].bbox.cy()).collect();
    let pitch = median(ys.windows(2).map(|p| p[1] - p[0]).collect());
    let label_h = median(rows().map(|r| r[anchor].bbox.h).collect());
    let header = head[col].bbox;
    if !(2.8 * label_h..=8.0 * label_h).contains(&pitch)
        || !(0.55 * pitch..=1.5 * pitch).contains(&(ys[0] - header.cy()))
        || ys
            .windows(2)
            .any(|p| ((p[1] - p[0]) - pitch).abs() > 0.16 * pitch)
    {
        return None;
    }
    let x = median(
        rows()
            .filter(|r| !r[col].words.is_empty())
            .map(|r| r[col].bbox.cx())
            .collect(),
    );
    if (header.cx() - x).abs() > 0.3 * pitch {
        return None;
    }

    // Leave a gutter on both sides of the inferred half-pitch boundaries.
    // A shared center and size keep a missing reading on the same footing as
    // its neighbors. Never extrapolate a blank into a heading or footer.
    let half = pitch * 0.37;
    let mut out = Vec::new();
    let mut owned = vec![false; page.words.len()];
    for (i, row) in rows().enumerate() {
        let cell = &row[col];
        let y = ys[i];
        let crop = Rect::new(x - half, y - half, half * 2.0, half * 2.0);
        if !inside(crop, sheet)
            || crop.y <= header.bottom()
            || !(0.55 * label_h..=1.55 * label_h).contains(&row[anchor].bbox.h)
        {
            return None;
        }
        for (j, other) in row.iter().enumerate() {
            if j == col {
                continue;
            }
            let r = other.bbox;
            if !prose(b.source_reading(other))
                || (r.cy() - y).abs() > pitch * 0.4
                || (j < col && r.right() > x - pitch * 0.6)
                || (j > col && r.x < x + pitch * 0.6)
            {
                return None;
            }
        }
        if cell.words.is_empty() {
            if i == 0
                || i + 1 == ys.len()
                || body[(i - 1) * cols + col].words.is_empty()
                || body[(i + 1) * cols + col].words.is_empty()
            {
                return None;
            }
        } else {
            let r = cell.bbox;
            if r.w > pitch * 0.5
                || r.h > pitch * 0.45
                || (r.cx() - x).abs() > pitch * 0.2
                || !inside(r, crop)
            {
                return None;
            }
            for &id in &cell.words {
                if std::mem::replace(&mut owned[id as usize], true) {
                    return None;
                }
            }
        }
        out.push(Symbol {
            row: cell.row,
            col: cell.col,
            crop,
        });
    }

    // Ordered, disjoint squares: only the first one reaching an obstacle's
    // top edge can be its first collision. Include zero-width vector rules.
    let crosses = |r: &Rect| {
        let r = r.grow(pitch * 0.035);
        if r.right() < x - half || r.x > x + half {
            return false;
        }
        let i = out.partition_point(|s| s.crop.bottom() < r.y);
        out.get(i).is_some_and(|s| s.crop.y <= r.bottom())
    };
    if page.rules.iter().any(crosses)
        || page
            .words
            .iter()
            .zip(owned)
            .any(|(w, own)| !own && crosses(&w.bbox))
    {
        return None;
    }
    // Edited slots still participate in registration, ownership and collisions.
    out.retain(|s| !b.original_cells.contains_key(&(s.row, s.col)));
    Some(out)
}
