//! A combination chart can print its primary series vertically inside the
//! columns. Keep line data (including ambiguous labels) on the original
//! figure. Only the printed integers, years and matching legend move.
use super::{ColorBox, Element, Font, Origin, PageInput, Rect, Role, element, stacked};
use std::collections::{HashMap, HashSet};

pub(super) struct Remainder {
    index: usize,
    ids: HashSet<u32>,
    transferred: bool,
    pictures: usize,
}

// in_flow excludes rotated words. The final non-flow element can therefore
// own visible type that was inside a figure and could not form a side note.
// Transfer only a complete and exclusively owned set. Never use visibility
// of the picture to infer visibility of its words.
pub(super) fn available(
    pages: &[PageInput],
    index: &HashMap<u32, usize>,
    elements: &[Element],
    eligible: impl Fn(&PageInput) -> bool,
) -> HashMap<u32, Remainder> {
    let mut found = HashMap::new();
    for (at, e) in elements.iter().enumerate() {
        if e.role != Role::Hidden
            || !(4..=64).contains(&e.words.len())
            || !e.cells.is_empty()
            || !e.spans.is_empty()
            || e.source_figure.is_some()
        {
            continue;
        }
        let Some(p) = index.get(&e.page).and_then(|&i| pages.get(i)) else {
            continue;
        };
        if !eligible(p) || p.words.len() > 2048 {
            continue;
        }
        let visible = Rect::new(0., 0., p.width, p.height);
        if e.words.iter().all(|&id| {
            p.words.get(id as usize).is_some_and(|w| {
                w.rotated
                    && w.origin == Origin::Native
                    && !w.hidden
                    && w.excluded.is_none()
                    && w.bbox.finite()
                    && w.bbox.w > 0.
                    && w.bbox.h > 0.
                    && w.bbox.x >= 0.
                    && w.bbox.y >= 0.
                    && w.bbox.right() <= visible.right()
                    && w.bbox.bottom() <= visible.bottom()
            })
        }) {
            let ids: HashSet<_> = e.words.iter().copied().collect();
            if ids.len() == e.words.len() {
                found.insert(
                    e.page,
                    Remainder {
                        index: at,
                        ids,
                        transferred: false,
                        pictures: 0,
                    },
                );
            }
        }
    }
    if !found.is_empty() {
        for (at, e) in elements.iter().enumerate() {
            let Some(set) = found.get_mut(&e.page) else {
                continue;
            };
            if e.role == Role::Picture && e.bbox.intersection_area(&elements[set.index].bbox) > 0. {
                set.pictures += 1;
            }
            if set.index != at
                && e.words
                    .iter()
                    .chain(e.cells.iter().flat_map(|c| &c.words))
                    .any(|id| set.ids.contains(id))
            {
                found.remove(&e.page);
            }
        }
    }
    found
}

impl Remainder {
    pub(super) fn single_owner(&self) -> Option<usize> {
        (self.pictures == 1).then_some(self.index)
    }

    pub(super) fn consumed(&self, at: usize) -> bool {
        self.transferred && self.index == at
    }
}

// Permit both thousands and lakh grouping. Never reformat the source.
fn integer(text: &str) -> Option<u32> {
    if text.is_empty() || text.len() > 14 || (text.len() > 1 && text.starts_with('0')) {
        return None;
    }
    let mut groups = text.rsplit(',');
    let last = groups.next()?;
    if text.contains(',') {
        if last.len() != 3 {
            return None;
        }
        let mut rest = groups.peekable();
        let mut width = None;
        while let Some(group) = rest.next() {
            let n = group.len();
            if rest.peek().is_none() {
                if n == 0 || n > width.unwrap_or(3) {
                    return None;
                }
            } else if !(2..=3).contains(&n) || *width.get_or_insert(n) != n {
                return None;
            }
        }
    }
    text.bytes().filter(|&b| b != b',').try_fold(0u32, |v, b| {
        if !b.is_ascii_digit() {
            return None;
        }
        v.checked_mul(10)?.checked_add(u32::from(b - b'0'))
    })
}

