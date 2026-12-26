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
}

pub fn away(character: &PdfPageTextChar<'_>) -> bool {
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
    paths.iter().any(|path| {
        let points = path.iter().map(|at| (at.x().value, at.y().value));
        Extent::of(points).is_some_and(|area| area.excludes(&drawn))
    })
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
