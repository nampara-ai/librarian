//! Read small groups of horizontal bar panels with a shared year key.
//! The unit belongs to the heading. Each value still needs its own printed
//! word. A missing mark can confirm a printed zero but never supply one.
use super::{
    ColorBox, Element, Font, Origin, PageInput, Rect, Role, Span, bars, element, union_all,
};
use std::collections::{HashMap, HashSet};

struct Plot {
    keys: [ColorBox; 2],
    starts: Vec<f32>,
    bands: Vec<f32>,
    marks: Vec<Vec<Option<Rect>>>,
    height: f32,
}

fn clusters(mut values: Vec<f32>, tolerance: f32) -> Vec<f32> {
    values.sort_by(f32::total_cmp);
    values.dedup_by(|a, b| (*a - *b).abs() <= tolerance);
    values
}

impl Plot {
    fn read(page: &PageInput, area: Rect) -> Option<Self> {
        if !(12..=512).contains(&page.color_boxes.len())
            || page.paint_observations.is_empty()
            || !bars::checked_paint(page, area)
        {
            return None;
        }
        let local = |m: &ColorBox| area.contains_center(&m.bbox);
        // The intersection of the two sets of supported endpoint rows
        // has at least left+right-rows members, even in the worst case.
        // Require a majority across the same rows, not opposing fragments.
        if page
            .paint_observations
            .iter()
            .filter(|check| local(&check.declared))
            .any(|c| {
                !inside(area, c.declared.bbox)
                    || (c.left + c.right) * 2 <= c.rows * 3
                    || c.matching * 5 < c.samples * 4
            })
        {
            return None;
        }
        let marks = |m: &ColorBox| (m.bbox, m.rgb);
        let mut paint: Vec<_> = page.color_boxes.iter().copied().filter(local).collect();
        if paint.len() < 12
            || !paint.iter().map(marks).eq(page
                .rendered_boxes
                .iter()
                .copied()
                .filter(local)
                .map(|m| marks(&m)))
            || !paint.iter().map(marks).eq(page
                .paint_observations
                .iter()
                .map(|m| m.declared)
                .filter(local)
                .map(|m| marks(&m)))
        {
            return None;
        }
        paint.sort_unstable_by(|a, b| a.bbox.cy().total_cmp(&b.bbox.cy()));
        let mut keys = [paint[0], paint[1]];
        keys.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
        let [a, b] = keys;
        let bars = &paint[2..];
        let h = bars[0].bbox.h;
        if !a.swatch()
            || !b.swatch()
            || a.rgb == b.rgb
            || (a.bbox.cy() - b.bbox.cy()).abs() > 0.8
            || (a.bbox.h - b.bbox.h).abs() > 0.8
            || a.bbox.right() >= b.bbox.x
            || h < 3.
            || bars[0].bbox.y - b.bbox.bottom() < h
            || bars.iter().any(|m| (m.bbox.h - h).abs() > 0.4)
        {
            return None;
        }
        let starts = clusters(bars.iter().map(|b| b.bbox.x).collect(), 0.5);
        let bands = clusters(bars.iter().map(|b| b.bbox.cy()).collect(), 0.5);
        if !(2..=8).contains(&starts.len())
            || !(6..=128).contains(&bands.len())
            || !bands.len().is_multiple_of(2)
            || starts.windows(2).any(|p| p[1] - p[0] < 3. * h)
            || bands
                .chunks_exact(2)
                .any(|p| (p[1] - p[0] - h).abs() > 0.15 * h)
            || bands[1..].chunks_exact(2).any(|p| p[1] - p[0] < 1.25 * h)
            || bands
                .windows(3)
                .any(|w| ((w[2] - w[0]) - (bands[2] - bands[0])).abs() > 0.15 * h)
        {
            return None;
        }
        let mut marks = vec![vec![None; starts.len()]; bands.len()];
        for mark in bars {
            let r = mark.bbox;
            let i = bands.iter().position(|y| (r.cy() - y).abs() <= 0.5)?;
            let j = starts.iter().position(|x| (r.x - x).abs() <= 0.5)?;
            if mark.rgb != keys[i % 2].rgb
                || starts.get(j + 1).is_some_and(|x| r.right() >= *x)
                || marks[i][j].replace(r).is_some()
            {
                return None;
            }
        }
        Some(Self {
            keys,
            starts,
            bands,
            marks,
            height: h,
        })
    }

