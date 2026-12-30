//! Small multiples with one printed decimal inside each horizontal bar.
//! Read the text. Use shape, an independent linear axis and restored
//! end pixels as cross-checks. A repeated category has a separate printed
//! source in every panel, even when two panels use the same colour.
use super::{Element, Font, Origin, PageInput, Rect, Role, bars, element, stacked, union_all};
use std::collections::{BTreeMap, HashMap, HashSet};

const WIDTH_TOLERANCE: f32 = 0.85;

struct Plot {
    key: Rect,
    strips: Vec<Rect>,
}

fn plots(page: &PageInput, area: Rect) -> Option<Vec<Plot>> {
    if !(8..=512).contains(&page.paint_observations.len()) || !bars::checked_paint(page, area) {
        return None;
    }
    // A separate paint operation defines each series. Retain the
    // subpath identity and reject a contour that leaves the picture.
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for m in &page.paint_observations {
        groups.entry(&m.object_path).or_default().push(m);
    }
    let mut series = Vec::new();
    let mut keys = Vec::new();
    for group in groups.into_values() {
        if !group.iter().any(|m| area.contains_center(&m.declared.bbox)) {
            continue;
        }
        let rgb = group[0].declared.rgb;
        for (i, m) in group.iter().enumerate() {
            let a = m.declared.bbox;
            if m.subpath as usize != i
                || !area.contains_point(a.x, a.y)
                || !area.contains_point(a.right(), a.bottom())
                || m.declared.rgb != rgb
                || m.measured != Some(rgb)
                || (m.left + m.right) * 2 <= 3 * m.rows
            {
                return None;
            }
        }
        let a = group[0].declared.bbox;
        if group.len() == 1 && (1.5..=7.).contains(&a.h) && (2.5..=10.).contains(&(a.w / a.h)) {
            keys.push((rgb, a));
        } else if (3..=32).contains(&group.len()) {
            let mut strips: Vec<_> = group.iter().map(|m| m.declared.bbox).collect();
            strips.sort_by(|a, b| a.y.total_cmp(&b.y));
            if a.h < 4.
                || strips.iter().any(|r| {
                    (r.x - a.x).abs() > 0.6 || (r.h - a.h).abs() > 0.12 * a.h || r.w <= r.h
                })
                || strips
                    .windows(2)
                    .any(|w| w[0].bottom() >= w[1].y || w[1].y - w[0].bottom() > a.h)
            {
                return None;
            }
            series.push((rgb, strips));
        } else {
            return None;
        }
    }
    if !(2..=12).contains(&series.len()) || series.len() != keys.len() {
        return None;
    }
    let mut used = HashSet::new();
    let mut plots = Vec::new();
    for (rgb, strips) in series {
        let top = strips[0];
        let mut nearby = keys.iter().enumerate().filter(|(_, (c, b))| {
            *c == rgb
                && (b.cx() - top.x).abs() <= top.h
                && (0.5..=3.).contains(&((top.y - b.bottom()) / top.h))
        });
        let (k, &(_, key)) = nearby.next()?;
        if nearby.next().is_some() || !used.insert(k) {
            return None;
        }
        plots.push(Plot { key, strips });
    }
    plots.sort_by(|a, b| a.key.y.total_cmp(&b.key.y));
    for row in plots.chunk_by_mut(|a, b| (a.key.cy() - b.key.cy()).abs() < a.strips[0].h * 0.5) {
        row.sort_by(|a, b| a.key.x.total_cmp(&b.key.x));
    }
    Some(plots)
}

fn fraction(s: &str) -> Option<f32> {
    let (int, dec) = s.split_once('.')?;
    if !matches!(int, "0" | "1")
        || !(1..=6).contains(&dec.len())
        || !dec.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    s.parse().ok().filter(|n| (0.0..=1.0).contains(n))
}

struct Panel {
    bbox: Rect,
    name: Vec<u32>,
    pairs: Vec<[u32; 2]>,
    ticks: Vec<u32>,
    scale: f32,
}

