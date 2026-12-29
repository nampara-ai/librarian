//! Original word boxes constrain the Reading crop. Moving the picture or
//! caption in the editor changes neither its source nor the cut line.
use super::surface::Content;
use librarian_core::{
    layout::{PageInput, Rect, Role},
    studio::Block,
};
use std::collections::HashMap;

pub(super) struct Captions<'a>(HashMap<&'a str, &'a Block>);

impl<'a> Captions<'a> {
    pub fn new(blocks: &'a [Block]) -> Self {
        let mut uses = HashMap::<&str, usize>::new();
        for id in blocks
            .iter()
            .filter(|b| b.visible())
            .filter_map(|b| b.caption_id.as_deref())
        {
            *uses.entry(id).or_default() += 1;
        }
        Self(
            blocks
                .iter()
                .filter(|b| {
                    b.visible()
                        && b.element.role == Role::Caption
                        && uses.get(b.element.id.as_str()) == Some(&1)
                })
                .map(|b| (b.element.id.as_str(), b))
                .collect(),
        )
    }

    pub fn content(&self, picture: &Block, page: &PageInput, crop: Rect) -> Option<Content> {
        let caption = &self.0.get(picture.caption_id.as_deref()?)?.element;
        if caption.page != picture.element.page || !crop.finite() || crop.w <= 0. || crop.h <= 0. {
            return None;
        }
        let coords = |r: Rect| {
            [
                (r.x - crop.x) / crop.w,
                (r.y - crop.y) / crop.h,
                (r.right() - crop.x) / crop.w,
                (r.bottom() - crop.y) / crop.h,
            ]
        };
        let mut labels = None::<Rect>;
        for &i in &picture.element.words {
            let r = page.words.get(i as usize)?.bbox;
            if !r.finite() {
                return None;
            }
            labels = Some(labels.map_or(r, |prev| prev.union(&r)));
        }
        let mut first_line = Vec::new();
        if let Some(&i) = caption.words.first() {
            let top = page.words.get(i as usize)?.bbox;
            if top.finite()
                && top.h > 0.
                && top.y >= crop.bottom()
                && top.y - crop.bottom() < top.h * 0.5
            {
                for &word in caption.words.iter().take(64) {
                    let w = page.words.get(word as usize)?;
                    if w.excluded.is_some() || !w.bbox.finite() || w.bbox.w <= 0. || w.bbox.h <= 0.
                    {
                        break;
                    }
                    if w.bbox.overlap_y(&top) < top.h * 0.5 {
                        break;
                    }
                    first_line.push(coords(w.bbox));
                }
            }
        }
        let scan = page
            .images
            .iter()
            .any(|image| image.intersection_area(&crop) >= crop.area() * 0.95);
        Some(Content {
            physical_edges: [
                scan && crop.x <= 0.01,
                scan && crop.right() >= page.width - 0.01,
            ],
            labels: labels.map(coords),
            first_line,
            below: None,
        })
    }
}