    // Require one common scale with a tight majority, allowing rounding of
    // individual printed percentages by at most one unit.
    fn corroborate(&self, values: &[Vec<u32>], page: &PageInput) -> Option<()> {
        let mut pairs = Vec::new();
        let mut series = vec![Vec::new(); self.starts.len() * 2];
        let h = self.height;
        for (i, line) in values.iter().enumerate() {
            if line.len() != self.starts.len() {
                return None;
            }
            for (j, id) in line.iter().enumerate() {
                let w = &page.words[*id as usize];
                let r = w.bbox;
                if w.text.len() > 3
                    || !w.text.bytes().all(|c| c.is_ascii_digit())
                    || r.x < self.starts[j] - 0.5
                    || self.starts.get(j + 1).is_some_and(|x| r.right() >= *x)
                {
                    return None;
                }
                let val = w.text.parse::<u32>().ok()?;
                match (val, self.marks[i][j]) {
                    (0, None) if w.text == "0" && (r.x - self.starts[j]).abs() <= 0.15 * h => {}
                    (1..=100, Some(bar)) if !w.text.starts_with('0') => {
                        let gap = (r.x - bar.right()).max(bar.right() - r.right());
                        if !(0.0..=0.45 * h).contains(&gap) {
                            return None;
                        }
                        series[j * 2 + i % 2].push((val as f32, bar.w));
                        pairs.push((val as f32, bar.w));
                    }
                    _ => return None,
                }
            }
        }
        let mut scales: Vec<_> = pairs.iter().map(|(v, width)| width / v).collect();
        scales.sort_unstable_by(f32::total_cmp);
        let unit = *scales.get(scales.len() / 2)?;
        let residual = |&(v, width): &(f32, f32)| (width / unit - v).abs();
        if unit < 0.25
            || !unit.is_finite()
            || series.iter().any(|s| {
                s.len() < 2 || s.iter().filter(|p| residual(p) <= 0.1).count() * 2 <= s.len()
            })
            || pairs.iter().any(|p| residual(p) > 1.)
            || pairs.iter().filter(|p| residual(p) <= 0.1).count() * 5 < pairs.len() * 4
        {
            return None;
        }
        Some(())
    }
}

// The words are sorted here only after checking a single, disjoint source
// region. The layout's column order need not be the chart's reading order.
fn same_line(ids: &[u32], page: &PageInput, h: f32) -> Option<()> {
    let bbox = |i: u32| page.words[i as usize].bbox;
    let y = bbox(*ids.first()?).cy();
    if ids.iter().any(|&id| (bbox(id).cy() - y).abs() > 0.3 * h)
        || ids
            .windows(2)
            .any(|p| !(-0.5..=h).contains(&(bbox(p[1]).x - bbox(p[0]).right())))
    {
        return None;
    }
    Some(())
}

struct Labels {
    years: [u32; 2],
    panels: Vec<Vec<u32>>,
    categories: Vec<Vec<u32>>,
    values: Vec<Vec<u32>>,
}

