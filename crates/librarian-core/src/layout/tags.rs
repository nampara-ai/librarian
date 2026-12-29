//! Tables that the author declared in the structure tree of a tagged PDF.
//!
//! The tree is a claim, not a measurement. A table is taken from it only when
//! the words of its cells lie on the page as the rows and columns say.
use super::geom::{median, union_all};
use super::text::{list_marker, word_baseline, word_size};
use super::{ModelRegion, PageInput, Rect, RegionKind, ShapeCell, TableShape, Tag};

const ROWS_MOST: usize = 2_000;
const COLUMNS_MOST: usize = 200;
const COLUMNS_FITTED: usize = 40;

#[derive(Clone)]
struct Cell {
    row: usize,
    col: usize,
    rowspan: usize,
    colspan: usize,
    header: bool,
    words: Vec<u32>,
    bbox: Option<Rect>,
}

/// Tables of the page whose tags agree with the geometry.
pub fn tables(page: &PageInput) -> Vec<ModelRegion> {
    let tags = &page.tags;
    let parent = |at: usize| tags[at].parent.map(|p| p as usize).filter(|p| *p < at);
    let nearest = |from: Option<usize>, kinds: &[&str]| {
        let mut at = from;
        while let Some(tag) = at {
            if kinds.contains(&tags[tag].kind.as_str()) {
                return at;
            }
            at = parent(tag);
        }
        None
    };
    // A table that holds another table arranges the page.
    let mut nested = vec![false; tags.len()];
    for (at, tag) in tags.iter().enumerate() {
        if tag.kind == "Table"
            && let Some(outer) = nearest(parent(at), &["Table"])
        {
            nested[outer] = true;
        }
    }
    let mut words: Vec<Vec<u32>> = vec![Vec::new(); tags.len()];
    for (id, word) in page.words.iter().enumerate() {
        let owner = word.tag.map(|o| o as usize).filter(|o| *o < tags.len());
        if let Some(cell) = nearest(owner, &["TD", "TH"]) {
            words[cell].push(id as u32);
        }
    }
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); tags.len()];
    let mut cells: Vec<Vec<usize>> = vec![Vec::new(); tags.len()];
    for (at, tag) in tags.iter().enumerate() {
        match tag.kind.as_str() {
            "TR" => {
                if let Some(table) = nearest(parent(at), &["Table"]) {
                    rows[table].push(at);
                }
            }
            "TD" | "TH" => {
                if let Some(row) = nearest(parent(at), &["TR", "Table"]) {
                    cells[row].push(at);
                }
            }
            _ => {}
        }
    }
    let mut tried: Vec<(ModelRegion, Vec<Cell>)> = Vec::new();
    let mut pieces: Vec<Vec<Cell>> = Vec::new();
    for at in (0..tags.len()).filter(|at| tags[*at].kind == "Table" && !nested[*at]) {
        let Some(lists) = listed(page, tags, &rows[at], &cells, &mut words) else {
            continue;
        };
        let filled = lists.iter().flatten().filter(|cell| cell.bbox.is_some());
        let filled: Vec<Cell> = filled.cloned().collect();
        match table(page, lists) {
            Some(next) => tried.push((next, filled)),
            None if filled.is_empty() => {}
            None => pieces.push(filled),
        }
    }
    let mut free = vec![true; page.words.len()];
    for id in tried
        .iter()
        .filter_map(|r| r.0.table.as_ref())
        .flat_map(held)
    {
        free[id as usize] = false;
    }
    let mut found: Vec<(ModelRegion, Vec<Cell>)> = Vec::new();
    for (next, cells) in tried {
        if partial(page, &next, &free) {
            pieces.push(cells);
            continue;
        }
        match found.last_mut() {
            Some((last, held)) if continues(page, last, &next) => {
                append(last, next);
                held.extend(cells);
            }
            _ => found.push((next, cells)),
        }
    }
    free.fill(true);
    let whole = assembled(page, pieces, &mut found);
    let mut found: Vec<ModelRegion> = found.into_iter().map(|(region, _)| region).collect();
    found.extend(whole);
    // Many words between the cells that the tree does not place there: the
    // table arranges the page around them.
    found.retain(|region| {
        let own: std::collections::HashSet<u32> = region.table.iter().flat_map(held).collect();
        let foreign = (0..page.words.len() as u32).filter(|id| {
            let word = &page.words[*id as usize];
            !own.contains(id)
                && page.readable(word, false)
                && region.bbox.contains_center(&word.bbox)
        });
        let foreign = foreign.count();
        foreign < 20 || 5 * foreign < own.len()
    });
    for id in found.iter().filter_map(|r| r.table.as_ref()).flat_map(held) {
        free[id as usize] = false;
    }
    for region in &mut found {
        crown(page, region, &mut free);
    }
    found
}

enum Place {
    /// Not in the tree, as page furniture is.
    Outside,
    Cell,
    Plain,
    Other,
}

/// Whether a word stands in a cell of a declared table.
pub(crate) fn celled(page: &PageInput, id: u32) -> bool {
    matches!(place(page, id), Place::Cell)
}

/// The declared table that a word stands in.
pub fn within(page: &PageInput, id: u32) -> Option<usize> {
    let mut at = page.words[id as usize].tag.map(|tag| tag as usize);
    while let Some((here, tag)) = at.and_then(|at| Some((at, page.tags.get(at)?))) {
        if tag.kind == "Table" {
            return Some(here);
        }
        at = tag.parent.map(|p| p as usize).filter(|p| *p < here);
    }
    None
}

fn place(page: &PageInput, id: u32) -> Place {
    let mut found = Place::Outside;
    let mut at = page.words[id as usize].tag.map(|tag| tag as usize);
    while let Some(tag) = at.and_then(|at| page.tags.get(at).map(|tag| (at, tag))) {
        found = match (tag.1.kind.as_str(), found) {
            ("TD" | "TH", _) => return Place::Cell,
            ("P" | "Span" | "Div" | "NonStruct", Place::Outside) => Place::Plain,
            (_, Place::Outside) => Place::Other,
            ("P" | "Span" | "Div" | "NonStruct" | "Sect" | "Document" | "Part" | "Art", kept) => {
                kept
            }
            _ => Place::Other,
        };
        at = tag.1.parent.map(|p| p as usize).filter(|p| *p < tag.0);
    }
    found
}

fn held(shape: &TableShape) -> impl Iterator<Item = u32> + '_ {
    shape
        .cells
        .iter()
        .flat_map(|cell| cell.words.iter().copied())
}

