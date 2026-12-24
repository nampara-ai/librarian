//! Demote chart labels mistaken for headings. Require a regular value axis,
//! a band of small category labels and larger display type above the plot.
use super::{Block, Layer};
use crate::layout::{Evidence, PageInput, Rect, Role, Word};

fn value(word: &Word) -> Option<f32> {
    if !word.text.as_bytes().iter().any(u8::is_ascii_digit) {
        return None;
    }
    let s = word.text.trim().replace('−', "-").replace(',', "");
    let s = s.trim_matches(|c: char| "$€£+%kKMBx×".contains(c));
    s.parse::<f32>().ok().filter(|v| v.is_finite())
}

/// Right-aligned, evenly spaced values that fall by a constant step down the
/// page. Numbered lists rise instead. Returns bounds and type size.
pub(super) fn value_axes(words: &[&Word], horizontal: bool) -> Vec<(Rect, f32)> {
    // Transpose horizontal ticks, which increase from left to right.
    let transpose = |r: Rect| {
        if horizontal {
            Rect {
                x: r.y,
                y: r.x,
                w: r.h,
                h: r.w,
            }
        } else {
            r
        }
    };
    let tick = |w: &&Word| {
        let n = value(w)?;
        Some((transpose(w.bbox), w.size, if horizontal { -n } else { n }))
    };
    let mut ticks: Vec<(Rect, f32, f32)> = words.iter().filter_map(tick).collect();
    ticks.sort_unstable_by(|a, b| a.0.right().total_cmp(&b.0.right()));
    let mut axes = Vec::new();
    for column in ticks.chunk_by_mut(|a, b| b.0.right() - a.0.right() <= 0.25 * a.1) {
        column.sort_unstable_by(|a, b| a.0.cy().total_cmp(&b.0.cy()));
        let step = |i: usize| {
            let (a, b) = (column[i], column[i + 1]);
            (b.0.cy() - a.0.cy(), b.2 - a.2, (b.1 - a.1).abs())
        };
        let mut i = 0;
        while i + 3 < column.len() {
            let ((dy, dv, _), size, mut end) = (step(i), column[i].1, i + 1);
            let regular = |(y, v, ds): (f32, f32, f32)| {
                let even = (y - dy).abs() <= 0.15 * dy && (v - dv).abs() <= 0.05 * dv.abs();
                even && dy >= 1.2 * size && dv < 0. && ds <= 0.2 * size
            };
            while end + 1 < column.len() && regular(step(end)) {
                end += 1;
            }
            if end - i >= 3 {
                axes.push((transpose(column[i].0.union(&column[end].0)), size));
            }
            i = end;
        }
    }
    axes
}

/// Bounds of the axis, its plot and the label row. Words are sorted by top edge.
fn chart(axis: Rect, size: f32, words: &[&Word], width: f32) -> Option<Rect> {
    let floor = axis.bottom() - 0.5 * size;
    let mut rest = &words[words.partition_point(|w| w.bbox.y < floor)..];
    while rest.first().is_some_and(|w| w.bbox.y <= floor + 5. * size) {
        let top = rest[0].bbox.y;
        let (line, below) = rest.split_at(rest.partition_point(|w| w.bbox.y <= top + 0.6 * size));
        rest = below;
        let mut row = line.to_vec();
        row.retain(|w| w.size <= 1.3 * size && w.bbox.x >= axis.right());
        row.sort_unstable_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
        let (mut end, mut bottom, mut count, mut named) = (axis.right(), floor, 0, 0);
        // Normal word spaces stay in one label. Stop at prose or a far column.
        for label in row.chunk_by(|a, b| b.bbox.x - a.bbox.right() <= 0.45 * size) {
            let r = label.iter().fold(label[0].bbox, |r, w| r.union(&w.bbox));
            if r.x - end > 0.25 * width || r.w > 0.2 * width {
                break;
            }
            (end, bottom, count) = (r.right(), bottom.max(r.bottom()), count + 1);
            named += usize::from(label.iter().any(|w| w.text.contains(char::is_alphabetic)));
        }
        if count >= 4 && named * 2 >= count && end - axis.right() >= 0.2 * width {
            // Include a few tightly wrapped label lines.
            for r in below.iter().map(|w| w.bbox) {
                if r.y > top + 6. * size {
                    break;
                }
                let near = r.y <= bottom + 0.5 * size && r.bottom() <= top + 6. * size;
                if near && r.x >= axis.right() && r.right() <= end + size {
                    bottom = bottom.max(r.bottom());
                }
            }
            let (x, y, pad) = (axis.x - 3. * size, axis.y - 0.5 * size, 0.5 * size);
            return Some(Rect::from_edges(
                x,
                y,
                end + size,
                bottom + pad + 1.5 * size,
            ));
        }
    }
    None
}

