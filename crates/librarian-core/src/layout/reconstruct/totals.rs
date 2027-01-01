//! Adjacent vertical plots can share a baseline without sharing a unit.
//! Retain the axes and key as figure text. Only a number printed above
//! a complete column can become its total. Never infer a segment value.
use super::{
    Element, Font, Origin, PageInput, Rect, Role, Word, bars, element, non_space_chars, stacked,
    union_all,
};
use std::collections::{HashMap, HashSet};

struct Plot {
    area: Rect,
    ticks: Vec<u32>,
    step: f32,
    percent: bool,
    em: f32,
}

fn number(word: &Word, percent: bool) -> Option<f32> {
    let s = if percent {
        word.text.strip_suffix('%')?
    } else {
        &word.text
    };
    if s.is_empty()
        || s.len() > 16
        || s.ends_with('.')
        || !s.bytes().all(|c| c.is_ascii_digit() || c == b'.')
    {
        return None;
    }
    s.parse::<f32>()
        .ok()
        .filter(|n| n.is_finite() && (!percent || *n <= 100.))
}

// Only the plot or figure backing can extend behind print. A small
// correction rectangle can hide part of a digit even if its native reading
// still agrees with the original column height.
pub(super) fn encloses(outer: Rect, inner: Rect) -> bool {
    outer.x <= inner.x
        && outer.y <= inner.y
        && outer.right() >= inner.right()
        && outer.bottom() >= inner.bottom()
}

fn sides(page: &PageInput, cap: Rect, start: f32, end: f32) -> bool {
    [cap.x, cap.right()].iter().all(|x| {
        page.rules.iter().any(|r| {
            r.w <= 1.
                && (r.cx() - x).abs() < 0.6
                && (r.y - start).abs() < 0.6
                && (r.bottom() - end).abs() < 0.6
        })
    })
}

// A second row under the categories might be their continuation. Retain
// a shared key only when each group starts beside a square of its own.
fn keyed(page: &PageInput, w: &Word) -> bool {
    let beside = |r: Rect| {
        let em = w.size;
        (0. ..=em).contains(&(w.bbox.x - r.right()))
            && (0.65 * em..=1.5 * em).contains(&r.w)
            && (r.w - r.h).abs() <= 0.15 * em
            && (r.cy() - w.bbox.cy()).abs() < 0.3 * em
    };
    if page.fills.iter().any(|r| beside(*r)) {
        return true;
    }
    let Some(cap) = page
        .rules
        .iter()
        .find(|cap| cap.h <= 1. && beside(Rect::new(cap.x, cap.cy(), cap.w, cap.w)))
    else {
        return false;
    };
    let bottom = cap.cy() + cap.w;
    sides(page, *cap, cap.cy(), bottom)
        && page.rules.iter().any(|end| {
            end.h <= 1.
                && (cap.x - end.x).abs() < 0.5
                && (cap.w - end.w).abs() < 0.5
                && (end.cy() - bottom).abs() < 0.5
        })
}

pub(super) fn ruled_ticks(page: &PageInput, ids: &[u32], zero: &Word) -> Option<Vec<u32>> {
    Some(Plot::read(page, ids, zero)?.ticks)
}

impl Plot {
    fn read(page: &PageInput, ids: &[u32], zero: &Word) -> Option<Self> {
        let em = zero.size;
        let z = zero.bbox;
        let percent = zero.text.ends_with('%');
        let mut ticks: Vec<_> = ids
            .iter()
            .copied()
            .filter(|&i| {
                let w = &page.words[i as usize];
                (w.bbox.right() - z.right()).abs() < 0.25 * em && number(w, percent).is_some()
            })
            .collect();
        let step = bars::calibrate(page, &mut ticks, bars::Axis::Up, -z.cy(), |w| {
            number(w, percent)
        })?;
        let top = page.words[*ticks.last()? as usize].bbox.cy();
        let mut axes = page.rules.iter().filter(|r| {
            r.w <= 1.
                && (0.0..=1.6 * em).contains(&(r.cx() - z.right()))
                && (r.bottom() - z.cy()).abs() <= 1.5
                && (r.y - top).abs() <= 1.5
        });
        let axis = axes.next()?;
        if axes.next().is_some() {
            return None;
        }
        // Every tick must have an actual horizontal rule of the same width.
        let mut edge: Option<f32> = None;
        for &i in &ticks {
            let y = page.words[i as usize].bbox.cy();
            let mut found = false;
            for line in &page.rules {
                if line.h <= 1.
                    && line.w >= 7. * em
                    && (line.x - axis.cx()).abs() <= 1.5
                    && (line.cy() - y).abs() <= 1.5
                {
                    if (line.right() - *edge.get_or_insert(line.right())).abs() > 1.5 {
                        return None;
                    }
                    found = true;
                }
            }
            if !found {
                return None;
            }
        }
        let area = Rect::from_edges(axis.cx(), top, edge?, z.cy());
        Some(Self {
            area,
            ticks,
            step,
            percent,
            em,
        })
    }

