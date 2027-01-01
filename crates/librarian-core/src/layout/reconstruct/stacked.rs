//! Read adjacent horizontal percentage panels. Each colored part needs
//! a printed label and its own key in the matching panel. A neutral
//! remainder with no label contributes an empty cell, never a number.
use super::{
    Cell, ColorBox, Element, Font, Origin, PageInput, Rect, Role, Span, Word, bars::percent,
    element, union_all,
};
use std::collections::HashSet;

#[derive(Debug)]
struct Track {
    bbox: Rect,
    keys: Vec<ColorBox>,
    title: u32,
    names: Vec<u32>,
}

#[derive(Debug)]
struct Row {
    label: Vec<u32>,
    values: Vec<Option<u32>>,
}

fn same_ink(a: &ColorBox, b: &ColorBox) -> bool {
    a.rgb.iter().zip(b.rgb).all(|(a, b)| a.abs_diff(b) <= 3)
}
fn line(a: &Rect, b: &Rect) -> bool {
    (a.cy() - b.cy()).abs() <= 0.18 * a.h.min(b.h) + 0.2
        && (a.h - b.h).abs() <= 0.17 * a.h.min(b.h) + 0.25
}
fn strip(a: &ColorBox) -> bool {
    a.bbox.h >= 2. && a.bbox.w >= 1. && a.bbox.w <= a.bbox.h * 1.45
}

pub(super) fn bands(ink: &[ColorBox], region: Rect) -> Option<Vec<Vec<ColorBox>>> {
    let mut marks: Vec<_> = ink
        .iter()
        .copied()
        .filter(|c| region.contains_center(&c.bbox))
        .collect();
    if !(12..=512).contains(&marks.len())
        || marks
            .iter()
            .any(|c| !c.bbox.finite() || c.bbox.w <= 0. || c.bbox.h <= 0.)
    {
        return None;
    }
    marks.sort_by(|a, b| a.bbox.cy().total_cmp(&b.bbox.cy()));
    let mut rows: Vec<Vec<ColorBox>> = Vec::new();
    for mark in marks {
        if let Some(row) = rows.last_mut().filter(|row| line(&row[0].bbox, &mark.bbox)) {
            row.push(mark);
        } else {
            if rows
                .last()
                .is_some_and(|row| row[0].bbox.bottom() >= mark.bbox.y)
            {
                return None;
            }
            rows.push(vec![mark]);
        }
    }
    for row in &mut rows {
        row.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
        if row
            .windows(2)
            .any(|pair| pair[0].bbox.right() > pair[1].bbox.x + 0.26)
        {
            return None;
        }
    }
    Some(rows)
}

fn span(row: &[ColorBox]) -> Rect {
    row.iter()
        .map(|m| m.bbox)
        .reduce(|a, b| a.union(&b))
        .unwrap_or_default()
}

fn legend<'a>(
    keys: &[ColorBox],
    word: &impl Fn(u32) -> &'a Word,
    ids: &[u32],
) -> Option<(Vec<Track>, Rect)> {
    if !(4..=48).contains(&keys.len()) || !keys.iter().all(strip) {
        return None;
    }
    let area = span(keys);
    let mut entries: Vec<_> = ids
        .iter()
        .copied()
        .filter(|&i| {
            let r = word(i).bbox;
            (r.cy() - area.cy()).abs() < area.h * 0.7
        })
        .collect();
    if entries.len() != keys.len() {
        return None;
    }
    entries.sort_by(|&a, &b| word(a).bbox.x.total_cmp(&word(b).bbox.x));
    for (j, (&id, key)) in entries.iter().zip(keys).enumerate() {
        let w = word(id);
        let gap = w.bbox.x - key.bbox.right();
        if !w.text.chars().any(char::is_alphabetic)
            || gap < -0.2
            || gap > area.h
            || keys
                .get(j + 1)
                .is_some_and(|n| n.bbox.x < w.bbox.right() - 0.2)
        {
            return None;
        }
    }
    let tag = |j: usize| word(entries[j]).text.as_str();
    let count = (1..entries.len()).find(|&i| tag(0) == tag(i))?;
    if !(2..=6).contains(&count)
        || !keys.len().is_multiple_of(count)
        || !(2..=12).contains(&(keys.len() / count))
        || (0..count).map(tag).collect::<HashSet<_>>().len() != count
        || (count..entries.len()).any(|i| tag(i) != tag(i % count))
    {
        return None;
    }
    let mut tracks = Vec::new();
    for (colors, labels) in keys.chunks_exact(count).zip(entries.chunks_exact(count)) {
        if colors
            .iter()
            .enumerate()
            .any(|(i, c)| colors[..i].iter().any(|d| same_ink(d, c)))
        {
            return None;
        }
        tracks.push(Track {
            bbox: Rect::default(),
            keys: colors.to_vec(),
            title: 0,
            names: labels.to_vec(),
        });
    }
    Some((tracks, area))
}
// A full panel always occupies the same horizontal span. Its key names,
// not an ordering by lightness, say which metric each fill represents.
fn groups(row: &[ColorBox]) -> Vec<&[ColorBox]> {
    row.chunk_by(|a, b| b.bbox.x - a.bbox.right() <= 0.3)
        .collect()
}

