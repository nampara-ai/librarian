//! Closed, unambiguous color swatches in displayed page coordinates.
//! This supplements the page art. It never participates in cover exclusion.
use super::{PdfColor, Rect};
use librarian_core::layout::ColorBox;
use std::collections::BTreeMap;

const LIMIT: usize = 512;

#[derive(Default)]
pub(super) struct Paint {
    squares: Vec<ColorBox>,
    full: bool,
}

#[derive(Default)]
pub(super) struct Path {
    vertices: [(f32, f32); 5],
    count: usize,
    complete: Vec<Rect>,
    invalid: bool,
}

impl Path {
    pub(super) fn push(&mut self, p: (f32, f32), start: bool, close: bool) {
        if self.invalid {
            return;
        }
        if !p.0.is_finite()
            || !p.1.is_finite()
            || start != (self.count == 0)
            || close != (self.count == 4)
        {
            self.invalid = true;
            return;
        }
        self.vertices[self.count] = p;
        self.count += 1;
        if !close {
            return;
        }
        self.count = 0;
        let [a, b, c, d, end] = self.vertices;
        let horizontal =
            |a: (f32, f32), b: (f32, f32)| (a.1 - b.1).abs() <= 0.05 && (a.0 - b.0).abs() >= 1.;
        let vertical = |a: (f32, f32), b: (f32, f32)| horizontal((a.1, a.0), (b.1, b.0));
        if a != end
            || !(horizontal(a, b) && vertical(b, c) && horizontal(c, d) && vertical(d, a)
                || vertical(a, b) && horizontal(b, c) && vertical(c, d) && horizontal(d, a))
        {
            self.invalid = true;
            return;
        }
        self.complete.push(Rect::new(
            a.0.min(c.0),
            a.1.min(c.1),
            (a.0 - c.0).abs(),
            (a.1 - c.1).abs(),
        ));
    }
}

impl Paint {
    pub(super) fn accept(&mut self, path: Path, outer: Rect, color: &PdfColor) {
        if self.full || path.invalid || path.count != 0 || color.alpha() != 255 {
            return;
        }
        let rgb = [color.red(), color.green(), color.blue()];
        if rgb.iter().max().unwrap() - rgb.iter().min().unwrap() < 22 {
            return;
        }
        let Some(span) = path.complete.iter().copied().reduce(|a, b| a.union(&b)) else {
            return;
        };
        if !span.finite()
            || !outer.finite()
            || [
                span.x - outer.x,
                span.y - outer.y,
                span.right() - outer.right(),
                span.bottom() - outer.bottom(),
            ]
            .iter()
            .any(|d| d.abs() > 0.25)
        {
            return;
        }
        // A partial page can lose a competing key or a bar. Drop the evidence as a unit.
        if self.squares.len() + path.complete.len() > LIMIT {
            self.full = true;
            self.squares.clear();
            return;
        }
        self.squares
            .extend(path.complete.into_iter().map(|bbox| ColorBox { bbox, rgb }));
    }

    pub(super) fn finish(self) -> Vec<ColorBox> {
        let mut keys = BTreeMap::<_, (usize, bool)>::new();
        for a in &self.squares {
            let (count, key) = keys.entry(a.rgb).or_default();
            *count += 1;
            *key |= a.swatch();
        }
        if keys.values().filter(|(n, k)| *n >= 3 && *k).count() >= 2 {
            self.squares
        } else {
            Vec::new()
        }
    }
}
