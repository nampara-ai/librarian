//! A grouped percentage chart can be paired with a stacked breakdown of
//! one of its series. Require a complete printed reading of both panels.
//! Lengths, colors and sums can reject a reading, never supply a value.
use super::{
    ColorBox, Element, Origin, PageInput, Rect, Role,
    bars::{Axis, checked_paint, declared_group, percent, scale},
    stacked::{headers, put, style_headers},
    union_all,
};
use std::collections::{HashMap, HashSet};

type Ink = [u8; 3];

fn eligible(page: &PageInput, parts: &[Element], area: Rect) -> Option<HashSet<u32>> {
    if page.rendered_boxes.is_empty() || !checked_paint(page, area) || !declared_group(page, area) {
        return None;
    }
    let mut ids = HashSet::new();
    for e in parts {
        if e.page != parts[0].page
            || e.origin != Origin::Native
            || e.words.len() > 256
            || e.words.is_empty()
            || e.image_asset.is_some()
            || e.continues
            || e.display
        {
            return None;
        }
        let mut words = Vec::new();
        for &i in &e.words {
            let w = page.words.get(i as usize)?;
            if !ids.insert(i)
                || w.origin != Origin::Native
                || w.hidden
                || w.rotated
                || w.excluded.is_some()
                || w.hyphen
                || w.leftward
                || !w.marks.is_empty()
                || w.has_glyph_readings()
                || !w.scripts.is_empty()
                || w.superscript_start.is_some()
                || w.ink_font.is_some()
                || w.text.is_empty()
                || w.text.len() > 256
                || !w.bbox.finite()
                || w.bbox.w <= 0.
                || w.bbox.h <= 0.
                || !w.size.is_finite()
                || w.size <= 0.
                || !area.contains_center(&w.bbox)
            {
                return None;
            }
            words.push(w.text.as_str());
        }
        if e.role != Role::Table {
            let mut printed = e
                .text
                .split_whitespace()
                .take(words.len() + 1)
                .collect::<Vec<_>>();
            printed.sort_unstable();
            words.sort_unstable();
            if words != printed {
                return None;
            }
        }
    }
    Some(ids)
}

fn keys(page: &PageInput, area: Rect, y: f32) -> Vec<ColorBox> {
    let mut keys = page
        .rendered_boxes
        .iter()
        .copied()
        .filter(|c| area.contains_center(&c.bbox) && c.swatch() && (c.bbox.cy() - y).abs() <= 1.5)
        .collect::<Vec<_>>();
    keys.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
    keys
}

struct Breakdown {
    title: Vec<u32>,
    bold: HashSet<u32>,
    ticks: Vec<u32>,
    categories: Vec<Vec<u32>>,
    labels: Vec<Vec<u32>>,
    values: HashMap<Ink, Vec<u32>>,
}

