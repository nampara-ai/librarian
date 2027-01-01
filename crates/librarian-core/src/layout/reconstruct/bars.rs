//! Recover printed series in grouped bar charts. The colored lengths only
//! corroborate labels. Never interpolate, round or fill a missing value.
use super::{
    Cell, ColorBox, Element, Origin, PageInput, Rect, Role, Word, element, non_space_chars,
    union_all,
};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy)]
pub(super) enum Axis {
    Right,
    Up,
}

impl Axis {
    // Use increasing values along x and successive categories along y.
    fn plot(self, r: Rect) -> Rect {
        match self {
            Self::Right => r,
            Self::Up => Rect::new(-r.bottom(), r.x, r.h, r.w),
        }
    }

    fn tick(self, r: Rect) -> f32 {
        match self {
            Self::Right => r.cx(),
            Self::Up => -r.cy(),
        }
    }
    fn line(self, r: Rect) -> f32 {
        match self {
            Self::Right => r.cy(),
            Self::Up => r.right(),
        }
    }
}

pub(super) fn percent(w: &Word) -> Option<f32> {
    let s = w.text.strip_suffix('%')?;
    if !s.bytes().all(|c| c.is_ascii_digit() || c == b'.') {
        return None;
    }
    let v = s.parse::<f32>().ok()?;
    (0.0..=100.).contains(&v).then_some(v)
}

// A printed linear scale starting at zero, independent of the bar labels.
pub(super) fn scale(page: &PageInput, ids: &mut [u32], axis: Axis, start: f32) -> Option<f32> {
    calibrate(page, ids, axis, start, percent)
}

pub(super) fn calibrate(
    page: &PageInput,
    ids: &mut [u32],
    axis: Axis,
    start: f32,
    value: impl Fn(&Word) -> Option<f32>,
) -> Option<f32> {
    if !(4..=32).contains(&ids.len()) {
        return None;
    }
    let word = |i: u32| &page.words[i as usize];
    let coord = |i| axis.tick(word(i).bbox);
    ids.sort_unstable_by(|a, b| coord(*a).total_cmp(&coord(*b)));
    let origin = coord(ids[0]);
    let step = value(word(ids[1]))?;
    let advance = (coord(*ids.last()?) - origin) / (ids.len() - 1) as f32;
    if step <= 0. || advance < 6. || (start - origin).abs() > word(ids[0]).size {
        return None;
    }
    for (index, id) in ids.iter().enumerate() {
        let n = index as f32;
        // A fixed numeric epsilon can exceed an entire tick on a fine
        // scale. Bound error in tick units as well.
        if (value(word(*id))? - n * step).abs() > (0.001 * step).min(0.01)
            || (coord(*id) - origin - n * advance).abs() > 2.
            || (axis.line(word(*id).bbox) - axis.line(word(ids[0]).bbox)).abs() > 2.
        {
            return None;
        }
    }
    Some(advance / step)
}

