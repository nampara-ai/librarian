use super::markup::{self, Field};
use librarian_core::layout::{ModelRegion, PageInput, Rect, RegionKind, ShapeCell, TableShape};
use std::collections::{BTreeMap, HashSet};
use unicode_normalization::UnicodeNormalization;

const ABOVE: f32 = 36.0;
const BELOW: f32 = 24.0;
const ASIDE: f32 = 0.012;
const OVER: f32 = 0.008;
const COVERED: f32 = 0.9;
const CONFIRMED: f32 = 0.6;
const STRAYED: f32 = 0.03;
const MOST_PAIRS: usize = 4_000_000;

pub fn strips(page: &PageInput, found: &[Rect]) -> Vec<Rect> {
    let mut tables: Vec<Rect> = page
        .regions
        .iter()
        .flatten()
        .filter(|r| r.tabular() && r.table.is_some())
        .map(|r| r.bbox)
        .chain(found.iter().copied())
        .collect();
    tables.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut strips: Vec<(f32, f32)> = Vec::new();
    for table in tables {
        let top = (table.y - ABOVE).max(0.0);
        let bottom = (table.bottom() + BELOW).min(page.height);
        match strips.last_mut() {
            Some(last) if top <= last.1 => last.1 = last.1.max(bottom),
            _ => strips.push((top, bottom)),
        }
    }
    strips
        .into_iter()
        .map(|(top, bottom)| Rect::from_edges(0.0, top, page.width, bottom))
        .collect()
}

pub fn adopt(page: &mut PageInput, found: &[Rect], strip: Rect, reading: &str) {
    let layer = page.has_hidden_ocr_layer();
    let readable: Vec<u32> = (0..page.words.len() as u32)
        .filter(|&id| {
            let word = &page.words[id as usize];
            word.bbox.finite() && page.readable(word, layer)
        })
        .collect();
    let bars = !readable
        .iter()
        .any(|&id| page.words[id as usize].text.contains('|'));
    let mut tables: Vec<ModelRegion> = Vec::new();
    let mut spoken: HashSet<String> = HashSet::new();
    for block in markup::blocks(reading) {
        if block.label != "table" {
            spoken.extend(tokens(block.body));
            continue;
        }
        let [left, top, right, bottom] = block.corners.map(|c| c.min(1000.0) / 1000.0);
        let area = Rect::from_edges(
            strip.x + left * strip.w,
            strip.y + top * strip.h,
            strip.x + right.max(left) * strip.w,
            strip.y + bottom.max(top) * strip.h,
        );
        let fields = markup::fields(block.body, bars);
        let near = place(page, &readable, area, &fields);
        let table = match near {
            Some(near) if near.sure() => Some(near),
            near => {
                let far = place(page, &readable, strip, &fields);
                near.into_iter()
                    .chain(far)
                    .max_by(|a, b| a.confirmed.total_cmp(&b.confirmed))
            }
        };
        if let Some(table) = table.filter(Placed::sure) {
            tables.push(table.region);
        }
    }
    let regions = page.regions.take().unwrap_or_default();
    let (rivals, mut kept): (Vec<ModelRegion>, Vec<ModelRegion>) = regions
        .into_iter()
        .partition(|old| old.tabular() && tables.iter().any(|new| rival(&old.bbox, &new.bbox)));
    let held = |tables: &[ModelRegion], old: &Rect| {
        let (mut read, mut all) = (0usize, 0usize);
        for word in readable.iter().map(|&id| &page.words[id as usize]) {
            if !old.contains_center(&word.bbox) || leader(&word.text) {
                continue;
            }
            all += 1;
            let inside = tables
                .iter()
                .any(|new| new.bbox.contains_center(&word.bbox));
            read += usize::from(inside || tokens(&word.text).iter().all(|t| spoken.contains(t)));
        }
        read as f32 >= COVERED * all as f32
    };
    for old in found {
        if !held(&tables, old) {
            tables.retain(|new| !rival(old, &new.bbox));
        }
    }
    for old in rivals {
        if !held(&tables, &old.bbox) {
            tables.retain(|new| !rival(&old.bbox, &new.bbox));
            kept.push(old);
        } else if let Some(shape) = &old.table {
            for new in tables.iter_mut().filter(|n| rival(&old.bbox, &n.bbox)) {
                if let Some(table) = &mut new.table {
                    widen(page, &readable, shape, table);
                }
            }
        }
    }
    kept.extend(tables);
    page.regions = Some(kept);
}

fn rival(old: &Rect, new: &Rect) -> bool {
    old.intersection_area(new) > 0.3 * old.area().min(new.area())
}

