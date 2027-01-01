//! A horizontal percentage chart can be classified as a table before
//! figure reading. Rebuild its cells only from an intact printed scale,
//! colour key, category labels and individually labelled segments.
use super::{
    ColorBox, Element, Origin, PageInput, Role,
    bars::{self, Axis, percent, scale},
    element,
    stacked::{bands, neutral, put},
};
use crate::layout::{Evidence, PaintOutcome, Rect, Span};
use std::collections::HashSet;

// A bar can be painted over a longer neutral background. The exposed
// tail carries no printed number. Never use its nominal width as a value.
fn backing(page: &PageInput, last: &ColorBox, key: &ColorBox, end: f32) -> Option<usize> {
    let r = last.bbox;
    page.paint_observations.iter().position(|obs| {
        let b = obs.declared.bbox;
        obs.outcome == PaintOutcome::Mixed
            && obs.declared.rgb == key.rgb
            && obs.measured == Some(last.rgb)
            && (b.x - r.x).abs() <= 0.25
            && (b.y - r.y).abs() <= 0.25
            && (b.h - r.h).abs() <= 0.25
            && (b.right() - end).abs() <= 0.5
            && b.right() > r.right() + 0.5
            && (1..=9).contains(&obs.object_path.len())
            && (1..=32).contains(&obs.rows)
            && (obs.rows..=96 * obs.rows).contains(&obs.samples)
            && obs.matching <= obs.samples
            && obs.left <= obs.rows
            && obs.right <= obs.rows
            && obs.left * 2 >= obs.rows
            && obs.right * 2 < obs.rows
    })
}

fn words(
    page: &PageInput,
    grid: &Element,
    fonts: &[super::Font],
) -> Option<(HashSet<u32>, HashSet<u32>)> {
    let mut ids = HashSet::new();
    let mut bold = HashSet::new();
    for &i in &grid.words {
        let w = page.words.get(i as usize)?;
        if !ids.insert(i)
            || w.origin != Origin::Native
            || w.hidden
            || w.excluded.is_some()
            || w.text.is_empty()
            || w.text.len() > 128
            || w.hyphen
            || w.leftward
            || w.rotated
            || !w.bbox.finite()
            || w.bbox.w <= 0.
            || w.bbox.h <= 0.
            || !grid.bbox.contains_center(&w.bbox)
            || !w.marks.is_empty()
            || !w.scripts.is_empty()
            || w.ink_font.is_some()
            || w.has_glyph_readings()
            || w.superscript_start.is_some()
        {
            return None;
        }
        if grid.role == Role::Picture {
            let font = fonts.get(w.font as usize)?;
            if font.italic {
                return None;
            }
            if font.bold {
                bold.insert(i);
            }
        }
    }
    // A printed label may belong to a line that straddles the picture.
    // Exhausting only the picture's own slots cannot prove an empty cell.
    let layer = page.has_hidden_ocr_layer();
    if page.words.iter().enumerate().any(|(i, w)| {
        !ids.contains(&(i as u32)) && grid.bbox.contains_center(&w.bbox) && page.readable(w, layer)
    }) {
        return None;
    }
    if grid.role == Role::Picture {
        return Some((ids, bold));
    }
    let mut seen = HashSet::new();
    for c in &grid.cells {
        if c.legend_col.is_some() {
            return None;
        }
        let emphasis = !c.spans.is_empty();
        if emphasis
            && c.spans
                != [Span {
                    start: 0,
                    end: c.text.len() as u32,
                    bold: true,
                    ..Default::default()
                }]
        {
            return None;
        }
        let mut text = Vec::new();
        for &i in &c.words {
            let w = page.words.get(i as usize)?;
            if !seen.insert(i) || !ids.contains(&i) {
                return None;
            }
            if emphasis {
                bold.insert(i);
            }
            text.push(w.text.as_str());
        }
        if text.join(" ") != c.text {
            return None;
        }
    }
    (ids == seen).then_some((ids, bold))
}