impl Plot {
    fn read(&self, page: &PageInput, ids: &[u32]) -> Option<Panel> {
        let words = &page.words;
        let get = |i: u32| &words[i as usize];
        let box_of = |i: u32| get(i).bbox;
        let order = |a: &u32, b: &u32| box_of(*a).x.total_cmp(&box_of(*b).x);
        let first = self.strips[0];
        let h = first.h;
        let mut legend: Vec<_> = ids
            .iter()
            .copied()
            .filter(|&i| {
                let r = box_of(i);
                (r.cy() - self.key.cy()).abs() <= 0.28 * h && r.x >= self.key.right()
            })
            .collect();
        legend.sort_by(order);
        let mut name = Vec::new();
        let mut x = self.key.right();
        for id in legend {
            let r = box_of(id);
            if r.x - x > 0.45 * h {
                break;
            }
            if r.x < x - 0.2 || name.len() >= 12 {
                return None;
            }
            name.push(id);
            x = r.right();
        }
        if !name
            .iter()
            .any(|&i| get(i).text.chars().any(char::is_alphabetic))
        {
            return None;
        }
        let mut bbox = self.key.union(&union_all(name.iter().map(|&i| box_of(i))));
        let mut pairs = Vec::new();
        let mut distinct = HashSet::new();
        let mut measures = Vec::new();
        for &a in &self.strips {
            let mut labels = Vec::new();
            let mut values = Vec::new();
            for &i in ids {
                let r = box_of(i);
                if (r.cy() - a.cy()).abs() > 0.32 * a.h {
                    continue;
                }
                if r.right() <= a.x && a.x - r.right() < a.h * 0.6 {
                    labels.push(i);
                }
                if a.contains_center(&r) {
                    values.push(i);
                }
            }
            let (&[label], &[value]) = (labels.as_slice(), values.as_slice()) else {
                return None;
            };
            let r = box_of(value);
            let number = fraction(&get(value).text)?;
            if number <= 0.
                || get(value).text.len() < 5
                || r.x < a.x
                || r.x - a.x > 0.65 * h
                || r.right() > a.right()
                || !get(label).text.chars().any(char::is_alphabetic)
                || !distinct.insert(get(label).text.as_str())
            {
                return None;
            }
            // A sign can straddle the axis, or be a rule instead of a
            // character. The center test above would miss either. Keep
            // even a detached qualifier or category prefix out of notes.
            let left = box_of(label).x - h;
            let right = r.right() + h * 0.6;
            if ids.iter().any(|&i| {
                let b = box_of(i);
                i != label
                    && i != value
                    && b.right() > left
                    && b.x < right
                    && b.bottom() > a.y
                    && b.y < a.bottom()
            }) || page.rules.iter().any(|b| {
                b.w > b.h && b.right() > left && b.x < right && b.cy() > a.y && b.cy() < a.bottom()
            }) {
                return None;
            }
            bbox = bbox.union(&a).union(&box_of(label));
            pairs.push([label, value]);
            measures.push((number, a.w));
        }
        // The width-to-label ratio only suggests a search window.
        // The endpoints and intervening ticks set the actual scale.
        let mut estimates = measures.iter().map(|(n, w)| w / n).collect::<Vec<_>>();
        estimates.sort_by(f32::total_cmp);
        let guess = estimates[estimates.len() / 2];
        let y = self.strips.last()?.bottom();
        let mut ticks = ids
            .iter()
            .copied()
            .filter(|&i| {
                let r = box_of(i);
                r.cy() > y
                    && r.cy() <= y + h
                    && r.cx() >= first.x - 0.45 * h
                    && r.cx() <= first.x + guess + 0.6 * h
            })
            .collect::<Vec<_>>();
        ticks.sort_by(order);
        if !(3..=16).contains(&ticks.len()) {
            return None;
        }
        let start = box_of(ticks[0]);
        let unit = box_of(*ticks.last()?).cx() - start.cx();
        if unit <= 0. || (start.cx() - first.x).abs() > 0.33 * h {
            return None;
        }
        for (j, &id) in ticks.iter().enumerate() {
            let v = fraction(&get(id).text)?;
            let r = box_of(id);
            if (r.cy() - start.cy()).abs() > 1.
                || (v - j as f32 / (ticks.len() - 1) as f32).abs() > 0.0001
                || (r.cx() - start.cx() - unit * v).abs() > 1.
            {
                return None;
            }
            bbox = bbox.union(&r);
        }
        if measures
            .iter()
            .any(|(n, w)| (unit * n - w).abs() > WIDTH_TOLERANCE)
        {
            return None;
        }
        Some(Panel {
            bbox,
            name,
            pairs,
            ticks,
            scale: unit,
        })
    }
}

