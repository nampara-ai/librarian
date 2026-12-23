//! Keep form appearances in the edition without assigning words to widgets.
use super::{Block, Layer, piece};
use crate::layout::{PageInput, Rect, Role};

pub(super) fn project(page: &PageInput, blocks: &mut Vec<Block>, start: usize) {
    let Some(overlays) = &page.overlays else {
        return;
    };
    let bounds = Rect::new(0., 0., page.width, page.height);
    let Some(fields) = overlays
        .items
        .iter()
        .filter(|item| !item.hidden && item.kind.is_field())
        .filter_map(|item| item.bbox)
        .filter(|r| r.finite() && bounds.intersection_area(r) > 0.)
        .reduce(|a, b| a.union(&b))
    else {
        return;
    };

    let id = format!("p{}-fields", page.number);
    let view = format!("p{}-view", page.number);
    if blocks[start..].iter().any(|b| {
        b.element.id == id
            || b.element.id == view
            || (b.visible()
                && b.element.role == Role::Picture
                && b.crop.is_some_and(|r| {
                    r.intersection_area(&bounds) >= 0.72 * bounds.area()
                        && r.contains_point(fields.x, fields.y)
                        && r.contains_point(fields.right(), fields.bottom())
                }))
    }) {
        return;
    }

    // Keep some context even on scans without words. Search farther to either
    // side for inline text, but never let a hit extend the search into prose.
    let dx = (page.width * 0.1).min(72.);
    let dy = (page.height * 0.03).min(24.);
    let context = Rect::from_edges(
        fields.x - dx,
        fields.y - dy,
        fields.right() + dx,
        fields.bottom() + dy,
    );
    let band = Rect::from_edges(
        fields.x - 3. * dx,
        context.y,
        fields.right() + 3. * dx,
        context.bottom(),
    );
    let vertical = Rect::from_edges(
        context.x,
        fields.y - 3. * dx,
        context.right(),
        fields.bottom() + 3. * dx,
    );
    let area = page
        .words
        .iter()
        .filter(|word| {
            let lane = if word.quarter_turns % 2 == 0 {
                band
            } else {
                vertical
            };
            word.bbox.finite() && lane.intersection_area(&word.bbox) > 0.
        })
        .map(|w| w.bbox)
        .fold(context, |a, b| a.union(&b))
        .grow(3.);
    let crop = Rect::from_edges(
        area.x.max(0.),
        area.y.max(0.),
        area.right().min(page.width),
        area.bottom().min(page.height),
    );
    let picture = piece(
        id,
        page.number,
        Role::Picture,
        crop,
        format!("Form fields as shown on source page {}", page.number),
    );
    blocks.push(Block::new(picture, Layer::Content));
}