fn widen(page: &PageInput, readable: &[u32], old: &TableShape, new: &mut TableShape) {
    let homes: BTreeMap<u32, usize> = (0..new.cells.len())
        .flat_map(|cell| new.cells[cell].words.iter().map(move |&id| (id, cell)))
        .collect();
    let mut pairs: Vec<Vec<usize>> = vec![Vec::new(); old.cells.len()];
    for &id in readable {
        let spot = &page.words[id as usize].bbox;
        let from = old.cells.iter().position(|c| c.bbox.contains_center(spot));
        if let (Some(from), Some(&to)) = (from, homes.get(&id)) {
            pairs[from].push(to);
        }
    }
    let mut gone = vec![false; new.cells.len()];
    for (wide, held) in old.cells.iter().zip(&pairs) {
        let Some(&home) = held.first().filter(|_| wide.rowspan * wide.colspan > 1) else {
            continue;
        };
        if held.iter().any(|&cell| cell != home) {
            continue;
        }
        let reach = |track: fn(&ShapeCell) -> (u32, u32)| {
            let (first, count) = track(wide);
            let mut range = track(&new.cells[home]);
            range.1 += range.0;
            let single = || {
                old.cells
                    .iter()
                    .zip(&pairs)
                    .filter(|(c, _)| track(c).1 == 1)
            };
            let inside = |cell: &ShapeCell| (first..first + count).contains(&track(cell).0);
            for (_, cells) in single().filter(|(c, _)| inside(c)) {
                for place in cells.iter().map(|&to| track(&new.cells[to])) {
                    range = (range.0.min(place.0), range.1.max(place.0 + place.1));
                }
            }
            let crossed = single().filter(|(c, _)| !inside(c)).any(|(_, cells)| {
                cells
                    .iter()
                    .map(|&to| track(&new.cells[to]))
                    .any(|place| place.0 < range.1 && place.0 + place.1 > range.0)
            });
            (!crossed).then_some(range)
        };
        let (Some(rows), Some(cols)) =
            (reach(|c| (c.row, c.rowspan)), reach(|c| (c.col, c.colspan)))
        else {
            continue;
        };
        let met: Vec<usize> = (0..new.cells.len())
            .filter(|&at| {
                let cell = &new.cells[at];
                at != home
                    && !gone[at]
                    && cell.row < rows.1
                    && cell.row + cell.rowspan > rows.0
                    && cell.col < cols.1
                    && cell.col + cell.colspan > cols.0
            })
            .collect();
        let whole = |cell: &ShapeCell| {
            cell.empty
                && cell.row >= rows.0
                && cell.row + cell.rowspan <= rows.1
                && cell.col >= cols.0
                && cell.col + cell.colspan <= cols.1
        };
        if met.iter().any(|&at| !whole(&new.cells[at])) {
            continue;
        }
        met.iter().for_each(|&at| gone[at] = true);
        let cell = &mut new.cells[home];
        (cell.row, cell.rowspan) = (rows.0, rows.1 - rows.0);
        (cell.col, cell.colspan) = (cols.0, cols.1 - cols.0);
    }
    let mut gone = gone.into_iter();
    new.cells.retain(|_| !gone.next().unwrap_or(false));
    let titled = |row: u32| {
        let mut line = new.cells.iter().filter(|c| c.row == row).peekable();
        line.peek().is_some() && line.all(|c| c.header)
    };
    let heads: Vec<(u32, u32)> = new
        .cells
        .iter()
        .filter(|c| c.header && c.rowspan > 1 && !c.empty && titled(c.row))
        .map(|c| (c.row, c.row + c.rowspan))
        .collect();
    for cell in &mut new.cells {
        let end = cell.row + cell.rowspan;
        cell.header |= heads.iter().any(|h| cell.row >= h.0 && end <= h.1);
    }
}

struct Placed {
    region: ModelRegion,
    covered: f32,
    confirmed: f32,
    strayed: f32,
}

impl Placed {
    fn sure(&self) -> bool {
        self.covered >= COVERED && self.confirmed >= CONFIRMED && self.strayed <= STRAYED
    }
}

fn leader(token: &str) -> bool {
    token.chars().all(|c| matches!(c, '.' | '·' | '_'))
}

fn tokens(text: &str) -> Vec<String> {
    let folded: String = text
        .nfkc()
        .filter(|c| !matches!(c, '*' | '_' | '`' | '\\' | '^' | '{' | '}'))
        .map(|c| match c {
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201c}' | '\u{201d}' => '"',
            '•' | '●' => '·',
            '×' => 'x',
            c => c,
        })
        .flat_map(char::to_lowercase)
        .collect();
    folded.split_whitespace().map(str::to_owned).collect()
}

struct Bands {
    columns: Vec<(f32, f32)>,
    rows: Vec<(f32, f32)>,
}

impl Bands {
    fn across(&self, field: &Field) -> (f32, f32) {
        let last = (field.col + field.colspan) as usize - 1;
        (self.columns[field.col as usize].0, self.columns[last].1)
    }
    fn down(&self, field: &Field) -> (f32, f32) {
        let last = (field.row + field.rowspan) as usize - 1;
        (self.rows[field.row as usize].0, self.rows[last].1)
    }
}