fn breakdown(
    page: &PageInput,
    pic: &Element,
    original: &Element,
    swatches: &[ColorBox],
    legend_y: f32,
) -> Option<Breakdown> {
    let word = |i: u32| &page.words[i as usize];
    let mut paint: Vec<_> = page
        .rendered_boxes
        .iter()
        .copied()
        .filter(|b| {
            pic.bbox.contains_center(&b.bbox)
                && !swatches.iter().any(|k| k.bbox == b.bbox && k.rgb == b.rgb)
        })
        .collect();
    let n = original.words.len();
    let mut original_ticks = original.words.clone();
    let base = word(*original_ticks.first()?).bbox.cy();
    let top = word(*original_ticks.last()?).bbox.cy();
    let units = scale(page, &mut original_ticks, Axis::Up, -base)?;
    if percent(word(*original_ticks.last()?))? != 100. || top >= base {
        return None;
    }
    paint.sort_by(|a, b| a.bbox.cx().total_cmp(&b.bbox.cx()));
    let first = paint.first()?.bbox;
    let mut groups = Vec::<Vec<ColorBox>>::new();
    for b in paint {
        if (b.bbox.w - first.w).abs() > 0.6 || b.bbox.y < top - 1. || b.bbox.bottom() > base + 1. {
            return None;
        }
        if let Some(last) = groups.last_mut()
            && (b.bbox.cx() - last[0].bbox.cx()).abs() <= 0.5
        {
            last.push(b);
        } else {
            if groups.last().is_some_and(|g| g[0].bbox.right() >= b.bbox.x) {
                return None;
            }
            groups.push(vec![b]);
        }
    }
    let count = groups.len();
    if !(2..=8).contains(&count) {
        return None;
    }
    for group in &mut groups {
        group.sort_by(|a, b| b.bbox.y.total_cmp(&a.bbox.y));
        if !(3..=12).contains(&group.len())
            || (group[0].bbox.bottom() - base).abs() > 1.
            || (group.last()?.bbox.y - top).abs() > 1.
            || group
                .windows(2)
                .any(|p| (p[0].bbox.y - p[1].bbox.bottom()).abs() > 0.5)
        {
            return None;
        }
    }
    let mut title = Vec::new();
    let mut ticks = Vec::new();
    let mut labels = vec![vec![]; swatches.len()];
    let mut categories = vec![vec![]; count];
    let mut values = HashMap::<Ink, Vec<u32>>::new();
    let mut marks = vec![Vec::new(); count];
    for &id in &pic.words {
        let w = word(id);
        let r = w.bbox;
        if (r.cy() - legend_y).abs() <= 0.6 * swatches[0].bbox.h {
            let slot = swatches.partition_point(|c| c.bbox.right() <= r.x + 0.5);
            if slot == 0
                || swatches
                    .get(slot)
                    .is_some_and(|s| r.right() > s.bbox.x + 0.5)
            {
                return None;
            }
            labels[slot - 1].push(id);
        } else if r.bottom() < top - 0.3 * w.size {
            title.push(id);
        } else if r.right() < first.x && r.cy() < base + 0.5 * w.size && r.cy() > top - 0.5 * w.size
        {
            ticks.push(id);
        } else {
            let column = groups
                .iter()
                .position(|g| (g[0].bbox.cx() - r.cx()).abs() < 0.5 * first.w)?;
            if r.y > base && r.bottom() < legend_y {
                categories[column].push(id);
            } else {
                percent(w)?;
                if (r.cx() - groups[column][0].bbox.cx()).abs() > 0.5 * w.size {
                    return None;
                }
                marks[column].push(id);
            }
        }
    }
    if ticks.len() != n
        || title.is_empty()
        || (scale(page, &mut ticks, Axis::Up, -base)? - units).abs() > 0.01
        || !ticks.iter().zip(&original_ticks).all(|(&a, &b)| {
            word(a).text == word(b).text && (word(a).bbox.cy() - word(b).bbox.cy()).abs() <= 1.
        })
    {
        return None;
    }
    for line in labels
        .iter_mut()
        .chain(&mut categories)
        .chain(std::iter::once(&mut title))
    {
        let y = word(*line.first()?).bbox.cy();
        if line
            .iter()
            .any(|&i| (word(i).bbox.cy() - y).abs() > 0.4 * word(i).size)
        {
            return None;
        }
        line.sort_by(|&a, &b| word(a).bbox.x.total_cmp(&word(b).bbox.x));
    }
    let bold = headers(pic, page, &title)?;
    for (label, key) in labels.iter().zip(swatches) {
        if word(label[0]).bbox.x - key.bbox.right() > 2. * key.bbox.w {
            return None;
        }
    }
    for (col, (bars, ids)) in groups.iter().zip(&mut marks).enumerate() {
        ids.sort_by(|&a, &b| word(b).bbox.cy().total_cmp(&word(a).bbox.cy()));
        if ids.len() != bars.len() || bars.len() != groups[0].len() {
            return None;
        }
        for ((bar, &id), seed) in bars.iter().zip(ids.iter()).zip(&groups[0]) {
            let w = word(id);
            let y = w.bbox.cy();
            if bar.rgb != seed.rgb
                || y < bar.bbox.y - 0.3 * w.size
                || y > bar.bbox.bottom() + 0.3 * w.size
                || (bar.bbox.h - percent(w)? * units).abs() > 0.65 * units + 0.2
            {
                return None;
            }
            let track = values.entry(bar.rgb).or_default();
            if track.len() != col {
                return None;
            }
            track.push(id);
        }
    }
    Some(Breakdown {
        title,
        bold,
        ticks,
        categories,
        labels,
        values,
    })
}