// For a horizontal plot, look for category names just to the left of
// the scale and numeric observations above it. A year row alone is weak.
fn horizontal_band(axis: Rect, size: f32, words: &[&Word], blocks: &[Block]) -> Option<Rect> {
    let mut labels = blocks
        .iter()
        .filter(|b| {
            let e = &b.element;
            b.visible()
                && e.bbox.bottom() < axis.y
                && e.bbox.y > axis.y - axis.w
                && e.bbox.right() <= axis.x + size
                && e.bbox.right() >= axis.x - 4.0 * size
                && e.bbox.w < 0.4 * axis.w
                && e.font_size <= 1.4 * size
                && e.text.contains(char::is_alphabetic)
        })
        .map(|b| b.element.bbox);
    let mut range = labels.next()?;
    let mut count = 1;
    for label in labels {
        range = range.union(&label);
        count += 1;
    }
    if count < 3 || range.h < 5.0 * size {
        return None;
    }
    let x2 = axis.right() + size;
    let plot = Rect::from_edges(axis.x, range.y - size, x2, axis.y);
    if words
        .iter()
        .filter(|w| plot.contains_center(&w.bbox) && value(w).is_some())
        .take(count)
        .count()
        < count
    {
        return None;
    }
    Some(Rect::from_edges(
        range.x - size,
        plot.y,
        x2 + 0.35 * axis.w,
        axis.bottom(),
    ))
}

pub(super) fn refine(page: &PageInput, blocks: &mut [Block]) -> Option<f32> {
    if blocks
        .iter()
        .any(|b| b.visible() && b.element.role == Role::Table)
        || blocks
            .iter()
            .filter(|b| b.visible() && b.element.role == Role::Heading)
            .take(4)
            .count()
            < 4
    {
        return None;
    }
    let mut words: Vec<_> = page
        .words
        .iter()
        .filter(|w| w.excluded.is_none() && w.bbox.finite() && w.size > 0.0 && !w.rotated)
        .collect();
    words.sort_unstable_by(|a, b| a.bbox.y.total_cmp(&b.bbox.y));
    let mut ceiling: Option<f32> = None;
    for horizontal in [false, true] {
        for (axis, size) in value_axes(&words, horizontal).into_iter().take(16) {
            let titled = blocks.iter().any(|b| {
                let e = &b.element;
                b.visible()
                    && matches!(e.role, Role::Title | Role::Heading)
                    && e.font_size >= 1.5 * size
                    && e.bbox.bottom() <= axis.y
            });
            if !titled {
                continue;
            }
            let area = if horizontal {
                horizontal_band(axis, size, &words, blocks)
            } else {
                chart(axis, size, &words, page.width)
            };
            let Some(area) = area else {
                continue;
            };
            ceiling = Some(ceiling.unwrap_or(page.height).min(area.y).min(axis.y));
            for b in blocks.iter_mut() {
                let e = &mut b.element;
                if b.layer == Layer::Content
                    && !b.removed
                    && !b.edited
                    && e.role == Role::Heading
                    && e.evidence == Evidence::Layout
                    && e.font_size > 0.
                    && e.font_size <= 1.35 * size
                    && area.contains_center(&e.bbox)
                {
                    e.role = Role::Paragraph;
                    e.level = None;
                }
            }
        }
    }
    ceiling
}
