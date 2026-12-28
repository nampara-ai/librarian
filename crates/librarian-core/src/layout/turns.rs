//! Do layout in the dominant writing direction, then return all geometry
//! to the PDF viewer. Keep a borrowed page for the ordinary upright case.
use super::{PageInput, Rect};
use std::borrow::Cow;

/// Clockwise quarter turns from reading coordinates to the displayed PDF.
/// Short rotated stamps, sparse charts and text on oblique paths do not
/// establish the direction of a page.
pub(super) fn direction(p: &PageInput) -> u32 {
    if !p.words.iter().any(|w| w.quarter_turns != 0) {
        return 0;
    }
    let mut counts = [0usize; 4];
    let mut glyphs = [0usize; 4];
    let (mut downward, mut written) = (0usize, 0usize);
    let layer = p.has_hidden_ocr_layer();
    for w in &p.words {
        if !p.readable(w, layer) {
            continue;
        }
        let letters = w.text.chars().filter(|c| c.is_alphanumeric()).count();
        written += letters;
        if w.quarter_turns == 1 && w.text.chars().any(ideographic) {
            downward += letters;
        }
        let i = match w.quarter_turns {
            1..=3 => w.quarter_turns as usize,
            _ => 0,
        };
        counts[i] += 1;
        glyphs[i] += w
            .text
            .chars()
            .filter(|c| c.is_alphanumeric())
            .count()
            .min(32);
    }
    let n = counts.iter().sum::<usize>();
    let total = glyphs.iter().sum::<usize>();
    if downward * 2 > written {
        return 1;
    }
    (1..=3)
        .find(|&i| {
            counts[i] >= 5
                && counts[i] * 4 >= 3 * n
                && glyphs[i] >= 24
                && glyphs[i] * 4 >= 3 * total
        })
        .unwrap_or(0) as u32
}

fn ideographic(c: char) -> bool {
    matches!(u32::from(c), 0x3040..=0x30FF | 0x3400..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF)
}

/// Both dimensions belong to the source of this transformation.
fn rotate(r: Rect, w: f32, h: f32, q: u32) -> Rect {
    match q {
        1 => Rect::new(h - r.bottom(), r.x, r.h, r.w),
        2 => Rect::new(w - r.right(), h - r.bottom(), r.w, r.h),
        3 => Rect::new(r.y, w - r.right(), r.h, r.w),
        _ => r,
    }
}

pub(super) fn reading(p: &PageInput, turn: u32) -> Cow<'_, PageInput> {
    if turn == 0 {
        return Cow::Borrowed(p);
    }
    let unrotate = |r: Rect| rotate(r, p.width, p.height, 4 - turn);
    let mut view = p.clone();
    if turn % 2 == 1 {
        (view.width, view.height) = (p.height, p.width);
    }
    // This page is internal. Only original pages get a viewer transform.
    view.pdf_to_view = None;
    for word in &mut view.words {
        word.bbox = unrotate(word.bbox);
        word.baseline = 0.;
        if !(word.rotated && word.quarter_turns == 0) {
            word.quarter_turns = (word.quarter_turns + 4 - turn) % 4;
            word.rotated = word.quarter_turns != 0;
        }
    }
    for rect in view
        .rules
        .iter_mut()
        .chain(&mut view.fills)
        .chain(&mut view.images)
        .chain(&mut view.drawings)
    {
        *rect = unrotate(*rect);
    }
    for region in &mut view.raster_regions {
        region.bbox = unrotate(region.bbox);
    }
    for link in &mut view.links {
        link.rect = unrotate(link.rect);
    }
    Cow::Owned(view)
}

pub(super) fn display(r: Rect, reading: &PageInput, turn: u32) -> Rect {
    rotate(r, reading.width, reading.height, turn)
}