impl Plot {
    fn labels(&self, page: &PageInput, mut ids: Vec<u32>) -> Option<Labels> {
        let word = |id: u32| &page.words[id as usize];
        ids.sort_unstable_by(|&a, &b| word(a).bbox.x.total_cmp(&word(b).bbox.x));
        let h = self.height;
        let top = self.keys[0].bbox.cy();
        let mut keys = Vec::new();
        let mut panels = vec![Vec::new(); self.starts.len()];
        let mut categories = vec![Vec::new(); self.bands.len() / 2];
        let mut values = vec![Vec::new(); self.bands.len()];
        for id in ids {
            let r = word(id).bbox;
            if (r.cy() - top).abs() < 0.45 * self.keys[0].bbox.h {
                let key = self.keys.get(keys.len())?.bbox;
                let s = &word(id).text;
                if s.len() != 4
                    || !s.bytes().all(|c| c.is_ascii_digit())
                    || !(0.0..=key.w).contains(&(r.x - key.right()))
                    || self
                        .keys
                        .get(keys.len() + 1)
                        .is_some_and(|next| r.right() >= next.bbox.x)
                    || r.right() >= self.starts[0]
                {
                    return None;
                }
                keys.push(id);
            } else if r.y > self.keys[0].bbox.bottom() && r.bottom() < self.bands[0] - h * 0.5 {
                let j = self
                    .starts
                    .partition_point(|&x| x <= r.x + 0.5)
                    .checked_sub(1)?;
                if self.starts.get(j + 1).is_some_and(|x| r.right() >= *x) {
                    return None;
                }
                panels[j].push(id);
            } else if r.right() < self.starts[0] {
                let j = self
                    .bands
                    .chunks_exact(2)
                    .position(|p| (r.cy() - (p[0] + p[1]) * 0.5).abs() <= 0.4 * h)?;
                categories[j].push(id);
            } else {
                let j = self
                    .bands
                    .iter()
                    .position(|&y| (r.cy() - y).abs() <= 0.22 * h)?;
                values[j].push(id);
            }
        }
        let years: [u32; 2] = keys.try_into().ok()?;
        if word(years[0]).text == word(years[1]).text {
            return None;
        }
        let mut names = HashSet::new();
        let mut title_y = None;
        for (j, panel) in panels.iter().enumerate() {
            same_line(panel, page, h)?;
            let first = word(panel[0]).bbox;
            if (first.x - self.starts[j]).abs() > 0.25 * h
                || (first.cy() - *title_y.get_or_insert(first.cy())).abs() > 0.25 * h
                || !panel
                    .iter()
                    .any(|&id| word(id).text.chars().any(char::is_alphabetic))
            {
                return None;
            }
        }
        for row in &categories {
            same_line(row, page, h)?;
            if (word(row[0]).bbox.x - self.keys[0].bbox.x).abs() > h {
                return None;
            }
        }
        // The common stub must reach into the space immediately beside the
        // first track. An isolated column further left is not evidence.
        if !categories
            .iter()
            .flatten()
            .any(|&id| self.starts[0] - word(id).bbox.right() <= 3. * h)
        {
            return None;
        }
        for ids in panels.iter().chain(&categories) {
            if !names.insert(
                ids.iter()
                    .map(|&id| word(id).text.as_str())
                    .collect::<Vec<_>>(),
            ) {
                return None;
            }
        }
        self.corroborate(&values, page)?;
        Some(Labels {
            years,
            panels,
            categories,
            values,
        })
    }
}

fn inside(outer: Rect, inner: Rect) -> bool {
    inner.finite()
        && outer.contains_point(inner.x, inner.y)
        && outer.contains_point(inner.right(), inner.bottom())
}

// Only coalesce a left-to-right strip of complete panels. Every fragment
// supplies all the labels and marks in at least one track. No fragment
// can borrow a title or a value from another picture.
fn connected(pictures: &[&Element], labels: &Labels, plot: &Plot) -> Option<()> {
    let left = pictures.first()?;
    if labels
        .years
        .iter()
        .chain(labels.categories.iter().flatten())
        .any(|id| !left.words.contains(id))
        || plot.keys.iter().any(|key| !inside(left.bbox, key.bbox))
    {
        return None;
    }
    let mut track = 0;
    for (n, pic) in pictures.iter().enumerate() {
        if n > 0 {
            let prior = pictures[n - 1].bbox;
            if pic.bbox.x < prior.right()
                || (pic.bbox.bottom() - prior.bottom()).abs() > plot.height
            {
                return None;
            }
        }
        let first = track;
        while let Some(names) = labels.panels.get(track) {
            if !pic.words.contains(names.first()?) {
                break;
            }
            if names.iter().any(|id| !pic.words.contains(id))
                || labels
                    .values
                    .iter()
                    .any(|line| !pic.words.contains(&line[track]))
                || plot
                    .marks
                    .iter()
                    .any(|line| line[track].is_some_and(|b| !inside(pic.bbox, b)))
            {
                return None;
            }
            track += 1;
        }
        if track == first {
            return None;
        }
    }
    (track == labels.panels.len()).then_some(())
}

