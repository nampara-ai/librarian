//! Page segmentation by whitespace. A gutter is a vertical strip of white that
//! persists over consecutive rows; each gutter is then explained as separating
//! independent text columns, separating table columns, or as noise.
use super::geom::{cluster, free_of, intersect, median, merge_intervals, quantile, union_all};
use super::tables::{TableNode, column_gaps, from_strips, prose_like, split_line};
use super::text::{Ctx, Line, lines_from, list_marker, word_baseline, word_size};
use super::{Rect, RegionKind};

mod broadsheet;
mod handouts;
mod native;
pub(super) use handouts::read as handout_flows;

/// A short inset of figures beside a taller paragraph can have the
/// same line pitch. A coincident baseline does not bind each printed
/// number to the neighbouring line of prose.
fn cuts_paragraph(ctx: &Ctx, table: &TableNode, regions: &[super::ModelRegion]) -> bool {
    if table.cols != 2
        || !(3..=16).contains(&table.rows)
        || table.cells.len() != 2 * table.rows as usize
        || table
            .cells
            .iter()
            .any(|c| c.rowspan != 1 || c.colspan != 1 || c.words.is_empty())
        || !table.words().all(|id| {
            let w = ctx.word(id);
            w.origin == super::Origin::Ocr && !w.hidden && !w.rotated && !w.leftward
        })
        || regions.iter().any(|r| {
            matches!(r.kind, RegionKind::Table | RegionKind::KeyValueRegion)
                && r.bbox.intersection_area(&table.bbox) > 0.3 * table.bbox.area()
        })
    {
        return false;
    }
    for col in 0..2 {
        let lane = |side| table.cells.iter().filter(move |c| c.col == side);
        if !lane(col).all(|c| {
            c.words
                .iter()
                .filter(|&&i| ctx.word(i).text.chars().any(char::is_alphabetic))
                .count()
                >= 3
        }) || !lane(1 - col).all(|c| c.words.len() <= 3)
        {
            continue;
        }
        let area =
            |side| union_all(lane(side).flat_map(|c| c.words.iter().map(|&i| ctx.word(i).bbox)));
        let body = area(col);
        let note = area(1 - col);
        if note.w >= 0.8 * body.w || note.overlap_x(&body) > 0.0 {
            continue;
        }
        let Some(block) = regions.iter().find(|r| {
            r.kind == RegionKind::Text
                && r.score >= 0.8
                && r.bbox.h >= 1.8 * body.h
                && r.bbox.intersection_area(&body) >= 0.9 * body.area()
                && r.bbox.overlap_x(&note) == 0.0
                && r.bbox.w <= 1.35 * body.w
        }) else {
            continue;
        };
        if !regions.iter().any(|r| {
            r.kind == RegionKind::Text
                && r.score >= 0.5
                && r.bbox.intersection_area(&note) >= 0.85 * note.area()
                && r.bbox.h <= 1.32 * note.h
                && r.bbox.overlap_x(&body) == 0.0
        }) {
            continue;
        }
        // Require a printed continuation on both sides of the candidate
        // within the same block. A label or a footnote alone cannot veto it.
        let pitch = body.h / table.rows as f32;
        let mut above = 0;
        let mut below = 0;
        for w in &ctx.page.words {
            if w.origin != super::Origin::Ocr
                || w.excluded.is_some()
                || w.hidden
                || w.rotated
                || !block.bbox.contains_center(&w.bbox)
                || !w.text.chars().any(char::is_alphabetic)
            {
                continue;
            }
            let y = w.bbox.cy();
            if y < body.y && y >= body.y - 1.4 * pitch {
                above += 1;
            }
            if y > body.bottom() && y <= body.bottom() + 1.4 * pitch {
                below += 1;
            }
        }
        if above >= 3 && below >= 3 {
            return true;
        }
    }
    false
}

/// A whitespace grid can bisect a paragraph when several ordinary spaces
/// happen to align. Require independent optical lines and compare their
/// proposed column breaks with word spacing in this same candidate.
fn cuts_optical_prose(ctx: &Ctx, table: &TableNode, continuous: bool) -> bool {
    if ctx.observed.is_none()
        || table.ruled
        || table.modelled
        || !table.words().all(|i| {
            let w = ctx.word(i);
            w.origin == super::Origin::Ocr
                && !w.hidden
                && !w.rotated
                && w.quarter_turns == 0
                && !w.leftward
        })
    {
        return false;
    }
    // A narrow amount lane can be a minority of the cells. Do not
    // reject the grid on spacing alone when a value stands by itself.
    if table.cells.iter().any(|c| {
        if c.col == 0 {
            return false;
        }
        let mut digit = false;
        for &id in &c.words {
            let word = &ctx.word(id).text;
            if word.chars().any(char::is_alphabetic) {
                return false;
            }
            digit |= word.chars().any(char::is_numeric);
        }
        digit
    }) {
        return false;
    }
    if continuous {
        return !table.numeric(ctx);
    }
    let mut map: Vec<_> = table
        .cells
        .iter()
        .flat_map(|c| c.words.iter().map(|&id| (id, c.row, c.col)))
        .collect();
    map.sort_unstable();
    let mut within = Vec::new();
    let mut crossings = Vec::new();
    for edge in map.windows(2) {
        let (i, r, c) = edge[0];
        let (j, row, col) = edge[1];
        if row != r || !ctx.fitted_pair(i, j) {
            continue;
        }
        let (a, b) = (ctx.word(i), ctx.word(j));
        if a.line != b.line || a.bbox.cx() >= b.bbox.cx() {
            continue;
        }
        let h = (a.bbox.h + b.bbox.h) * 0.5;
        if h < 1.0 || a.bbox.overlap_y(&b.bbox) < 0.35 * h {
            continue;
        }
        let gap = (b.bbox.x - a.bbox.right()) / h;
        if gap < 0.0 || !gap.is_finite() {
            continue;
        }
        if c == col {
            within.push(gap);
        } else if c.checked_add(1) == Some(col) && !ctx.divided(a.bbox, b.bbox) {
            crossings.push((c, r, a.line, gap));
        }
    }
    if within.len() < 4 || crossings.len() < 2 {
        return false;
    }
    let limit = (1.35 * median(&mut within)).min(1.5);
    crossings.retain(|x| x.3 <= limit);
    crossings.sort_unstable_by_key(|x| x.0);
    // Require two different rows and source lines at *each* proposed
    // boundary. A single narrow gap cannot disprove a wider column.
    let mut boundaries = crossings.chunk_by(|a, b| a.0 == b.0);
    table.cols >= 2
        && (0..table.cols - 1).all(|col| {
            let Some(group) = boundaries.next() else {
                return false;
            };
            let first = group[0];
            first.0 == col
                && group.iter().any(|c| c.1 != first.1)
                && group.iter().any(|c| c.2 != first.2)
        })
        && !table.numeric(ctx)
}

// Classify every physical gap before considering ordinary optical word
// spacing. A paragraph can line up across several consecutive lines.
fn cuts_observation(ctx: &Ctx, entries: &[Entry], rows: &[Row], gutters: &[(f32, f32)]) -> bool {
    if ctx.observed.is_none() || gutters.is_empty() {
        return false;
    }
    let mut crossed = vec![false; gutters.len()];
    let mut gaps = Vec::new();
    let mut height = Vec::new();
    'next: for row in rows {
        if row.members.len() < 5 {
            continue;
        }
        gaps.clear();
        height.clear();
        let mut prev = None;
        for &id in &row.members {
            let Item::Word(index) = entries[id].item else {
                continue 'next;
            };
            let w = ctx.word(index);
            if !w.text.chars().any(char::is_alphabetic) {
                continue 'next;
            }
            if let Some(previous) = prev {
                let a = ctx.word(previous);
                let gap = w.bbox.x - a.bbox.right();
                if gap < 0.0 || !ctx.fitted_pair(previous, index) {
                    continue 'next;
                }
                gaps.push(gap);
            }
            height.push(w.bbox.h);
            prev = Some(index);
        }
        let limit = (1.5 * median(&mut gaps)).min(1.6 * median(&mut height));
        for pair in row.members.windows(2) {
            let a = entries[pair[0]].bbox;
            let b = entries[pair[1]].bbox;
            if b.x - a.right() > limit {
                continue;
            }
            let k = gutters.partition_point(|&(x, _)| x < a.right());
            if k < gutters.len() && gutters[k].1 <= b.x && !ctx.divided(a, b) {
                crossed[k] = true;
            }
        }
    }
    crossed.into_iter().all(|v| v)
}