struct Part {
    words: Vec<u32>,
    bbox: Rect,
}

/// The box of a cell without its dotted leaders. They run on under the next
/// cells, which cover them on the page.
fn hull(page: &PageInput, words: &[u32]) -> Option<Rect> {
    let boxed = |id: &u32| {
        let word = &page.words[*id as usize];
        let letters = word
            .text
            .trim_end_matches(['.', '·', '…', '_'])
            .chars()
            .count();
        let dots = word.text.chars().count() - letters;
        // A dot is about half as wide as a letter.
        let share = match dots {
            0..=3 => 1.0,
            _ => 2.0 * letters as f32 / (2 * letters + dots) as f32,
        };
        Rect::new(word.bbox.x, word.bbox.y, share * word.bbox.w, word.bbox.h)
    };
    let all = || words.iter().map(boxed);
    let solid = all().filter(|b| b.w > 0.0).reduce(|a, b| a.union(&b));
    solid.or_else(|| all().reduce(|a, b| a.union(&b)))
}

/// Lines of text, each cut where a gap is wider than a word space.
fn lines(page: &PageInput, mut ids: Vec<u32>) -> Vec<Vec<Part>> {
    let word = |id: u32| &page.words[id as usize];
    ids.sort_by(|a, b| word_baseline(word(*a)).total_cmp(&word_baseline(word(*b))));
    let mut lines: Vec<(f32, Vec<u32>)> = Vec::new();
    for id in ids {
        let baseline = word_baseline(word(id));
        match lines.last_mut() {
            Some((last, line)) if baseline - *last <= 0.3 * word_size(word(id)) => line.push(id),
            _ => lines.push((baseline, vec![id])),
        }
    }
    let cut = |(_, mut line): (f32, Vec<u32>)| {
        line.sort_by(|a, b| word(*a).bbox.x.total_cmp(&word(*b).bbox.x));
        let mut parts: Vec<Part> = Vec::new();
        for id in line {
            let bbox = word(id).bbox;
            match parts.last_mut() {
                Some(part) if bbox.x - part.bbox.right() < word_size(word(id)) => {
                    part.words.push(id);
                    part.bbox = part.bbox.union(&bbox);
                }
                _ => parts.push(Part {
                    words: vec![id],
                    bbox,
                }),
            }
        }
        parts
    };
    lines.into_iter().map(cut).collect()
}

/// A cell that holds several rows of the same three columns or more arranges
/// the page around another table. Justified text has wide gaps too, but they
/// do not line up.
fn crowded(page: &PageInput, words: &[u32]) -> bool {
    if words.len() < 9 {
        return false;
    }
    let lines = lines(page, words.to_vec());
    let level = |above: &[Part], below: &[Part]| {
        above.len() >= 3
            && above.len() == below.len()
            && above.iter().enumerate().all(|(at, part)| {
                let met = |other: &Part| part.bbox.overlap_x(&other.bbox) > 0.0;
                below
                    .iter()
                    .enumerate()
                    .all(|(other, p)| met(p) == (at == other))
            })
    };
    lines
        .windows(2)
        .filter(|pair| level(&pair[0], &pair[1]))
        .count()
        >= 2
}

fn columns(shape: &TableShape) -> Vec<Option<(f32, f32)>> {
    let mut extents = vec![None; shape.cols as usize];
    for cell in shape.cells.iter().filter(|c| c.colspan == 1 && !c.empty) {
        let (from, to) = (cell.bbox.x, cell.bbox.right());
        let slot: &mut Option<(f32, f32)> = &mut extents[cell.col as usize];
        *slot = Some(slot.map_or((from, to), |s| (s.0.min(from), s.1.max(to))));
    }
    extents
}

/// Authors break one table into two that stand directly below each other.
/// The second one goes on with the same columns and has no header.
fn continues(page: &PageInput, above: &ModelRegion, below: &ModelRegion) -> bool {
    let (Some(first), Some(second)) = (&above.table, &below.table) else {
        return false;
    };
    if first.cols != second.cols || second.cells.iter().any(|c| c.header) {
        return false;
    }
    let text = |c: &ShapeCell| {
        !c.words.iter().any(|id| {
            page.words[*id as usize]
                .text
                .contains(|c: char| c.is_ascii_digit())
        })
    };
    let mut opening = second.cells.iter().filter(|c| c.row == 0 && !c.empty);
    if opening.clone().count() >= 2 && opening.all(text) {
        return false;
    }
    let mut tops = vec![f32::MAX; first.rows as usize];
    for cell in first.cells.iter().filter(|c| !c.empty) {
        let top = &mut tops[cell.row as usize];
        *top = top.min(cell.bbox.y);
    }
    tops.retain(|top| *top < f32::MAX);
    let mut steps: Vec<f32> = tops.windows(2).map(|pair| pair[1] - pair[0]).collect();
    let gap = below.bbox.y - above.bbox.bottom();
    if steps.is_empty() || gap < -1.0 || gap > median(&mut steps) {
        return false;
    }
    let between = |word: &super::Word| {
        word.bbox.cy() > above.bbox.bottom()
            && word.bbox.cy() < below.bbox.y
            && word.bbox.overlap_x(&above.bbox) > 0.0
    };
    if page.words.iter().any(between) {
        return false;
    }
    let pairs = || {
        columns(first)
            .into_iter()
            .zip(columns(second))
            .filter_map(|(a, b)| a.zip(b))
    };
    pairs().count() >= 2 && pairs().all(|(a, b)| a.0 < b.1 && b.0 < a.1)
}