// A picture's source slots need not follow its displayed order. Let
// measured bands supply that order, then require that it reproduces
// every token and every emphasis boundary of the existing projection.
fn accounts_for_picture(
    page: &PageInput,
    pic: &Element,
    table: &Element,
    ticks: &[u32],
    bold: &HashSet<u32>,
) -> bool {
    let mut rest = pic.text.as_str();
    let mut spans = Vec::<Span>::new();
    let mut in_bold = false;
    for &id in table.words.iter().chain(ticks) {
        let token = &page.words[id as usize].text;
        rest = rest.trim_start();
        let start = (pic.text.len() - rest.len()) as u32;
        let Some(after) = rest.strip_prefix(token) else {
            return false;
        };
        if after.starts_with(|c: char| !c.is_whitespace()) {
            return false;
        }
        rest = after;
        let end = (pic.text.len() - rest.len()) as u32;
        if bold.contains(&id) {
            if in_bold && let Some(s) = spans.last_mut() {
                s.end = end;
            } else {
                spans.push(Span {
                    start,
                    end,
                    bold: true,
                    ..Default::default()
                });
            }
            in_bold = true;
        } else {
            in_bold = false;
        }
    }
    rest.trim().is_empty() && pic.spans == spans
}

// A pair of axes can cross a model's proposed table. Only the bottom
// percentage scale and its left edge are allowed. Any interior ruling,
// extra segment or different corner preserves the original grid.
fn chart_axes(
    page: &PageInput,
    grid: &Element,
    plot: Rect,
    gap: f32,
    tick_top: f32,
) -> Option<bool> {
    if grid.role != Role::Table {
        return Some(false);
    }
    if grid.evidence == Evidence::Ruling || page.rules.len() > 8192 {
        return None;
    }
    // A divider crossing an inset may have its midpoint outside the
    // table. A hairline has zero area but still divides the plot.
    let region = grid.bbox;
    let mut lines = page.rules.iter().filter(|r| {
        (r.overlap_x(&region) > 0. && r.y <= region.bottom() && r.bottom() >= region.y)
            || (r.overlap_y(&region) > 0. && r.x <= region.right() && r.right() >= region.x)
    });
    if page.fills.len() > 8192
        || page.fills.iter().any(|r| {
            r.x < plot.x - gap
                && r.right() > plot.x + gap
                && r.h < 2. * gap
                && r.overlap_y(&plot) > 0.
        })
    {
        return None;
    }
    let Some(a) = lines.next() else {
        return Some(false);
    };
    let b = lines.next()?;
    let (h, v) = if a.w > a.h { (a, b) } else { (b, a) };
    (grid.evidence == Evidence::Model
        && lines.next().is_none()
        && h.h == 0.
        && v.w == 0.
        && (h.x - plot.x).abs() <= 0.5
        && (h.right() - plot.right()).abs() <= 0.5
        && h.y >= plot.bottom() - 0.25
        && h.y <= (plot.bottom() + gap).min(tick_top)
        && (h.x - v.x).abs() <= 0.25
        && (h.y - v.bottom()).abs() <= 0.25
        && v.y <= plot.y + 0.25
        && v.y >= plot.y - gap)
        .then_some(true)
}

// A model can group adjacent values in the same cell. Only separate
// these when both axes and every individual labelled segment have
// already been checked. No word can cross a row or change its order.
fn preserves_groups(grid: &Element, table: &Element, ticks: &[u32], axes: bool) -> bool {
    let mut printed = table
        .cells
        .iter()
        .filter(|c| c.row > 0 && !c.words.is_empty())
        .map(|c| (c.row, c.col, c.words.as_slice()))
        .chain(
            ticks
                .iter()
                .map(|id| (table.rows, 0, std::slice::from_ref(id))),
        );
    for c in grid
        .cells
        .iter()
        .filter(|c| c.row > 0 && !c.words.is_empty())
    {
        let Some((row, col, words)) = printed.next() else {
            return false;
        };
        if c.row != row || c.rowspan != 1 || grid.rows != table.rows + 1 {
            return false;
        }
        if c.words == words {
            continue;
        }
        if !axes || col == 0 || words != &c.words[..1] {
            return false;
        }
        for (offset, id) in c.words.iter().enumerate().skip(1) {
            if printed.next() != Some((row, col + offset as u32, std::slice::from_ref(id))) {
                return false;
            }
        }
    }
    printed.next().is_none()
}