fn labels(page: &PageInput, pic: &Element, axis: Axis) -> Option<(Element, Vec<u32>)> {
    let word = |id: u32| &page.words[id as usize];
    let mut paint: Vec<ColorBox> = page
        .color_boxes
        .iter()
        .copied()
        .filter(|c| pic.bbox.contains_center(&c.bbox))
        .collect();
    if !(6..=260).contains(&paint.len()) {
        return None;
    }
    let bottom = paint.iter().map(|c| c.bbox.cy()).max_by(f32::total_cmp)?;
    let mut keys = Vec::new();
    paint.retain(|c| {
        if c.swatch() && (c.bbox.cy() - bottom).abs() <= 1.5 {
            keys.push(*c);
            false
        } else {
            true
        }
    });
    let k = keys.len();
    if !(2..=8).contains(&k)
        || !paint.len().is_multiple_of(k)
        || paint.len() < 2 * k
        || keys.iter().map(|c| c.rgb).collect::<HashSet<_>>().len() != k
        || paint.iter().any(|c| c.bbox.bottom() >= bottom - 2.)
    {
        return None;
    }
    keys.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
    let mut header = vec![Vec::new(); k + 1];
    let mut body = Vec::new();
    for &i in &pic.words {
        let r = word(i).bbox;
        if (r.cy() - bottom).abs() <= 0.6 * keys[0].bbox.h {
            let slot = keys.partition_point(|c| c.bbox.right() <= r.x + 0.5);
            if slot == 0 || keys.get(slot).is_some_and(|c| r.right() > c.bbox.x + 0.5) {
                return None;
            }
            header[slot].push(i);
        } else {
            body.push(i);
        }
    }
    for (cell, key) in header[1..].iter().zip(&keys) {
        if cell.is_empty()
            || union_all(cell.iter().map(|&i| word(i).bbox)).x - key.bbox.right() > 2. * key.bbox.w
        {
            return None;
        }
    }
    for c in &mut paint {
        c.bbox = axis.plot(c.bbox);
    }
    paint.sort_by(|a, b| a.bbox.y.total_cmp(&b.bbox.y));
    let first = paint[0].bbox;
    let last = paint.last()?.bbox;
    if first.h < 2. || paint.iter().any(|c| (first.x - c.bbox.x).abs() > 0.65) {
        return None;
    }
    let uneven = paint.iter().any(|c| (first.h - c.bbox.h).abs() > 0.65);
    let mut gaps = paint.windows(2).enumerate().map(|(i, pair)| {
        let gap = pair[1].bbox.y - pair[0].bbox.bottom();
        ((i + 1).is_multiple_of(k), gap)
    });
    // Adjacent colors can touch. If the intragroup gaps would themselves
    // qualify as group breaks, require a repeated pattern with a distinct
    // larger break and a one-to-one match to observed paint.
    let compact = gaps.clone().all(|(boundary, gap)| {
        if boundary {
            gap >= 0.3 * first.h
        } else {
            (-0.5..=0.25 * first.h).contains(&gap)
        }
    });
    if !compact || uneven {
        let mark = |c: &ColorBox| pic.bbox.contains_center(&c.bbox).then_some((c.bbox, c.rgb));
        if !paint
            .iter()
            .zip(keys.iter().cycle())
            .all(|(bar, key)| bar.rgb == key.rgb)
            || !page
                .color_boxes
                .iter()
                .filter_map(mark)
                .eq(page.rendered_boxes.iter().filter_map(mark))
        {
            return None;
        }
    }
    // Some exporters snap shared edges to a coarse grid. Accept a
    // one-point spread only for independently confirmed touching
    // groups. Never relax the spacing and thickness checks together.
    if uneven {
        let min = paint.iter().map(|b| b.bbox.h).min_by(f32::total_cmp)?;
        let max = paint.iter().map(|b| b.bbox.h).max_by(f32::total_cmp)?;
        if max - min > 1.0_f32.min(0.15 * min)
            || !gaps.all(|(boundary, gap)| {
                if boundary {
                    gap >= 0.5 * max
                } else {
                    gap.abs() <= 0.1
                }
            })
        {
            return None;
        }
    } else if !compact {
        let spacing = paint[1].bbox.y - first.bottom();
        if spacing <= 0.25 * first.h
            || spacing > 0.5 * first.h
            || !gaps.all(|(boundary, gap)| {
                if boundary {
                    gap >= spacing + 0.5 * first.h
                } else {
                    (gap - spacing).abs() <= 0.65
                }
            })
        {
            return None;
        }
    }
    let mut ticks = Vec::new();
    let mut grid = vec![vec![Vec::new(); k + 1]; paint.len() / k];
    for &i in &body {
        let r = axis.plot(word(i).bbox);
        let outside = match axis {
            Axis::Right => r.y >= last.bottom(),
            Axis::Up => r.bottom() <= first.y,
        };
        if outside {
            ticks.push(i);
            continue;
        }
        let row = paint
            .chunks_exact(k)
            .position(|group| r.cy() >= group[0].bbox.y && r.cy() <= group[k - 1].bbox.bottom())?;
        let group = &paint[row * k..(row + 1) * k];
        if r.right() <= first.x + 0.5 {
            let center = (group[0].bbox.y + group[k - 1].bbox.bottom()) / 2.;
            if (center - r.cy()).abs() > 0.45 * first.h || first.x - r.right() > pic.bbox.w * 0.5 {
                return None;
            }
            grid[row][0].push(i);
        } else {
            let bar = group
                .iter()
                .find(|b| (b.bbox.cy() - r.cy()).abs() < 0.42 * first.h)?;
            let col = keys.iter().position(|key| key.rgb == bar.rgb)? + 1;
            let offset = r.x - bar.bbox.right();
            if !(-0.75..=1.8 * word(i).size).contains(&offset) {
                return None;
            }
            grid[row][col].push(i);
        }
    }
    let units = scale(page, &mut ticks, axis, first.x)?;
    for (row, group) in grid.iter().zip(paint.chunks_exact(k)) {
        if row[0].is_empty()
            || !row[0]
                .iter()
                .any(|&i| word(i).text.chars().any(char::is_alphabetic))
        {
            return None;
        }
        for (values, key) in row[1..].iter().zip(&keys) {
            let [i] = values.as_slice() else {
                return None;
            };
            let printed = percent(word(*i))?;
            let bar = group.iter().find(|b| b.rgb == key.rgb)?;
            if (bar.bbox.w - printed * units).abs() > units * 1.1 + 0.5 {
                return None;
            }
        }
    }
    let mut table = element(pic.page, Role::Table, pic.bbox);
    table.id = format!("{}-values", pic.id);
    table.source_figure = Some(pic.id.clone());
    table.font_size = pic.font_size;
    table.rows = grid.len() as u32 + 1;
    table.cols = k as u32 + 1;
    let mut names = HashSet::new();
    for (row, line) in std::iter::once(header).chain(grid).enumerate() {
        for (col, mut words) in line.into_iter().enumerate() {
            for &id in &words {
                if word(id).origin == Origin::Ocr {
                    // A corroborated ligature is only a category label. The
                    // scale, data and legend must still be native readings.
                    if row == 0 || col != 0 {
                        return None;
                    }
                    table.origin = Origin::Ocr;
                    table.confidence = table.confidence.min(word(id).confidence);
                }
            }
            words.sort_by(|a, b| word(*a).bbox.x.total_cmp(&word(*b).bbox.x));
            let text = words
                .iter()
                .map(|&i| word(i).text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            if (row == 0 || col == 0) && !names.insert(text.clone()) {
                return None;
            }
            if col > 0 {
                table.text.push_str(" | ");
            } else if row > 0 {
                table.text.push('\n');
            }
            table.text.push_str(&text);
            let bbox = union_all(words.iter().map(|&i| word(i).bbox));
            table.words.extend_from_slice(&words);
            table.cells.push(Cell {
                legend_col: None,
                row: row as u32,
                col: col as u32,
                rowspan: 1,
                colspan: 1,
                header: row == 0,
                text,
                bbox,
                words,
                spans: Vec::new(),
            });
        }
    }
    Some((table, ticks))
}

// A rejected rectangle can be a missing key or segment. Never silently
// remove it and shift values onto its neighbors. Keep unrelated pictures
// independent, even when they share the same PDF page.
pub(super) fn checked_paint(page: &PageInput, region: Rect) -> bool {
    checked_series(page, region, None)
}

// Only a verified unlabelled backing rectangle can be left unclaimed.
// Every mark used for a value still needs an observed colour and both edges.
pub(super) fn checked_series(page: &PageInput, region: Rect, backing: Option<usize>) -> bool {
    use crate::layout::PaintOutcome;
    if page.paint_observations.is_empty() {
        return page.rendered_boxes.is_empty();
    }
    if page.paint_observations.len() > 512 || page.rendered_boxes.len() > 512 {
        return false;
    }
    let mut painted = page
        .rendered_boxes
        .iter()
        .filter(|m| region.contains_center(&m.bbox));
    for (i, check) in page.paint_observations.iter().enumerate() {
        let r = check.declared.bbox;
        if !r.finite() || r.w <= 0. || r.h <= 0. {
            return false;
        }
        if region.intersection_area(&r) <= 0. {
            continue;
        }
        if Some(i) == backing && check.outcome == PaintOutcome::Mixed {
            continue;
        }
        if !region.contains_center(&r)
            || check.outcome != PaintOutcome::Observed
            || !(1..=9).contains(&check.object_path.len())
            || !(1..=32).contains(&check.rows)
            || !(check.rows..=96 * check.rows).contains(&check.samples)
            || check.matching > check.samples
            || check.matching * 5 <= check.samples * 3
            || check.left.max(check.right) > check.rows
            || check.left.min(check.right) * 5 < check.rows * 2
        {
            return false;
        }
        let Some(actual) = painted.next() else {
            return false;
        };
        if actual.bbox != r
            || Some(actual.rgb) != check.measured
            || actual.rgb.iter().all(|&v| v >= 246)
        {
            return false;
        }
    }
    painted.next().is_none()
}

// Three stacked series can look like a regular group once the neutral
// remainders disappear. A touching stack or a changed shade rules out
// interpreting those same paths as independent raw-color bars.
pub(super) fn declared_group(page: &PageInput, region: Rect) -> bool {
    let local = page
        .paint_observations
        .iter()
        .filter(|m| region.contains_center(&m.declared.bbox));
    for a in local.clone() {
        if Some(a.declared.rgb) != a.measured {
            return false;
        }
        let r = a.declared.bbox;
        if local.clone().any(|b| {
            let s = b.declared.bbox;
            (r.cy() - s.cy()).abs() <= 0.18 * r.h.min(s.h) + 0.2
                && (r.right() - s.x).abs() <= 0.4
                && r.x < s.x
        }) {
            return false;
        }
    }
    true
}

fn split(
    page: &PageInput,
    pic: &mut Element,
    slots: Option<&mut super::columns::Remainder>,
    fonts: &[super::Font],
) -> Option<Element> {
    if (page.color_boxes.is_empty() && page.rendered_boxes.is_empty())
        || page.color_boxes.len() > 512
        || !(12..=512).contains(&pic.words.len())
        || !checked_paint(page, pic.bbox)
    {
        return None;
    }
    let mut chars = 0;
    for &i in &pic.words {
        let w = page.words.get(i as usize)?;
        if (w.origin != Origin::Native
            && !page.ligature.as_ref().is_some_and(|fix| fix.matches(i, w)))
            || w.rotated
            || w.hidden
            || w.leftward
            || w.excluded.is_some()
            || w.hyphen
            || !w.marks.is_empty()
            || w.has_glyph_readings()
            || w.text.is_empty()
            || !w.bbox.finite()
        {
            return None;
        }
        chars += non_space_chars(&w.text);
    }
    if non_space_chars(&pic.text) != chars {
        return None;
    }
    if let Some(slots) = slots
        && let Some(table) = super::columns::read(page, pic, slots, fonts)
    {
        return Some(table);
    }
    if let Some(table) = super::stacked::read(page, pic, &page.rendered_boxes) {
        pic.text.clear();
        pic.words.clear();
        pic.spans.clear();
        return Some(table);
    }
    if page.color_boxes.is_empty() || !pic.spans.is_empty() || !declared_group(page, pic.bbox) {
        return None;
    }
    let (table, ticks) = labels(page, pic, Axis::Right).or_else(|| labels(page, pic, Axis::Up))?;
    pic.text = ticks
        .iter()
        .map(|&i| page.words[i as usize].text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    pic.words = ticks;
    Some(table)
}

pub(super) fn expand(
    elements: &mut Vec<Element>,
    pages: &[PageInput],
    index: &HashMap<u32, usize>,
    fonts: &[super::Font],
) {
    if pages
        .iter()
        .all(|p| p.color_boxes.is_empty() && p.rendered_boxes.is_empty())
    {
        return;
    }
    let mut slots = super::columns::available(pages, index, elements, |p| {
        (5..=512).contains(&p.rendered_boxes.len())
    });
    let mut rows = Vec::new();
    let mut previous_table_continues = false;
    for (i, pic) in elements.iter_mut().enumerate() {
        if pic.role.furniture() {
            continue;
        }
        // Keep both ends of a cross-page grid. The final fragment has
        // no outgoing marker of its own.
        let incoming = previous_table_continues;
        previous_table_continues = pic.role == Role::Table && pic.continues;
        if incoming || !matches!(pic.role, Role::Table | Role::Picture) {
            continue;
        }
        let Some(&p) = index.get(&pic.page) else {
            continue;
        };
        if let Some((table, ticks)) = super::survey::split(&pages[p], pic, fonts) {
            // A survey prints its legend and data before the scale below it.
            *pic = table;
            rows.push((i, ticks));
        } else if pic.role == Role::Picture
            && let Some(table) = split(&pages[p], pic, slots.get_mut(&pic.page), fonts)
        {
            rows.push((i, table));
        }
    }
    if rows.is_empty() {
        return;
    }
    let mut output = Vec::with_capacity(elements.len() + rows.len());
    let mut following = rows.into_iter().peekable();
    for (i, e) in elements.drain(..).enumerate() {
        if slots.get(&e.page).is_some_and(|r| r.consumed(i)) {
            continue;
        }
        output.push(e);
        if let Some((_, next)) = following.next_if(|(n, _)| *n == i) {
            output.push(next);
        }
    }
    *elements = output;
}