/// Some programs split one table into two that stand side by side, or leave a
/// column out. The missing words then stand beside the rows.
fn partial(page: &PageInput, region: &ModelRegion, free: &[bool]) -> bool {
    let Some(shape) = &region.table else {
        return true;
    };
    let ids = held(shape).collect();
    let level: Vec<f32> = lines(page, ids)
        .iter()
        .map(|line| base(page, line))
        .collect();
    let beside = |left: bool| {
        let near = |id: &u32| {
            let word = &page.words[*id as usize];
            free[*id as usize]
                && page.readable(word, false)
                && !word.rotated
                && word.bbox.cy() > region.bbox.y
                && word.bbox.cy() < region.bbox.bottom()
                && match left {
                    true => word.bbox.right() <= region.bbox.x,
                    false => word.bbox.x >= region.bbox.right(),
                }
        };
        let ids: Vec<u32> = (0..page.words.len() as u32).filter(near).collect();
        let all = lines(page, ids);
        let on = |line: &&Vec<Part>| {
            let at = base(page, line);
            level.iter().any(|l| (l - at).abs() <= 2.0)
        };
        let met = all.iter().filter(on).count();
        met >= 3 && 10 * met >= 9 * all.len() && 2 * met >= shape.rows as usize
    };
    // Some spreadsheets are written as many tables of one cell each. Two of
    // them then stand side by side directly above or below.
    let shreds = |below: bool| {
        let touching = (0..page.words.len() as u32).filter(|id| {
            let word = &page.words[*id as usize];
            let gap = match below {
                true => word.bbox.y - region.bbox.bottom(),
                false => region.bbox.y - word.bbox.bottom(),
            };
            free[*id as usize]
                && word.bbox.overlap_x(&region.bbox) > 0.0
                && (-1.0..=1.5 * word_size(word)).contains(&gap)
        });
        let mut tables: Vec<usize> = touching.filter_map(|id| within(page, id)).collect();
        tables.sort_unstable();
        tables.dedup();
        tables.len() >= 2
    };
    beside(true) || beside(false) || shreds(true) || shreds(false)
}

fn base(page: &PageInput, line: &[Part]) -> f32 {
    let words = line.iter().flat_map(|part| &part.words);
    let mut bases: Vec<f32> = words
        .map(|id| word_baseline(&page.words[*id as usize]))
        .collect();
    median(&mut bases)
}

fn append(above: &mut ModelRegion, below: ModelRegion) {
    let bbox = above.bbox.union(&below.bbox);
    if let (Some(first), Some(second)) = (&mut above.table, below.table) {
        let rows = first.rows;
        first.rows += second.rows;
        first.cells.extend(second.cells.into_iter().map(|mut cell| {
            cell.row += rows;
            cell
        }));
        above.bbox = bbox;
    }
}

/// A header row that repeats on every page is often marked as page furniture
/// or left out of the table. Take it back when each of its entries stands
/// over a column of its own.
fn crown(page: &PageInput, region: &mut ModelRegion, free: &mut [bool]) {
    let Some(shape) = region.table.as_mut() else {
        return;
    };
    if shape.cells.iter().any(|c| c.header) {
        return;
    }
    let extents = columns(shape);
    let filled: Vec<(usize, (f32, f32))> = extents
        .iter()
        .enumerate()
        .filter_map(|(c, e)| Some((c, (*e)?)))
        .collect();
    let above: Vec<u32> = (0..page.words.len() as u32)
        .filter(|id| {
            let word = &page.words[*id as usize];
            free[*id as usize]
                && page.readable(word, false)
                && !word.rotated
                && word.bbox.cy() < region.bbox.y
                && word.bbox.right() > region.bbox.x
                && word.bbox.x < region.bbox.right()
        })
        .collect();
    let mut top = region.bbox.y;
    let mut rows: Vec<(Rect, Vec<Vec<u32>>)> = Vec::new();
    for line in lines(page, above).into_iter().rev() {
        let bbox = union_all(line.iter().map(|part| part.bbox));
        let size = line
            .iter()
            .flat_map(|part| &part.words)
            .map(|id| word_size(&page.words[*id as usize]))
            .fold(0.0, f32::max);
        let gap = top - bbox.bottom();
        if gap > 1.2 * size || line.len() < 2 {
            break;
        }
        // The column is the one whose words the entry overlaps most.
        let mut home: Vec<usize> = Vec::new();
        for part in &line {
            let shared = |e: &(f32, f32)| part.bbox.right().min(e.1) - part.bbox.x.max(e.0);
            let best = filled
                .iter()
                .max_by(|a, b| shared(&a.1).total_cmp(&shared(&b.1)));
            match best.filter(|(_, e)| shared(e) > 0.0) {
                Some((col, _)) if home.last().is_none_or(|last| last < col) => home.push(*col),
                _ => break,
            }
        }
        if home.len() < line.len() {
            break;
        }
        let mut words = line.iter().flat_map(|part| &part.words);
        let fits = words.all(|id| match place(page, *id) {
            Place::Outside | Place::Cell => true,
            Place::Plain => {
                let named = home[0] != filled[0].0;
                home.len() >= 3 && home.len() + usize::from(named) == filled.len()
            }
            Place::Other => false,
        });
        if !fits {
            break;
        }
        top = bbox.y;
        // Lines that nearly touch are one wrapped row.
        if rows.is_empty() || gap > 0.5 * size {
            rows.push((bbox, vec![Vec::new(); shape.cols as usize]));
        }
        let Some((row, cells)) = rows.last_mut() else {
            break;
        };
        *row = row.union(&bbox);
        for (part, col) in line.into_iter().zip(home) {
            let mut words = part.words;
            words.append(&mut cells[col]);
            cells[col] = words;
        }
    }
    let most = rows
        .iter()
        .map(|(_, cells)| cells.iter().filter(|c| !c.is_empty()).count())
        .max();
    if most.is_none_or(|most| 2 * most < filled.len()) {
        return;
    }
    let count = rows.len() as u32;
    for cell in &mut shape.cells {
        cell.row += count;
    }
    shape.rows += count;
    for (row, (band, cells)) in rows.into_iter().rev().enumerate() {
        region.bbox = region.bbox.union(&band);
        for (col, words) in cells.into_iter().enumerate() {
            let (left, right) = extents[col].unwrap_or((band.x, band.x));
            words.iter().for_each(|id| free[*id as usize] = false);
            shape.cells.push(ShapeCell {
                row: row as u32,
                col: col as u32,
                rowspan: 1,
                colspan: 1,
                header: true,
                empty: words.is_empty(),
                bbox: match words.is_empty() {
                    true => Rect::from_edges(left, band.y, right, band.bottom()),
                    false => union_all(words.iter().map(|id| page.words[*id as usize].bbox)),
                },
                words,
            });
        }
    }
}