pub(super) fn neutral(c: &ColorBox) -> bool {
    c.rgb.iter().max().unwrap() - c.rgb.iter().min().unwrap() < 12
}

fn position(
    tracks: &mut [Track],
    first: &[ColorBox],
    page: &PageInput,
    titles: &mut [u32],
) -> Option<()> {
    let groups = groups(first);
    if groups.len() != tracks.len() || titles.len() != tracks.len() {
        return None;
    }
    let w = |i: u32| &page.words[i as usize];
    titles.sort_by(|&a, &b| w(a).bbox.x.total_cmp(&w(b).bbox.x));
    let mut used = HashSet::new();
    for ((track, group), &title) in tracks.iter_mut().zip(groups).zip(titles.iter()) {
        let r = span(group);
        let label = w(title);
        if label.origin != Origin::Native
            || !label.text.chars().any(char::is_alphabetic)
            || !used.insert(&label.text)
            || (label.bbox.cx() - r.cx()).abs() > 0.25 * r.w
            || track
                .keys
                .iter()
                .any(|k| k.bbox.cx() < r.x - r.w * 0.15 || k.bbox.cx() > r.right() + r.w * 0.15)
            || !neutral(track.keys.last()?)
            || track.keys[..track.keys.len() - 1].iter().any(neutral)
        {
            return None;
        }
        track.bbox = r;
        track.title = title;
    }
    Some(())
}

// Each non-neutral segment requires exactly one printed percentage. Small
// segments may be narrower than the label, so match a whole track at once.
// Both the paint and width must agree. Never use the width as a reading.
fn track_values(
    page: &PageInput,
    track: &Track,
    parts: &[ColorBox],
    ids: &[u32],
) -> Option<Vec<Option<u32>>> {
    let area = span(parts);
    let full = track.bbox;
    if (area.x - full.x).abs() > 0.7
        || (area.right() - full.right()).abs() > 0.7
        || area.w < 2.0 * area.h
        || (area.h - full.h).abs() > 0.17 * full.h + 0.25
    {
        return None;
    }
    let mut values = vec![None; track.keys.len()];
    let mut prev = None;
    let mut labels = ids.iter();
    let mut sum = 0.0;
    let mut rounding = 0.0;
    for (part_index, part) in parts.iter().enumerate() {
        let mut matches = track
            .keys
            .iter()
            .enumerate()
            .filter(|(_, k)| same_ink(k, part));
        let (slot, _) = matches.next()?;
        if matches.next().is_some() || prev.is_some_and(|p| p >= slot) {
            return None;
        }
        prev = Some(slot);
        if slot + 1 == track.keys.len() {
            continue;
        }
        let id = *labels.next()?;
        let w = &page.words[id as usize];
        let value = percent(w)?;
        let expected = value * area.w / 100.;
        let tolerance = 0.5 + 0.011 * area.w;
        // A single reading must have exactly one physical owner. Include
        // the neutral remainder and competing cumulative endpoints.
        let mut owner = None;
        for (idx, candidate) in parts.iter().enumerate() {
            let r = candidate.bbox;
            if w.bbox.x < r.x - 0.35 * w.bbox.h || w.bbox.x > r.right() + 0.7 * w.bbox.h {
                continue;
            }
            if r.x > area.x + 0.26 && (expected - (r.right() - area.x)).abs() <= tolerance {
                return None;
            }
            if (expected - r.w).abs() <= tolerance && owner.replace(idx).is_some() {
                return None;
            }
        }
        let printed = w.text.strip_suffix('%')?;
        let decimals = printed.split_once('.').map_or(0, |(_, frac)| frac.len());
        sum += value;
        // Only the printed resolution can accumulate. Apply geometric
        // slack once to the entire prefix, never once per segment.
        rounding += 0.5 * 0.1_f32.powi(decimals.min(9) as i32);
        let painted = part.bbox.right() - area.x;
        if owner != Some(part_index)
            || value <= 0.
            || sum > 100. + rounding
            || (sum * area.w / 100. - painted).abs() > 0.5 + rounding * area.w / 100.
        {
            return None;
        }
        values[slot] = Some(id);
    }
    labels.next().is_none().then_some(values)
}