pub(crate) enum Node {
    /// Words of one column of running text.
    Flow(Vec<u32>),
    /// Physical lines of one index entry, and whether it continues
    /// at the top of the following column.
    Reference(Vec<Line>, bool),
    Table(TableNode),
    Code(Box<super::Element>),
    /// A picture or vector figure with the words drawn inside it.
    Figure(Rect, Vec<u32>),
}

impl Node {
    pub(super) fn bbox(&self, ctx: &Ctx) -> Rect {
        match self {
            Node::Flow(words) => union_all(words.iter().map(|id| ctx.word(*id).bbox)),
            Node::Table(table) => table.bbox,
            Node::Reference(lines, _) => union_all(lines.iter().map(|l| l.bbox)),
            Node::Code(code) => code.bbox,
            Node::Figure(rect, _) => *rect,
        }
    }
}

#[derive(Clone, Copy)]
enum Item {
    Word(u32),
    Atom(usize),
}

#[derive(Clone, Copy)]
struct Entry {
    item: Item,
    bbox: Rect,
}

struct Row {
    top: f32,
    bottom: f32,
    members: Vec<usize>,
    /// Merged ink intervals on the x axis.
    ink: Vec<(f32, f32)>,
}

struct Segmenter<'a, 'b> {
    ctx: &'a Ctx<'b>,
    atoms: Vec<Option<Node>>,
    /// y positions and extents of horizontal rules on the page.
    rules: &'a [Rect],
    expected: Option<&'a [f32]>,
    out: Vec<Node>,
}

enum Kind {
    Columns,
    IndexColumns,
    Table(TableNode),
    Labels { side: usize, tops: Vec<Label> },
    Reject,
}

const CANDIDATES: usize = 48;
const TABULAR: f32 = 0.25;

// An index can wrap the page number to a line of its own. Treat the
// printed delimiter and the number as a pair even across a font change.
pub(super) fn reference_tail(ctx: &Ctx, line: &Line) -> bool {
    line.words
        .last()
        .is_some_and(|&id| page_reference(&ctx.word(id).text))
}

pub(super) fn hanging_index(ctx: &Ctx, lines: &[Line]) -> bool {
    if lines.len() < 12
        || !lines.iter().flat_map(|l| &l.words).all(|&id| {
            let w = ctx.word(id);
            w.origin == super::Origin::Native && !w.rotated && !w.hidden && !w.leftward
        })
    {
        return false;
    }
    let mut wraps = 0;
    let mut entries = 0;
    let mut last = None;
    for line in lines {
        let mut tail = line.words.iter().rev().map(|&i| ctx.word(i).text.as_str());
        if let Some(page) = tail.next()
            && page_reference(page)
        {
            match tail.next() {
                Some(label) if label.ends_with(',') && label.chars().any(char::is_alphabetic) => {
                    entries += 1
                }
                None if last.is_some_and(|prev: &Line| {
                    prev.words
                        .last()
                        .is_some_and(|&id| ctx.word(id).text.ends_with(','))
                        && line.bbox.x > prev.bbox.x + line.size
                }) =>
                {
                    entries += 1;
                    wraps += 1;
                }
                _ => {}
            }
        }
        last = Some(line)
    }
    wraps >= 2 && entries * 3 >= lines.len()
}

// Some technical indexes print a long type name right across the gutter.
// Only trust native stream order when it describes two descending columns
// that independently pair wrapped labels with page references.
fn printed_index(ctx: &Ctx, words: &[u32]) -> Option<Vec<Node>> {
    let height = ctx.page.height;
    if words.len() < 24 || words.len() > 6000 {
        return None;
    }
    let mut breaks = words.windows(2).enumerate().filter(|(_, w)| {
        word_baseline(ctx.word(w[0])) - word_baseline(ctx.word(w[1])) > 0.4 * height
    });
    let (at, _) = breaks.next()?;
    if breaks.next().is_some() {
        return None;
    }
    let regions = ctx.page.regions.as_ref()?;
    if regions
        .iter()
        .any(|r| r.tabular() || r.kind == RegionKind::KeyValueRegion)
    {
        return None;
    }
    let furniture = |id, kind| {
        regions
            .iter()
            .any(|r| r.kind == kind && r.bbox.contains_center(&ctx.word(id).bbox))
    };
    let (l, r) = words.split_at(at + 1);
    let top = l
        .iter()
        .take_while(|&&id| furniture(id, RegionKind::PageHeader))
        .count();
    let bottom = r
        .iter()
        .rev()
        .take_while(|&&id| furniture(id, RegionKind::PageFooter))
        .count();
    let (above, left) = l.split_at(top);
    let (right, below) = r.split_at(r.len() - bottom);
    let bounds = |ids: &[u32]| {
        if ids.len() < 12
            || ids.windows(2).any(|pair| {
                let a = ctx.word(pair[0]);
                let b = ctx.word(pair[1]);
                word_baseline(a) - word_baseline(b) > 0.25 * word_size(a)
            })
        {
            return None;
        }
        let lines = lines_from(ctx, ids);
        if !hanging_index(ctx, &lines) {
            return None;
        }
        let frame = union_all(lines.iter().map(|line| line.bbox));
        let reach = lines.iter().map(|line| line.bbox.x).fold(frame.x, f32::max);
        Some((frame, reach))
    };
    let (a, max_start) = bounds(left)?;
    let (b, _) = bounds(right)?;
    if a.overlap_y(&b) < 0.4 * height
        || a.w.min(b.w) < 0.18 * ctx.page.width
        || max_start >= b.x
        || a.right() < b.x
        || a.right() >= b.cx()
    {
        return None;
    }
    Some(
        [above, left, right, below]
            .into_iter()
            .filter(|ids| !ids.is_empty())
            .map(|ids| Node::Flow(ids.to_vec()))
            .collect(),
    )
}

pub(crate) fn segment(
    ctx: &Ctx,
    words: &[u32],
    atoms: Vec<Node>,
    rules: &[Rect],
    expected: Option<&[f32]>,
) -> Vec<Node> {
    if atoms.is_empty()
        && let Some(columns) = printed_index(ctx, words)
    {
        return columns;
    }
    let mut entries: Vec<Entry> = words
        .iter()
        .map(|id| Entry {
            item: Item::Word(*id),
            bbox: ctx.word(*id).bbox,
        })
        .collect();
    for (index, atom) in atoms.iter().enumerate() {
        entries.push(Entry {
            item: Item::Atom(index),
            bbox: atom.bbox(ctx),
        });
    }
    let stream = native::stream(ctx, words, &atoms);
    let mut segmenter = Segmenter {
        ctx,
        atoms: atoms.into_iter().map(Some).collect(),
        rules,
        expected,
        out: Vec::new(),
    };
    if let Some(strips) = broadsheet::strips(ctx, &entries) {
        let mut ordered = Vec::new();
        for strip in strips {
            segmenter.split(strip, 0);
            ordered.extend(super::arbiter::arrange(
                ctx,
                std::mem::take(&mut segmenter.out),
            ));
        }
        return ordered;
    }
    segmenter.split(entries, 0);
    let ordered = super::arbiter::arrange(ctx, segmenter.out);
    if let Some(stream) = stream
        && let Some(flows) = native::repair(ctx, &stream, &ordered)
    {
        return flows;
    }
    ordered
}

struct Candidate {
    first: usize,
    last: usize,
    gap: (f32, f32),
    support: usize,
}