/// Records that the author wrote into one row, line by line. The cells have
/// the same number of lines at the same heights, and one lists figures.
fn unstacked(page: &PageInput, lists: Vec<Vec<Cell>>, size: f32) -> Vec<Vec<Cell>> {
    let mut rows: Vec<Vec<Cell>> = Vec::new();
    for mut list in lists {
        let stacks: Vec<Vec<Vec<Part>>> = list
            .iter()
            .filter(|cell| cell.bbox.is_some())
            .map(|cell| lines(page, cell.words.clone()))
            .collect();
        let count = stacks.first().map_or(0, Vec::len);
        let level = |stack: &Vec<Vec<Part>>| {
            stack.len() == count
                && stack
                    .iter()
                    .zip(&stacks[0])
                    .all(|(line, first)| (base(page, line) - base(page, first)).abs() <= 0.3 * size)
        };
        let figures = |stack: &Vec<Vec<Part>>| {
            stack.iter().all(|line| {
                let ids = || line.iter().flat_map(|part| &part.words);
                let text = |id: &u32| page.words[*id as usize].text.as_str();
                ids().count() <= 2
                    && ids().any(|id| text(id).contains(|c: char| c.is_ascii_digit()))
            })
        };
        if stacks.len() >= 2 && count >= 3 && stacks.iter().all(level) && stacks.iter().any(figures)
        {
            let mut stacks = stacks.into_iter();
            let mut split: Vec<Vec<Cell>> = (0..count).map(|_| Vec::new()).collect();
            for cell in list {
                let mut stack = cell.bbox.and_then(|_| stacks.next()).into_iter().flatten();
                for row in &mut split {
                    let line: Vec<Part> = stack.next().unwrap_or_default();
                    row.push(Cell {
                        bbox: (!line.is_empty()).then(|| union_all(line.iter().map(|p| p.bbox))),
                        words: line.into_iter().flat_map(|part| part.words).collect(),
                        ..cell
                    });
                }
            }
            rows.extend(split);
        } else {
            rows.push(std::mem::take(&mut list));
        }
    }
    for (row, list) in rows.iter_mut().enumerate() {
        list.iter_mut().for_each(|cell| cell.row = row);
    }
    rows
}

/// Column numbers as the span attributes give them.
fn placed(lists: Vec<Vec<Cell>>) -> Option<(usize, Vec<Cell>)> {
    let mut cells = Vec::new();
    // Rows still covered by a cell from above, for each column.
    let mut covered: Vec<usize> = Vec::new();
    for list in lists {
        let mut col = 0;
        for mut cell in list {
            while covered.get(col).is_some_and(|left| *left > 0) {
                col += 1;
            }
            let end = col + cell.colspan;
            if end > COLUMNS_MOST {
                return None;
            }
            covered.resize(covered.len().max(end), 0);
            covered[col..end].fill(cell.rowspan);
            cell.col = col;
            cells.push(cell);
            col = end;
        }
        covered
            .iter_mut()
            .for_each(|left| *left = left.saturating_sub(1));
    }
    Some((covered.len(), cells))
}

/// Column numbers for a table without span attributes whose rows differ in
/// length. Office programs write no spans. They leave out the cells that a
/// merged cell covers, and some leave out empty cells. The rows with the most
/// cells show the columns, and the cells of every other row are laid over
/// them in their order at the least total misfit.
fn arranged(mut lists: Vec<Vec<Cell>>, size: f32) -> Option<(usize, Vec<Cell>)> {
    let filled = |list: &[Cell]| list.iter().any(|c| c.bbox.is_some());
    let cols = lists.iter().filter(|l| filled(l)).map(Vec::len).max()?;
    if !(2..=COLUMNS_FITTED).contains(&cols) {
        return None;
    }
    let mut extents: Vec<Option<(f32, f32)>> = vec![None; cols];
    for list in &mut lists {
        if list.iter().all(|cell| cell.bbox.is_some()) {
            let middle = |cell: &Cell| cell.bbox.map_or(0.0, |b| b.cx());
            list.sort_by(|a, b| middle(a).total_cmp(&middle(b)));
        }
        if list.len() == cols {
            for (slot, cell) in extents.iter_mut().zip(list) {
                if let Some(b) = cell.bbox {
                    let (from, to) = slot.unwrap_or((b.x, b.right()));
                    *slot = Some((from.min(b.x), to.max(b.right())));
                }
            }
        }
    }
    // A column that is empty in every full row lies between its neighbours.
    let before: Vec<f32> = (0..=cols)
        .map(|c| {
            extents[..c]
                .iter()
                .flatten()
                .map(|e| e.1)
                .fold(f32::MIN, f32::max)
        })
        .collect();
    let after: Vec<f32> = (0..=cols)
        .map(|c| {
            extents[c..]
                .iter()
                .flatten()
                .map(|e| e.0)
                .fold(f32::MAX, f32::min)
        })
        .collect();
    let left = |c: usize| extents[c].map_or(before[c], |e| e.0);
    let right = |c: usize| extents[c].map_or(after[c + 1], |e| e.1);
    let misfit = |cell: &Cell, from: usize, to: usize| -> f32 {
        let Some(b) = cell.bbox else {
            return if from == to { 0.0 } else { f32::INFINITY };
        };
        let (start, end) = (left(from), right(to));
        let over = (before[from] - b.x).max(0.0) + (b.right() - after[to + 1]).max(0.0);
        let mut off = (b.x - start)
            .abs()
            .min((b.cx() - (start + end) / 2.0).abs());
        if from == to {
            off = off.min((b.right() - end).abs());
        }
        (3.0 * over + off) / size + 0.5 * (to - from) as f32
    };
    const SKIPPED: f32 = 0.3;
    let count = lists.len();
    let mut cells: Vec<Cell> = Vec::new();
    let mut taken = vec![vec![false; cols]; count];
    for (row, list) in lists.into_iter().enumerate() {
        if !filled(&list) {
            continue;
        }
        // The least cost of laying the first cells over the first columns,
        // with the first column of the last cell or none for a skipped one.
        let mut best = vec![vec![(f32::INFINITY, None); cols + 1]; list.len() + 1];
        best[0][0].0 = 0.0;
        for used in 0..=list.len() {
            for end in 1..=cols {
                let mut least = (best[used][end - 1].0 + SKIPPED, None);
                if let Some(last) = used.checked_sub(1) {
                    for (from, before) in best[last][..end].iter().enumerate() {
                        let cost = before.0 + misfit(&list[last], from, end - 1);
                        if cost < least.0 {
                            least = (cost, Some(from));
                        }
                    }
                }
                best[used][end] = least;
            }
        }
        let (mut used, mut end) = (list.len(), cols);
        if !best[used][end].0.is_finite() {
            return None;
        }
        let alone = used == 1;
        for mut cell in list.into_iter().rev() {
            while best[used][end].1.is_none() {
                end = end.checked_sub(1)?;
            }
            let from = best[used][end].1?;
            (cell.col, cell.colspan) = (from, end - from);
            // A title is centred on the table, a heading of a group of columns
            // on the group.
            if let Some(b) = cell.bbox.filter(|_| alone && cell.colspan > 1) {
                let off = |from: usize, to: usize| (b.cx() - (left(from) + right(to)) / 2.0).abs();
                if from == 0 || off(0, cols - 1) <= off(from, end - 1) + size {
                    (cell.col, cell.colspan) = (0, cols);
                }
            }
            taken[row][cell.col..cell.col + cell.colspan].fill(true);
            cells.push(cell);
            (used, end) = (used - 1, from);
        }
    }
    cells.sort_by_key(|cell| (cell.row, cell.col));
    deepen(&mut cells, &mut taken);
    for (row, taken) in taken.iter().enumerate() {
        for col in (0..cols).filter(|col| !taken[*col]) {
            cells.push(Cell {
                row,
                col,
                rowspan: 1,
                colspan: 1,
                header: false,
                words: Vec::new(),
                bbox: None,
            });
        }
    }
    Some((cols, cells))
}