fn band(mut extents: Vec<Vec<(f32, f32)>>, low: f32, high: f32) -> Vec<(f32, f32)> {
    let count = extents.len();
    let known: Vec<Option<(f32, f32)>> = extents
        .iter_mut()
        .map(|found| {
            let tenth = found.len() / 10;
            let mut starts: Vec<f32> = found.iter().map(|e| e.0).collect();
            let mut ends: Vec<f32> = found.iter().map(|e| e.1).collect();
            starts.sort_by(f32::total_cmp);
            ends.sort_by(|a, b| b.total_cmp(a));
            Some((*starts.get(tenth)?, *ends.get(tenth)?))
        })
        .collect();
    (0..count)
        .map(|at| {
            known[at].unwrap_or_else(|| {
                let before = (0..at).rev().find_map(|k| Some((k as f32, known[k]?.1)));
                let after = (at + 1..count).find_map(|k| Some((k as f32, known[k]?.0)));
                let (first, start) = before.unwrap_or((-1.0, low));
                let (last, end) = after.unwrap_or((count as f32, high));
                let step = (end - start) / (last - first - 1.0);
                let offset = at as f32 - first - 1.0;
                (start + step * offset, start + step * (offset + 1.0))
            })
        })
        .collect()
}

struct Matching<'a> {
    page: &'a PageInput,
    fields: &'a [Field],
    printed: Vec<(u32, String)>,
    read: Vec<(usize, String)>,
    given: Vec<Option<usize>>,
    used: Vec<bool>,
    area: Rect,
    rows: usize,
    columns: usize,
}

impl Matching<'_> {
    fn spot(&self, token: usize) -> &Rect {
        &self.page.words[self.printed[token].0 as usize].bbox
    }

    fn together(&self, run: std::ops::Range<usize>) -> bool {
        let mut block: Option<Rect> = None;
        let mut last = usize::MAX;
        for token in run {
            let word = self.printed[token].0 as usize;
            if word == last {
                continue;
            }
            let spot = &self.page.words[word].bbox;
            if let Some(so_far) = &block {
                let before = &self.page.words[last].bbox;
                let level = (spot.cy() - before.cy()).abs() < 0.5 * spot.h.max(before.h);
                let apart = if level {
                    spot.x < before.x
                } else {
                    spot.y < before.y
                        || spot.y - before.bottom() > 1.2 * spot.h
                        || spot.right().min(so_far.right()) - spot.x.max(so_far.x) <= -0.5 * spot.h
                };
                if apart {
                    return false;
                }
            }
            block = Some(block.map_or(*spot, |b| b.union(spot)));
            last = word;
        }
        true
    }

    fn give(&mut self, printed: usize, read: usize) {
        self.given[printed] = Some(read);
        self.used[read] = true;
    }

    fn phrases(&mut self) {
        let mut phrases: BTreeMap<Vec<&str>, Vec<usize>> = BTreeMap::new();
        let mut from = 0;
        for cell in self.read.chunk_by(|a, b| a.0 == b.0) {
            let words = cell.iter().map(|(_, t)| t.as_str()).collect();
            phrases.entry(words).or_default().push(from);
            from += cell.len();
        }
        let mut starts: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (at, (_, token)) in self.printed.iter().enumerate() {
            starts.entry(token).or_default().push(at);
        }
        let mut phrases: Vec<(Vec<&str>, Vec<usize>)> = phrases.into_iter().collect();
        phrases.sort_by_key(|(words, _)| std::cmp::Reverse(words.len()));
        let mut taken = vec![false; self.printed.len()];
        let mut pairs = Vec::new();
        for (words, cells) in &phrases {
            let mut runs: Vec<usize> = Vec::new();
            for &at in starts.get(words[0]).into_iter().flatten() {
                let run = at..at + words.len();
                if runs.last().is_none_or(|last| at >= last + words.len())
                    && run.end <= self.printed.len()
                    && !taken[run.clone()].contains(&true)
                    && self.printed[run.clone()]
                        .iter()
                        .zip(words)
                        .all(|((_, a), b)| a == b)
                    && self.together(run)
                {
                    runs.push(at);
                }
            }
            if runs.len() != cells.len() {
                continue;
            }
            runs.sort_by(|&a, &b| self.spot(a).cy().total_cmp(&self.spot(b).cy()));
            let ordered = runs
                .chunk_by(|&a, &b| {
                    self.spot(b).cy() - self.spot(a).cy() < 0.5 * self.spot(a).h.max(1.0)
                })
                .flat_map(|line| {
                    let mut line = line.to_vec();
                    line.sort_by(|&a, &b| self.spot(a).x.total_cmp(&self.spot(b).x));
                    line
                });
            for (at, &cell) in ordered.zip(cells) {
                for offset in 0..words.len() {
                    taken[at + offset] = true;
                    pairs.push((at + offset, cell + offset));
                }
            }
        }
        for (printed, read) in pairs {
            self.give(printed, read);
        }
    }

    fn bands(&self) -> Bands {
        let mut found: Vec<Option<Rect>> = vec![None; self.fields.len()];
        for (at, read) in self.given.iter().enumerate() {
            let Some(read) = read else { continue };
            let whole = &mut found[self.read[*read].0];
            *whole = Some(whole.map_or(*self.spot(at), |w| w.union(self.spot(at))));
        }
        let mut columns = vec![Vec::new(); self.columns];
        let mut labels = vec![Vec::new(); self.columns];
        let mut rows = vec![Vec::new(); self.rows];
        for (field, whole) in self.fields.iter().zip(&found) {
            let Some(whole) = whole else { continue };
            if field.colspan == 1 {
                let kind = if field.header {
                    &mut labels
                } else {
                    &mut columns
                };
                kind[field.col as usize].push((whole.x, whole.right()));
            }
            if field.rowspan == 1 {
                rows[field.row as usize].push((whole.y, whole.bottom()));
            }
        }
        for (body, label) in columns.iter_mut().zip(labels) {
            if body.is_empty() {
                *body = label;
            }
        }
        Bands {
            columns: band(columns, self.area.x, self.area.right()),
            rows: band(rows, self.area.y, self.area.bottom()),
        }
    }

    fn nearest(&mut self, bands: &Bands, last: bool) -> bool {
        let mut middles: Vec<Vec<(f32, f32)>> = vec![Vec::new(); self.fields.len()];
        for (at, read) in self.given.iter().enumerate() {
            if let Some(read) = read {
                let spot = self.spot(at);
                middles[self.read[*read].0].push((spot.cx(), spot.cy()));
            }
        }
        let mut open: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (at, (_, token)) in self.read.iter().enumerate() {
            if !self.used[at] {
                open.entry(token).or_default().push(at);
            }
        }
        let (width, height) = (self.page.width.max(1.0), self.page.height.max(1.0));
        let mut pairs: Vec<(f32, usize, usize)> = Vec::new();
        for (at, (_, token)) in self.printed.iter().enumerate() {
            if self.given[at].is_some() {
                continue;
            }
            let spot = self.spot(at);
            for &read in open.get(token.as_str()).into_iter().flatten() {
                let cell = self.read[read].0;
                let field = &self.fields[cell];
                let ((left, right), (top, bottom)) = (bands.across(field), bands.down(field));
                let outside = (left - spot.cx()).max(spot.cx() - right).max(0.0) / width
                    + 2.0 * (top - spot.cy()).max(spot.cy() - bottom).max(0.0) / height;
                let near = middles[cell]
                    .iter()
                    .map(|(x, y)| {
                        (spot.cx() - x).abs() / width + 3.0 * (spot.cy() - y).abs() / height
                    })
                    .min_by(f32::total_cmp);
                let distance = near.map_or(outside + 0.02, |near| 0.5 * outside + 0.1 * near);
                pairs.push((distance, at, read));
            }
            if pairs.len() > MOST_PAIRS {
                return false;
            }
        }
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
        if !last {
            pairs.truncate((pairs.len() / 3).max(1));
        }
        for (_, printed, read) in pairs {
            if self.given[printed].is_none() && !self.used[read] {
                self.give(printed, read);
            }
        }
        true
    }
}