impl Segmenter<'_, '_> {
    /// Rows are text lines (words sharing a baseline) and atoms. Lines of
    /// neighbouring columns keep their own rows even when they overlap
    /// vertically, so one long line cannot hide a gutter beside the others.
    fn rows(&self, entries: &[Entry], display: Option<f32>) -> Vec<Row> {
        let mut words: Vec<(f32, f32, usize)> = Vec::new(); // baseline, size, entry
        let mut rows: Vec<Row> = Vec::new();
        let mut atoms: Vec<usize> = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            match entry.item {
                Item::Word(id) => {
                    let word = self.ctx.word(id);
                    words.push((word_baseline(word), word_size(word), index));
                }
                Item::Atom(_) => atoms.push(index),
            }
        }
        words.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
        let mut anchor = f32::MIN;
        for (baseline, size, index) in words {
            let bbox = entries[index].bbox;
            match rows.last_mut() {
                Some(row) if baseline - anchor <= 0.3 * size.max(1.0) => {
                    row.top = row.top.min(bbox.y);
                    row.bottom = row.bottom.max(bbox.bottom());
                    row.members.push(index);
                }
                _ => {
                    anchor = baseline;
                    rows.push(Row {
                        top: bbox.y,
                        bottom: bbox.bottom(),
                        members: vec![index],
                        ink: Vec::new(),
                    });
                }
            }
        }
        for row in &mut rows {
            let mut ink: Vec<(f32, f32)> = row
                .members
                .iter()
                .map(|i| (entries[*i].bbox.x, entries[*i].bbox.right()))
                .collect();
            // A gutter below a spanning headline can run straight through
            // its word spaces. Bridge them only when the whole row is one
            // continuous display run, including its source line and face.
            if let Some(size) = display
                && row.members.len() >= 3
                && let (Some(first), Some(last)) = (ink.first(), ink.last())
                && last.1 - first.0 > 0.5 * self.ctx.page.width
                && row.members.windows(2).all(|pair| {
                    let (Item::Word(a), Item::Word(b)) =
                        (entries[pair[0]].item, entries[pair[1]].item)
                    else {
                        return false;
                    };
                    let (a, b) = (self.ctx.word(a), self.ctx.word(b));
                    let em = a.size.min(b.size);
                    em >= 1.5 * size
                        && b.bbox.x - a.bbox.right() <= 0.5 * em
                        && a.font == b.font
                        && a.line == b.line
                        && !a.ocr_typography()
                        && !b.ocr_typography()
                        && a.text.chars().any(char::is_alphabetic)
                        && b.text.chars().any(char::is_alphabetic)
                })
            {
                // Preserve overlaps and the original word boxes.
                for i in 1..ink.len() {
                    ink[i - 1].1 = ink[i - 1].1.max(ink[i].0);
                }
            }
            // An atom blocks every line it stands beside.
            let middle = (row.top + row.bottom) / 2.0;
            for &atom in &atoms {
                let bbox = entries[atom].bbox;
                if middle >= bbox.y && middle <= bbox.bottom() {
                    ink.push((bbox.x, bbox.right()));
                }
            }
            row.ink = merge_intervals(ink, 0.0);
        }
        for atom in atoms {
            let bbox = entries[atom].bbox;
            rows.push(Row {
                top: bbox.y,
                bottom: bbox.bottom(),
                members: vec![atom],
                ink: vec![(bbox.x, bbox.right())],
            });
        }
        rows.sort_by(|a, b| (a.top + a.bottom).total_cmp(&(b.top + b.bottom)));
        rows
    }

    /// Number of text lines (or their height equivalent) on one side of a gap.
    fn side_lines(
        &self,
        entries: &[Entry],
        rows: &[Row],
        left: bool,
        gap: (f32, f32),
        size: f32,
    ) -> usize {
        let mut baselines = Vec::new();
        let mut atom_lines = 0.0;
        for row in rows {
            for &i in &row.members {
                let entry = &entries[i];
                let on_side = if left {
                    entry.bbox.right() <= gap.0 + 0.5
                } else {
                    entry.bbox.x >= gap.1 - 0.5
                };
                if !on_side {
                    continue;
                }
                match entry.item {
                    Item::Word(id) => baselines.push(word_baseline(self.ctx.word(id))),
                    Item::Atom(_) => atom_lines += entry.bbox.h / (1.2 * size),
                }
            }
        }
        cluster(baselines, 0.3 * size).len() + atom_lines as usize
    }

    fn candidates(&self, entries: &[Entry], rows: &[Row], size: f32) -> Vec<Candidate> {
        let left = entries.iter().map(|e| e.bbox.x).fold(f32::MAX, f32::min);
        let right = entries
            .iter()
            .map(|e| e.bbox.right())
            .fold(f32::MIN, f32::max);
        let min = (0.75 * size).max(3.0);
        let free: Vec<Vec<(f32, f32)>> =
            rows.iter().map(|r| free_of(&r.ink, left, right)).collect();
        let mut found: Vec<Candidate> = Vec::new();
        for first in 0..rows.len() {
            // Margins count: a row with text on one side only still leaves
            // the gutter free. Whether a gap is interior is settled by support.
            let mut active: Vec<(f32, f32)> = free[first]
                .iter()
                .copied()
                .filter(|g| g.1 - g.0 >= min)
                .collect();
            // Only start where the row above closes the gap: maximal runs.
            // A gap wholly free in the row above was already tracked from there.
            if first > 0 {
                active.retain(|g| {
                    !free[first - 1]
                        .iter()
                        .any(|f| f.0 <= g.0 + 0.01 && f.1 >= g.1 - 0.01)
                });
            }
            let mut last = first;
            while !active.is_empty() {
                let next = if last + 1 < rows.len() {
                    intersect(&active, &free[last + 1], min)
                } else {
                    Vec::new()
                };
                for gap in &active {
                    let survives = next
                        .iter()
                        .any(|n| n.0 >= gap.0 - 0.01 && n.1 <= gap.1 + 0.01);
                    if !survives && gap.0 > left + 0.5 && gap.1 < right - 0.5 {
                        found.push(Candidate {
                            first,
                            last,
                            gap: *gap,
                            support: 0,
                        });
                    }
                }
                active = next;
                last += 1;
            }
        }
        // A run does not reach across open space to take a line that sits
        // tight against like text beyond it: that line ends the block above
        // (or starts the one below), whatever gap it happens to leave free.
        let type_size = |row: &Row| -> Option<f32> {
            let mut sizes: Vec<f32> = row
                .members
                .iter()
                .filter_map(|i| match entries[*i].item {
                    Item::Word(id) => Some(word_size(self.ctx.word(id))),
                    Item::Atom(_) => None,
                })
                .collect();
            (sizes.len() == row.members.len()).then(|| super::geom::median(&mut sizes))
        };
        let belongs_beyond = |edge: &Row, inner: &Row, outer: &Row| -> bool {
            let (inside, outside) = if inner.top >= edge.top {
                (inner.top - edge.bottom, edge.top - outer.bottom)
            } else {
                (edge.top - inner.bottom, outer.top - edge.bottom)
            };
            let alike = match (type_size(edge), type_size(outer)) {
                (Some(a), Some(b)) => (a - b).abs() <= 0.12 * a.max(b),
                _ => false,
            };
            alike && inside > 1.5 * size && inside > 2.0 * outside.max(0.25 * size)
        };
        for candidate in &mut found {
            while candidate.last > candidate.first
                && candidate.first > 0
                && belongs_beyond(
                    &rows[candidate.first],
                    &rows[candidate.first + 1],
                    &rows[candidate.first - 1],
                )
            {
                candidate.first += 1;
            }
            while candidate.last > candidate.first
                && candidate.last + 1 < rows.len()
                && belongs_beyond(
                    &rows[candidate.last],
                    &rows[candidate.last - 1],
                    &rows[candidate.last + 1],
                )
            {
                candidate.last -= 1;
            }
        }
        // Rank by how many rows a gap spans, then measure real support.
        found.sort_by(|a, b| {
            (b.last - b.first)
                .cmp(&(a.last - a.first))
                .then((b.gap.1 - b.gap.0).total_cmp(&(a.gap.1 - a.gap.0)))
        });
        found.truncate(CANDIDATES * 4);
        for candidate in &mut found {
            let run = &rows[candidate.first..=candidate.last];
            candidate.support = self
                .side_lines(entries, run, true, candidate.gap, size)
                .min(self.side_lines(entries, run, false, candidate.gap, size));
        }
        found.retain(|c| valid(c.gap.1 - c.gap.0, c.support, size));
        found.sort_by(|a, b| {
            b.support
                .cmp(&a.support)
                .then((b.gap.1 - b.gap.0).total_cmp(&(a.gap.1 - a.gap.0)))
        });
        let mut tried = std::collections::HashSet::new();
        found.retain(|c| tried.insert((c.first, c.last)));
        found.truncate(CANDIDATES);
        found
    }

    fn split(&mut self, entries: Vec<Entry>, depth: usize) {
        if entries.is_empty() {
            return;
        }
        if entries.len() < 2 || depth > 24 {
            self.leaf(entries);
            return;
        }
        let mut sizes: Vec<f32> = entries
            .iter()
            .filter_map(|e| match e.item {
                Item::Word(id) => Some(word_size(self.ctx.word(id))),
                Item::Atom(_) => None,
            })
            .collect();
        let size = if sizes.is_empty() {
            self.ctx.stats.body
        } else {
            median(&mut sizes)
        };
        // Median sorted the sizes. A gap shorter than half an em can
        // only reach the candidate minimum (three quarters of the median)
        // on a page with sufficiently large display type.
        let display = (self.ctx.page.regions.is_none()
            && sizes.last().is_some_and(|&largest| largest >= 1.5 * size))
        .then_some(size);
        let rows = self.rows(&entries, display);
        if depth == 0 {
            let em = size.max(1.);
            let mut first = 0;
            for band in rows.chunk_by(|a, b| b.top - a.bottom < 1.35 * em) {
                let last = first + band.len() - 1;
                if let Some(lines) = labelled_amounts(self.ctx, &entries, band, em)
                    && rows[..first].iter().all(|r| r.bottom <= band[0].top - em)
                    && rows[last + 1..]
                        .iter()
                        .all(|r| r.top >= rows[last].bottom + em)
                    && !self
                        .ctx
                        .page
                        .rules
                        .iter()
                        .any(|r| r.bottom() > band[0].top && r.y < rows[last].bottom)
                {
                    let (before, after) = outside(&entries, &rows, first, last);
                    self.split(before, depth + 1);
                    self.out.extend(lines.into_iter().map(Node::Flow));
                    self.split(after, depth + 1);
                    return;
                }
                first = last + 1;
            }
        }
        for candidate in self.candidates(&entries, &rows, size) {
            let run = &rows[candidate.first..=candidate.last];
            // Every gutter shared by the run, not only the one that ranked first.
            let left = entries.iter().map(|e| e.bbox.x).fold(f32::MAX, f32::min);
            let right = entries
                .iter()
                .map(|e| e.bbox.right())
                .fold(f32::MIN, f32::max);
            let min = (0.75 * size).max(3.0);
            let mut common = free_of(&run[0].ink, left, right);
            for row in &run[1..] {
                common = intersect(&common, &free_of(&row.ink, left, right), min);
            }
            let gutters: Vec<(f32, f32)> = common
                .into_iter()
                .filter(|g| g.1 - g.0 >= min && g.0 > left + 0.5 && g.1 < right - 0.5)
                .filter(|g| {
                    let support = self
                        .side_lines(&entries, run, true, *g, size)
                        .min(self.side_lines(&entries, run, false, *g, size));
                    valid(g.1 - g.0, support, size)
                })
                .collect();
            if gutters.is_empty() {
                continue;
            }
            let runs_through_text = cuts_observation(self.ctx, &entries, run, &gutters);
            let cuts: Vec<f32> = gutters.iter().map(|g| (g.0 + g.1) / 2.0).collect();
            let mut strips: Vec<Vec<Entry>> = vec![Vec::new(); cuts.len() + 1];
            for row in run {
                for &i in &row.members {
                    let entry = entries[i];
                    strips[cuts.iter().filter(|c| **c < entry.bbox.cx()).count()].push(entry);
                }
            }
            if strips.iter().any(Vec::is_empty) {
                continue;
            }
            // A page number or footnote mark standing in a gutter splits it in
            // two. Such a sliver is a stray item, not a column: set it aside
            // and let its neighbours share one gutter.
            let mut gutters = gutters;
            let mut strays: Vec<Entry> = Vec::new();
            let mut k = 1;
            while k + 1 < strips.len() {
                let sliver = strips[k].len() <= 3
                    && strips[k].iter().all(|e| matches!(e.item, Item::Word(_)))
                    && union_all(strips[k].iter().map(|e| e.bbox)).w <= 4.0 * size;
                if sliver {
                    strays.extend(strips.remove(k));
                    let right_gutter = gutters.remove(k);
                    gutters[k - 1].1 = right_gutter.1;
                } else {
                    k += 1;
                }
            }
            let mut k = 0;
            while k + 1 < strips.len() {
                if strips.len() > 2 && self.bulleted(&strips[k], &strips[k + 1]) {
                    let bullets = strips.remove(k);
                    strips[k].extend(bullets);
                    gutters.remove(k);
                } else {
                    k += 1;
                }
            }
            let run_middle = (run[0].top + run[run.len() - 1].bottom) / 2.0;
            let narrowest = gutters.iter().map(|g| g.1 - g.0).fold(f32::MAX, f32::min);
            match self.classify(&strips, narrowest, size, runs_through_text) {
                Kind::Columns
                    if runs_through_text
                        || (gutters.len() != cuts.len()
                            && cuts_observation(self.ctx, &entries, run, &gutters)) =>
                {
                    continue;
                }
                Kind::Reject => continue,
                kind @ (Kind::Columns | Kind::IndexColumns) => {
                    let (mut before, mut after) =
                        outside(&entries, &rows, candidate.first, candidate.last);
                    // An upper-right block and a lower-left block can share a
                    // gutter without occupying the same band. Keep the upper
                    // block first, even if its left margin is farther right.
                    if matches!(kind, Kind::Columns)
                        && strays.is_empty()
                        && let [left, right] = strips.as_mut_slice()
                        && left
                            .iter()
                            .chain(right.iter())
                            .all(|e| matches!(e.item, Item::Word(_)))
                    {
                        let top = left.iter().map(|e| e.bbox.y).fold(f32::MAX, f32::min);
                        let bottom = right
                            .iter()
                            .map(|e| e.bbox.bottom())
                            .fold(f32::MIN, f32::max);
                        if bottom + 1.35 * size < top {
                            std::mem::swap(left, right);
                        }
                    }
                    if matches!(kind, Kind::IndexColumns) {
                        // A title centered over the columns can geometrically
                        // belong to the middle strip while preceding every entry.
                        let common_top = strips
                            .iter()
                            .map(|strip| strip.iter().map(|e| e.bbox.y).fold(f32::MAX, f32::min))
                            .fold(f32::MIN, f32::max);
                        for strip in &mut strips {
                            strip.retain(|e| {
                                if e.bbox.bottom() + 2.0 * size < common_top {
                                    before.push(*e);
                                    return false;
                                }
                                true
                            });
                        }
                    }
                    for stray in strays {
                        if stray.bbox.cy() < run_middle {
                            before.push(stray);
                        } else {
                            after.push(stray);
                        }
                    }
                    self.split(before, depth + 1);
                    for strip in strips {
                        self.split(strip, depth + 1);
                    }
                    self.split(after, depth + 1);
                    return;
                }
                Kind::Labels { side, tops } => {
                    let (mut before, mut after) =
                        outside(&entries, &rows, candidate.first, candidate.last);
                    for stray in strays {
                        if stray.bbox.cy() < run_middle {
                            before.push(stray);
                        } else {
                            after.push(stray);
                        }
                    }
                    let mut bands = vec![[Vec::new(), Vec::new()]; tops.len()];
                    let aside = strips.split_off(2);
                    for (k, strip) in strips.into_iter().enumerate() {
                        for entry in strip {
                            let band = tops.partition_point(|label| label.top <= entry.bbox.cy());
                            let band = band.max(1) - 1;
                            let part = usize::from(k != side && !tops[band].run_in);
                            bands[band][part].push(entry);
                        }
                    }
                    self.split(before, depth + 1);
                    for part in bands.into_iter().flatten().chain(aside) {
                        self.split(part, depth + 1);
                    }
                    self.split(after, depth + 1);
                    return;
                }
                Kind::Table(mut table) => {
                    // Match against the whole local region before cutting the run.
                    // The header may be in the prefix or trimmed from the run itself.
                    let mut taken: std::collections::HashSet<u32> = table.words().collect();
                    let middle = table.bbox.cy();
                    if let Some(expanded) = self.with_header(&table, &entries, &rows, &taken) {
                        taken.extend(expanded.words());
                        table = expanded;
                    }
                    let (mut before, mut after) =
                        outside(&entries, &rows, candidate.first, candidate.last);
                    before.retain(|e| !matches!(e.item, Item::Word(id) if taken.contains(&id)));
                    for row in run {
                        for &i in &row.members {
                            let entry = entries[i];
                            if let Item::Word(id) = entry.item
                                && !taken.contains(&id)
                            {
                                if entry.bbox.cy() < middle {
                                    before.push(entry);
                                } else {
                                    after.push(entry);
                                }
                            }
                        }
                    }
                    self.split(before, depth + 1);
                    let better = match self.expected {
                        Some(_) => super::tables::open::rebuilt(self.ctx, &table),
                        None => Vec::new(),
                    };
                    if better.is_empty() {
                        self.out.push(Node::Table(table));
                    } else {
                        self.out.extend(better.into_iter().map(Node::Table));
                    }
                    self.split(after, depth + 1);
                    return;
                }
            }
        }
        self.leaf(entries);
    }

    // A wide label can close a body gutter. Match word starts, not gutter midpoints.
    fn with_header(
        &self,
        table: &TableNode,
        entries: &[Entry],
        rows: &[Row],
        taken: &std::collections::HashSet<u32>,
    ) -> Option<TableNode> {
        let ctx = self.ctx;
        let cols = table.cols as usize;
        if table.ruled || cols < 4 || table.rows < 3 {
            return None;
        }
        let owned = |i: &usize| matches!(entries[*i].item, Item::Word(id) if taken.contains(&id));
        let first = rows.iter().position(|r| r.members.iter().any(owned))?;
        let above = rows.get(first.checked_sub(1)?)?;
        let body = rows.get(first..first + table.rows as usize)?;
        // from_strips emits row-major cells and flags row zero even for pure data.
        // Require a complete grid and the exact local words on each baseline.
        if table.cells.len() != body.len().checked_mul(cols)? {
            return None;
        }
        let mut strips: Vec<Vec<Line>> = (0..cols).map(|_| Vec::new()).collect();
        let mut seen = std::collections::HashSet::new();
        for (r, cells) in table.cells.chunks_exact(cols).enumerate() {
            let mut local = std::collections::HashSet::new();
            for &i in &body[r].members {
                let Item::Word(id) = entries[i].item else {
                    return None;
                };
                if !seen.insert(id) {
                    return None;
                }
                local.insert(id);
            }
            let mut right = f32::MIN;
            for (c, cell) in cells.iter().enumerate() {
                if cell.row as usize != r
                    || cell.col as usize != c
                    || cell.colspan != 1
                    || cell.rowspan != 1
                    || !(1..=2).contains(&cell.words.len())
                    || !cell.words.iter().all(|id| local.remove(id))
                {
                    return None;
                }
                let line = Line::build(ctx, cell.words.clone());
                let value = ctx.word(line.words[0]);
                if value.bbox.x <= right
                    || !value.text.chars().any(char::is_numeric)
                    || value.text.chars().any(char::is_alphabetic)
                {
                    return None;
                }
                // A suffix must be close to the value and repeat verbatim down the column.
                let suffix = |l: &Line| l.words.get(1).map(|&id| ctx.word(id).text.as_str());
                if let Some(&id) = line.words.get(1) {
                    let unit = ctx.word(id);
                    let gap = unit.bbox.x - value.bbox.right();
                    if !(0.0..=0.75 * line.size).contains(&gap)
                        || (word_baseline(unit) - word_baseline(value)).abs() > 0.15 * line.size
                        || !(1..=4).contains(&unit.text.chars().count())
                        || !unit
                            .text
                            .chars()
                            .all(|ch| ch.is_alphabetic() || "%‰°/".contains(ch))
                        || unit.text == "/"
                    {
                        return None;
                    }
                }
                if strips[c]
                    .first()
                    .is_some_and(|l| suffix(l) != suffix(&line))
                {
                    return None;
                }
                right = line.bbox.right();
                strips[c].push(line);
            }
            if !local.is_empty() {
                return None;
            }
        }
        if &seen != taken {
            return None;
        }
        let base = &strips[0];
        let size = base[0].size;
        let step = base[1].baseline - base[0].baseline;
        let tol = 0.15 * size;
        if !(0.8 * size..=2.5 * size).contains(&step)
            || base
                .windows(2)
                .any(|w| (w[1].baseline - w[0].baseline - step).abs() > tol)
            || strips.iter().any(|s| {
                s.iter().zip(base).any(|(l, b)| {
                    l.bold
                        || (l.bbox.x - s[0].bbox.x).abs() > tol
                        || (l.baseline - b.baseline).abs() > tol
                        || (l.size - size).abs() > tol
                })
            })
        {
            return None;
        }
        let ids = above
            .members
            .iter()
            .map(|i| match entries[*i].item {
                Item::Word(id) if ctx.font(id)?.bold && seen.insert(id) => Some(id),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        let line = Line::build(ctx, ids);
        // Do not take the bottom line of a stacked or wrapped heading.
        if first >= 2 && rows[first - 2].bottom >= line.bbox.bottom() - step - tol {
            return None;
        }
        if (line.baseline + step - base[0].baseline).abs() > tol
            || (line.size - size).abs() > 2.0 * tol
            || self.framed(&table.bbox, size)
            || self.rules.iter().any(|r| {
                r.overlap_x(&table.bbox) >= 0.5 * table.bbox.w
                    && r.cy() > line.bbox.y
                    && r.cy() < table.bbox.bottom()
            })
        {
            return None;
        }
        let mut labels = vec![Vec::new(); cols];
        let mut next = 0;
        let mut right = f32::MIN;
        for id in line.words {
            let word = ctx.word(id);
            let x = word.bbox.x;
            if x <= right || (word_baseline(word) - line.baseline).abs() > tol {
                return None;
            }
            if next < cols && (x - strips[next][0].bbox.x).abs() <= tol {
                next += 1;
            } else if next == 0 || x - right > size || x <= strips[next - 1][0].bbox.x + tol {
                return None;
            }
            labels[next - 1].push(id);
            right = word.bbox.right();
        }
        if next != cols {
            return None;
        }
        for (strip, words) in strips.iter_mut().zip(labels) {
            let label = Line::build(ctx, words);
            let text = label.text(ctx);
            if label.words.len() > 4
                || !text.chars().any(char::is_alphabetic)
                || text.ends_with(['.', '?', '!', ':', ';'])
            {
                return None;
            }
            strip.insert(0, label);
        }
        let result = from_strips(ctx, &strips, &[])?;
        if result.rows != table.rows + 1
            || result.cols != table.cols
            || result.cells.len() != table.cells.len() + cols
            || result
                .cells
                .iter()
                .enumerate()
                .any(|(i, cell)| cell.words != strips[i % cols][i / cols].words)
        {
            return None;
        }
        Some(result)
    }

    /// One column: text and atoms in top-to-bottom order.
    fn leaf(&mut self, entries: Vec<Entry>) {
        let rows = self.rows(&entries, None);
        let mut pending: Vec<u32> = Vec::new();
        for row in rows {
            let mut atoms: Vec<(f32, usize)> = Vec::new();
            let mut words: Vec<u32> = Vec::new();
            for &i in &row.members {
                match entries[i].item {
                    Item::Word(id) => words.push(id),
                    Item::Atom(index) => atoms.push((entries[i].bbox.x, index)),
                }
            }
            if atoms.is_empty() {
                pending.extend(words);
                continue;
            }
            if !pending.is_empty() {
                self.out.push(Node::Flow(std::mem::take(&mut pending)));
            }
            atoms.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (_, index) in atoms {
                if let Some(node) = self.atoms[index].take() {
                    self.out.push(node);
                }
            }
            pending = words;
        }
        if !pending.is_empty() {
            self.out.push(Node::Flow(pending));
        }
    }

    fn bulleted(&self, strip: &[Entry], beside: &[Entry]) -> bool {
        let mut signs = strip.iter().map(|entry| match entry.item {
            Item::Word(id) => Some(self.ctx.word(id).text.as_str()),
            Item::Atom(_) => None,
        });
        let Some(Some(first)) = signs.next() else {
            return false;
        };
        if strip.len() < 2 || first.chars().count() != 1 || !signs.all(|sign| sign == Some(first)) {
            return false;
        }
        let bounds = union_all(beside.iter().map(|e| e.bbox));
        let lead = |mark: &Entry| {
            let on_line = |e: &&Entry| {
                matches!(e.item, Item::Word(_)) && e.bbox.overlap_y(&mark.bbox) > 0.5 * mark.bbox.h
            };
            beside
                .iter()
                .filter(on_line)
                .map(|e| e.bbox.x)
                .fold(f32::MAX, f32::min)
        };
        strip.iter().all(|mark| {
            lead(mark) - bounds.x <= 0.1 * bounds.w
                && lead(mark) - mark.bbox.right() <= 4.0 * mark.bbox.h
        }) && beside.len() >= 6 * strip.len()
    }

    fn classify(
        &self,
        strips: &[Vec<Entry>],
        narrowest: f32,
        size: f32,
        runs_through_text: bool,
    ) -> Kind {
        let ctx = self.ctx;
        let mut lines: Vec<Vec<Line>> = Vec::with_capacity(strips.len());
        let mut atomic = Vec::with_capacity(strips.len());
        for strip in strips {
            let words: Vec<u32> = strip
                .iter()
                .filter_map(|e| match e.item {
                    Item::Word(id) => Some(id),
                    Item::Atom(_) => None,
                })
                .collect();
            atomic.push(strip.iter().any(|e| matches!(e.item, Item::Atom(_))));
            lines.push(lines_from(ctx, &words));
        }
        form_baselines(ctx, &mut lines, size);
        let prose: Vec<bool> = lines.iter().map(|l| prose_like(l, size)).collect();
        // A narrow gutter is trustworthy once many lines on both sides respect
        // it: chance alignments of word spaces do not persist that long.
        let fewest = lines.iter().map(Vec::len).min().unwrap_or(0);
        let boxes: Vec<Rect> = strips
            .iter()
            .map(|strip| union_all(strip.iter().map(|e| e.bbox)))
            .collect();
        let divided = boxes
            .windows(2)
            .all(|pair| super::guide::divides(ctx.page, &pair[0], &pair[1]));
        let wide = divided || narrowest >= 1.0 * size || (narrowest >= 0.75 * size && fewest >= 8);
        // A strip of bullets or item numbers beside its text is a list.
        if strips.len() == 2 && !lines[0].is_empty() {
            let markers = lines[0].iter().filter(|l| marker_only(ctx, l)).count();
            if markers * 5 >= lines[0].len() * 3 {
                return Kind::Reject;
            }
        }
        let any_atom = atomic.iter().any(|a| *a);
        let parted = divided || narrowest >= 1.5 * size || (wide && fewest >= 8);
        if any_atom && parted && !prose[0] {
            let written = union_all(lines[0].iter().map(|l| l.bbox));
            let clear = strips[0].iter().all(|entry| {
                matches!(entry.item, Item::Word(_)) || entry.bbox.overlap_y(&written) <= 0.0
            });
            if clear
                && let Some(Kind::Labels { side: 0, tops }) = side_labels(ctx, &lines, &prose, size)
                && tops.len() >= 4
            {
                return Kind::Labels { side: 0, tops };
            }
        }
        if (0..strips.len()).all(|k| prose[k] || atomic[k]) {
            return if wide { Kind::Columns } else { Kind::Reject };
        }
        if any_atom {
            // A picture beside text: independent columns when clearly apart.
            return if parted { Kind::Columns } else { Kind::Reject };
        }
        // A contents list (titles, then page numbers) reads as lines, not cells.
        if strips.len() <= 3
            && lines.last().is_some_and(|l| {
                l.len() >= 3
                    && l.iter().all(|line| {
                        let text = line.text(ctx);
                        text.chars().count() <= 5
                            && text
                                .chars()
                                .all(|c| c.is_ascii_digit() || "ivxlcIVXLC".contains(c))
                    })
            })
        {
            return Kind::Reject;
        }
        let baselines = cluster(
            lines.iter().flatten().map(|l| l.baseline).collect(),
            0.3 * size,
        );
        let shared = |baseline: f32, skip: usize| {
            lines.iter().enumerate().any(|(k, strip)| {
                k != skip
                    && strip
                        .iter()
                        .any(|l| (l.baseline - baseline).abs() <= 0.3 * size)
            })
        };
        let aligned_rows = baselines
            .iter()
            .filter(|(b, _)| {
                lines
                    .iter()
                    .filter(|strip| strip.iter().any(|l| (l.baseline - b).abs() <= 0.3 * size))
                    .count()
                    >= 2
            })
            .count();
        let bbox = union_all(lines.iter().flatten().map(|l| l.bbox));
        let ruled = self.framed(&bbox, size);
        // In a multi-column index, each column has its own labels and folios.
        // Matching baselines across the gutter do not make those entries rows.
        if wide && !ruled && fewest >= 4 && lines.iter().all(|strip| index_entries(ctx, strip)) {
            return Kind::IndexColumns;
        }
        let regions = ctx.page.regions.as_deref().unwrap_or_default();
        let tabular = regions
            .iter()
            .any(|r| r.tabular() && r.bbox.intersection_area(&bbox) > 0.3 * bbox.area());
        // Repeated inset panels can be as short as a label above a
        // single line of display text. Keep each pair in its own flow.
        if !ruled && ctx.page.regions.is_none() && narrowest >= 2.0 * size && panels(ctx, &lines) {
            return Kind::Columns;
        }
        if wide
            && !ruled
            && !tabular
            && let Some(labels) = side_labels(ctx, &lines, &prose, size)
        {
            return labels;
        }
        let cell_strips_aligned = (0..strips.len()).filter(|k| !prose[*k]).all(|k| {
            let hits = lines[k].iter().filter(|l| shared(l.baseline, k)).count();
            hits * 5 >= lines[k].len() * 3
        });
        let any_prose = prose.iter().any(|p| *p);
        // A table column is set in one size, give or take a header. Display
        // type above small print in one strip is a designed layout, not a
        // grid. Sizes in an OCR layer are estimates and prove nothing.
        let mixed = lines.iter().any(|strip| {
            let small = strip.iter().map(|l| l.size).fold(f32::MAX, f32::min);
            let large = strip.iter().map(|l| l.size).fold(0.0, f32::max);
            large > 1.6 * small.max(1.0)
        });
        if mixed && !ruled {
            let scanned = ctx.page.has_hidden_ocr_layer();
            if !scanned {
                return if wide { Kind::Columns } else { Kind::Reject };
            }
        }
        let table_like = if any_prose {
            cell_strips_aligned && aligned_rows >= 2
        } else {
            aligned_rows >= 3 || (aligned_rows >= 2 && (strips.len() >= 3 || ruled))
        };
        if table_like {
            if wide && !ruled && !tabular && independent(ctx, &lines, size) {
                return Kind::Columns;
            }
            let body = trim(&lines, size);
            if !ruled && flowing_pair(ctx, &body, size) {
                return Kind::Columns;
            }
            let trimmed: Vec<_> = body
                .into_iter()
                .flat_map(|strip| refine_strip(ctx, strip, size))
                .collect();
            if trimmed.iter().filter(|s| !s.is_empty()).count() >= 2
                && trimmed.iter().all(|s| !s.is_empty())
            {
                let bbox = union_all(trimmed.iter().flatten().map(|l| l.bbox));
                let rule_ys: Vec<f32> = self
                    .rules
                    .iter()
                    .filter(|r| r.h <= 1.5 && r.overlap_x(&bbox) >= 0.5 * bbox.w)
                    .filter(|r| r.cy() > bbox.y && r.cy() < bbox.bottom())
                    .map(Rect::cy)
                    .collect();
                let supported = ctx.page.regions.as_ref().is_none_or(|regions| {
                    regions
                        .iter()
                        .any(|r| r.tabular() && r.bbox.intersection_area(&bbox) > 0.3 * bbox.area())
                });
                let listed: f32 = regions
                    .iter()
                    .filter(|r| r.kind == RegionKind::ListItem)
                    .map(|r| r.bbox.intersection_area(&bbox))
                    .sum();
                if let Some(table) = from_strips(ctx, &trimmed, &rule_ys)
                    && (supported || (listed < 0.6 * bbox.area() && table.numeric(ctx)))
                    && self.expects(&table)
                {
                    if !ruled
                        && !tabular
                        && rule_ys.is_empty()
                        && (cuts_optical_prose(ctx, &table, runs_through_text)
                            || cuts_paragraph(ctx, &table, regions))
                    {
                        return Kind::Reject;
                    }
                    return Kind::Table(table);
                }
            }
            return Kind::Reject;
        }
        if any_prose && wide && lines.iter().all(|l| l.len() >= 2) {
            // Body text with a side note or margin column.
            return Kind::Columns;
        }
        Kind::Reject
    }

    fn expects(&self, table: &TableNode) -> bool {
        self.expected.is_none_or(|expected| {
            let (mut sum, mut count) = (0.0, 0.0f32);
            for id in table.words() {
                sum += expected[id as usize];
                count += 1.0;
            }
            sum >= TABULAR * count
        })
    }

    /// Horizontal rules directly above and below a region suggest a table.
    fn framed(&self, bbox: &Rect, size: f32) -> bool {
        let near = |y: f32| {
            self.rules.iter().any(|r| {
                r.h <= 1.5 && r.overlap_x(bbox) >= 0.6 * bbox.w && (r.cy() - y).abs() <= 2.0 * size
            })
        };
        near(bbox.y) && near(bbox.bottom())
    }
}

struct Label {
    top: f32,
    run_in: bool,
}

fn side_labels(ctx: &Ctx, lines: &[Vec<Line>], prose: &[bool], size: f32) -> Option<Kind> {
    let colon = |line: &Line| {
        let last = line.words.last().map(|id| ctx.word(*id).text.as_str());
        let valued = lines.get(1).into_iter().flatten().any(|value| {
            let first = value.words.first().map(|id| ctx.word(*id).text.as_str());
            (value.baseline - line.baseline).abs() <= 0.4 * size
                && first.is_some_and(|text| text.starts_with([':', '：']))
        });
        valued || last.is_some_and(|text| text.ends_with([':', '：']))
    };
    let titled = lines[0].len() >= 2
        && lines[0].iter().filter(|l| colon(l)).count() * 5 >= lines[0].len() * 3;
    let side = match prose {
        _ if titled => 0,
        [false, true] => 0,
        [true, false] => 1,
        _ => return None,
    };
    let (labels, body) = (&lines[side], &lines[1 - side]);
    let figures = body.iter().filter(|line| {
        let chars = || line.words.iter().flat_map(|id| ctx.word(*id).text.chars());
        chars().filter(char::is_ascii_digit).count()
            >= 2 * chars().filter(|c| c.is_alphabetic()).count().max(1)
    });
    if body.is_empty() || (body.len() >= 3 && figures.count() * 5 >= body.len() * 3) {
        return None;
    }
    let left = body.iter().map(|l| l.bbox.x).fold(f32::MAX, f32::min);
    let right = body.iter().map(|l| l.bbox.right()).fold(f32::MIN, f32::max);
    let gap = |at: usize| body[at].bbox.y - body[at - 1].bbox.bottom();
    let mut gaps: Vec<f32> = (1..body.len()).map(gap).collect();
    let usual = median(&mut gaps).max(0.0);
    let opens = |at: usize| {
        at == 0
            || gap(at) > usual + 0.3 * size
            || body[at - 1].bbox.right() < right - 0.2 * (right - left)
    };
    let beside = |line: &Line| {
        body.iter()
            .position(|l| (l.baseline - line.baseline).abs() <= 0.4 * size)
    };
    let straddled = |label: &Line| {
        let below = body.iter().position(|l| l.baseline > label.baseline)?;
        let above = below.checked_sub(1)?;
        let close = body[below].baseline - body[above].baseline <= 2.0 * size;
        let first = (0..=above).rev().find(|at| opens(*at))?;
        let last = (below..body.len()).find(|at| *at + 1 == body.len() || opens(*at + 1))?;
        let middle = (body[first].bbox.y + body[last].bbox.bottom()) / 2.0;
        (close && !opens(below) && (middle - label.bbox.cy()).abs() <= 0.5 * size).then_some(first)
    };
    let mut groups: Vec<Vec<&Line>> = Vec::new();
    for line in labels {
        match groups.last_mut() {
            Some(group)
                if line.bbox.y - group[group.len() - 1].bbox.bottom() <= usual + 0.5 * size
                    && !(titled && colon(line))
                    && !beside(line).is_some_and(opens) =>
            {
                group.push(line);
            }
            _ => groups.push(vec![line]),
        }
    }
    let worded = groups.iter().filter(|group| {
        let mut words = group.iter().flat_map(|line| &line.words);
        words.any(|id| {
            let letters = ctx.word(*id).text.chars().filter(|c| c.is_alphabetic());
            letters.count() >= 3
        })
    });
    let widest = labels.iter().map(|l| l.bbox.w).fold(0.0, f32::max);
    if groups.len() < 2
        || (!titled && worded.count() * 5 < groups.len() * 4)
        || (!titled && body.len() < groups.len())
        || (!titled && widest > 0.5 * (right - left))
        || groups.iter().any(|group| group.len() > 6)
    {
        return None;
    }
    let anchors: Vec<Option<usize>> = groups.iter().map(|group| beside(group[0])).collect();
    let (mut anchored, mut expected) = (0, 0);
    for (group, at) in groups.iter().zip(&anchors) {
        if !titled || colon(group[group.len() - 1]) {
            expected += 1;
            anchored += usize::from(
                at.is_some_and(|at| titled || opens(at)) || straddled(group[0]).is_some(),
            );
        }
    }
    if anchored * 5 < expected * 4 {
        return None;
    }
    let brief = titled || body.len() <= 3 * groups.len();
    let tops = groups
        .iter()
        .zip(anchors)
        .map(|(group, at)| Label {
            top: at
                .or_else(|| straddled(group[0]))
                .map_or(f32::MAX, |at| body[at].bbox.y)
                .min(group[0].bbox.y),
            run_in: brief && group.len() == 1 && at.is_some(),
        })
        .collect();
    Some(Kind::Labels { side, tops })
}

fn panels(ctx: &Ctx, lines: &[Vec<Line>]) -> bool {
    let Some([label, body, ..]) = lines.first().map(Vec::as_slice) else {
        return false;
    };
    let aligned = |line: &Line, other: &Line| {
        (line.baseline - other.baseline).abs() < 0.25 * line.size
            && (line.size - other.size).abs() < 0.1 * line.size
    };
    lines.len() >= 2
        && body.size > 1.2 * label.size
        && lines.iter().all(|strip| {
            let [head, text, ..] = strip.as_slice() else {
                return false;
            };
            strip.len() <= 3
                && aligned(head, label)
                && aligned(text, body)
                && !head.ocr_typography
                && !text.ocr_typography
                && (text.bbox.x - head.bbox.x).abs() < head.size
                && (0.0..=3.0 * head.size).contains(&(text.bbox.y - head.bbox.bottom()))
                && [head, text].iter().all(|line| {
                    line.words
                        .first()
                        .is_some_and(|id| ctx.word(*id).text.starts_with(char::is_alphabetic))
                })
        })
}

fn independent(ctx: &Ctx, lines: &[Vec<Line>], size: f32) -> bool {
    #[derive(Clone, Copy, PartialEq)]
    enum Start {
        Opens,
        Continues,
        Unknown,
    }
    let starts = |strip: &[Line]| -> Vec<Start> {
        let mut rights: Vec<f32> = strip.iter().map(|l| l.bbox.right()).collect();
        let edge = quantile(&mut rights, 0.9);
        let wrapped = |at: usize| {
            let (above, line) = (&strip[at - 1], &strip[at]);
            let first = ctx.word(line.words[0]).bbox.w;
            line.bbox.y - above.bbox.bottom() <= 0.8 * size
                && above.bbox.right() + 0.25 * size + first > edge
        };
        (0..strip.len())
            .map(|at| {
                let first = strip[at].words.first();
                let sign = first.and_then(|id| ctx.word(*id).text.chars().next());
                match sign {
                    Some(c) if at > 0 && c.is_lowercase() => Start::Continues,
                    Some(c) if c.is_lowercase() => Start::Unknown,
                    Some(_) if at == 0 || !wrapped(at) => Start::Opens,
                    _ => Start::Unknown,
                }
            })
            .collect()
    };
    let kinds: Vec<Vec<Start>> = lines.iter().map(|strip| starts(strip)).collect();
    let flowing = kinds.iter().all(|kinds| {
        let wrapped = kinds.iter().filter(|k| **k == Start::Continues).count();
        wrapped >= 3 && wrapped * 6 >= kinds.len()
    });
    if !flowing {
        return false;
    }
    let (mut together, mut apart) = (0, 0);
    for (k, strip) in lines.iter().enumerate() {
        for (line, kind) in strip.iter().zip(&kinds[k]) {
            for (other, theirs) in lines[k + 1..].iter().zip(&kinds[k + 1..]) {
                let level = other
                    .iter()
                    .position(|l| (l.baseline - line.baseline).abs() <= 0.3 * size);
                match level.map(|at| (*kind, theirs[at])) {
                    Some((Start::Opens, Start::Opens)) => together += 1,
                    Some((Start::Opens, Start::Continues) | (Start::Continues, Start::Opens)) => {
                        apart += 1;
                    }
                    _ => {}
                }
            }
        }
    }
    apart >= 3 && 4 * apart >= together
}

pub(super) fn index_entries(ctx: &Ctx, strip: &[Line]) -> bool {
    if strip.len() < 4 {
        return false;
    }
    let mut entries = 0;
    let mut multiple = false;
    for line in strip {
        let mut words = line
            .words
            .iter()
            .rev()
            .map(|id| ctx.word(*id).text.as_str());
        let Some(last) = words.next() else { continue };
        if !page_reference(last) {
            continue;
        }
        let mut range = last.contains(['-', '–', '—']);
        for word in words {
            if page_reference(word) {
                range |= word.ends_with(',');
            } else {
                if word.chars().any(char::is_alphabetic) {
                    entries += 1;
                    multiple |= range;
                }
                break;
            }
        }
    }
    multiple && entries * 2 >= strip.len()
}

pub(super) fn page_reference(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_digit())
        && s.chars().all(|c| c.is_ascii_digit() || ",-–—".contains(c))
}

