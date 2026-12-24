//! Some scanned posters have a two-line title and paired column headings.
//! The artwork and first lines of prose can occupy the same detected region.
use super::{Block, Layer, from_words};
use crate::layout::{Evidence, Origin, PageInput, Rect, Role};
use std::collections::HashSet;

// Never reorder a scan by sorting words globally. Require consecutive
// source rows, directly followed by a gap to the body of the same column.
fn panel(page: &PageInput, ids: &[u32]) -> Option<([f32; 2], usize)> {
    let bbox = |id: u32| page.words[id as usize].bbox;
    let mut rest = ids;
    let mut baselines = [0.; 2];
    let mut last = Rect::default();
    for (i, baseline) in baselines.iter_mut().enumerate() {
        let first = bbox(*rest.first()?);
        if i > 0 && !(0.8 * last.h..2.6 * last.h).contains(&(first.cy() - last.cy())) {
            return None;
        }
        let len = rest
            .iter()
            .take_while(|&&id| (bbox(id).cy() - first.cy()).abs() <= first.h * 0.4)
            .count();
        let row = &rest[..len];
        let letters = row
            .iter()
            .flat_map(|&j| page.words[j as usize].text.chars());
        if !letters.clone().any(char::is_uppercase)
            || letters.clone().any(char::is_lowercase)
            || row.windows(2).any(|p| bbox(p[0]).x >= bbox(p[1]).x)
        {
            return None;
        }
        last = row.iter().map(|&j| bbox(j)).reduce(|a, b| a.union(&b))?;
        *baseline = last.cy();
        rest = &rest[len..];
    }
    let gap = bbox(*rest.first()?).y - last.bottom();
    if gap < (3. * last.h).max(page.height * 0.04)
        || !rest
            .iter()
            .any(|&j| page.words[j as usize].text.contains(char::is_lowercase))
        || rest.iter().any(|&j| bbox(j).y < last.bottom())
    {
        return None;
    }
    Some((baselines, ids.len() - rest.len()))
}

pub(super) fn refine(page: &PageInput, blocks: &mut Vec<Block>, start: usize) {
    if page.width <= 0.
        || page.height <= page.width
        || !page.links.is_empty()
        || page.words.len() > 1200
    {
        return;
    }
    let mut active = (start..blocks.len())
        .filter(|&i| blocks[i].visible() && !blocks[i].element.words.is_empty());
    let (Some(a), Some(b)) = (active.next(), active.next()) else {
        return;
    };
    let first = &blocks[a].element;
    let next = &blocks[b].element;
    let display = |e: &crate::layout::Element| {
        e.bbox.w > page.width * 0.75
            && (e.bbox.cx() - page.width * 0.5).abs() < 0.08 * page.width
            && e.bbox.h < 1.6 * e.font_size
            && e.text.contains(char::is_uppercase)
            && !e.text.contains(char::is_lowercase)
    };
    if first.role != Role::Heading
        || first.level != Some(1)
        || next.role != Role::Paragraph
        || !display(first)
        || !display(next)
        || first.words.len() < 3
        || next.words.len() > 2
        || first.bbox.y > page.height * 0.2
        || next.bbox.bottom() > page.height * 0.35
        || next.font_size < first.font_size * 1.8
        || !(0.0..next.font_size * 1.5).contains(&(next.bbox.y - first.bbox.bottom()))
    {
        return;
    }
    let mut panels = active.filter(|&i| blocks[i].element.role == Role::Picture);
    let (Some(l), Some(r), None) = (panels.next(), panels.next(), panels.next()) else {
        return;
    };
    let mut seen = HashSet::new();
    for i in [a, b, l, r] {
        let block = &blocks[i];
        let e = &block.element;
        if block.layer != Layer::Content
            || block.edited
            || block.caption_id.is_some()
            || block.marker.is_some()
            || e.evidence != Evidence::Layout
            || e.origin != Origin::Ocr
            || e.continues
            || !e.spans.is_empty()
            || e.image_asset.is_some()
            || e.words.iter().any(|&id| {
                !seen.insert(id)
                    || page.words.get(id as usize).is_none_or(|w| {
                        w.origin != Origin::Ocr
                            || w.rotated
                            || w.hidden
                            || w.excluded.is_some()
                            || !w.bbox.finite()
                            || w.bbox.area() <= 0.
                    })
            })
            || e.words
                .iter()
                .flat_map(|&j| page.words[j as usize].text.split_whitespace())
                .collect::<String>()
                != e.text.split_whitespace().collect::<String>()
        {
            return;
        }
    }
    let (left, right) = (&blocks[l].element, &blocks[r].element);
    if left.bbox.y.min(right.bbox.y) <= next.bbox.bottom()
        || left.bbox.right() > right.bbox.x - page.width * 0.02
    {
        return;
    }
    let (Some((ys, left_cut)), Some((other, right_cut))) =
        (panel(page, &left.words), panel(page, &right.words))
    else {
        return;
    };
    if ys
        .into_iter()
        .zip(other)
        .any(|(y, v)| (y - v).abs() > 0.6 * left.font_size.min(right.font_size))
    {
        return;
    }

    let mut title = from_words(
        page,
        format!("{}-joined", first.id),
        Role::Heading,
        [first.words.as_slice(), next.words.as_slice()].concat(),
    );
    title.level = Some(1);
    title.font_size = next.font_size;
    // Keep the unchanged raster rectangle, with its OCR represented once as
    // editable text. Inserting backwards preserves the intervening paragraphs.
    for (i, cut) in [(r, right_cut), (l, left_cut)] {
        let e = &blocks[i].element;
        let (heading, body) = e.words.split_at(cut);
        let mut h = from_words(
            page,
            format!("{}-heading", e.id),
            Role::Heading,
            heading.to_vec(),
        );
        h.level = Some(2);
        let p = from_words(
            page,
            format!("{}-body", e.id),
            Role::Paragraph,
            body.to_vec(),
        );
        let mut art = e.clone();
        art.id.push_str("-art");
        art.words.clear();
        art.text.clear();
        blocks[i].layer = Layer::Evidence;
        blocks.splice(i..i, [h, art, p].map(|e| Block::new(e, Layer::Content)));
    }
    blocks[a].layer = Layer::Evidence;
    blocks[b].layer = Layer::Evidence;
    blocks.insert(a, Block::new(title, Layer::Content));
}
