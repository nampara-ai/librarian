//! Distinguish panel titles and credits from the dominant display title.
use super::{Block, Layer};
use crate::layout::{Evidence, PageInput, Rect, Role};

fn eligible(b: &Block) -> bool {
    let e = &b.element;
    b.layer == Layer::Content
        && b.visible()
        && !b.edited
        && e.evidence == Evidence::Layout
        && e.role == Role::Heading
        && e.font_size > 0.
        && e.font_size.is_finite()
}

// A bare web address (sometimes with a single QR border artifact) or a
// short copyright / licence credit followed by a year lacks heading text.
fn label(s: &str) -> bool {
    let mut words = s.split_whitespace();
    let Some(a) = words.next() else { return false };
    let b = words.next();
    if words.next().is_some() {
        return false;
    }
    if let Some(year) = b {
        let first = a.trim_end_matches(',');
        if (first == "©"
            || first
                .strip_prefix("CC")
                .is_some_and(|v| v.len() <= 1 && v.bytes().all(|x| x.is_ascii_digit())))
            && year.len() == 4
            && year.bytes().all(|x| x.is_ascii_digit())
        {
            return true;
        }
    }
    let host = match b {
        None => a,
        Some(t) if a.chars().count() == 1 => t,
        _ => return false,
    };
    let host = host
        .strip_prefix("https://")
        .or_else(|| host.strip_prefix("http://"))
        .unwrap_or(host);
    let parts: Vec<_> = host.split('/').next().unwrap_or("").split('.').collect();
    parts.len() >= 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|x| x.is_ascii_alphanumeric() || x == b'-'))
        && parts
            .last()
            .is_some_and(|t| t.len() >= 2 && t.bytes().all(|x| x.is_ascii_alphabetic()))
}

fn aligned_above(kicker: Rect, title: Rect, title_size: f32, page_width: f32) -> bool {
    let gap = title.y - kicker.bottom();
    if !(0.0..=title_size * 2.0).contains(&gap) || kicker.w >= title.w * 0.92 {
        return false;
    }
    let left_aligned = (kicker.x - title.x).abs() <= title_size * 1.5;
    let centered = (kicker.cx() - title.cx()).abs() <= page_width * 0.08;
    left_aligned || centered
}

pub(super) fn refine(page: &PageInput, blocks: &mut [Block]) {
    if page.words.len() > 600
        || (page.width <= page.height
            && page.images.len() < 2
            && page.drawings.len() < 16
            && page.fills.len() < 4)
    {
        return;
    }
    let Some((idx, title)) = blocks
        .iter()
        .enumerate()
        .filter(|(_, b)| eligible(b))
        .max_by(|a, b| a.1.element.font_size.total_cmp(&b.1.element.font_size))
    else {
        return;
    };
    let size = title.element.font_size;
    let area = title.element.bbox;
    for b in blocks.iter_mut().filter(|b| eligible(b)) {
        if b.element.font_size < size * 0.6 && label(&b.element.text) {
            b.element.role = Role::Paragraph;
            b.element.level = None;
        }
    }
    // Only infer subheadings for a row or sequence of smaller panels under
    // one clear display title. Leave independently titled columns alone.
    if area.y > page.height * 0.20
        || blocks
            .iter()
            .enumerate()
            .any(|(i, b)| i != idx && eligible(b) && b.element.font_size >= size * 0.8)
    {
        return;
    }
    let panel = |b: &Block| {
        eligible(b)
            && b.element.level == Some(1)
            && b.element.bbox.y >= area.bottom()
            && b.element.font_size <= size * 0.72
    };
    if blocks.iter().filter(|b| panel(b)).count() < 3 {
        return;
    }
    for b in blocks.iter_mut().filter(|b| panel(b)) {
        b.element.level = Some(2);
    }
    if let Some(k) = blocks[..idx]
        .iter_mut()
        .rev()
        .find(|b| b.visible() && b.element.role != Role::Picture)
        && eligible(k)
        && !k.element.bold
        && k.element.font_size < size * 0.75
        && aligned_above(k.element.bbox, area, size, page.width)
    {
        k.element.role = Role::Paragraph;
        k.element.level = None;
    }
}