/// A cell whose words are centred on several rows that leave its column out
/// covers those rows.
fn deepen(cells: &mut [Cell], taken: &mut [Vec<bool>]) {
    let bands: Vec<Vec<(usize, Rect)>> = (0..taken.len())
        .map(|row| {
            let of = cells.iter().filter(|cell| cell.row == row);
            of.filter_map(|cell| Some((cell.col, cell.bbox?))).collect()
        })
        .collect();
    let band = |row: usize, but: usize| {
        let others = || bands[row].iter().filter(|(col, _)| *col != but);
        (others().next().is_some()).then(|| union_all(others().map(|(_, b)| *b)))
    };
    for cell in cells {
        let (Some(b), 1) = (cell.bbox, cell.colspan) else {
            continue;
        };
        let Some(first) = band(cell.row, cell.col) else {
            continue;
        };
        let mut nearest = ((b.cy() - first.cy()).abs() - 1.0, 1);
        for (row, taken) in taken.iter().enumerate().skip(cell.row + 1) {
            let Some(last) = band(row, cell.col).filter(|_| !taken[cell.col]) else {
                break;
            };
            let off = (b.cy() - (first.y + last.bottom()) / 2.0).abs();
            if off < nearest.0 {
                nearest = (off, row - cell.row + 1);
            }
        }
        cell.rowspan = nearest.1;
        for row in &mut taken[cell.row..cell.row + cell.rowspan] {
            row[cell.col] = true;
        }
    }
}

/// The cells of a table as the tree lists them, row by row.
fn listed(
    page: &PageInput,
    tags: &[Tag],
    rows: &[usize],
    contents: &[Vec<usize>],
    words: &mut [Vec<u32>],
) -> Option<Vec<Vec<Cell>>> {
    if rows.len() > ROWS_MOST {
        return None;
    }
    let mut lists: Vec<Vec<Cell>> = Vec::new();
    for (row, tag) in rows.iter().enumerate() {
        let mut list = Vec::new();
        for &at in &contents[*tag] {
            let words = std::mem::take(&mut words[at]);
            if crowded(page, &words) {
                return None;
            }
            list.push(Cell {
                row,
                col: 0,
                rowspan: (tags[at].rowspan as usize).clamp(1, rows.len() - row),
                colspan: (tags[at].colspan as usize).max(1),
                header: tags[at].kind == "TH",
                bbox: hull(page, &words),
                words,
            });
        }
        lists.push(list);
    }
    Some(lists)
}

/// Spreadsheets with hidden or narrow columns are written as many small
/// tables, down to one for each cell. The cells are right and their rows and
/// columns are lost. Pieces that touch or stand side by side are put together
/// by the heights of their lines. A small table directly above or below, as
/// the header often is, joins when the columns stay the same.
fn assembled(
    page: &PageInput,
    mut pieces: Vec<Vec<Cell>>,
    found: &mut Vec<(ModelRegion, Vec<Cell>)>,
) -> Vec<ModelRegion> {
    let boxed = |piece: &[Cell]| union_all(piece.iter().filter_map(|cell| cell.bbox));
    let apart = |a: &Rect, b: &Rect| (b.y - a.bottom()).max(a.y - b.bottom());
    let mut whole = Vec::new();
    while let Some(piece) = pieces.pop() {
        let (mut count, mut area, mut cells) = (1, boxed(&piece), piece);
        let words = cells.iter().filter_map(|cell| cell.words.first());
        let size = words.map(|id| word_size(&page.words[*id as usize]));
        let size = median(&mut size.collect::<Vec<_>>());
        while let Some(at) = pieces.iter().position(|piece| {
            let b = boxed(piece);
            let gap = apart(&area, &b);
            gap < -0.5 * b.h.min(area.h) || gap <= 3.0 * size && b.overlap_x(&area) > 0.0
        }) {
            let piece = pieces.swap_remove(at);
            area = area.union(&boxed(&piece));
            cells.extend(piece);
            count += 1;
        }
        let single = |cell: &&Cell| cell.bbox.is_some_and(|b| b.h < 2.0 * size);
        if count < 3 || 5 * cells.iter().filter(single).count() < 4 * cells.len() {
            continue;
        }
        for mut cells in divided(page, cells, size) {
            let Some(mut region) = levelled(page, cells.clone(), size) else {
                continue;
            };
            let shape = |region: &ModelRegion| {
                let shape = region.table.as_ref();
                shape.map_or((0, 0), |t| (t.rows, t.cols))
            };
            let (mut at, mut joined) = (0, Vec::new());
            while let Some((near, own)) = found.get(at) {
                let (rows, cols) = shape(&region);
                let inside = near.bbox.x > region.bbox.x - size
                    && near.bbox.right() < region.bbox.right() + size
                    && apart(&region.bbox, &near.bbox) <= 3.0 * size
                    && shape(near).0 < rows;
                let all = inside.then(|| [&cells[..], &own[..]].concat());
                match all.and_then(|all| Some((levelled(page, all.clone(), size)?, all))) {
                    Some((next, all)) if shape(&next).1 == cols => {
                        (region, cells) = (next, all);
                        joined.push(found.remove(at));
                        at = 0;
                    }
                    _ => at += 1,
                }
            }
            let mut free = vec![true; page.words.len()];
            for id in region.table.iter().flat_map(held) {
                free[id as usize] = false;
            }
            match partial(page, &region, &free) {
                true => found.extend(joined),
                false => whole.push(region),
            }
        }
    }
    whole
}