fn line_order(page: &PageInput, ids: &mut [u32]) {
    let w = |i: u32| &page.words[i as usize];
    ids.sort_by(|&a, &b| w(a).baseline.total_cmp(&w(b).baseline));
    for row in ids.chunk_by_mut(|&a, &b| {
        (w(a).baseline - w(b).baseline).abs() < 0.25 * w(a).size.min(w(b).size)
    }) {
        row.sort_by(|&a, &b| w(a).bbox.x.total_cmp(&w(b).bbox.x));
    }
}

fn row(page: &PageInput, tracks: &[Track], band: &[ColorBox], ids: &[u32]) -> Option<Row> {
    let area = span(band);
    let w = |i: u32| &page.words[i as usize];
    let mut numbers = Vec::new();
    let mut label = Vec::new();
    for &id in ids {
        let word = w(id);
        let r = word.bbox;
        if (r.cy() - area.cy()).abs() > 0.58 * area.h {
            continue;
        }
        if r.right() <= area.x && !word.text.contains('%') {
            label.push(id);
        } else if percent(word).is_some() {
            numbers.push(id);
        } else {
            return None;
        }
    }
    if label.is_empty() || numbers.is_empty() {
        return None;
    }
    line_order(page, &mut label);
    numbers.sort_by(|&a, &b| w(a).bbox.cx().total_cmp(&w(b).bbox.cx()));
    if numbers.windows(2).any(|pair| {
        let a = w(pair[0]).bbox;
        let b = w(pair[1]).bbox;
        a.x >= b.x || a.right() > b.x + 0.20 * a.h.min(b.h)
    }) {
        return None;
    }
    let mut values = Vec::new();
    let groups = groups(band);
    if groups.len() != tracks.len() {
        return None;
    }
    let mut remaining = numbers.as_slice();
    for (track, parts) in tracks.iter().zip(groups) {
        let n = remaining.partition_point(|id| w(*id).bbox.cx() < track.bbox.right());
        let (here, next) = remaining.split_at(n);
        if here
            .first()
            .is_some_and(|id| w(*id).bbox.cx() < track.bbox.x)
        {
            return None;
        }
        values.extend(track_values(page, track, parts, here)?);
        remaining = next;
    }
    remaining.is_empty().then_some(Row { label, values })
}

pub(super) fn style_values(table: &mut Element, page: &PageInput, fonts: &[Font]) -> Option<()> {
    style_slots(table, page, |id| {
        Some(fonts.get(page.words[id as usize].font as usize)?.bold)
    })
}

pub(super) fn style_headers(
    table: &mut Element,
    page: &PageInput,
    bold: &HashSet<u32>,
) -> Option<()> {
    style_slots(table, page, |id| Some(bold.contains(&id)))
}