fn read(
    items: &[Element],
    page: &PageInput,
    fonts: &[Font],
) -> Option<(usize, usize, Vec<Element>)> {
    let mut pictures = items
        .iter()
        .enumerate()
        .filter(|(_, e)| e.role == Role::Picture);
    let (start, pic) = pictures.next()?;
    if pictures.next().is_some() || !page.images.is_empty() || pic.words.is_empty() {
        return None;
    }
    if page.rules.len() > 2048 {
        return None;
    }
    let bars = plots(page, pic.bbox)?;
    let mut end = start + 1;
    let mut ids = Vec::new();
    let mut owned = HashSet::new();
    let mut tabulated = HashSet::new();
    // A panel can be split out as a sparse text table. Only reassemble
    // contiguous pieces fully contained by the same picture.
    for (i, e) in items.iter().enumerate() {
        if i != start {
            if e.bbox.intersection_area(&pic.bbox) <= 0. {
                continue;
            }
            if i != end
                || e.role != Role::Table
                || e.source_figure.is_some()
                || !pic.bbox.contains_point(e.bbox.x, e.bbox.y)
                || !pic.bbox.contains_point(e.bbox.right(), e.bbox.bottom())
            {
                return None;
            }
            end += 1;
        }
        if e.origin != Origin::Native
            || e.continues
            || e.bold
            || !e.spans.is_empty()
            || e.cells.iter().any(|c| !c.spans.is_empty())
            || e.words.len() > 512 - ids.len()
        {
            return None;
        }
        for &i in &e.words {
            let w = page.words.get(i as usize)?;
            let f = fonts.get(w.font as usize)?;
            if !owned.insert(i)
                || w.excluded.is_some()
                || w.hidden
                || w.origin != Origin::Native
                || w.rotated
                || w.leftward
                || w.hyphen
                || w.text.is_empty()
                || w.text.len() > 128
                || !w.marks.is_empty()
                || !w.scripts.is_empty()
                || w.superscript_start.is_some()
                || w.ink_font.is_some()
                || !w.tabular_digits.is_empty()
                || !w.bbox.finite()
                || w.bbox.w <= 0.
                || w.bbox.h <= 0.
                || f.bold
                || f.italic
                || f.mono
            {
                return None;
            }
            if e.role == Role::Table {
                tabulated.insert(i);
            }
            ids.push(i);
        }
    }
    let get = |i: u32| &page.words[i as usize];
    let mut tables = Vec::new();
    let mut names = HashSet::new();
    let mut categories = None;
    let mut picture = pic.clone();
    picture.words.clear();
    picture.text.clear();
    let mut regions = Vec::<Rect>::new();
    for (ordinal, plot) in bars.iter().enumerate() {
        let v = plot.read(page, &ids)?;
        let first = plot.strips[0];
        let area = v.bbox.grow(0.5 * first.h);
        if regions.iter().any(|old| {
            old.intersection_area(&area) > 0.
                && ids.iter().any(|&i| {
                    let r = get(i).bbox;
                    old.contains_center(&r) && area.contains_center(&r)
                })
        }) {
            return None;
        }
        regions.push(area);
        let names_here = v
            .name
            .iter()
            .map(|&i| get(i).text.as_str())
            .collect::<Vec<_>>();
        let row_labels: HashSet<_> = v
            .pairs
            .iter()
            .map(|pair| get(pair[0]).text.as_str())
            .collect();
        if !names.insert(names_here)
            || categories.get_or_insert_with(|| row_labels.clone()) != &row_labels
        {
            return None;
        }
        let mut table = element(pic.page, Role::Table, v.bbox);
        table.id = format!("{}-series-{}", pic.id, ordinal + 1);
        table.source_figure = Some(pic.id.clone());
        table.font_size = pic.font_size;
        table.cols = 2;
        table.rows = v.pairs.len() as u32 + 1;
        stacked::put(&mut table, page, 0, 0, (1, 1), Vec::new());
        stacked::put(&mut table, page, 0, 1, (1, 1), v.name);
        for (row, [label, value]) in v.pairs.into_iter().enumerate() {
            for (col, id) in [(0, label), (1, value)] {
                stacked::put(&mut table, page, row as u32 + 1, col, (1, 1), vec![id]);
                table.cells.last_mut()?.header = false;
            }
        }
        // Retain scales and reference lines as figure text. Do not
        // attach one of their decimals to a bar or invent axis labels.
        if table.words.iter().chain(&v.ticks).any(|i| !owned.remove(i)) {
            return None;
        }
        let mut notes: Vec<_> = ids
            .iter()
            .copied()
            .filter(|&i| owned.contains(&i) && area.contains_center(&get(i).bbox))
            .collect();
        for &id in &notes {
            let word = get(id);
            let r = word.bbox;
            // Unassigned body text could be a second label, unit or
            // neighboring record. Only a fraction printed beside a
            // full-height reference line at its own scale position
            // is unambiguous. Never demote table prose to a legend.
            if r.bottom() >= first.y || tabulated.contains(&id) {
                let width = fraction(&word.text)? * v.scale;
                let expected = first.x + width;
                // A second printed value can fit the bar just as well as
                // the interior label. An ordinary axis gridline can also
                // pass the reference-line test. Keep the figure intact
                // when either reading is plausible.
                if plot.strips.iter().any(|bar| {
                    (bar.cy() - r.cy()).abs() <= 0.5 * bar.h
                        && (bar.w - width).abs() <= WIDTH_TOLERANCE
                }) || (0..v.ticks.len()).any(|i| {
                    let grid = v.scale * i as f32 / (v.ticks.len() - 1) as f32;
                    (grid - width).abs() <= 1.5
                }) {
                    return None;
                }
                let last = plot.strips.last()?;
                if r.cy() < first.y
                    || r.cy() > last.bottom()
                    || !page.rules.iter().any(|b| {
                        b.h > b.w
                            && b.y <= first.cy()
                            && b.bottom() >= last.cy()
                            && (b.cx() - expected).abs() <= 1.5
                            && (0.0..=r.h).contains(&(r.x - b.cx()))
                    })
                {
                    return None;
                }
            }
            owned.remove(&id);
        }
        notes.sort_by(|&a, &b| get(a).bbox.cy().total_cmp(&get(b).bbox.cy()));
        for line in notes.chunk_by_mut(|&a, &b| (get(a).bbox.cy() - get(b).bbox.cy()).abs() <= 2.) {
            line.sort_by(|&a, &b| get(a).bbox.x.total_cmp(&get(b).bbox.x));
        }
        notes.extend(v.ticks);
        if !picture.text.is_empty() {
            picture.text.push('\n');
        }
        for (j, &i) in notes.iter().enumerate() {
            if j > 0 {
                picture.text.push(
                    if (get(notes[j - 1]).bbox.cy() - get(i).bbox.cy()).abs() > 2. {
                        '\n'
                    } else {
                        ' '
                    },
                );
            }
            picture.text.push_str(&get(i).text);
        }
        picture.words.extend(notes);
        tables.push(table);
    }
    if !owned.is_empty() {
        return None;
    }
    tables.insert(0, picture);
    Some((start, end, tables))
}

pub(super) fn expand(
    elements: &mut Vec<Element>,
    pages: &[PageInput],
    index: &HashMap<u32, usize>,
    fonts: &[Font],
) {
    if pages.iter().all(|p| p.rendered_boxes.len() < 8) {
        return;
    }
    let mut changes = Vec::new();
    let mut at = 0;
    for items in elements.chunk_by(|a, b| a.page == b.page) {
        if let Some(&i) = index.get(&items[0].page)
            && pages[i].rendered_boxes.len() >= 8
            && let Some((from, to, new)) = read(items, &pages[i], fonts)
        {
            changes.push((at + from..at + to, new));
        }
        at += items.len();
    }
    for (range, blocks) in changes.into_iter().rev() {
        elements.splice(range, blocks);
    }
}