    // Group outlines into continuous vertical columns. A horizontal
    // ruling alone or a floating box is insufficient evidence.
    fn columns(&self, page: &PageInput) -> Option<Vec<Rect>> {
        let grid = self.area;
        let inside =
            |r: &Rect| grid.grow(1.).contains_center(r) && r.w >= self.em && r.w <= 0.58 * grid.w;
        let mut columns = Vec::new();
        for r in &page.fills {
            if grid.intersection_area(r) <= 0. || encloses(*r, grid) {
                continue;
            }
            if !inside(r) || (r.bottom() - grid.bottom()).abs() > 1. {
                return None;
            }
            columns.push(*r);
        }
        let mut cross: Vec<_> = page
            .rules
            .iter()
            .copied()
            .filter(|r| inside(r) && r.h <= 1.)
            .collect();
        cross.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
        for stack in cross.chunk_by(|a, b| (a.x - b.x).abs() < 0.5) {
            let cap = stack.first()?;
            let base = stack.last()?;
            if (base.cy() - grid.bottom()).abs() > 1.
                || stack
                    .iter()
                    .any(|r| (cap.x - r.x).abs() > 0.5 || (cap.right() - r.right()).abs() > 0.5)
            {
                return None;
            }
            for pair in stack.windows(2) {
                let (start, end) = (pair[0].cy(), pair[1].cy());
                if end - start <= 0.5 {
                    continue;
                }
                if !sides(page, *cap, start, end) {
                    return None;
                }
            }
            columns.push(Rect::from_edges(cap.x, cap.cy(), cap.right(), base.cy()));
        }
        columns.sort_by(|a, b| a.x.total_cmp(&b.x));
        let width = columns.first()?.w;
        if !(2..=16).contains(&columns.len()) {
            return None;
        }
        // No extra upright strokes or short horizontal marks inside a plot.
        // In particular do not ignore a second, narrower series.
        for r in page.rules.iter().filter(|r| grid.contains_center(r)) {
            if r.w <= 1. {
                if (r.cx() - grid.x).abs() > 1.5
                    && !columns.iter().any(|col| {
                        ((r.cx() - col.x).abs() < 0.6 || (r.cx() - col.right()).abs() < 0.6)
                            && r.y >= col.y - 0.6
                            && r.bottom() <= col.bottom() + 0.6
                    })
                {
                    return None;
                }
            } else if !(inside(r)
                || ((r.x - grid.x).abs() <= 1.5 && (r.right() - grid.right()).abs() <= 1.5))
            {
                return None;
            }
        }

        if columns.iter().any(|r| {
            r.x <= grid.x
                || r.right() >= grid.right()
                || r.h < self.em
                || r.y < grid.y - 1.
                || (r.w - width).abs() > 0.05 * width
        }) || columns
            .windows(2)
            .any(|r| r[1].x - r[0].right() < 0.35 * self.em)
        {
            return None;
        }
        Some(columns)
    }

