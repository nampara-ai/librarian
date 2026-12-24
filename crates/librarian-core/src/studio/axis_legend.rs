//! Restore a horizontal bar chart whose category labels and legend were read
//! as a two-column table. Require a drawn axis, evenly pitched bar groups of
//! varied length and one name beside each group. The figure is a source crop,
//! every reading stays as text and the original table stays as evidence.
use super::{Block, Layer, from_words, piece};
use crate::layout::{Evidence, Origin, PageInput, Rect, Role};

const MAX_SHAPES: usize = 1024;

/// Evenly pitched groups of bars growing right from the seed's left edge.
/// Returns the group bounds and their pitch.
fn groups(bars: &[Rect], seed: Rect) -> Option<(Vec<Rect>, f32)> {
    let thick = seed.h;
    let bars = bars
        .iter()
        .filter(|r| (r.x - seed.x).abs() <= 0.25 * thick && (r.h - thick).abs() <= 0.1 * thick);
    let mut widths = Vec::new();
    let mut groups: Vec<Rect> = Vec::new();
    for r in bars {
        widths.push(r.w);
        match groups.last_mut() {
            Some(g) if r.y - g.bottom() <= 0.5 * thick => *g = g.union(r),
            _ => groups.push(*r),
        }
    }
    if groups.len() < 4 {
        return None;
    }
    // Cell shading repeats one width. Measured values do not.
    widths.sort_unstable_by(f32::total_cmp);
    let longest = widths[widths.len() - 1];
    let steps = widths.windows(2).filter(|w| w[1] - w[0] > 0.02 * longest);
    if steps.count() < 3 || longest < 1.25 * widths[0] {
        return None;
    }
    let (first, last) = (groups[0], groups[groups.len() - 1]);
    let pitch = (last.cy() - first.cy()) / (groups.len() - 1) as f32;
    let even = groups
        .windows(2)
        .all(|g| (g[1].cy() - g[0].cy() - pitch).abs() <= 0.15 * pitch)
        && groups.iter().all(|g| (g.h - first.h).abs() <= 0.5 * thick);
    even.then_some((groups, pitch))
}

/// Bounds of the chart behind this table and the name words beside each bar
/// group from top to bottom, or None for anything doubtful.
fn chart(page: &PageInput, blocks: &[Block], at: usize) -> Option<(Rect, Vec<Vec<u32>>)> {
    let b = &blocks[at];
    let e = &b.element;
    if b.layer != Layer::Content
        || b.removed
        || b.edited
        || b.caption_id.is_some()
        || b.marker.is_some()
        || e.role != Role::Table
        || e.evidence != Evidence::Layout
        || e.cols != 2
        || !(4..=128).contains(&e.rows)
        || e.cells
            .iter()
            .filter(|c| c.col == 1 && c.words.is_empty())
            .count()
            * 2
            < e.rows as usize
        || e.continues
        || !e.bbox.finite()
        || e.cells.iter().any(|c| {
            c.rowspan != 1 || c.colspan != 1 || c.words.is_empty() != c.text.trim().is_empty()
        })
        || !e.cells.iter().flat_map(|c| &c.words).eq(&e.words)
    {
        return None;
    }
    let mut words = Vec::new();
    for &i in &e.words {
        let w = page.words.get(i as usize)?;
        if w.origin != Origin::Native
            || w.excluded.is_some()
            || w.hidden
            || w.rotated
            || !w.bbox.finite()
        {
            return None;
        }
        words.push((i, w));
    }

    let mut bars: Vec<Rect> = page
        .fills
        .iter()
        .copied()
        .filter(|r| r.finite() && r.w > 0. && r.h > 0. && e.bbox.contains_center(r))
        .collect();
    bars.sort_unstable_by(|a, b| a.y.total_cmp(&b.y));
    let (seed, (groups, pitch)) = bars
        .iter()
        .filter(|r| r.w > r.h)
        .find_map(|&r| Some((r, groups(&bars, r)?)))?;
    let (base, thick) = (seed.x, seed.h);
    let span = groups.iter().copied().reduce(|a, b| a.union(&b))?;

    // One thin vertical line must carry every bar.
    let axis = *page.rules.iter().chain(&page.drawings).find(|r| {
        r.finite()
            && r.w <= 0.5 * thick
            && (r.cx() - base).abs() <= 0.5 * thick
            && r.y <= span.y
            && r.bottom() >= span.bottom()
    })?;
    // Row lines or row shading across the axis belong to a real table.
    if page.rules.iter().chain(&page.fills).any(|r| {
        r.h < 2. * pitch
            && r.x < base - thick
            && r.right() > base + thick
            && (span.y..=span.bottom()).contains(&r.cy())
    }) {
        return None;
    }

    // Names sit left of the axis. Numbers there are a data column.
    let slack = 0.25 * thick;
    let (names, notes): (Vec<_>, Vec<_>) = words
        .into_iter()
        .partition(|(_, w)| w.bbox.right() <= base + slack);
    let numeric = |s: &str| s.contains(char::is_numeric) && !s.contains(char::is_alphabetic);
    if names.iter().any(|(_, w)| numeric(&w.text))
        || notes.iter().any(|(_, w)| w.bbox.x < base - slack)
    {
        return None;
    }
    // The table's cells may merge or split names. Each whole word must fall
    // within the band of exactly one bar group, and every group needs a name.
    let mut owned = vec![Vec::new(); groups.len()];
    let mut named = vec![false; groups.len()];
    for (i, w) in names {
        let mut owners = (0..groups.len())
            .filter(|&g| (w.bbox.cy() - groups[g].cy()).abs() + 0.5 * w.bbox.h <= 0.5 * pitch);
        let (Some(g), None) = (owners.next(), owners.next()) else {
            return None;
        };
        owned[g].push(i);
        named[g] |= w.text.contains(char::is_alphabetic);
    }
    if named.contains(&false) {
        return None;
    }
    // A legend or callout touches a few groups. A value column touches most.
    let noted = groups
        .iter()
        .filter(|g| notes.iter().any(|(_, w)| w.bbox.overlap_y(g) > 0.));
    if noted.count() * 2 > groups.len() {
        return None;
    }

    // Take in grid lines and callout boxes that spill over the table's edge.
    let core = e.bbox.union(&axis);
    let area = page
        .fills
        .iter()
        .chain(&page.rules)
        .filter(|r| r.finite() && r.w <= core.w && r.h <= core.h && core.contains_center(r))
        .fold(core, |a, r| a.union(r));
    // Never cut through a neighbor or swallow a heading, table or figure.
    let clear = |area: &Rect| {
        blocks.iter().enumerate().all(|(i, other)| {
            let r = other.element.bbox;
            i == at
                || !other.visible()
                || area.intersection_area(&r) <= 0.
                || (other.element.role == Role::Paragraph
                    && area.contains_point(r.x, r.y)
                    && area.contains_point(r.right(), r.bottom()))
        })
    };
    // Show a numeric scale printed just above the plot when it fits whole.
    // Its own paragraph stays in the reading order.
    let scale = blocks.iter().find_map(|other| {
        let (o, r) = (&other.element, other.element.bbox);
        let fits = other.visible()
            && o.role == Role::Paragraph
            && r.finite()
            && o.words.len() >= 2
            && o.words
                .iter()
                .all(|&i| page.words.get(i as usize).is_some_and(|w| numeric(&w.text)))
            && r.x >= base - slack
            && r.right() <= area.right()
            && r.y < area.y
            && (r.bottom() - area.y).abs() <= thick;
        fits.then(|| {
            let top = (r.y - slack).max(0.);
            Rect::from_edges(area.x, top, area.right(), area.bottom())
        })
    });
    let area = scale
        .filter(|r| clear(r))
        .or_else(|| clear(&area).then_some(area))?;
    Some((area, owned))
}