fn read(parts: &[Element], page: &PageInput) -> Option<(Element, Element)> {
    let [caption, left, grid, right] = parts else {
        return None;
    };
    if !matches!(caption.role, Role::Paragraph | Role::Heading)
        || left.role != Role::Picture
        || grid.role != Role::Table
        || right.role != Role::Picture
        || grid.source_figure.as_ref() != Some(&left.id)
        || grid.bbox != left.bbox
        || grid.id != format!("{}-values", left.id)
        || left.bbox.right() > right.bbox.x
        || right.bbox.x - left.bbox.right() > 0.25 * left.bbox.w
        || !(3..=9).contains(&grid.rows)
        || !(3..=9).contains(&grid.cols)
        || grid.cells.len() != (grid.rows * grid.cols) as usize
        || left.bold
        || !left.spans.is_empty()
        || grid.bold
        || !grid.spans.is_empty()
        || grid
            .cells
            .iter()
            .any(|c| !c.spans.is_empty() || c.legend_col.is_some())
        || page.rendered_boxes.len() > 512
    {
        return None;
    }
    let area = caption.bbox.union(&left.bbox).union(&right.bbox);
    let mut ids = eligible(page, parts, area)?;
    let mut bold = headers(caption, page, &caption.words)?;
    let word = |i: u32| &page.words[i as usize];
    let text = |line: &[u32]| {
        line.iter()
            .map(|&id| word(id).text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let bbox = |line: &[u32]| union_all(line.iter().map(|&id| word(id).bbox));
    let n = grid.rows as usize - 1;
    let k = grid.cols as usize - 1;
    let body = grid.cells.chunks_exact(k + 1).skip(1);
    let legend_y = bbox(&grid.cells[1].words).cy();
    let broad = keys(page, left.bbox, legend_y);
    let extra = keys(page, right.bbox, legend_y);
    if broad.len() != k || !(2..=8).contains(&extra.len()) {
        return None;
    }
    let detail = breakdown(page, right, left, &extra, legend_y)?;
    let title = bbox(&detail.title);
    if detail.categories.len() != n
        || detail.values.len() != k - 1 + extra.len()
        || (caption.bbox.cy() - title.cy()).abs() > 0.5 * title.h
        || (caption.bbox.cx() - left.bbox.cx()).abs() > left.bbox.w * 0.2
        || (title.cx() - right.bbox.cx()).abs() > right.bbox.w * 0.2
        || text(&detail.title) == text(&caption.words)
    {
        return None;
    }
    let mut colors = HashSet::new();
    if broad.iter().chain(&extra).any(|b| !colors.insert(b.rgb)) {
        return None;
    }
    let missing = 1 + broad
        .iter()
        .position(|b| !detail.values.contains_key(&b.rgb))?;
    if extra.iter().any(|b| !detail.values.contains_key(&b.rgb))
        || broad
            .iter()
            .filter(|b| !detail.values.contains_key(&b.rgb))
            .count()
            != 1
    {
        return None;
    }
    // Redundant printed evidence: the named aggregate is the one absent
    // series. Reject even an exact arithmetic match without the title.
    let name = grid.cells[missing].text.to_lowercase();
    if name.trim().is_empty()
        || !text(&detail.title)
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .windows(name.split_whitespace().count())
            .any(|w| w.join(" ") == name)
    {
        return None;
    }
    for (i, row) in body.clone().enumerate() {
        if row[0].text != text(&detail.categories[i])
            || (bbox(&row[0].words).cy() - bbox(&detail.categories[i]).cy()).abs() > 1.5
        {
            return None;
        }
        for (j, b) in broad.iter().enumerate() {
            let [id] = row[j + 1].words.as_slice() else {
                return None;
            };
            let v = percent(word(*id))?;
            if j + 1 == missing {
                let mut sum = 0.;
                for key in &extra {
                    sum += percent(word(detail.values.get(&key.rgb)?[i]))?;
                }
                if (v - sum).abs() > 1. {
                    return None;
                }
            } else if word(*id).text != word(detail.values.get(&b.rgb)?[i]).text {
                return None;
            }
        }
    }
    // A single physical table keeps each legend owned by its printed
    // words. Cells without a mark in this panel stay empty.
    let mut table = grid.clone();
    table.words.clear();
    table.cells.clear();
    table.text.clear();
    table.bbox = area;
    table.rows = (2 + k + extra.len()) as u32;
    table.cols = (1 + 2 * n) as u32;
    put(&mut table, page, 0, 0, (2, 1), vec![]);
    put(&mut table, page, 0, 1, (1, n as u32), caption.words.clone());
    put(
        &mut table,
        page,
        0,
        1 + n as u32,
        (1, n as u32),
        detail.title,
    );
    for (i, words) in body
        .clone()
        .map(|r| r[0].words.clone())
        .chain(detail.categories)
        .enumerate()
    {
        put(&mut table, page, 1, 1 + i as u32, (1, 1), words);
    }
    let mut names = HashSet::new();
    for (j, key) in broad.iter().chain(&extra).enumerate() {
        let row = 2 + j as u32;
        let name = if j < k {
            &grid.cells[j + 1].words
        } else {
            &detail.labels[j - k]
        };
        if name.is_empty() || !names.insert(text(name)) {
            return None;
        }
        put(&mut table, page, row, 0, (1, 1), name.clone());
        for (i, cells) in body.clone().enumerate() {
            let words = if j < k {
                cells[j + 1].words.clone()
            } else {
                Vec::new()
            };
            put(&mut table, page, row, 1 + i as u32, (1, 1), words);
        }
        for i in 0..n {
            let words = detail
                .values
                .get(&key.rgb)
                .map(|line| vec![line[i]])
                .unwrap_or_default();
            put(&mut table, page, row, 1 + (n + i) as u32, (1, 1), words);
        }
    }
    bold.extend(detail.bold);
    style_headers(&mut table, page, &bold)?;
    let mut picture = left.clone();
    picture.words.extend(detail.ticks);
    picture.text = text(&picture.words);
    picture.bbox = area;
    if !picture
        .words
        .iter()
        .chain(&table.words)
        .all(|v| ids.remove(v))
        || !ids.is_empty()
    {
        return None;
    }
    Some((picture, table))
}

pub(super) fn expand(
    elements: &mut Vec<Element>,
    pages: &[PageInput],
    index: &HashMap<u32, usize>,
) {
    if !pages.iter().any(|p| !p.rendered_boxes.is_empty()) {
        return;
    }
    let mut changes = HashMap::new();
    for (i, parts) in elements.windows(4).enumerate() {
        if parts[2].role == Role::Table
            && let Some(&p) = index.get(&parts[0].page)
            && let Some(pair) = read(parts, &pages[p])
        {
            changes.insert(i, pair);
        }
    }
    if changes.is_empty() {
        return;
    }
    let mut out = Vec::with_capacity(elements.len());
    let mut iter = std::mem::take(elements).into_iter().enumerate();
    while let Some((i, e)) = iter.next() {
        if let Some((picture, table)) = changes.remove(&i) {
            out.extend([picture, table]);
            iter.nth(2);
        } else {
            out.push(e);
        }
    }
    *elements = out;
}