fn style_slots(
    table: &mut Element,
    page: &PageInput,
    bold: impl Fn(u32) -> Option<bool>,
) -> Option<()> {
    for cell in &mut table.cells {
        let mut at = 0;
        for &id in &cell.words {
            let w = &page.words[id as usize];
            let end = at + w.text.len();
            if bold(id)? {
                if let Some(s) = cell.spans.last_mut()
                    && s.end as usize + 1 == at
                {
                    s.end = end as u32;
                    at = end + 1;
                    continue;
                }
                cell.spans.push(Span {
                    start: at as u32,
                    end: end as u32,
                    bold: true,
                    ..Span::default()
                });
            }
            at = end + 1;
        }
    }
    Some(())
}

pub(super) fn put(
    table: &mut Element,
    page: &PageInput,
    row: u32,
    col: u32,
    span: (u32, u32),
    words: Vec<u32>,
) {
    let text = words
        .iter()
        .map(|&i| page.words[i as usize].text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    if !table.cells.is_empty() {
        if table.cells.last().is_some_and(|c| c.row == row) {
            table.text.push_str(" | ");
        } else {
            table.text.push('\n');
        }
    }
    table.text.push_str(&text);
    let bbox = union_all(words.iter().map(|&i| page.words[i as usize].bbox));
    table.words.extend_from_slice(&words);
    table.cells.push(Cell {
        legend_col: None,
        row,
        col,
        rowspan: span.0,
        colspan: span.1,
        header: row < 2,
        text,
        bbox,
        words,
        spans: Vec::new(),
    });
}

// Project bold ranges onto entire printed words before changing separators.
// A split word, rich span or stray body style keeps the source picture intact.
pub(super) fn headers(pic: &Element, page: &PageInput, ids: &[u32]) -> Option<HashSet<u32>> {
    let mut bold = HashSet::new();
    let mut rest = pic.text.as_str();
    let mut spans = pic.spans.iter().peekable();
    let mut active = false;
    for &id in ids {
        rest = rest.trim_start();
        let start = pic.text.len() - rest.len();
        let after = rest.strip_prefix(&page.words.get(id as usize)?.text)?;
        if after.starts_with(|c: char| !c.is_whitespace()) {
            return None;
        }
        let end = pic.text.len() - after.len();
        if let Some(s) = spans.peek().copied()
            && (s.start as usize) < end
        {
            if (!active && s.start as usize != start)
                || (s.end as usize) < end
                || *s
                    != (Span {
                        start: s.start,
                        end: s.end,
                        bold: true,
                        ..Span::default()
                    })
            {
                return None;
            }
            bold.insert(id);
            active = s.end as usize != end;
            if !active {
                spans.next();
            }
        }
        rest = after;
    }
    if spans.next().is_some() {
        return None;
    }
    if pic.bold {
        if !rest.trim().is_empty() {
            return None;
        }
        bold.extend(ids);
    }
    Some(bold)
}

pub(super) fn read(page: &PageInput, pic: &Element, ink: &[ColorBox]) -> Option<Element> {
    if !(12..=512).contains(&ink.len()) {
        return None;
    }
    let bands = bands(ink, pic.bbox)?;
    let (keys, body) = bands.split_first()?;
    if !(3..=64).contains(&body.len()) {
        return None;
    }
    let word = |i: u32| &page.words[i as usize];
    let ids = &pic.words;
    if page.words.len() > 8192
        || ids.iter().any(|&i| {
            let w = word(i);
            w.origin != Origin::Native
                || !w.scripts.is_empty()
                || w.superscript_start.is_some()
                || w.ink_font.is_some()
        })
    {
        return None;
    }
    let (mut tracks, legend) = legend(keys, &word, ids)?;
    let mut before: Vec<u32> = ids
        .iter()
        .copied()
        .filter(|&i| word(i).bbox.cy() < legend.cy() - legend.h * 0.7)
        .collect();
    line_order(page, &mut before);
    let n = before.len().checked_sub(tracks.len())?;
    let (caption, titles) = before.split_at_mut(n);
    if !caption.is_empty() && word(*caption.last()?).baseline >= word(*titles.first()?).baseline {
        return None;
    }
    position(&mut tracks, body.first()?, page, titles)?;
    let title_base = word(titles[0]).baseline;
    if titles
        .iter()
        .any(|&i| (word(i).baseline - title_base).abs() > legend.h * 0.4)
        || !(0.0..=4.0 * legend.h).contains(&(legend.y - title_base))
    {
        return None;
    }
    let mut top = caption.to_vec();
    top.extend_from_slice(titles);
    top.extend(tracks.iter().flat_map(|g| g.names.iter().copied()));
    let bold = headers(pic, page, &top)?;
    let rows: Vec<Row> = body
        .iter()
        .map(|band| row(page, &tracks, band, ids))
        .collect::<Option<_>>()?;
    // A label from a separate left-hand chart must not complete an
    // otherwise unlabeled row. Look for one shared label column.
    let labels = rows
        .iter()
        .map(|row| {
            row.label
                .iter()
                .map(|&id| word(id).bbox)
                .reduce(|a, b| a.union(&b))
        })
        .collect::<Option<Vec<_>>>()?;
    let first = labels.first()?;
    let left = tracks.first()?.bbox;
    let slack = 0.18 * left.h + 0.25;
    if (!labels.iter().all(|r| (r.x - first.x).abs() <= slack)
        && !labels
            .iter()
            .all(|r| (r.right() - first.right()).abs() <= slack))
        || labels.iter().all(|r| left.x - r.right() > 2.0 * left.h)
    {
        return None;
    }
    let k = tracks.first()?.keys.len();
    let mut table = element(pic.page, Role::Table, pic.bbox);
    table.source_figure = Some(pic.id.clone());
    table.id = format!("{}-values", pic.id);
    table.font_size = pic.font_size;
    table.rows = 2 + rows.len() as u32;
    table.cols = 1 + (k * tracks.len()) as u32;
    put(&mut table, page, 0, 0, (2, 1), caption.to_vec());
    for (j, t) in tracks.iter().enumerate() {
        put(
            &mut table,
            page,
            0,
            1 + (j * k) as u32,
            (1, k as u32),
            vec![t.title],
        );
    }
    for (i, key) in tracks.iter().flat_map(|t| t.names.iter()).enumerate() {
        put(&mut table, page, 1, 1 + i as u32, (1, 1), vec![*key]);
    }
    let mut labels = HashSet::new();
    for (j, row) in rows.into_iter().enumerate() {
        let i = j as u32 + 2;
        if row.label.iter().any(|&id| word(id).origin == Origin::Ocr) {
            table.origin = Origin::Ocr;
            for &id in &row.label {
                table.confidence = table.confidence.min(word(id).confidence);
            }
        }
        put(&mut table, page, i, 0, (1, 1), row.label);
        let name = &table.cells.last()?.text;
        if !name.chars().any(char::is_alphabetic) || !labels.insert(name.clone()) {
            return None;
        }
        for (col, value) in row.values.into_iter().enumerate() {
            put(
                &mut table,
                page,
                i,
                1 + col as u32,
                (1, 1),
                value.into_iter().collect(),
            );
        }
    }
    // Neither partial geometry nor a duplicate assignment may release
    // ownership of the original picture text.
    let assigned: HashSet<_> = table.words.iter().copied().collect();
    if assigned.len() != ids.len()
        || assigned.len() != table.words.len()
        || !ids.iter().all(|i| assigned.contains(i))
        || page.words.iter().enumerate().any(|(i, w)| {
            !w.hidden
                && w.excluded.is_none()
                && pic.bbox.contains_center(&w.bbox)
                && !assigned.contains(&(i as u32))
        })
    {
        return None;
    }
    let mut printed = pic
        .text
        .split_whitespace()
        .take(ids.len() + 1)
        .collect::<Vec<_>>();
    let mut words = ids
        .iter()
        .map(|&i| word(i).text.as_str())
        .collect::<Vec<_>>();
    printed.sort_unstable();
    words.sort_unstable();
    if printed != words {
        return None;
    }
    style_headers(&mut table, page, &bold)?;
    Some(table)
}
