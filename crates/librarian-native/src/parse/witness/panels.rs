// Reuse Brunel's pixel grid on the existing page render. A band can veto
// a partial reading. It cannot mint a missing sign or supply any digits.
use super::*;
use std::collections::{HashMap, HashSet};

#[path = "../../ocr/ruled/grid.rs"]
mod ruled;

#[derive(Default)]
pub(super) struct Panels {
    // None means two bands cover the same glyph center.
    membership: HashMap<usize, Option<usize>>,
    numeric: Vec<Vec<usize>>,
}

impl Panels {
    pub(super) fn detect(image: &Raster, lines: &[Line], centers: &[Center]) -> Self {
        let mut result = Self::default();
        // Avoid a second pixel pass on pages with no repeated vertical rules.
        if lines
            .iter()
            .filter(|l| l.rules.iter().any(Option::is_some))
            .nth(1)
            .is_none()
        {
            return result;
        }
        let pixels = image
            .pixels
            .chunks_exact(image.stride)
            .flat_map(|r| r[..image.width].iter().copied())
            .collect();
        let Some(gray) =
            image::GrayImage::from_raw(image.width as u32, image.height as u32, pixels)
        else {
            return result;
        };
        let groups = ruled::locate(&gray);
        if groups.is_empty() {
            return result;
        }
        let numeric: HashSet<_> = lines
            .iter()
            .flat_map(|l| l.glyphs.iter().zip(&l.values))
            .filter(|(g, v)| g.digit.is_some() || sign(standard(g.raw)) || v.is_some_and(sign))
            .map(|(g, _)| g.index)
            .collect();
        for group in groups {
            for band in group {
                if band.ink.is_none() {
                    continue;
                }
                let [l, t, r, b] = band.rect;
                let area = Rect::from_edges(
                    l as f32 / image.sx,
                    t as f32 / image.sy,
                    r as f32 / image.sx,
                    b as f32 / image.sy,
                );
                let id = result.numeric.len();
                let mut values = Vec::new();
                for index in unclaimed(centers, area, &[]) {
                    result
                        .membership
                        .entry(index)
                        .and_modify(|m| *m = None)
                        .or_insert(Some(id));
                    if numeric.contains(&index) {
                        values.push(index);
                    }
                }
                result.numeric.push(values);
            }
        }
        result
    }

    pub(super) fn incomplete(&self, cell: &Evidence) -> bool {
        let Some(&first) = cell.indices.first() else {
            return false;
        };
        let Some(&Some(band)) = self.membership.get(&first) else {
            return false;
        };
        cell.indices
            .iter()
            .all(|i| self.membership.get(i) == Some(&Some(band)))
            && self.numeric[band].iter().any(|i| !cell.indices.contains(i))
    }
}