fn flowing_pair(ctx: &Ctx, lines: &[Vec<Line>], size: f32) -> bool {
    lines.len() == 2
        && lines.iter().all(|s| {
            if s.len() < 4 {
                return false;
            }
            let long = s
                .iter()
                .filter(|l| l.chars >= 20 && l.tokens >= 5 && l.bbox.w > 8.0 * size)
                .count();
            long * 2 >= s.len()
                && s.iter()
                    .filter(|l| {
                        l.words
                            .windows(2)
                            .any(|w| ctx.word(w[1]).bbox.x - ctx.word(w[0]).bbox.right() >= size)
                    })
                    .count()
                    * 3
                    < s.len()
        })
}

fn refine_strip(ctx: &Ctx, lines: Vec<Line>, size: f32) -> Vec<Vec<Line>> {
    if lines.len() < 2 {
        return vec![lines];
    }
    let pieces: Vec<Line> = lines
        .iter()
        .flat_map(|l| split_line(ctx, l, 0.75))
        .collect();
    let gaps = column_gaps(&pieces, (0.75 * size).max(3.0));
    if gaps.is_empty() || gaps.len() > 128 {
        return vec![lines];
    }
    let mut tracks: Vec<Vec<Line>> = vec![Vec::new(); gaps.len() + 1];
    for part in pieces {
        let i = gaps.partition_point(|g| g.1 <= part.bbox.x);
        let track = &mut tracks[i];
        if let Some(last) = track.last_mut()
            && (last.baseline - part.baseline).abs() <= 0.3 * size
        {
            last.words.extend(part.words);
            *last = Line::build(ctx, std::mem::take(&mut last.words));
        } else {
            track.push(part);
        }
    }
    for (adjacent, (start, end)) in tracks.windows(2).zip(gaps) {
        let mut right = adjacent[1].iter().peekable();
        let mut pairs = 0;
        for l in &adjacent[0] {
            while right
                .next_if(|r| r.baseline < l.baseline - 0.3 * size)
                .is_some()
            {}
            if right
                .next_if(|r| r.baseline <= l.baseline + 0.3 * size)
                .is_some()
            {
                pairs += 1;
            }
        }
        if !valid(end - start, pairs, size) || pairs * 2 < adjacent[0].len().max(adjacent[1].len())
        {
            return vec![lines];
        }
    }
    tracks
}

