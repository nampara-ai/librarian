//! Keep a model divider in the gap between the words on its two sides.
//! This runs after ownership and spans have been settled. It cannot move a
//! word, propose a value or replace an actual printed rule.
use super::{Ctx, TableNode};

#[derive(Clone, Copy)]
struct Cut {
    before: f32,
    after: f32,
    locked: bool,
    clipped: bool,
}

impl Cut {
    fn fit(self, edge: f32) -> f32 {
        if !self.clipped || self.locked || self.before > self.after {
            edge
        } else {
            edge.clamp(self.before, self.after)
        }
    }
}

struct Axis(Vec<Cut>);

impl Axis {
    fn new(count: u32, extent: f32) -> Self {
        Self(vec![
            Cut {
                before: 0.,
                after: extent,
                locked: false,
                clipped: false
            };
            count as usize + 1
        ])
    }

    // Use the two exterior edges of a spanning cell. Its internal dividers
    // belong to other rows (or columns). Even an empty cell must retain area.
    fn include(
        &mut self,
        first: usize,
        last: usize,
        start: f32,
        end: f32,
        boxes: impl Iterator<Item = (f32, f32)>,
    ) {
        let mid = (start + end) / 2.;
        let mut low = mid;
        let mut high = mid;
        let mut detached = false;
        for (a, b) in boxes {
            low = low.min(a);
            high = high.max(b);
            detached |= !a.is_finite() || !b.is_finite() || a >= b || b <= start || a >= end;
        }
        self.0[first].clipped |= low < start;
        self.0[last].clipped |= high > end;
        self.0[first].after = self.0[first].after.min(low);
        self.0[last].before = self.0[last].before.max(high);
        if detached {
            self.0[first].locked = true;
            self.0[last].locked = true;
        }
    }

    fn finish(&mut self) {
        // A collapsed spacer can leave no cell touching an intermediate
        // seam in this row. Respect evidence beyond that seam as well.
        for i in 1..self.0.len() {
            self.0[i].before = self.0[i].before.max(self.0[i - 1].before);
        }
        for i in (1..self.0.len()).rev() {
            self.0[i - 1].after = self.0[i - 1].after.min(self.0[i].after);
        }
    }

    fn fit(&self, first: usize, last: usize, start: &mut f32, extent: &mut f32) {
        let end = *start + *extent;
        let left = self.0[first].fit(*start);
        let right = self.0[last].fit(end);
        if left < right && (left != *start || right != end) {
            *start = left;
            *extent = right - left;
        }
    }
}

pub(in crate::layout) fn align(ctx: &Ctx, table: &mut TableNode) {
    if !table.modelled || table.ruled {
        return;
    }
    let mut x = Axis::new(table.cols, ctx.page.width);
    let mut y = Axis::new(table.rows, ctx.page.height);
    for c in &table.cells {
        let (i, j) = (c.col as usize, c.row as usize);
        let (right, bottom) = (i + c.colspan as usize, j + c.rowspan as usize);
        if right >= x.0.len() || bottom >= y.0.len() || i >= right || j >= bottom {
            return;
        }
        let r = c.rect;
        let boxes = c.words.iter().map(|&id| ctx.word(id).bbox);
        x.include(
            i,
            right,
            r.x,
            r.right(),
            boxes.clone().map(|w| (w.x, w.right())),
        );
        y.include(j, bottom, r.y, r.bottom(), boxes.map(|w| (w.y, w.bottom())));
    }
    x.finish();
    y.finish();
    for c in &mut table.cells {
        let (i, j) = (c.col as usize, c.row as usize);
        let r = &mut c.rect;
        x.fit(i, i + c.colspan as usize, &mut r.x, &mut r.w);
        y.fit(j, j + c.rowspan as usize, &mut r.y, &mut r.h);
    }
    include_currency(ctx, table);
}

// A model may assign a currency prefix to the right amount but leave
// the entire glyph outside that cell. The axis pass keeps detached ink
// locked. Adjust only the two rectangles in this row, in existing space.
// No new word assignment and no inference of the sign or amount.
fn include_currency(ctx: &Ctx, table: &mut TableNode) {
    use crate::layout::Origin;
    if ctx.page.rules.len() > 2048 || table.cells.len() > 16384 {
        return;
    }
    let em = ctx.stats.body;
    if !em.is_finite() || em <= 0. {
        return;
    }
    for n in 1..table.cells.len() {
        let (left, right) = table.cells.split_at_mut(n);
        let prev = &mut left[n - 1];
        let cell = &mut right[0];
        let [s, d] = cell.words.as_slice() else {
            continue;
        };
        let prefix = ctx.word(*s);
        let price = ctx.word(*d);
        if cell.header
            || prev.header
            || cell.row != prev.row
            || cell.rowspan != 1
            || prev.rowspan != 1
            || cell.colspan != 1
            || prev.col.checked_add(prev.colspan) != Some(cell.col)
            || !matches!(prefix.text.trim(), "$" | "£" | "€" | "¥" | "₹")
            || !price.text.contains(char::is_numeric)
            || !super::numeric_field(&price.text)
        {
            continue;
        }
        if [prefix, price].iter().any(|w| {
            w.origin != Origin::Native
                || w.hidden
                || w.rotated
                || w.leftward
                || w.quarter_turns != 0
                || w.reread
                || w.excluded.is_some()
                || w.baseline <= 0.
                || !w.baseline.is_finite()
                || !w.bbox.finite()
                || w.bbox.area() <= 0.
        }) || (prefix.baseline - price.baseline).abs() > 0.35 * em
        {
            continue;
        }
        let glyph = prefix.bbox;
        let mut a = prev.rect;
        let mut b = cell.rect;
        if !a.finite()
            || !b.finite()
            || a.area() <= 0.
            || b.area() <= 0.
            || glyph.right() > b.x
            || glyph.x < b.x - 4. * em
            || glyph.x < a.x + 0.4 * em
            || glyph.y < b.y - 0.1 * em
            || glyph.bottom() > b.bottom() + 0.1 * em
            || !b.contains_center(&price.bbox)
            || glyph.right() > price.bbox.x
            || prev
                .words
                .iter()
                .any(|&i| ctx.word(i).bbox.right() > glyph.x)
        {
            continue;
        }
        if ctx.page.rules.iter().any(|bar| {
            bar.h > em
                && bar.h > bar.w
                && bar.right() >= glyph.x
                && bar.x <= b.x
                && bar.y < glyph.bottom()
                && bar.bottom() > glyph.y
        }) {
            continue;
        }
        let end = b.right();
        // Leave the pre-existing gap alone when it already clears the sign.
        a.w = a.w.min(glyph.x - a.x);
        b.x = glyph.x;
        b.w = end - b.x;
        prev.rect = a;
        cell.rect = b;
    }
}