fn place(page: &PageInput, readable: &[u32], area: Rect, fields: &[Field]) -> Option<Placed> {
    let rows = fields.iter().map(|f| f.row + f.rowspan).max()?;
    let columns = fields.iter().map(|f| f.col + f.colspan).max()?;
    let reach = Rect::from_edges(
        area.x - ASIDE * page.width,
        area.y - OVER * page.height,
        area.right() + ASIDE * page.width,
        area.bottom() + OVER * page.height,
    );
    let printed: Vec<(u32, String)> = readable
        .iter()
        .filter(|&&id| reach.contains_center(&page.words[id as usize].bbox))
        .flat_map(|&id| {
            tokens(&page.words[id as usize].text)
                .into_iter()
                .map(move |t| (id, t))
        })
        .collect();
    let read: Vec<(usize, String)> = fields
        .iter()
        .enumerate()
        .flat_map(|(cell, field)| tokens(&field.text).into_iter().map(move |t| (cell, t)))
        .collect();
    if printed.is_empty() || read.is_empty() {
        return None;
    }
    let mut matching = Matching {
        given: vec![None; printed.len()],
        used: vec![false; read.len()],
        page,
        fields,
        printed,
        read,
        area,
        rows: rows as usize,
        columns: columns as usize,
    };
    matching.phrases();
    for round in 0..3 {
        let bands = matching.bands();
        if !matching.nearest(&bands, round == 2) {
            return None;
        }
    }
    let mut held: Vec<Vec<u32>> = vec![Vec::new(); fields.len()];
    let mut home: BTreeMap<u32, usize> = BTreeMap::new();
    for ((id, _), read) in matching.printed.iter().zip(&matching.given) {
        if let Some(read) = read {
            home.entry(*id).or_insert(matching.read[*read].0);
        }
    }
    let hull = home
        .keys()
        .map(|&id| page.words[id as usize].bbox)
        .reduce(|a, b| a.union(&b))?;
    let (mut found, mut all) = (0, 0);
    for (id, token) in &matching.printed {
        if !leader(token) && hull.contains_center(&page.words[*id as usize].bbox) {
            let letters = token.chars().count();
            all += letters;
            found += if home.contains_key(id) { letters } else { 0 };
        }
    }
    for (&id, &cell) in &home {
        held[cell].push(id);
    }
    let confirmed = matching.used.iter().filter(|u| **u).count();
    let confirmed = confirmed as f32 / matching.used.len() as f32;
    let covered = found as f32 / all.max(1) as f32;
    let mut fields = fields.to_vec();
    exchange(page, &mut fields, &held, columns);
    matching.fields = &fields;
    let bands = matching.bands();
    let cells: Vec<ShapeCell> = fields
        .iter()
        .zip(held)
        .map(|(field, words)| ShapeCell {
            row: field.row,
            col: field.col,
            rowspan: field.rowspan,
            colspan: field.colspan,
            header: field.header,
            empty: words.is_empty(),
            bbox: words
                .iter()
                .map(|&id| page.words[id as usize].bbox)
                .reduce(|a, b| a.union(&b))
                .unwrap_or_else(|| slot(field, &bands)),
            words,
        })
        .collect();
    let (rows, cells) = level(page, &hull, cells, &bands.columns);
    let strayed = strayed(&cells, &bands.columns);
    Some(Placed {
        covered,
        confirmed,
        strayed,
        region: ModelRegion {
            kind: RegionKind::Table,
            bbox: hull,
            score: COVERED,
            table: Some(TableShape {
                rows,
                cols: columns,
                cells,
            }),
        },
    })
}

