// Reuse Brunel's pixel grid on the existing page render. A band can veto
// a partial reading. It cannot mint a missing sign or supply any digits.
use super::*;
use std::collections::HashMap;

#[path = "../../ocr/ruled/grid.rs"]
mod ruled;

// Pixel bands can span several unruled columns within a printed frame.
type BandId = (usize, usize, usize);

#[derive(Default)]
pub(super) struct Panels {
    // None means two bands cover the same glyph center.
    membership: HashMap<usize, Option<BandId>>,
    numeric: HashMap<BandId, Vec<(usize, f32)>>,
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
        let mut numeric = HashMap::new();
        for line in lines {
            for (g, v) in line.glyphs.iter().zip(&line.values) {
                if g.digit.is_some() || sign(standard(g.raw)) || v.is_some_and(sign) {
                    numeric.insert(g.index, g.bbox.cx());
                }
            }
            // A label and numeric columns can share one outer frame.
            // A hyphen between words in the label cannot complete a
            // number on the far side of either word.
            let letter = |g: &Glyph| g.digit.is_none() && g.raw.is_alphabetic();
            for run in line.glyphs.windows(5) {
                let [a, b, m, c, d] = run else { continue };
                if m.raw == '-'
                    && [a, b, c, d].into_iter().all(letter)
                    && a.adjacent(b)
                    && c.adjacent(d)
                    && (b.bbox.right() - m.bbox.x).abs() < m.em
                    && (c.bbox.x - m.bbox.right()).abs() < m.em
                {
                    numeric.remove(&m.index);
                }
            }
        }
        for (table, group) in groups.into_iter().enumerate() {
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
                let id = (table, band.row, band.col);
                let mut values = Vec::new();
                for index in unclaimed(centers, area, &[]) {
                    result
                        .membership
                        .entry(index)
                        .and_modify(|m| *m = None)
                        .or_insert(Some(id));
                    if let Some(&x) = numeric.get(&index) {
                        values.push((index, x));
                    }
                }
                result.numeric.insert(id, values);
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
            && self.numeric[&band].iter().any(|&(i, x)| {
                // A recurring gutter has supporting baselines on both
                // sides. A single accidental gap supplies no such evidence.
                !(cell.indices.contains(&i)
                    || cell.left.method == "gutter" && x < cell.left.x
                    || cell.right.method == "gutter" && x >= cell.right.x)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_frame_may_enclose_a_second_column_or_a_split_amount() {
        let id = (0, 0, 0);
        let mut bands = Panels {
            membership: HashMap::from([(1, Some(id)), (2, Some(id))]),
            numeric: HashMap::from([(id, vec![(1, 10.), (2, 50.)])]),
        };
        let edge = Edge {
            x: 30.,
            method: "gap",
            support: 1,
        };
        let mut cell = Evidence {
            bounds: Rect::from_edges(0., 0., 30., 10.),
            indices: vec![1],
            sign_indices: vec![],
            ownership: "unsigned",
            left: edge,
            right: edge,
            top: edge,
            bottom: edge,
        };
        assert!(bands.incomplete(&cell));
        cell.right = Edge {
            method: "gutter",
            support: 2,
            ..edge
        };
        assert!(!bands.incomplete(&cell));
        bands.numeric.get_mut(&id).unwrap().push((3, 20.));
        assert!(bands.incomplete(&cell));
    }
}