// The independently printed zero and tick spacing have to explain the
// heights. A column cannot generate a value or repair a digit.
fn scale(page: &PageInput, pic: &Element, first: Rect) -> Option<f32> {
    let mut ticks = Vec::new();
    for &id in &pic.words {
        let w = &page.words[id as usize];
        if w.bbox.right() < first.x && w.bbox.cy() <= first.bottom() + w.bbox.h {
            ticks.push((w.bbox, integer(&w.text)?));
        }
    }
    ticks.sort_by_key(|t| t.1);
    if ticks.len() < 3 || ticks[0].1 != 0 || ticks[1].1 == 0 {
        return None;
    }
    let zero = ticks[0].0;
    if (zero.cy() - first.bottom()).abs() > 1.5 {
        return None;
    }
    let (top, max) = ticks.last().copied()?;
    let units = (zero.cy() - top.cy()) / max as f32;
    if !units.is_finite() || units <= 0. {
        return None;
    }
    let step = ticks[1].1;
    for (k, (r, value)) in ticks.into_iter().enumerate() {
        if value != step.checked_mul(k as u32)?
            || (r.right() - zero.right()).abs() > 2.
            || (r.cy() + value as f32 * units - zero.cy()).abs() > 1.25
        {
            return None;
        }
    }
    Some(units)
}

fn year(s: &str) -> Option<u32> {
    let digits = s
        .strip_suffix(|c: char| c.is_ascii_uppercase())
        .unwrap_or(s);
    if digits.len() != 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    integer(digits).filter(|v| (1000..=2999).contains(v))
}

fn grouping(page: &PageInput, pic: &Element) -> Option<(Vec<ColorBox>, Rect)> {
    let (mut keys, mut bars): (Vec<_>, Vec<_>) = page
        .rendered_boxes
        .iter()
        .copied()
        .filter(|p| pic.bbox.contains_center(&p.bbox))
        .partition(|p| p.bbox.w > p.bbox.h * 2.);
    if keys.len() != 1 || !(4..=64).contains(&bars.len()) {
        return None;
    }
    let key = keys.pop()?;
    bars.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
    let first = bars[0].bbox;
    let pitch = bars[1].bbox.cx() - first.cx();
    if pitch <= first.w || !(2.0..=36.0).contains(&first.w) || key.bbox.y <= first.bottom() {
        return None;
    }
    for (i, b) in bars.iter().enumerate() {
        let r = b.bbox;
        if b.rgb != key.rgb
            || r.h < r.w
            || (r.w - first.w).abs() > 0.5
            || (r.bottom() - first.bottom()).abs() > 0.75
            || (r.cx() - first.cx() - i as f32 * pitch).abs() > 1.
        {
            return None;
        }
    }
    Some((bars, key.bbox))
}

// A line sample may be a stroke, not a filled rectangle. Its label
// belongs to the secondary series, even if the typographic gap is small.
fn legend(page: &PageInput, key: Rect, ids: &[u32]) -> Option<Vec<u32>> {
    if page.rules.len() > 4096 || page.drawings.len() > 4096 {
        return None;
    }
    let level =
        |r: &Rect| r.finite() && r.x >= key.right() && (r.cy() - key.cy()).abs() <= key.h * 0.6;
    let mut rules = page.rules.iter().filter(|r| level(r));
    let other = rules.next()?;
    if rules.next().is_some()
        || other.h > 1.
        || (other.w - key.w).abs() > 1.5
        || page.drawings.iter().any(level)
    {
        return None;
    }
    let mut title = Vec::new();
    let mut right = key.right();
    let mut secondary = false;
    for &id in ids {
        let w = &page.words[id as usize];
        if w.bbox.x >= other.right() - 0.5 {
            if !secondary {
                secondary = true;
                right = other.right();
            }
        } else if w.bbox.right() >= other.x || !w.text.chars().any(char::is_alphabetic) {
            return None;
        }
        if w.bbox.x < right - 0.5 || w.bbox.x - right > w.bbox.h {
            return None;
        }
        if !secondary {
            title.push(id);
        }
        right = w.bbox.right();
    }
    (!title.is_empty() && secondary).then_some(title)
}