type Extent = (f32, f32);

struct Line {
    from: u32,
    cells: Vec<usize>,
    extent: Option<Extent>,
}

fn depth(cell: &ShapeCell) -> Extent {
    (cell.bbox.y, cell.bbox.bottom())
}

fn shared(a: Extent, b: Extent) -> f32 {
    a.1.min(b.1) - a.0.max(b.0)
}

fn same_line(a: Extent, b: Extent) -> bool {
    shared(a, b) > 0.6 * (a.1 - a.0).min(b.1 - b.0).max(1.0)
}

fn boxed(page: &PageInput, area: &Rect, sides: Extent, extent: Extent) -> bool {
    page.rules.iter().any(|r| {
        r.w <= 2.0
            && r.y <= extent.0 + 2.0
            && r.bottom() >= extent.1 - 2.0
            && (sides.0 - 12.0..=sides.1 + 12.0).contains(&r.cx())
    }) && !page.rules.iter().any(|r| {
        r.h <= 2.0 && r.cy() > extent.0 + 2.0 && r.cy() < extent.1 - 2.0 && r.overlap_x(area) > 0.0
    })
}

fn exchange(page: &PageInput, fields: &mut [Field], held: &[Vec<u32>], columns: u32) {
    let mut bodies: Vec<Option<Rect>> = vec![None; columns as usize];
    let mut labels = bodies.clone();
    for (field, words) in fields.iter().zip(held).filter(|(f, _)| f.colspan == 1) {
        let kind = if field.header {
            &mut labels
        } else {
            &mut bodies
        };
        let whole = &mut kind[field.col as usize];
        for &id in words {
            let spot = page.words[id as usize].bbox;
            *whole = Some(whole.map_or(spot, |w| w.union(&spot)));
        }
    }
    for left in 0..(columns as usize).saturating_sub(1) {
        let (from, to) = match (bodies[left], bodies[left + 1]) {
            (Some(_), None) => (left, left + 1),
            (None, Some(_)) => (left + 1, left),
            _ => continue,
        };
        let under = |label: usize| {
            labels[label]
                .zip(bodies[from])
                .map_or(0.0, |(l, b)| l.overlap_x(&b))
        };
        if under(to) > under(from).max(0.0) {
            bodies.swap(from, to);
            for field in fields.iter_mut().filter(|f| f.colspan == 1 && !f.header) {
                if field.col as usize == from {
                    field.col = to as u32;
                } else if field.col as usize == to {
                    field.col = from as u32;
                }
            }
        }
    }
}

fn slot(field: &Field, bands: &Bands) -> Rect {
    let ((left, right), (top, bottom)) = (bands.across(field), bands.down(field));
    Rect::from_edges(left, top, right.max(left + 1.0), bottom.max(top + 1.0))
}