impl Labels {
    fn table(self, pic: &Element, page: &PageInput, fonts: &[Font]) -> Option<Element> {
        use super::stacked::put;
        let mut table = element(pic.page, Role::Table, pic.bbox);
        table.id = format!("{}-values", pic.id);
        table.source_figure = Some(pic.id.clone());
        table.font_size = pic.font_size;
        table.rows = 2 + self.categories.len() as u32;
        table.cols = 1 + 2 * self.panels.len() as u32;
        put(&mut table, page, 0, 0, (2, 1), vec![]);
        for (j, ids) in self.panels.into_iter().enumerate() {
            put(&mut table, page, 0, 1 + 2 * j as u32, (1, 2), ids);
        }
        for col in 1..table.cols {
            let key = (col - 1) % 2;
            let id = self.years[key as usize];
            if col <= 2 {
                put(&mut table, page, 1, col, (1, 1), vec![id]);
            } else {
                put(&mut table, page, 1, col, (1, 1), vec![]);
                let label = table.cells.last_mut()?;
                label.bbox = page.words[id as usize].bbox;
                label.legend_col = Some(key + 1);
            }
        }
        for (i, ids) in self.categories.into_iter().enumerate() {
            let row = i as u32 + 2;
            put(&mut table, page, row, 0, (1, 1), ids);
            for col in 1..table.cols {
                let k = (col - 1) as usize;
                put(
                    &mut table,
                    page,
                    row,
                    col,
                    (1, 1),
                    vec![self.values[2 * i + k % 2][k / 2]],
                );
            }
        }
        for cell in &mut table.cells {
            let mut at = 0;
            for &id in &cell.words {
                let w = &page.words[id as usize];
                let end = at + w.text.len();
                if fonts.get(w.font as usize)?.bold {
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
        Some(table)
    }
}

// Join picture fragments only if the entire region has one owner. A note
// ordered between the fragments in column flow stays outside the chart.
fn read(elements: &[Element], page: &PageInput, fonts: &[Font]) -> Option<Element> {
    let first = elements.iter().position(|e| e.role == Role::Picture)?;
    let title = elements.get(first.checked_sub(1)?)?;
    if title.role != Role::Heading
        || title.origin != Origin::Native
        || !title.text.trim_end().ends_with("(%)")
        || !title
            .words
            .last()
            .and_then(|&i| page.words.get(i as usize))
            .is_some_and(|w| {
                w.origin == Origin::Native
                    && !w.hidden
                    && w.excluded.is_none()
                    && w.text.ends_with("(%)")
                    && title.bbox.contains_center(&w.bbox)
            })
    {
        return None;
    }
    let pictures = elements.iter().filter(|e| e.role == Role::Picture);
    if pictures.clone().count() > 8
        || pictures
            .clone()
            .any(|e| e.words.is_empty() || e.image_asset.is_some())
    {
        return None;
    }
    let area = union_all(pictures.clone().map(|e| e.bbox));
    if !(0.0..=3. * title.font_size).contains(&(area.y - title.bbox.bottom()))
        || (title.bbox.x - area.x).abs() > title.font_size
        || elements
            .iter()
            .any(|e| e.role != Role::Picture && e.bbox.intersection_area(&area) > 0.)
        || page
            .images
            .iter()
            .any(|image| image.intersection_area(&area) > 0.)
    {
        return None;
    }
    let last = elements.iter().rposition(|e| e.role == Role::Picture)?;
    if elements[first..last].iter().any(|e| {
        e.role != Role::Picture
            && (!matches!(e.role, Role::Caption | Role::Paragraph | Role::Footnote)
                || e.bbox.y < area.bottom()
                || e.bbox.x >= area.right()
                || e.bbox.right() <= area.x)
    }) {
        return None;
    }
    let plot = Plot::read(page, area)?;
    let mut ids = Vec::new();
    let mut owned = HashSet::new();
    for pic in pictures {
        if pic.words.len() > 512 - ids.len()
            || pic.origin != Origin::Native
            || pic.spans.iter().any(|s| {
                !s.bold
                    || s.italic
                    || s.code
                    || s.superscript
                    || s.subscript
                    || s.underline
                    || s.strikeout
                    || s.highlight
                    || s.link.is_some()
            })
        {
            return None;
        }
        let mut tokens = Vec::new();
        for &id in &pic.words {
            let w = page.words.get(id as usize)?;
            let f = fonts.get(w.font as usize)?;
            if !owned.insert(id)
                || w.origin != Origin::Native
                || w.rotated
                || w.leftward
                || w.hidden
                || w.excluded.is_some()
                || w.hyphen
                || !w.marks.is_empty()
                || !w.tabular_digits.is_empty()
                || !w.scripts.is_empty()
                || w.superscript_start.is_some()
                || w.ink_font.is_some()
                || f.italic
                || f.mono
                || w.text.is_empty()
                || w.text.len() > 256
                || !w.bbox.finite()
                || w.bbox.w <= 0.
                || w.bbox.h <= 0.
                || !inside(pic.bbox, w.bbox)
            {
                return None;
            }
            ids.push(id);
            tokens.push(w.text.as_str());
        }
        let mut printed: Vec<_> = pic.text.split_whitespace().take(tokens.len() + 1).collect();
        printed.sort_unstable();
        tokens.sort_unstable();
        if printed != tokens {
            return None;
        }
    }
    if page
        .words
        .iter()
        .enumerate()
        .any(|(i, w)| !owned.contains(&(i as u32)) && area.contains_center(&w.bbox))
    {
        return None;
    }
    let labels = plot.labels(page, ids)?;
    let fragments = elements[first..=last]
        .iter()
        .filter(|e| e.role == Role::Picture)
        .collect::<Vec<_>>();
    connected(&fragments, &labels, &plot)?;
    let mut table = labels.table(&elements[first], page, fonts)?;
    if table.words.len() != owned.len()
        || table.words.iter().any(|id| !owned.remove(id))
        || table.legend_owners().ok().flatten().is_none()
    {
        return None;
    }
    table.bbox = area;
    Some(table)
}

pub(super) fn expand(
    elements: &mut Vec<Element>,
    pages: &[PageInput],
    index: &HashMap<u32, usize>,
    fonts: &[Font],
) {
    if pages
        .iter()
        .all(|p| p.rendered_boxes.len() < 12 || p.color_boxes.len() < 12)
    {
        return;
    }
    let mut changes = HashMap::new();
    let mut start = 0;
    for group in elements.chunk_by(|a, b| a.page == b.page) {
        if let Some(&p) = index.get(&group[0].page)
            && pages[p].rendered_boxes.len() >= 12
            && let Some(t) = read(group, &pages[p], fonts)
        {
            let mut at_first = Some(t);
            for (i, _) in group
                .iter()
                .enumerate()
                .filter(|(_, e)| e.role == Role::Picture)
            {
                changes.insert(start + i, at_first.take());
            }
        }
        start += group.len();
    }
    if changes.is_empty() {
        return;
    }
    let mut output = Vec::with_capacity(elements.len() + changes.len());
    for (i, mut e) in elements.drain(..).enumerate() {
        match changes.remove(&i) {
            None => output.push(e),
            Some(None) => {}
            Some(Some(t)) => {
                e.bbox = t.bbox;
                e.text.clear();
                e.words.clear();
                e.spans.clear();
                output.push(e);
                output.push(t);
            }
        }
    }
    *elements = output;
}