    fn table(
        &self,
        page: &PageInput,
        fonts: &[Font],
        pic: &Element,
        part: usize,
        owned: &mut HashSet<u32>,
    ) -> Option<Element> {
        let bounds = self.area;
        let word = |i: u32| &page.words[i as usize];
        let inside = |b: Rect| b.x >= bounds.x && b.right() <= bounds.right();
        let mut heading = Vec::new();
        for &i in &pic.words {
            let w = word(i);
            if inside(w.bbox) && w.bbox.bottom() < bounds.y && fonts.get(w.font as usize)?.bold {
                heading.push(i);
            }
        }
        heading.sort_by(|&a, &b| word(a).baseline.total_cmp(&word(b).baseline));
        let mut lines = 0;
        for line in heading.chunk_by_mut(|&a, &b| word(a).line == word(b).line) {
            line.sort_by(|&a, &b| word(a).bbox.x.total_cmp(&word(b).bbox.x));
            let r = union_all(line.iter().map(|&i| word(i).bbox));
            if (r.cx() - bounds.cx()).abs() > 0.55 * self.em || bounds.y - r.y > 5. * self.em {
                return None;
            }
            lines += 1;
        }
        if !(1..=3).contains(&lines) {
            return None;
        }
        let columns = self.columns(page)?;
        let mut t = element(pic.page, Role::Table, bounds);
        t.id = format!("{}-totals-{}", pic.id, part + 1);
        t.source_figure = Some(pic.id.clone());
        t.font_size = self.em;
        t.rows = columns.len() as u32 + 1;
        t.cols = 2;
        stacked::put(&mut t, page, 0, 0, (1, 1), Vec::new());
        stacked::put(&mut t, page, 0, 1, (1, 1), heading);
        let mut names = HashSet::new();
        let mut level: Option<f32> = None;
        for (at, col) in columns.iter().enumerate() {
            let centered = |r: Rect| (col.cx() - r.cx()).abs() <= 0.35 * self.em;
            let mut top = pic.words.iter().copied().filter(|&id| {
                let b = word(id).bbox;
                centered(b) && (-0.25 * self.em..=1.0 * self.em).contains(&(col.y - b.bottom()))
            });
            let value = top.next()?;
            let measure = word(value);
            let printed = number(measure, self.percent)?;
            // Corroborate the printed precision. No rounding of cell text.
            let places = measure
                .text
                .trim_end_matches('%')
                .split_once('.')
                .map_or(0, |(_, s)| s.len().min(6));
            let tolerance =
                (0.5 * self.step * 10f32.powi(-(places as i32))).min(0.3 * self.em) + 0.8;
            if top.next().is_some()
                || printed <= 0.
                || (col.h - printed * self.step).abs() > tolerance
            {
                return None;
            }
            let mut label: Vec<_> = pic
                .words
                .iter()
                .copied()
                .filter(|&id| {
                    let r = word(id).bbox;
                    r.cx() >= col.x
                        && r.cx() <= col.right()
                        && (0.0..=2. * self.em).contains(&(r.y - bounds.bottom()))
                })
                .collect();
            let first = word(*label.first()?);
            if label.iter().any(|&i| word(i).line != first.line)
                || (first.baseline - *level.get_or_insert(first.baseline)).abs() > 0.25 * self.em
                || !centered(union_all(label.iter().map(|&i| word(i).bbox)))
            {
                return None;
            }
            label.sort_by(|&a, &b| word(a).bbox.x.total_cmp(&word(b).bbox.x));
            if !label
                .iter()
                .any(|&i| word(i).text.contains(char::is_alphabetic))
                || !names.insert(
                    label
                        .iter()
                        .map(|&i| word(i).text.as_str())
                        .collect::<Vec<_>>(),
                )
            {
                return None;
            }
            for (index, ids) in [(0, label), (1, vec![value])] {
                stacked::put(&mut t, page, at as u32 + 1, index, (1, 1), ids);
                t.cells.last_mut()?.header = false;
            }
        }
        if t.words
            .iter()
            .chain(&self.ticks)
            .any(|id| !owned.remove(id))
        {
            return None;
        }
        t.bbox = union_all(t.words.iter().map(|&i| word(i).bbox)).union(&bounds);
        stacked::style_values(&mut t, page, fonts)?;
        Some(t)
    }
}

