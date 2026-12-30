use pdfium_render::prelude::*;

const EDGE: f32 = 0.5;

#[derive(Clone, Copy)]
struct Extent {
    left: f32,
    low: f32,
    right: f32,
    high: f32,
}

impl Extent {
    fn of(points: impl Iterator<Item = (f32, f32)>) -> Option<Self> {
        let mut extent = Self {
            left: f32::MAX,
            low: f32::MAX,
            right: f32::MIN,
            high: f32::MIN,
        };
        for (x, y) in points {
            if !x.is_finite() || !y.is_finite() {
                return None;
            }
            extent.left = extent.left.min(x);
            extent.low = extent.low.min(y);
            extent.right = extent.right.max(x);
            extent.high = extent.high.max(y);
        }
        (extent.right - extent.left > EDGE && extent.high - extent.low > EDGE).then_some(extent)
    }

    fn excludes(&self, drawn: &Self) -> bool {
        drawn.right < self.left - EDGE
            || drawn.left > self.right + EDGE
            || drawn.high < self.low - EDGE
            || drawn.low > self.high + EDGE
    }

    // A single PDF text operator can draw an entire line through the
    // edge of a cell. Use untransformed PDF coordinates on both sides.
    // Ignore degenerate or misplaced glyph boxes, and tolerate rounding
    // and overhang at the boundaries just as for the enclosing operator.
    fn past_side(&self, drawn: &Self, glyph: PdfRect) -> bool {
        let (l, b, r, t) = (
            glyph.left().value,
            glyph.bottom().value,
            glyph.right().value,
            glyph.top().value,
        );
        self.low <= drawn.low
            && self.high >= drawn.high
            && self.left < drawn.right
            && self.right > drawn.left
            && l < r
            && b < t
            && drawn.left - EDGE <= l
            && r <= drawn.right + EDGE
            && drawn.low - EDGE <= b
            && t <= drawn.high + EDGE
            && (r < self.left - EDGE || l > self.right + EDGE)
    }
}

pub(super) fn corners(object: &PdfPageObject<'_>) -> Option<[(f32, f32); 4]> {
    let paths = object.get_clip_path()?;
    if paths.len() != 1 {
        return None;
    }
    let path = paths.get(0).ok()?;
    if path.len() != 5 {
        return None;
    }
    let mut vertices = [(0., 0.); 5];
    for (i, point) in vertices.iter_mut().enumerate() {
        let segment = path.get(i.try_into().ok()?).ok()?;
        match (i, segment.segment_type()) {
            (0, PdfPathSegmentType::MoveTo) | (1.., PdfPathSegmentType::LineTo) => {}
            _ => return None,
        }
        let (x, y) = segment.point();
        *point = (x.value, y.value);
        // The binding also returns the origin on a failed point read.
        if !x.value.is_finite() || !y.value.is_finite() || *point == (0., 0.) {
            return None;
        }
    }
    let [a, b, c, d, end] = vertices;
    if a != end {
        return None;
    }
    Some([a, b, c, d])
}

pub fn away(character: &PdfPageTextChar<'_>, glyph: PdfRect) -> bool {
    let Ok(text) = character.text_object() else {
        return false;
    };
    let object = PdfPageObject::Text(text);
    let Some(paths) = object.get_clip_path().filter(|paths| !paths.is_empty()) else {
        return false;
    };
    let Ok(bounds) = object.bounds().map(|quad| quad.to_rect()) else {
        return false;
    };
    let drawn = Extent {
        left: bounds.left().value,
        low: bounds.bottom().value,
        right: bounds.right().value,
        high: bounds.top().value,
    };
    if ![drawn.left, drawn.right, drawn.low, drawn.high]
        .iter()
        .all(|x| x.is_finite())
        || drawn.left >= drawn.right
        || drawn.low >= drawn.high
    {
        return false;
    }
    let mut candidate = false;
    if paths.iter().any(|path| {
        let points = path.iter().map(|at| (at.x().value, at.y().value));
        Extent::of(points).is_some_and(|area| {
            candidate |= area.past_side(&drawn, glyph);
            area.excludes(&drawn)
        })
    }) {
        return true;
    }
    if !candidate {
        return false;
    }
    // Text inside a transformed Form can have local operator coordinates
    // and page-space character boxes. Require matching, finite transforms
    // before judging a single character against a shared clip.
    let (Ok(a), Ok(b)) = (character.matrix(), object.matrix()) else {
        return false;
    };
    let left = [a.a(), a.b(), a.c(), a.d(), a.e(), a.f()];
    left.iter().all(|x| x.is_finite())
        && left == [b.a(), b.b(), b.c(), b.d(), b.e(), b.f()]
        && (a.a() * a.d() - a.b() * a.c()).abs() > f32::EPSILON
        && corners(&object).is_some()
}

#[cfg(test)]
mod tests {
    use super::Extent;

    #[test]
    fn text_is_hidden_only_by_a_real_area_that_it_lies_outside() {
        let area = |points: &[(f32, f32)]| Extent::of(points.iter().copied());
        let text = area(&[(72.0, 566.0), (403.0, 576.0)]).unwrap();
        for unusable in [
            &[(f32::NAN, f32::NAN); 5][..],
            &[(0.0, 0.0); 5],
            &[(0.0, 0.0), (612.0, 0.0)],
            &[],
        ] {
            assert!(area(unusable).is_none());
        }
        let clip = |low, high| area(&[(0.0, low), (612.0, high)]).unwrap();
        assert!(!clip(0.0, 792.0).excludes(&text));
        assert!(!clip(0.0, 566.0).excludes(&text));
        assert!(clip(0.0, 560.0).excludes(&text));
    }
}