/// A lone cell in larger type is the title of the table below it.
fn divided(page: &PageInput, mut cells: Vec<Cell>, size: f32) -> Vec<Vec<Cell>> {
    let level = |cell: &Cell| {
        let first = cell.words.first();
        first.map_or(0.0, |id| word_baseline(&page.words[*id as usize]))
    };
    cells.sort_by(|a, b| level(a).total_cmp(&level(b)));
    let title = |at: usize| {
        let near = |other: usize| (level(&cells[other]) - level(&cells[at])).abs() <= 0.4 * size;
        let words = cells[at].words.iter();
        let large = words.map(|id| word_size(&page.words[*id as usize]));
        large.fold(f32::MAX, f32::min) >= 1.15 * size
            && !(at > 0 && near(at - 1))
            && !(at + 1 < cells.len() && near(at + 1))
    };
    let starts: Vec<usize> = (1..cells.len())
        .filter(|at| title(*at) && !title(*at - 1))
        .collect();
    let mut parts = Vec::new();
    for at in starts.into_iter().rev() {
        parts.push(cells.split_off(at));
    }
    parts.push(cells);
    parts
}

/// A table of cells whose rows follow from the heights of their first words.
fn levelled(page: &PageInput, mut cells: Vec<Cell>, size: f32) -> Option<ModelRegion> {
    let level = |cell: &Cell| {
        let first = cell.words.first();
        first.map_or(0.0, |id| word_baseline(&page.words[*id as usize]))
    };
    cells.sort_by(|a, b| level(a).total_cmp(&level(b)));
    let mut lists: Vec<Vec<Cell>> = Vec::new();
    for mut cell in cells {
        (cell.rowspan, cell.colspan) = (1, 1);
        match lists.last_mut() {
            Some(list) if level(&cell) - level(&list[0]) <= 0.4 * size => {
                cell.row = list[0].row;
                list.push(cell);
            }
            _ => {
                cell.row = lists.len();
                lists.push(vec![cell]);
            }
        }
    }
    for list in &mut lists {
        let left = |cell: &Cell| cell.bbox.map_or(0.0, |b| b.x);
        list.sort_by(|a, b| left(a).total_cmp(&left(b)));
    }
    (lists.len() >= 3).then(|| table(page, lists))?
}

/// A title above the frame of a table and notes below it are cells of the
/// sheet and not part of the table.
fn bared(page: &PageInput, rows: usize, cols: usize, mut cells: Vec<Cell>) -> (usize, Vec<Cell>) {
    let lone = |row: usize| {
        let mut own = cells.iter().filter(|c| c.row == row && c.bbox.is_some());
        let first = own.next().filter(|c| c.colspan == cols && c.rowspan == 1);
        first.filter(|_| own.next().is_none()).and_then(|c| c.bbox)
    };
    // A row like it farther down heads a section, and so does this one.
    let section = |row: usize, b: &Rect| {
        let mut rest = (row + 1..rows)
            .map(lone)
            .skip_while(Option::is_some)
            .flatten();
        rest.any(|other| (other.x - b.x).abs() < 2.0 && (other.h - b.h).abs() < 0.2 * b.h)
    };
    let area = union_all(cells.iter().filter_map(|cell| cell.bbox));
    let ruled = |from: f32, to: f32| {
        let near = |r: &&Rect| r.h < 2.0 && (from..=to).contains(&r.cy());
        let covered = page.rules.iter().filter(near).map(|r| r.overlap_x(&area));
        covered.sum::<f32>() > 0.8 * area.w
    };
    let mut from = 0;
    while let Some(b) = lone(from).filter(|b| !section(from, b) && !ruled(b.y - b.h, b.cy())) {
        from += 1;
        if ruled(b.cy(), b.bottom() + b.h) {
            break;
        }
    }
    let mut to = rows;
    let last = |to: usize| lone(to.checked_sub(1)?).filter(|b| !ruled(b.cy(), b.bottom() + b.h));
    while let Some(b) = last(to) {
        to -= 1;
        if ruled(b.y - b.h, b.cy()) {
            break;
        }
    }
    if to < from + 2 || cells.iter().any(|c| c.row < to && c.row + c.rowspan > to) {
        return (rows, cells);
    }
    cells.retain(|cell| (from..to).contains(&cell.row));
    cells.iter_mut().for_each(|cell| cell.row -= from);
    (to - from, cells)
}

/// A list whose numbers or bullets stand in a column of their own.
fn numbered(page: &PageInput, cols: usize, cells: &[Cell]) -> bool {
    let marked = |cell: &Cell| {
        let mut words = cell.words.iter().map(|id| &page.words[*id as usize].text);
        let only = words.next().filter(|_| words.next().is_none());
        only.is_some_and(|text| list_marker(&format!("{text} x")).is_some())
    };
    let mut first = cells.iter().filter(|c| c.col == 0 && c.bbox.is_some());
    cols == 2 && first.all(marked)
}

/// Whether the author marked nearly all of these words as one paragraph of a
/// page that has several.
pub(crate) fn prose(page: &PageInput, words: impl Iterator<Item = u32>) -> bool {
    let block = |id: usize| {
        let mut found = None;
        let mut at = page.words[id].tag.map(|tag| tag as usize);
        while let Some((here, tag)) = at.and_then(|at| Some((at, page.tags.get(at)?))) {
            match tag.kind.as_str() {
                "P" | "LI" | "LBody" | "BlockQuote" | "Note" => found = found.or(Some(here)),
                "TD" | "TH" | "Table" | "Figure" => return None,
                _ => {}
            }
            at = tag.parent.map(|p| p as usize).filter(|p| *p < here);
        }
        found
    };
    if page.tags.is_empty() {
        return false;
    }
    let mut own: Vec<Option<usize>> = words.map(|id| block(id as usize)).collect();
    let count = own.len();
    own.sort_unstable();
    let Some(most) = own.chunk_by(|a, b| a == b).max_by_key(|run| run.len()) else {
        return false;
    };
    if most[0].is_none() || 10 * most.len() < 9 * count {
        return false;
    }
    let mut all: Vec<usize> = (0..page.words.len()).filter_map(block).collect();
    all.sort_unstable();
    all.dedup();
    all.len() >= 5
}