pub(super) fn read(
    page: &PageInput,
    pic: &mut Element,
    slots: &mut Remainder,
    fonts: &[Font],
) -> Option<Element> {
    if slots.pictures != 1
        || slots.transferred
        || page.words.len() > 2048
        || pic.source_figure.is_some()
    {
        return None;
    }
    let (bars, key) = grouping(page, pic)?;
    let first = bars[0].bbox;
    let unit = scale(page, pic, first)?;
    let word = |id: u32| &page.words[id as usize];
    let mut years = Vec::new();
    let mut key_line = Vec::new();
    for &id in &pic.words {
        let w = word(id);
        if w.origin != Origin::Native || !w.scripts.is_empty() || w.bbox.w <= 0. || w.bbox.h <= 0. {
            return None;
        }
        if w.bbox.cy() > first.bottom() + w.bbox.h * 0.5 {
            if (w.bbox.cy() - key.cy()).abs() <= w.bbox.h * 0.5 {
                key_line.push(id);
            } else {
                years.push(id);
            }
        } else if w.bbox.cx() >= first.x
            && w.bbox.cx() <= bars.last()?.bbox.right()
            && w.text.chars().any(|c| c.is_ascii_digit())
            && !w.text.ends_with('%')
        {
            // A second plausible reading in the plot defeats this pairing.
            return None;
        }
    }
    if years.len() != bars.len() || slots.ids.len() != years.len() {
        return None;
    }
    for line in [&mut years, &mut key_line] {
        line.sort_by(|a, b| word(*a).bbox.x.total_cmp(&word(*b).bbox.x))
    }
    let title = legend(page, key, &key_line)?;
    let line = |ids: &[u32]| {
        ids.iter()
            .map(|&id| word(id).text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let suffix = format!("\n{}\n{}", line(&years), line(&key_line));
    let base = pic.text.strip_suffix(&suffix)?;
    if pic.spans.iter().any(|s| s.end as usize > base.len()) {
        return None;
    }
    let mut labels = Vec::new();
    for (i, w) in page
        .words
        .iter()
        .enumerate()
        .filter(|(_, w)| w.rotated && pic.bbox.contains_center(&w.bbox))
    {
        if !slots.ids.contains(&(i as u32))
            || w.quarter_turns != 3
            || w.leftward
            || !w.bbox.finite()
            || !w.marks.is_empty()
            || w.hyphen
            || !w.scripts.is_empty()
            || w.has_glyph_readings()
            || w.superscript_start.is_some()
            || w.text.is_empty()
        {
            return None;
        }
        labels.push(i as u32);
    }
    if labels.len() != years.len() {
        return None;
    }
    labels.sort_by(|a, b| word(*a).bbox.cx().total_cmp(&word(*b).bbox.cx()));
    let mut previous = 0;
    let mut table = element(pic.page, Role::Table, pic.bbox);
    table.source_figure = Some(pic.id.clone());
    table.id = format!("{}-values", pic.id);
    table.font_size = pic.font_size;
    table.cols = 2;
    table.rows = years.len() as u32 + 1;
    stacked::put(&mut table, page, 0, 0, (1, 1), Vec::new());
    stacked::put(&mut table, page, 0, 1, (1, 1), title.clone());
    for (i, b) in bars.iter().enumerate() {
        let date = word(years[i]);
        let printed = word(labels[i]);
        let y = year(&date.text)?;
        if y <= previous
            || (date.bbox.cx() - b.bbox.cx()).abs() > b.bbox.w * 0.4
            || (date.bbox.cy() - word(years[0]).bbox.cy()).abs() > 1.5
            || !b.bbox.contains_center(&printed.bbox)
            || b.bbox.intersection_area(&printed.bbox) < printed.bbox.area() * 0.87
            || (b.bbox.h - unit * integer(&printed.text)? as f32).abs() > 1.25
        {
            return None;
        }
        previous = y;
        for (c, id) in [years[i], labels[i]].into_iter().enumerate() {
            stacked::put(&mut table, page, i as u32 + 1, c as u32, (1, 1), vec![id]);
            table.cells.last_mut()?.header = false;
        }
    }
    for &id in &table.words {
        let font = fonts.get(word(id).font as usize)?;
        if font.italic || font.mono {
            return None;
        }
    }
    stacked::style_values(&mut table, page, fonts)?;
    let rest = &key_line[title.len()..];
    pic.text = if rest.is_empty() {
        base.to_owned()
    } else {
        format!("{}\n{}", base, line(rest))
    };
    pic.words
        .retain(|i| !years.contains(i) && !title.contains(i));
    slots.transferred = true;
    Some(table)
}