fn valid(width: f32, support: usize, size: f32) -> bool {
    let em = width / size.max(1.0);
    (em >= 2.0 && support >= 2) || (em >= 1.0 && support >= 3) || (em >= 0.75 && support >= 5)
}

// The gap in an isolated list of labelled amounts is a tab stop.
// Splitting on it first leaves a column of labels, a column of
// values, and sometimes the title of the page between the two.
fn labelled_amounts(ctx: &Ctx, entries: &[Entry], rows: &[Row], em: f32) -> Option<Vec<Vec<u32>>> {
    if !(2..=16).contains(&rows.len()) {
        return None;
    }
    let mut lines = Vec::with_capacity(rows.len());
    let mut anchor: Option<(f32, Rect)> = None;
    let (mut left, mut right) = (true, true);
    for row in rows {
        if !(2..=16).contains(&row.members.len()) {
            return None;
        }
        let mut ids = Vec::with_capacity(row.members.len());
        for &i in &row.members {
            let Item::Word(id) = entries[i].item else {
                return None;
            };
            let word = ctx.word(id);
            if word.rotated || (word_size(word) - em).abs() > 0.4 * em {
                return None;
            }
            ids.push(id);
        }
        ids.sort_by(|&a, &b| ctx.word(a).bbox.x.total_cmp(&ctx.word(b).bbox.x));
        let (&id, label) = ids.split_last()?;
        let value = ctx.word(id);
        let end = ctx.word(*label.last()?);
        if !end.text.ends_with(':')
            || value.bbox.x - end.bbox.right() < 1.5 * em
            || !super::tables::numeric_field(&value.text)
            || !value.text.chars().any(char::is_numeric)
            || !label
                .iter()
                .any(|&i| ctx.word(i).text.chars().any(char::is_alphabetic))
            || label
                .windows(2)
                .any(|p| ctx.word(p[1]).bbox.x - ctx.word(p[0]).bbox.right() > em)
        {
            return None;
        }
        let x = ctx.word(*label.first()?).bbox.x;
        let (start, column) = *anchor.get_or_insert((x, value.bbox));
        left &= (value.bbox.x - column.x).abs() <= 0.4 * em;
        right &= (value.bbox.right() - column.right()).abs() <= 0.4 * em;
        if (start - x).abs() > 0.4 * em || !(left || right) {
            return None;
        }
        lines.push(ids);
    }
    Some(lines)
}