fn printed_lines(page: &PageInput, area: &Rect, cells: &[ShapeCell], rows: u32) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    for row in 0..rows {
        let mut members: Vec<usize> = (0..cells.len())
            .filter(|&c| cells[c].row == row && cells[c].rowspan == 1 && !cells[c].empty)
            .collect();
        members.sort_by(|&a, &b| cells[a].bbox.y.total_cmp(&cells[b].bbox.y));
        let first = lines.len();
        for member in members {
            let extent = depth(&cells[member]);
            if let Some(line) = lines[first..].last_mut()
                && let Some(so_far) = line.extent
                && (shared(so_far, extent) > 0.0
                    || boxed(
                        page,
                        area,
                        (area.x, area.right()),
                        (so_far.0, extent.1.max(so_far.1)),
                    ))
            {
                line.extent = Some((so_far.0, so_far.1.max(extent.1)));
                line.cells.push(member);
                continue;
            }
            lines.push(Line {
                from: row,
                cells: vec![member],
                extent: Some(extent),
            });
        }
        if lines.len() == first {
            lines.push(Line {
                from: row,
                cells: Vec::new(),
                extent: None,
            });
        }
    }
    lines
}

fn astray(cell: &ShapeCell, columns: &[Extent]) -> bool {
    let last = (cell.col + cell.colspan - 1) as usize;
    let slack = 0.5 * cell.bbox.h;
    cell.bbox.cx() < columns[cell.col as usize].0 - slack
        || cell.bbox.cx() > columns[last].1 + slack
}

fn strayed(cells: &[ShapeCell], columns: &[Extent]) -> f32 {
    let filled = cells.iter().filter(|c| !c.empty);
    let (mut lost, mut all) = (0, 0);
    for cell in filled {
        all += 1;
        let at = cell.col as usize;
        let own = shared((cell.bbox.x, cell.bbox.right()), columns[at]);
        let taken = cell.colspan == 1
            && [at.checked_sub(1), Some(at + 1)]
                .into_iter()
                .flatten()
                .filter_map(|c| columns.get(c))
                .any(|&band| shared((cell.bbox.x, cell.bbox.right()), band) > own.max(0.0));
        lost += usize::from(taken || astray(cell, columns));
    }
    lost as f32 / all.max(1) as f32
}

fn anchor(cells: &mut [ShapeCell], members: &[usize], columns: &[Extent]) {
    if !members.iter().any(|&m| astray(&cells[m], columns)) {
        return centre(cells, members, columns);
    }
    let mut places: Vec<(usize, usize, usize)> = members
        .iter()
        .map(|&member| {
            let cell = &cells[member];
            let extent = (cell.bbox.x, cell.bbox.right());
            let over: Vec<usize> = (0..columns.len())
                .filter(|&c| shared(extent, columns[c]) > 0.0)
                .collect();
            let gap = |c: &usize| {
                let outside = (columns[*c].0 - cell.bbox.cx()).max(cell.bbox.cx() - columns[*c].1);
                outside.max(0.0) - shared(extent, columns[*c]).max(0.0)
            };
            let best = (0..columns.len()).min_by(|a, b| gap(a).total_cmp(&gap(b)));
            match (over.first(), over.last()) {
                (Some(&first), Some(&last)) if cell.header || cell.colspan > 1 => {
                    (first, last, member)
                }
                _ => (best.unwrap_or(0), best.unwrap_or(0), member),
            }
        })
        .collect();
    places.sort_unstable();
    if places.windows(2).any(|p| p[0].1 >= p[1].0) {
        return;
    }
    for at in 0..places.len() {
        let low = at.checked_sub(1).map_or(0, |before| places[before].1 + 1);
        let high = places.get(at + 1).map_or(columns.len(), |after| after.0);
        let (first, last, member) = &mut places[at];
        let cell = &mut cells[*member];
        while *last - *first + 1 < cell.colspan as usize {
            let before = (*first > low).then(|| cell.bbox.cx() - columns[*first - 1].0);
            let after = (*last + 1 < high).then(|| columns[*last + 1].1 - cell.bbox.cx());
            match (before, after) {
                (Some(before), Some(after)) if before <= after => *first -= 1,
                (_, Some(_)) => *last += 1,
                (Some(_), None) => *first -= 1,
                (None, None) => break,
            }
        }
        cell.col = *first as u32;
        cell.colspan = (*last - *first + 1) as u32;
    }
    centre(cells, members, columns);
}

fn centre(cells: &mut [ShapeCell], members: &[usize], columns: &[Extent]) {
    let mut free = vec![true; columns.len()];
    for &member in members {
        let cell = &cells[member];
        free[cell.col as usize..(cell.col + cell.colspan) as usize].fill(false);
    }
    for &member in members {
        let cell = &mut cells[member];
        if !cell.header || cell.col == 0 {
            continue;
        }
        loop {
            let (first, last) = (cell.col as usize, (cell.col + cell.colspan) as usize - 1);
            let off = |first: usize, last: usize| {
                ((columns[first].0 + columns[last].1) / 2.0 - cell.bbox.cx()).abs()
            };
            let slack = 0.5 * cell.bbox.h;
            if first > 1 && free[first - 1] && off(first - 1, last) + slack < off(first, last) {
                free[first - 1] = false;
                cell.col -= 1;
            } else if last + 1 < columns.len()
                && free[last + 1]
                && off(first, last + 1) + slack < off(first, last)
            {
                free[last + 1] = false;
            } else {
                break;
            }
            cell.colspan += 1;
        }
    }
}