/// Spreadsheets keep the opening bracket or the currency sign of an amount in
/// a narrow column of its own, and the closing bracket or the percent sign in
/// another. Join such a column to the one with the figures.
fn glued(page: &PageInput, mut cols: usize, mut cells: Vec<Cell>) -> (usize, Vec<Cell>) {
    let marks = |cell: &Cell, set: &str| {
        let mut text = cell.words.iter().map(|id| &page.words[*id as usize].text);
        text.all(|text| text.chars().all(|c| set.contains(c)))
    };
    let mut at = 0;
    while at < cols && cols > 2 {
        let of = |col: usize, set: &str| {
            let own = |c: &&Cell| c.col == col && c.colspan == 1 && c.bbox.is_some();
            let mut own = cells.iter().filter(own).peekable();
            own.peek().is_some() && own.all(|cell| marks(cell, set))
        };
        let home = match () {
            () if at + 1 < cols && of(at, "($€£¥₹") && !of(at + 1, "($€£¥₹)%") => {
                at + 1
            }
            () if at > 0 && of(at, ")%*†") => at - 1,
            () => {
                at += 1;
                continue;
            }
        };
        let (own, mut kept): (Vec<Cell>, Vec<Cell>) = cells
            .into_iter()
            .partition(|cell| cell.col == at && cell.colspan == 1);
        for cell in own.into_iter().filter(|cell| cell.bbox.is_some()) {
            let same = |c: &&mut Cell| {
                (c.row..c.row + c.rowspan).contains(&cell.row)
                    && (c.col..c.col + c.colspan).contains(&home)
            };
            let Some(other) = kept.iter_mut().find(same) else {
                kept.push(Cell { col: home, ..cell });
                continue;
            };
            let words = std::mem::take(&mut other.words);
            other.words = match home > at {
                true => [cell.words, words].concat(),
                false => [words, cell.words].concat(),
            };
            other.bbox = [other.bbox, cell.bbox]
                .into_iter()
                .flatten()
                .reduce(|a, b| a.union(&b));
        }
        for cell in &mut kept {
            if cell.col > at {
                cell.col -= 1;
            } else if cell.col + cell.colspan > at {
                cell.colspan -= 1;
            }
        }
        (cells, cols) = (kept, cols - 1);
        at = at.saturating_sub(1);
    }
    (cols, cells)
}

fn table(page: &PageInput, mut lists: Vec<Vec<Cell>>) -> Option<ModelRegion> {
    if lists.len() < 2 {
        return None;
    }
    let size = {
        let of = |id: &u32| word_size(&page.words[*id as usize]);
        let held = lists.iter().flatten().flat_map(|cell| &cell.words);
        median(&mut held.map(of).collect::<Vec<_>>())
    };
    let spelled = lists
        .iter()
        .flatten()
        .any(|c| c.rowspan > 1 || c.colspan > 1);
    if !spelled {
        lists = unstacked(page, lists, size);
    }
    let rows = lists.len();
    let uneven = lists.windows(2).any(|pair| pair[0].len() != pair[1].len());
    let (cols, cells) = match uneven && !spelled {
        true => arranged(lists, size)?,
        false => placed(lists)?,
    };
    let (cols, cells) = glued(page, cols, cells);
    // Text that runs across every column is arranged by the table, not
    // listed in it.
    let across = |cell: &&Cell| cell.colspan == cols;
    let count =
        |cells: &mut dyn Iterator<Item = &Cell>| cells.map(|c| c.words.len()).sum::<usize>();
    if 2 * count(&mut cells.iter().filter(across)) > count(&mut cells.iter()) {
        return None;
    }
    let (rows, cells) = bared(page, rows, cols, cells);
    if numbered(page, cols, &cells) {
        return None;
    }
    let columns = tracks(cols, &cells, |c| (c.col, c.colspan), |r| (r.x, r.right()))?;
    let bands = tracks(rows, &cells, |c| (c.row, c.rowspan), |r| (r.y, r.bottom()))?;
    let bbox = union_all(cells.iter().filter_map(|cell| cell.bbox));
    // The leading rows made of header cells only. A header cell farther down
    // names its row.
    let heading = (0..rows)
        .take_while(|row| {
            let mut row = cells.iter().filter(|c| c.row == *row && c.bbox.is_some());
            row.clone().next().is_some() && row.all(|c| c.header)
        })
        .count();
    let heading = if heading == rows { 0 } else { heading };
    let cells = cells
        .into_iter()
        .map(|cell| {
            let (left, top) = (columns[cell.col].0, bands[cell.row].0);
            let right = columns[cell.col + cell.colspan - 1].1;
            let bottom = bands[cell.row + cell.rowspan - 1].1;
            ShapeCell {
                row: cell.row as u32,
                col: cell.col as u32,
                rowspan: cell.rowspan as u32,
                colspan: cell.colspan as u32,
                header: cell.row < heading,
                empty: cell.bbox.is_none(),
                bbox: cell
                    .bbox
                    .unwrap_or(Rect::from_edges(left, top, right, bottom)),
                words: cell.words,
            }
        })
        .collect();
    Some(ModelRegion {
        kind: RegionKind::Table,
        bbox,
        score: 1.0,
        order: None,
        also: Vec::new(),
        table: Some(TableShape {
            rows: rows as u32,
            cols: cols as u32,
            cells,
        }),
    })
}