pub(super) fn refine(page: &PageInput, blocks: &mut Vec<Block>, start: usize) {
    if page.fills.len() > MAX_SHAPES
        || page.rules.len() > MAX_SHAPES
        || page.drawings.len() > MAX_SHAPES
    {
        return;
    }
    for i in (start..blocks.len()).rev() {
        let Some((area, names)) = chart(page, &blocks[start..], i - start) else {
            continue;
        };
        let e = &blocks[i].element;
        let id = format!("{}-art", e.id);
        let art = piece(id, page.number, Role::Picture, area, String::new());
        let mut parts = vec![Block::new(art, Layer::Content)];
        // One name per bar group, then the legend and callouts left in each
        // cell. All keep their source words. No value is read from a bar.
        let notes: Vec<Vec<u32>> = e
            .cells
            .iter()
            .map(|cell| {
                let mut words = cell.words.clone();
                words.retain(|i| !names.iter().flatten().any(|n| n == i));
                words
            })
            .filter(|words| !words.is_empty())
            .collect();
        for (n, words) in names.into_iter().chain(notes).enumerate() {
            let id = format!("{}-label{n}", e.id);
            let mut label = from_words(page, id, Role::Paragraph, words);
            if let Some(cell) = e.cells.iter().find(|c| c.words == label.words) {
                label.text.clone_from(&cell.text);
            } else {
                // The table split a name or merged it with a note. Preserve
                // the source hyphen without inserting a space at a wrap.
                label.text.clear();
                let word = |i: u32| &page.words[i as usize];
                for (at, &i) in label.words.iter().enumerate() {
                    let w = word(i);
                    if at > 0 {
                        let prev = word(label.words[at - 1]);
                        let wrapped =
                            prev.bbox.overlap_y(&w.bbox) < 0.5 * prev.bbox.h.min(w.bbox.h);
                        if !wrapped || !crate::layout::ends_with_break_hyphen(prev.text.trim()) {
                            label.text.push(' ');
                        }
                    }
                    label.text.push_str(w.text.trim());
                }
            }
            parts.push(Block::new(label, Layer::Content));
        }
        blocks[i].layer = Layer::Evidence;
        blocks.splice(i..i, parts);
    }
}