fn outside(entries: &[Entry], rows: &[Row], first: usize, last: usize) -> (Vec<Entry>, Vec<Entry>) {
    let collect = |range: &[Row]| -> Vec<Entry> {
        range
            .iter()
            .flat_map(|r| r.members.iter().map(|i| entries[*i]))
            .collect()
    };
    (collect(&rows[..first]), collect(&rows[last + 1..]))
}

fn marker_only(ctx: &Ctx, line: &Line) -> bool {
    let text = line.text(ctx);
    let trimmed = text.trim();
    trimmed.chars().count() <= 4
        && (list_marker(&format!("{trimmed} x")).is_some() || trimmed.chars().count() == 1)
}

/// Drop leading and trailing baselines that only one strip uses: they are text
/// above or below the table that happens to leave the gutters free.
// On a filled scan, OCR measures the ink bottom (including descenders)
// while a typed answer has a true typographic baseline. Align the temporary
// lines only when two repeated columns give a unique matching for every row.
// Never move, merge or rewrite the underlying source rectangles.
fn form_baselines(ctx: &Ctx, lines: &mut [Vec<Line>], size: f32) {
    let [left, right] = lines else {
        return;
    };
    if left.len() < 3 || left.len() != right.len() {
        return;
    }
    let regular = |col: &[Line]| {
        col.iter()
            .all(|line| (line.bbox.x - col[0].bbox.x).abs() <= 0.9 * size && line.chars <= 80)
            && col
                .windows(2)
                .all(|pair| pair[1].bbox.y - pair[0].bbox.bottom() >= 0.45 * size)
    };
    let typed = |col: &[Line]| {
        col.iter().all(|line| {
            line.words.iter().all(|&id| {
                let w = ctx.word(id);
                w.origin == super::Origin::Native && !w.hidden && w.baseline > 0.0
            })
        })
    };
    let scan = |col: &[Line]| {
        col.iter().all(|line| {
            line.words.iter().all(|&id| {
                let w = ctx.word(id);
                w.hidden || matches!(w.origin, super::Origin::Ocr | super::Origin::OcrLayer)
            })
        })
    };
    if !regular(left) || !regular(right) {
        return;
    }
    let typed_right = typed(right) && scan(left);
    if !(typed_right || typed(left) && scan(right)) {
        return;
    }
    if !left.iter().zip(right.iter()).all(|(a, b)| {
        let (l, r) = (a.bbox, b.bbox);
        l.right() + size < r.x
            && l.overlap_y(&r) >= l.h.min(r.h) * 0.68
            && (a.baseline - b.baseline).abs() < size * 0.65
    }) {
        return;
    }
    for (a, b) in left.iter_mut().zip(right.iter_mut()) {
        if typed_right {
            a.baseline = b.baseline;
        } else {
            b.baseline = a.baseline;
        }
    }
}