pub(super) fn split(
    page: &PageInput,
    grid: &Element,
    fonts: &[super::Font],
) -> Option<(Element, Element)> {
    if grid.source_figure.is_some()
        || grid.origin != Origin::Native
        || grid.image_asset.is_some()
        || grid.continues
        || grid.display
        || grid.bold
        || (grid.role == Role::Table && !grid.spans.is_empty())
        || (grid.role == Role::Picture
            && (!grid.cells.is_empty()
                || grid.rows != 0
                || grid.cols != 0
                || grid.tight
                || grid.text.len() > 131 * 512
                || grid.spans.len() > 512))
        || grid.stacked
        || !(12..=512).contains(&page.rendered_boxes.len())
        || page.paint_observations.len() > 512
        || !(12..=512).contains(&grid.words.len())
        || page.words.len() > 8192
        || page.images.len() > 512
        || grid.cells.len() > 512
    {
        return None;
    }
    let rows = bands(&page.rendered_boxes, grid.bbox)?;
    // Require two regular rows of distinct square keys above the bars.
    if !(5..=66).contains(&rows.len())
        || rows[0].len() != rows[1].len()
        || !(2..=6).contains(&rows[0].len())
    {
        return None;
    }
    let (legend, body) = rows.split_at(2);
    let keys = legend.concat();
    let mut colors = HashSet::new();
    let side = keys[0].bbox.h;
    if side < 2.
        || keys.iter().any(|c| {
            (c.bbox.h - side).abs() > 0.5 || (c.bbox.w - side).abs() > 0.5 || !colors.insert(c.rgb)
        })
        || legend[0]
            .iter()
            .zip(&legend[1])
            .any(|(a, b)| (a.bbox.x - b.bbox.x).abs() > 0.5)
    {
        return None;
    }
    let (tail, series) = keys.split_last()?;
    if !neutral(tail) || series.iter().any(neutral) {
        return None;
    }
    let (mut ids, bold) = words(page, grid, fonts)?;
    let word = |id: u32| &page.words[id as usize];
    let start = body[0].first()?.bbox.x;
    let bottom = body.last()?.first()?.bbox.bottom();
    let mut ticks: Vec<_> = grid
        .words
        .iter()
        .copied()
        .filter(|&i| word(i).bbox.y >= bottom)
        .collect();
    let unit = scale(page, &mut ticks, Axis::Right, start)?;
    if percent(word(*ticks.last()?))? != 100.
        || ticks.iter().any(|i| bold.contains(i) || !ids.remove(i))
    {
        return None;
    }
    let end = start + 100. * unit;
    let first = body[0].first()?.bbox;
    let axes = chart_axes(
        page,
        grid,
        Rect {
            x: start,
            y: first.y,
            w: end - start,
            h: bottom - first.y,
        },
        first.h,
        ticks
            .iter()
            .map(|&id| word(id).bbox.y)
            .min_by(f32::total_cmp)?,
    )?;
    let mut table = element(grid.page, Role::Table, grid.bbox);
    table.id = format!("{}-values", grid.id);
    table.source_figure = Some(grid.id.clone());
    table.font_size = grid.font_size;
    table.confidence = grid.confidence;
    table.rows = 1 + body.len() as u32;
    table.cols = 1 + keys.len() as u32;
    put(&mut table, page, 0, 0, (1, 1), Vec::new());
    let by_x = |a: &u32, b: &u32| word(*a).bbox.x.total_cmp(&word(*b).bbox.x);
    let mut names = HashSet::new();
    for (n, k) in keys.iter().enumerate() {
        let end = keys
            .get(n + 1)
            .filter(|q| q.bbox.x > k.bbox.x)
            .map_or(grid.bbox.right() + 0.3, |q| q.bbox.x);
        let mut name: Vec<_> = ids
            .iter()
            .copied()
            .filter(|&i| {
                let r = word(i).bbox;
                (r.cy() - k.bbox.cy()).abs() < 0.45 * side
                    && r.x >= k.bbox.right() - 0.25
                    && r.right() <= end
            })
            .collect();
        name.sort_by(by_x);
        if name
            .windows(2)
            .any(|p| word(p[0]).bbox.x == word(p[1]).bbox.x)
        {
            return None;
        }
        if word(*name.first()?).bbox.x - k.bbox.right() > side
            || name.iter().any(|i| bold.contains(i) || !ids.remove(i))
        {
            return None;
        }
        put(&mut table, page, 0, n as u32 + 1, (1, 1), name);
        if !names.insert(table.cells.last()?.text.clone()) {
            return None;
        }
        table.bbox = table.bbox.union(&k.bbox);
    }
    let mut overpaint = None;
    let mut left = None::<f32>;
    let mut labels = HashSet::new();
    for (n, band) in body.iter().enumerate() {
        let row = 1 + n as u32;
        let first = band.first()?.bbox;
        let last = band.last()?;
        if (first.x - start).abs() > 0.5
            || band
                .windows(2)
                .any(|v| (v[0].bbox.right() - v[1].bbox.x).abs() > 0.3)
            || !band.iter().zip(&keys).all(|(a, b)| a.rgb == b.rgb)
        {
            return None;
        }
        if band.len() == keys.len() {
            if (last.bbox.right() - end).abs() > 0.5 {
                return None;
            }
        } else if band.len() == series.len() && overpaint.is_none() {
            overpaint = Some(backing(page, last, tail, end)?);
        } else {
            return None;
        }
        let mut line: Vec<_> = ids
            .iter()
            .copied()
            .filter(|&i| (word(i).bbox.cy() - first.cy()).abs() <= first.h * 0.42)
            .collect();
        line.sort_by(by_x);
        if line
            .windows(2)
            .any(|p| word(p[0]).bbox.x == word(p[1]).bbox.x)
        {
            return None;
        }
        let start_numbers = line.partition_point(|&i| word(i).bbox.right() < start);
        if start_numbers == 0
            || line.len() != start_numbers + series.len()
            || !line.iter().all(|i| ids.remove(i))
        {
            return None;
        }
        let marks = line.split_off(start_numbers);
        let x = word(line[0]).bbox.x;
        if (x - *left.get_or_insert(x)).abs() > 1. || line.iter().any(|i| bold.contains(i)) {
            return None;
        }
        put(&mut table, page, row, 0, (1, 1), line);
        if !labels.insert(table.cells.last()?.text.clone()) {
            return None;
        }
        for (j, (&id, b)) in marks.iter().zip(band).enumerate() {
            let w = word(id);
            let value = w.text.parse::<u8>().ok()?;
            if !w.text.bytes().all(|c| c.is_ascii_digit())
                || !(1..=100).contains(&value)
                || !b.bbox.contains_center(&w.bbox)
                || w.bbox.x < b.bbox.x - 0.5
                || w.bbox.right() > b.bbox.right() + 0.5
                || (unit * f32::from(value) - b.bbox.w).abs() > unit * 0.52 + 0.12
            {
                return None;
            }
            put(&mut table, page, row, 1 + j as u32, (1, 1), vec![id]);
            if bold.contains(&id) {
                table.cells.last_mut()?.spans.push(Span {
                    start: 0,
                    end: w.text.len() as u32,
                    bold: true,
                    ..Default::default()
                });
            }
        }
        put(&mut table, page, row, keys.len() as u32, (1, 1), Vec::new());
    }
    if !ids.is_empty()
        || (grid.role == Role::Table && !preserves_groups(grid, &table, &ticks, axes))
        || !bars::checked_series(page, table.bbox, overpaint)
        || (grid.role == Role::Picture && !accounts_for_picture(page, grid, &table, &ticks, &bold))
    {
        return None;
    }
    for cell in &mut table.cells {
        cell.header = cell.row == 0;
    }
    let mut picture = element(grid.page, Role::Picture, table.bbox);
    picture.id = grid.id.clone();
    picture.evidence = grid.evidence;
    picture.confidence = grid.confidence;
    picture.font_size = grid.font_size;
    picture.text = ticks
        .iter()
        .map(|&i| word(i).text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    picture.words = ticks;
    Some((table, picture))
}