/// Extent of each row or column, when at least two hold words and the words
/// of hardly any cell reach into a neighbour. An empty track has no width.
fn tracks(
    count: usize,
    cells: &[Cell],
    place: impl Fn(&Cell) -> (usize, usize),
    extent: impl Fn(&Rect) -> (f32, f32),
) -> Option<Vec<(f32, f32)>> {
    let single = || {
        cells.iter().filter_map(|cell| {
            let (track, span) = place(cell);
            (span == 1).then_some((track, extent(cell.bbox.as_ref()?)))
        })
    };
    let mut middles: Vec<Vec<f32>> = vec![Vec::new(); count];
    for (track, (from, to)) in single() {
        middles[track].push((from + to) / 2.0);
    }
    let filled: Vec<usize> = (0..count).filter(|t| !middles[*t].is_empty()).collect();
    if filled.len() < 2 {
        return None;
    }
    let centre = |track: usize| middles[track].iter().sum::<f32>() / middles[track].len() as f32;
    let centres: Vec<f32> = filled.iter().map(|t| centre(*t)).collect();
    if centres.windows(2).any(|pair| pair[1] <= pair[0]) {
        return None;
    }
    // The cut between two neighbours is the one that the fewest cells cross.
    let mut sides: Vec<(Vec<f32>, Vec<f32>)> = vec![Default::default(); count];
    for (track, (from, to)) in single() {
        sides[track].0.push(from);
        sides[track].1.push(to);
    }
    for (from, to) in &mut sides {
        from.sort_by(f32::total_cmp);
        to.sort_by(f32::total_cmp);
    }
    let (mut strays, mut total) = (0, 0);
    for pair in filled.windows(2) {
        let (before, after) = (&sides[pair[0]].1, &sides[pair[1]].0);
        let crossed = |cut: f32| {
            before.len() - before.partition_point(|end| *end <= cut + 1.0)
                + after.partition_point(|start| *start < cut - 1.0)
        };
        let ends = before.iter().chain(after);
        strays += ends.map(|cut| crossed(*cut)).min().unwrap_or(0);
        total += before.len() + after.len();
    }
    if strays * 50 > total {
        return None;
    }
    let mut last = *sides[filled[0]].0.first()?;
    let extents = sides.iter().map(|(from, to)| {
        let (Some(from), Some(to)) = (from.first(), to.last()) else {
            return (last, last);
        };
        last = *to;
        (*from, *to)
    });
    Some(extents.collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Word;

    /// A page with one table. Each row lists its cells as text and left edge,
    /// 12 points a row. An empty text is an empty cell.
    fn page(rows: &[&[(&str, f32, f32)]]) -> PageInput {
        let tag = |kind: &str, parent| Tag {
            kind: kind.to_owned(),
            parent,
            rowspan: 1,
            colspan: 1,
        };
        let mut page = PageInput {
            width: 600.0,
            height: 800.0,
            tags: vec![tag("Table", None)],
            ..PageInput::default()
        };
        for (row, cells) in rows.iter().enumerate() {
            let line = page.tags.len() as u32;
            page.tags.push(tag("TR", Some(0)));
            for (text, x, down) in *cells {
                let cell = page.tags.len() as u32;
                page.tags.push(tag("TD", Some(line)));
                if !text.is_empty() {
                    let y = 100.0 + 12.0 * (row as f32 + down);
                    page.words.push(Word {
                        text: (*text).to_owned(),
                        bbox: Rect::new(*x, y, 5.0 * text.len() as f32, 8.0),
                        baseline: y + 8.0,
                        size: 10.0,
                        tag: Some(cell),
                        ..Word::default()
                    });
                }
            }
        }
        page
    }

    fn grid(page: &PageInput) -> Vec<(u32, u32, u32, u32, String)> {
        let mut regions = tables(page);
        let table = regions.pop().and_then(|region| region.table);
        let cells = table.into_iter().flat_map(|table| table.cells);
        let mut cells: Vec<_> = cells
            .filter(|cell| !cell.empty)
            .map(|cell| {
                let text = |id: &u32| page.words[*id as usize].text.clone();
                let text = cell.words.iter().map(text).collect::<Vec<_>>().join(" ");
                (cell.row, cell.col, cell.rowspan, cell.colspan, text)
            })
            .collect();
        cells.sort();
        cells
    }

    /// Office programs leave out the cells that a merged cell covers and do
    /// not say so. Spreadsheets also leave out empty cells.
    #[test]
    fn unstated_spans_follow_from_the_positions() {
        let found = grid(&page(&[
            &[("Region", 50.0, 0.5), ("Revenue", 232.0, 0.0)],
            &[("2020", 200.0, 0.0), ("2021", 300.0, 0.0)],
            &[("North", 50.0, 0.0), ("10", 200.0, 0.0), ("11", 300.0, 0.0)],
            &[("South", 50.0, 0.0), ("12", 300.0, 0.0)],
            &[("Total", 50.0, 0.0), ("10", 200.0, 0.0), ("23", 300.0, 0.0)],
        ]));
        let at = |text: &str| {
            let of = |cell: &&(u32, u32, u32, u32, String)| cell.4 == text;
            found.iter().find(of).map(|c| (c.0, c.1, c.2, c.3))
        };
        assert_eq!(at("Region"), Some((0, 0, 2, 1)));
        assert_eq!(at("Revenue"), Some((0, 1, 1, 2)));
        assert_eq!(at("2020"), Some((1, 1, 1, 1)));
        assert_eq!(at("12"), Some((3, 2, 1, 1)));
        assert_eq!(found.len(), 12);
    }

    /// The tree is not believed against the page.
    #[test]
    fn a_table_whose_words_lie_elsewhere_is_refused() {
        let row = |left: f32, right: f32| [("one", left, 0.0), ("two", right, 0.0)];
        let good = [row(50.0, 200.0), row(50.0, 200.0), row(50.0, 200.0)];
        let bad = [row(50.0, 200.0), row(200.0, 50.0), row(50.0, 50.0)];
        let rows = |rows: &[[(&'static str, f32, f32); 2]; 3]| {
            let rows: Vec<&[(&str, f32, f32)]> = rows.iter().map(|row| &row[..]).collect();
            tables(&page(&rows)).len()
        };
        assert_eq!((rows(&good), rows(&bad)), (1, 0));
    }
    /// Spreadsheets with hidden columns are written as one table a cell.
    #[test]
    fn a_shredded_table_is_put_together() {
        let whole = page(&[
            &[
                ("Sales", 50.0, 0.0),
                ("30", 200.0, 0.0),
                ("(", 290.0, 0.0),
                ("59)", 300.0, 0.0),
            ],
            &[("Costs", 50.0, 0.0), ("23", 200.0, 0.0), ("46", 300.0, 0.0)],
            &[("Other", 50.0, 0.0), ("64", 300.0, 0.0)],
            &[("Profit", 50.0, 0.0), ("7", 205.0, 0.0), ("13", 300.0, 0.0)],
        ]);
        let mut shreds = page(&[]);
        shreds.tags.clear();
        for word in &whole.words {
            let at = shreds.tags.len() as u32;
            for (kind, parent) in [("Table", None), ("TR", Some(at)), ("TD", Some(at + 1))] {
                shreds.tags.push(Tag {
                    kind: kind.to_owned(),
                    parent,
                    rowspan: 1,
                    colspan: 1,
                });
            }
            shreds.words.push(Word {
                tag: Some(at + 2),
                ..word.clone()
            });
        }
        let found = grid(&shreds);
        let at = |row, col| {
            let of = |cell: &&(u32, u32, u32, u32, String)| (cell.0, cell.1) == (row, col);
            found.iter().find(of).map(|cell| cell.4.as_str())
        };
        assert_eq!((at(0, 0), at(0, 2)), (Some("Sales"), Some("( 59)")));
        assert_eq!((at(2, 1), at(2, 2)), (None, Some("64")));
        assert_eq!(found.len(), 11);
    }
}