fn trim(lines: &[Vec<Line>], size: f32) -> Vec<Vec<Line>> {
    let baselines = cluster(
        lines.iter().flatten().map(|l| l.baseline).collect(),
        0.3 * size,
    );
    let users = |baseline: f32| {
        lines
            .iter()
            .filter(|strip| {
                strip
                    .iter()
                    .any(|l| (l.baseline - baseline).abs() <= 0.3 * size)
            })
            .count()
    };
    let first = baselines.iter().position(|(b, _)| users(*b) >= 2);
    let last = baselines.iter().rposition(|(b, _)| users(*b) >= 2);
    let (Some(first), Some(last)) = (first, last) else {
        return lines.to_vec();
    };
    let (top, bottom) = (
        baselines[first].0 - 0.3 * size,
        baselines[last].0 + 0.3 * size,
    );
    // Wrapped lines of the last row belong to it: extend down while the pitch
    // stays tight.
    let mut bottom = bottom;
    let mut pitch = if last > first {
        (baselines[last].0 - baselines[first].0) / (last - first) as f32
    } else {
        1.4 * size
    };
    pitch = pitch.min(1.6 * size);
    for (baseline, _) in &baselines[last + 1..] {
        if *baseline - bottom <= pitch {
            bottom = *baseline + 0.3 * size;
        } else {
            break;
        }
    }
    lines
        .iter()
        .map(|strip| {
            strip
                .iter()
                .filter(|l| l.baseline >= top && l.baseline <= bottom)
                .cloned()
                .collect()
        })
        .collect()
}
