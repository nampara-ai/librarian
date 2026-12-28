//! A PDF producer can batch an entire run of filled rules into a single
//! paint operation. Accept a batch only when every subpath is a thin,
//! axis-aligned rectangle or a tiny joint. Keep the original paint bounds
//! for the independent overpaint check.
use super::Rect;

type Point = (f32, f32);

pub(super) fn rule(r: Rect) -> Option<Rect> {
    if r.h <= 1.5 && r.w >= 4.0 {
        Some(Rect::new(r.x, r.cy(), r.w, 0.0))
    } else if r.w <= 1.5 && r.h >= 4.0 {
        Some(Rect::new(r.cx(), r.y, 0.0, r.h))
    } else {
        None
    }
}

#[derive(Default)]
pub(super) struct Batch {
    points: [Point; 4],
    count: usize,
    boxes: Vec<(Rect, bool)>,
}

impl Batch {
    pub(super) fn push(&mut self, point: Point, start: bool, close: bool) -> Option<()> {
        if start && self.count > 0 {
            self.finish()?;
        }
        if !point.0.is_finite() || !point.1.is_finite() || start != (self.count == 0) {
            return None;
        }
        if self.count == 4 && point == self.points[0] {
            return self.finish();
        }
        *self.points.get_mut(self.count)? = point;
        self.count += 1;
        if close {
            self.finish()?;
        }
        Some(())
    }

    fn finish(&mut self) -> Option<()> {
        if self.count != 4 {
            return None;
        }
        self.count = 0;
        let [a, b, c, d] = self.points;
        // Transformed axis-aligned edges share exact input coordinates.
        let horizontal = a.1 == b.1 && b.0 == c.0 && c.1 == d.1 && d.0 == a.0;
        let vertical = a.0 == b.0 && b.1 == c.1 && c.0 == d.0 && d.1 == a.1;
        let (w, h) = ((a.0 - c.0).abs(), (a.1 - c.1).abs());
        if !(horizontal || vertical) || w == 0.0 || h == 0.0 || w.min(h) > 1.5 {
            return None;
        }
        let r = Rect::new(a.0.min(c.0), a.1.min(c.1), w, h);
        if !r.finite() || (rule(r).is_none() && w.max(h) > 1.5) {
            return None;
        }
        let clockwise = horizontal ^ (a.0 < c.0) ^ (a.1 < c.1);
        self.boxes.push((r, clockwise));
        Some(())
    }

    pub(super) fn append(mut self, winding: bool, out: &mut Vec<Rect>) -> Option<()> {
        if self.count > 0 {
            self.finish()?;
        }
        // SEGMENT_BUDGET limits this to 100 rectangles. Overlap can
        // subtract ink under even-odd fill or opposite winding.
        if self.boxes.len() < 2 || self.boxes.len() + out.len() > 4000 {
            return None;
        }
        let mut count = 0;
        for (i, &(a, direction)) in self.boxes.iter().enumerate() {
            if self.boxes[..i].iter().any(|&(b, other)| {
                (!winding || direction != other)
                    && a.x < b.right()
                    && b.x < a.right()
                    && a.y < b.bottom()
                    && b.y < a.bottom()
            }) {
                return None;
            }
            count += usize::from(rule(a).is_some());
        }
        if count < 2 {
            return None;
        }
        out.extend(self.boxes.into_iter().filter_map(|(r, _)| rule(r)));
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add(batch: &mut Batch, a: Point, c: Point, reverse: bool) {
        let (b, d) = ((c.0, a.1), (a.0, c.1));
        let points = if reverse { [a, d, c, b] } else { [a, b, c, d] };
        for (i, point) in points.into_iter().enumerate() {
            batch.push(point, i == 0, i == 3).unwrap();
        }
    }

    #[test]
    fn contours_preserve_paint_semantics_and_commit_atomically() {
        for (winding, reverse, valid) in [
            (true, false, true),
            (true, true, false),
            (false, false, false),
        ] {
            let mut b = Batch::default();
            add(&mut b, (0., 0.), (1., 10.), false);
            add(&mut b, (0., 4.), (10., 5.), reverse);
            let mut out = Vec::new();
            assert_eq!(b.append(winding, &mut out).is_some(), valid);
            assert_eq!(out.len(), if valid { 2 } else { 0 });
        }
        let mut b = Batch::default();
        add(&mut b, (0., 0.), (1., 10.), true);
        add(&mut b, (5., 0.), (6., 10.), false);
        add(&mut b, (9., 0.), (10., 1.), false);
        let mut out = Vec::new();
        b.append(false, &mut out).unwrap();
        assert_eq!(
            out,
            [Rect::new(0.5, 0., 0., 10.), Rect::new(5.5, 0., 0., 10.)]
        );
    }

    #[test]
    fn incomplete_slant_and_broad_artwork_fail_closed() {
        for p in [(0.1, 7.), (0., 9.), (0., 7.)] {
            let mut b = Batch::default();
            b.push((0., 0.), true, false).unwrap();
            b.push((8., 0.), false, false).unwrap();
            b.push((8., 7.), false, false).unwrap();
            assert!(b.push(p, false, true).is_none());
        }
        let mut b = Batch::default();
        b.push((0., 0.), true, false).unwrap();
        assert!(b.push((1., 0.), false, true).is_none());
    }
}
