//! Registration is the last operation. Line reconstruction, detector
//! ownership and the table graph all use the reader's working frame.
//! Only the editor view returns to the original PDF print.
use super::{Anchor, Document, INVALID, Page, PageInput, Rect, WordPosition, assignment, clip};
use crate::layout::Origin;

struct Turn {
    cx: f32,
    cy: f32,
    cos: f32,
    xy: f32,
    yx: f32,
}

impl Turn {
    fn from_page(p: &PageInput) -> Result<Option<Self>, &'static str> {
        let Some(s) = p.scan_frame else {
            return Ok(None);
        };
        if s.width_px == 0 || s.height_px == 0 || !s.deskew_degrees.is_finite() {
            return Err(INVALID);
        }
        if s.deskew_degrees == 0. {
            return Ok(None);
        }
        // The bitmap sampler maps each straightened pixel back onto the
        // input bitmap. The two pixel counts were rounded independently.
        let sx = s.width_px as f32 / p.width;
        let sy = s.height_px as f32 / p.height;
        let (sin, cos) = s.deskew_degrees.to_radians().sin_cos();
        let (xy, yx) = (-sin * sy / sx, sin * sx / sy);
        if !(xy.is_finite() && yx.is_finite() && cos.is_finite()) {
            return Err(INVALID);
        }
        Ok(Some(Self {
            cx: p.width / 2.,
            cy: p.height / 2.,
            cos,
            xy,
            yx,
        }))
    }

    fn hull(&self, b: Rect) -> Rect {
        let (x, y) = (b.cx() - self.cx, b.cy() - self.cy);
        let u = self.cx + x * self.cos + y * self.xy;
        let v = self.cy + x * self.yx + y * self.cos;
        let dx = (b.w * self.cos.abs() + b.h * self.xy.abs()) * 0.5;
        let dy = (b.w * self.yx.abs() + b.h * self.cos.abs()) * 0.5;
        Rect::from_edges(u - dx, v - dy, u + dx, v + dy)
    }
}

fn optical(origin: Origin) -> bool {
    matches!(origin, Origin::Ocr | Origin::OcrLayer)
}

pub(super) fn restore(p: &PageInput, doc: &Document, page: &mut Page) -> Result<(), &'static str> {
    let turn = Turn::from_page(p)?;
    if turn.is_none() && !p.words.iter().any(|w| w.scan_top.is_some()) {
        return Ok(());
    }
    let rotated = |b: Rect| turn.as_ref().map_or(b, |t| t.hull(b));
    for block in &mut page.blocks {
        let start = page.word_positions.len();
        let mut printed = None::<Rect>;
        let mut native = false;
        for &word in &block.words {
            let w = &p.words[word as usize];
            let b = if optical(w.origin) {
                let r = rotated(w.scan_bounds());
                let bbox = clip(r, p).ok_or(INVALID)?;
                if r != w.bbox {
                    page.word_positions.push(WordPosition { word, bbox });
                }
                bbox
            } else {
                native = true;
                clip(w.bbox, p).ok_or(INVALID)?
            };
            printed = Some(printed.map_or(b, |old| old.union(&b)));
        }
        let moved = page.word_positions.len() != start;
        let anchor = match block.anchor {
            Anchor::Region(i) => {
                if turn.is_none() && !moved {
                    continue;
                }
                let region = &p.regions.as_ref().ok_or(INVALID)?[i as usize];
                rotated(region.bbox)
            }
            Anchor::Element(i) => {
                if !moved {
                    continue;
                }
                let e = &doc.elements[i as usize];
                // A native overlay stays in PDF points. A mixed text
                // element has no common rotation so use its individual slots.
                if !native && optical(e.origin) {
                    rotated(e.bbox)
                } else if assignment::visual(block.kind) {
                    e.bbox
                } else {
                    printed.ok_or(INVALID)?
                }
            }
        };
        let original = clip(anchor, p).or(printed).ok_or(INVALID)?;
        block.word_bounds = printed;
        block.edit_bounds = printed.map_or(original, |r| r.union(&original));
        block.bbox = if assignment::visual(block.kind) {
            original
        } else {
            printed.unwrap_or(original)
        };
    }
    page.word_positions.sort_unstable_by_key(|v| v.word);
    Ok(())
}