fn split(page: &PageInput, fonts: &[Font], pic: &Element) -> Option<Vec<Element>> {
    if !(16..=384).contains(&pic.words.len())
        || pic.source_figure.is_some()
        || !pic.cells.is_empty()
        || page.unopened
        || page.blank_text_preview
        || !page.covered_text.is_empty()
        || page
            .drawings
            .iter()
            .any(|b| b.intersection_area(&pic.bbox) > 0.)
        || !bars::checked_paint(page, pic.bbox)
        || page
            .images
            .iter()
            .any(|img| img.intersection_area(&pic.bbox) > 0.)
        || pic.spans.iter().any(|s| {
            !s.bold
                || s.italic
                || s.underline
                || s.strikeout
                || s.superscript
                || s.subscript
                || s.code
                || s.highlight
                || s.overprint
                || s.link.is_some()
        })
    {
        return None;
    }
    let mut zeros = Vec::new();
    let mut chars = 0;
    let mut owned = HashSet::new();
    for &i in &pic.words {
        let w = page.words.get(i as usize)?;
        if !owned.insert(i)
            || w.origin != Origin::Native
            || w.rotated
            || w.leftward
            || w.hidden
            || w.excluded.is_some()
            || w.ink_font.is_some()
            || w.hyphen
            || w.has_glyph_readings()
            || !w.marks.is_empty()
            || w.superscript_start.is_some()
            || !w.scripts.is_empty()
            || w.text.is_empty()
            || fonts.get(w.font as usize)?.italic
            || !w.bbox.finite()
            || !(3.0..=72.0).contains(&w.size)
            || !pic.bbox.contains_center(&w.bbox)
        {
            return None;
        }
        chars += non_space_chars(&w.text);
        if matches!(w.text.as_str(), "0" | "0%") {
            if zeros.len() >= 4 {
                return None;
            }
            zeros.push(w);
        }
    }
    if zeros.len() < 2 || chars != non_space_chars(&pic.text) {
        return None;
    }
    let mut plots = zeros
        .into_iter()
        .map(|w| Plot::read(page, &pic.words, w))
        .collect::<Option<Vec<_>>>()?;
    plots.sort_by(|a, b| a.area.x.total_cmp(&b.area.x));
    let base = plots[0].area;
    if plots
        .windows(2)
        .any(|pair| pair[1].area.x <= pair[0].area.right())
        || plots.iter().any(|plot| {
            (plot.area.bottom() - base.bottom()).abs() > 1.5 || (plot.area.y - base.y).abs() > 1.5
        })
    {
        return None;
    }
    if page.words.iter().enumerate().any(|(i, w)| {
        !owned.contains(&(i as u32)) && plots.iter().any(|p| p.area.intersection_area(&w.bbox) > 0.)
    }) || page.fills.iter().any(|r| {
        !encloses(*r, pic.bbox)
            && !plots.iter().any(|p| encloses(*r, p.area))
            && pic
                .words
                .iter()
                .any(|&i| r.intersection_area(&page.words[i as usize].bbox) > 0.)
    }) {
        return None;
    }
    let mut parts = Vec::new();
    let mut notes = Vec::new();
    for (part, plot) in plots.iter().enumerate() {
        parts.push(plot.table(page, fonts, pic, part, &mut owned)?);
        if plot
            .ticks
            .iter()
            .any(|&i| fonts[page.words[i as usize].font as usize].bold)
        {
            return None;
        }
        notes.push(plot.ticks.clone());
    }
    // Preserve a shared legend in its printed order. Never borrow a
    // category, value or unit from the other panel.
    let word = |i: u32| &page.words[i as usize];
    let mut key: Vec<_> = owned.into_iter().collect();
    if let Some(&one) = key.first() {
        for &i in &key {
            let w = word(i);
            if w.line != word(one).line
                || w.bbox.y < base.bottom() + 2. * w.size
                || w.text.contains(char::is_numeric)
                || fonts.get(w.font as usize)?.bold
            {
                return None;
            }
        }
        key.sort_by(|&a, &b| word(a).bbox.x.total_cmp(&word(b).bbox.x));
        let mut groups = 0;
        for group in key.chunk_by(|&a, &b| word(b).bbox.x - word(a).bbox.right() < word(a).size) {
            if !keyed(page, word(group[0])) {
                return None;
            }
            groups += 1;
        }
        if groups < 2 {
            return None;
        }
        notes.push(key);
    }
    let mut image = pic.clone();
    image.words.clear();
    image.text.clear();
    image.spans.clear();
    for row in notes {
        if !image.text.is_empty() {
            image.text.push('\n');
        }
        for (at, id) in row.into_iter().enumerate() {
            if at > 0 {
                image.text.push(' ');
            }
            image.words.push(id);
            image.text.push_str(&word(id).text);
        }
    }
    parts.insert(0, image);
    Some(parts)
}

pub(super) fn expand(
    elements: &mut Vec<Element>,
    pages: &[PageInput],
    index: &HashMap<u32, usize>,
    fonts: &[Font],
) {
    let mut replacements = Vec::new();
    let mut start = 0;
    for group in elements.chunk_by(|a, b| a.page == b.page) {
        let at = start;
        start += group.len();
        let Some(&p) = index.get(&group[0].page) else {
            continue;
        };
        let page = &pages[p];
        if !(10..=1024).contains(&page.rules.len()) || page.fills.len() > 512 {
            continue;
        }
        let mut pictures = group
            .iter()
            .enumerate()
            .filter(|(_, e)| e.role == Role::Picture);
        let Some((i, pic)) = pictures.next() else {
            continue;
        };
        if pictures.next().is_some()
            || group.iter().enumerate().any(|(j, e)| {
                j != i && e.role != Role::Hidden && e.bbox.intersection_area(&pic.bbox) > 0.
            })
        {
            continue;
        }
        if let Some(parts) = split(page, fonts, pic) {
            replacements.push((at + i, parts));
        }
    }
    if replacements.is_empty() {
        return;
    }
    let mut output = Vec::with_capacity(elements.len() + replacements.len() * 2);
    let mut following = replacements.into_iter().peekable();
    for (i, e) in elements.drain(..).enumerate() {
        if let Some((_, parts)) = following.next_if(|(at, _)| *at == i) {
            output.extend(parts);
        } else {
            output.push(e);
        }
    }
    *elements = output;
}