fn narrow(cells: &mut [ShapeCell], columns: &[Extent]) {
    let Some(&end) = columns.last() else {
        return;
    };
    for cell in cells {
        if cell.empty || cell.colspan == 1 {
            continue;
        }
        let next = columns.get(cell.col as usize + 1).map_or(end.1, |c| c.0);
        let left = columns[cell.col as usize].0 + cell.bbox.h;
        if !cell.header && cell.bbox.x < left && cell.bbox.right() < next {
            cell.colspan = 1;
        }
        if cell.colspan as usize != columns.len() {
            continue;
        }
        let off = |first: usize| ((columns[first].0 + end.1) / 2.0 - cell.bbox.cx()).abs();
        if columns.len() > 2 && cell.bbox.x > columns[0].1 && off(1) + 0.5 * cell.bbox.h < off(0) {
            cell.col = 1;
            cell.colspan -= 1;
        }
    }
}

fn level(
    page: &PageInput,
    area: &Rect,
    mut cells: Vec<ShapeCell>,
    columns: &[Extent],
) -> (u32, Vec<ShapeCell>) {
    let rows = cells.iter().map(|c| c.row + c.rowspan).max().unwrap_or(0);
    narrow(&mut cells, columns);
    let mut lines = printed_lines(page, area, &cells, rows);
    for (at, cell) in cells.iter_mut().enumerate() {
        let extent = depth(cell);
        let one = cell
            .words
            .iter()
            .map(|&id| page.words[id as usize].bbox)
            .all(|b| same_line((b.y, b.bottom()), extent));
        if cell.rowspan == 1 || cell.empty || !cell.header || !one {
            continue;
        }
        let whole = lines
            .iter()
            .filter(|l| (cell.row..cell.row + cell.rowspan).contains(&l.from))
            .filter_map(|l| l.extent)
            .fold(extent, |a, b| (a.0.min(b.0), a.1.max(b.1)));
        let left = (cell.col as usize).checked_sub(1).map(|c| columns[c].1);
        let right = columns.get((cell.col + cell.colspan) as usize).map(|c| c.0);
        let sides = (left.unwrap_or(area.x), right.unwrap_or(area.right()));
        if boxed(page, &cell.bbox, sides, whole) {
            continue;
        }
        let beside: Vec<usize> = (0..lines.len())
            .filter(|&l| lines[l].extent.is_some_and(|e| shared(e, extent) > 0.0))
            .collect();
        match beside[..] {
            [] => {
                let from = cell.row + cell.rowspan - 1;
                let after = lines.partition_point(|l| l.from <= from);
                lines.insert(
                    after,
                    Line {
                        from,
                        cells: vec![at],
                        extent: Some(extent),
                    },
                );
            }
            [only] => lines[only].cells.push(at),
            _ => continue,
        }
        cell.rowspan = 1;
    }
    let mut merged: Vec<(Line, Vec<u32>)> = Vec::new();
    for line in lines {
        let from = line.from;
        if let Some((above, sources)) = merged.last_mut()
            && let (Some(a), Some(b)) = (above.extent, line.extent)
            && !sources.contains(&from)
            && same_line(a, b)
        {
            let members: Vec<usize> = above.cells.iter().chain(&line.cells).copied().collect();
            let gap = |cell: &ShapeCell, c: u32| {
                let band = columns[c as usize];
                (band.0 - cell.bbox.cx()).max(cell.bbox.cx() - band.1)
            };
            let mut places: Vec<(u32, u32)> = members
                .iter()
                .map(|&m| {
                    let cell = &cells[m];
                    let crowded = members.iter().any(|&o| {
                        o != m
                            && cells[o].col < cell.col + cell.colspan
                            && cell.col < cells[o].col + cells[o].colspan
                    });
                    if cell.colspan == 1 || !crowded {
                        return (cell.col, cell.colspan);
                    }
                    let nearest = (cell.col..cell.col + cell.colspan)
                        .min_by(|&a, &b| gap(cell, a).total_cmp(&gap(cell, b)));
                    (nearest.unwrap_or(cell.col), 1)
                })
                .collect();
            let apart = |places: &[(u32, u32)]| {
                let mut places = places.to_vec();
                places.sort_unstable();
                places.windows(2).all(|p| p[0].0 + p[0].1 <= p[1].0)
            };
            if !apart(&places) {
                for (place, &m) in places.iter_mut().zip(&members) {
                    let nearest = (0..columns.len() as u32)
                        .min_by(|&a, &b| gap(&cells[m], a).total_cmp(&gap(&cells[m], b)));
                    *place = (nearest.unwrap_or(place.0), 1);
                }
            }
            if apart(&places) {
                for (&member, (col, colspan)) in members.iter().zip(places) {
                    cells[member].col = col;
                    cells[member].colspan = colspan;
                }
                above.cells = members;
                above.extent = Some((a.0.min(b.0), a.1.max(b.1)));
                sources.push(from);
                continue;
            }
        }
        merged.push((line, vec![from]));
    }
    for (line, _) in &merged {
        anchor(&mut cells, &line.cells, columns);
    }
    let mut height = f32::MIN;
    let mut order: Vec<(f32, usize)> = merged
        .iter()
        .enumerate()
        .map(|(at, (line, _))| {
            height = line.extent.map_or(height, |e| (e.0 + e.1) / 2.0);
            (height, at)
        })
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut out: Vec<ShapeCell> = Vec::new();
    let mut spans: Vec<(u32, u32)> = vec![(u32::MAX, 0); rows as usize];
    let mut titled: Vec<bool> = Vec::with_capacity(order.len());
    let mut headed = false;
    for (row, &(_, at)) in order.iter().enumerate() {
        let row = row as u32;
        let (line, sources) = &merged[at];
        for &from in sources {
            let span = &mut spans[from as usize];
            *span = (span.0.min(row), span.1.max(row));
        }
        let label = headed && line.cells.len() == 1 && cells[line.cells[0]].col == 0;
        let header = !label && line.cells.iter().any(|&c| cells[c].header);
        headed |= header;
        titled.push(header);
        out.extend(line.cells.iter().map(|&c| ShapeCell {
            row,
            header: cells[c].header && !label,
            ..cells[c].clone()
        }));
    }
    for cell in cells.iter().filter(|c| c.rowspan > 1 && !c.empty) {
        let covered = &spans[cell.row as usize..(cell.row + cell.rowspan) as usize];
        let first = covered.iter().map(|s| s.0).min().unwrap_or(0);
        let last = covered.iter().map(|s| s.1).max().unwrap_or(first);
        out.push(ShapeCell {
            row: first,
            rowspan: last - first + 1,
            ..cell.clone()
        });
    }
    let rows = order.len() as u32;
    let mut held = vec![false; order.len() * columns.len()];
    for cell in &out {
        for row in cell.row..cell.row + cell.rowspan {
            for col in cell.col..cell.col + cell.colspan {
                held[row as usize * columns.len() + col as usize] = true;
            }
        }
    }
    for (at, _) in held.iter().enumerate().filter(|(_, held)| !**held) {
        let (row, col) = (at / columns.len(), at % columns.len());
        let extent = merged[order[row].1]
            .0
            .extent
            .unwrap_or((area.y, area.y + 1.0));
        out.push(ShapeCell {
            row: row as u32,
            col: col as u32,
            rowspan: 1,
            colspan: 1,
            header: titled[row],
            empty: true,
            words: Vec::new(),
            bbox: Rect::from_edges(columns[col].0, extent.0, columns[col].1, extent.1),
        });
    }
    out.sort_by_key(|c| (c.row, c.col));
    (rows, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use librarian_core::layout::Word;

    #[test]
    fn cells_take_printed_words_and_none_that_was_misread() {
        let printed = [
            ("Item", 50.0, 100.0),
            ("Change", 210.0, 100.0),
            ("Sales", 50.0, 120.0),
            ("5", 190.0, 120.0),
            ("2%", 260.0, 120.0),
            ("Costs", 50.0, 140.0),
            ("5", 190.0, 140.0),
            ("3%", 260.0, 140.0),
        ];
        let mut page = PageInput {
            width: 600.0,
            height: 800.0,
            words: printed
                .iter()
                .map(|&(text, x, y)| Word {
                    text: text.into(),
                    bbox: Rect::from_edges(x, y, x + 7.0 * text.len() as f32, y + 10.0),
                    size: 10.0,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let reading = "![table](50,50,600,950) <table><tr><th>Item</th><th>Change</th></tr>\
            <tr><td>Sales</td><td>5</td><td>2%</td></tr>\
            <tr><td>Costs</td><td>5</td><td>8%</td></tr></table>";
        adopt(
            &mut page,
            &[],
            Rect::from_edges(0.0, 90.0, 600.0, 160.0),
            reading,
        );
        let regions = page.regions.expect("the table is placed");
        let table = regions[0].table.as_ref().expect("the region is a table");
        let cells: Vec<(u32, u32, u32, &[u32])> = table
            .cells
            .iter()
            .map(|c| (c.row, c.col, c.colspan, c.words.as_slice()))
            .collect();
        assert_eq!(
            cells,
            [
                (0, 0, 1, &[0][..]),
                (0, 1, 2, &[1]),
                (1, 0, 1, &[2]),
                (1, 1, 1, &[3]),
                (1, 2, 1, &[4]),
                (2, 0, 1, &[5]),
                (2, 1, 1, &[6]),
                (2, 2, 1, &[]),
            ]
        );
    }
}
