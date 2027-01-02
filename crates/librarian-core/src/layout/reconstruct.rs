//! Orchestration: per-page segmentation, document-level passes (page furniture,
//! declared headings, heading levels, continuation) and exact accounting.
mod bands;
mod bars;
mod columns;
mod compare;
mod detail;
mod facets;
mod fields;
mod listings;
mod optical;
mod panels;
mod pleading;
mod recovery;
mod scales;
mod spacing;
mod stacked;
mod survey;
mod testimony;
mod timetable;
mod titles;
mod totals;
use super::blocks::{Draft, cell_text, compose_cell, figure_text, flow_with_bookmarks};
use super::finder::Sheet;
use super::geom::union_all;
use super::guide::finer;
use super::lattice::grids;
use super::regions::{Node, segment};
use super::tables::refine::{split_columns, split_rows};
use super::tables::{TableNode, from_grid};
use super::text::{
    Ctx, DocStats, ends_with_break_hyphen, keep_hyphen, non_space_chars, sentence_end, solid,
    terminal,
};
use super::*;
use std::collections::{BTreeMap, HashMap, HashSet};

const HEADING: f32 = 0.45;
const RULED: f32 = 0.1;
const UNRULED: f32 = 0.3;
const WIDER: f32 = 1.03;
const COVERED: f32 = 0.9;

fn element(page: u32, role: Role, bbox: Rect) -> Element {
    Element {
        source_figure: None,
        image_asset: None,
        display: false,
        id: String::new(),
        page,
        role,
        level: None,
        text: String::new(),
        bbox,
        order: 0,
        font_size: 0.0,
        bold: false,
        spans: Vec::new(),
        cells: Vec::new(),
        rows: 0,
        cols: 0,
        continues: false,
        tight: false,
        stacked: false,
        origin: Origin::Native,
        evidence: Evidence::Layout,
        confidence: 1.0,
        words: Vec::new(),
    }
}

#[derive(Default)]
struct Tally {
    hyphens_removed: u32,
    hyphens_kept: u32,
}

fn from_draft(page: u32, draft: Draft, tally: &mut Tally) -> Element {
    tally.hyphens_removed += draft.hyphens_removed;
    tally.hyphens_kept += draft.hyphens_kept;
    let mut e = element(page, draft.role, draft.bbox);
    e.text = draft.text;
    e.spans = draft.spans;
    e.font_size = draft.size;
    e.bold = draft.bold;
    e.stacked = draft.stacked;
    e.words = draft.words;
    e
}

// A ruled caption can sit above a series of years, each spanning the
// same printed measure headings. Check the spans and the labels together
// before treating a row of four-digit numbers as part of the header.
fn repeated_year_groups(table: &Element, row: u32) -> bool {
    if !matches!(table.evidence, Evidence::Ruling) || table.cols < 5 || table.rows < row + 4 {
        return false;
    }
    let mut stub = false;
    let mut parents = Vec::new();
    let mut labels = Vec::new();
    for c in &table.cells {
        if c.row == row {
            if c.rowspan == 2 && c.colspan == 1 && c.text.contains(char::is_alphabetic) {
                stub |= c.col == 0;
                continue;
            }
            let s = c.text.trim();
            if c.rowspan != 1 || c.colspan < 2 || s.len() != 4 {
                return false;
            }
            let Ok(year @ 1800..=2199) = s.parse::<u16>() else {
                return false;
            };
            parents.push((c.col, c.colspan, year));
        } else if c.row == row + 1 {
            if c.rowspan != 1 || c.colspan != 1 || !c.text.contains(char::is_alphabetic) {
                return false;
            }
            labels.push((c.col, c.text.trim()));
        }
    }
    if !stub || parents.len() < 2 {
        return false;
    }
    parents.sort_unstable();
    labels.sort_unstable();
    let (first, width, y) = parents[0];
    let direction = y.cmp(&parents[1].2);
    if first == 0
        || direction.is_eq()
        || labels.len() != parents.len().saturating_mul(width as usize)
    {
        return false;
    }
    let fields = &labels[..width as usize];
    fields.iter().any(|v| v.1 != fields[0].1)
        && parents.windows(2).all(|pair| {
            let (x, w, a) = pair[0];
            let (z, u, b) = pair[1];
            w == u && x.checked_add(w) == Some(z) && a.cmp(&b) == direction
        })
        && labels.iter().enumerate().all(|(i, &(x, label))| {
            first.checked_add(i as u32) == Some(x) && label == fields[i % fields.len()].1
        })
}

/// Keep currency rows in the body. Column names may extend onto one or
/// two lines above a stable run of numeric rows, even in an unruled table.
fn settle_body_boundary(table: &mut Element, formula_header: bool) {
    #[derive(Clone, Copy, Default)]
    struct Band {
        filled: usize,
        words: usize,
        stub: bool,
        values: usize,
        amounts: usize,
        dashes: usize,
        numbers: usize,
        unsuitable: bool,
    }
    let head = table
        .cells
        .iter()
        .filter(|c| c.header)
        .map(|c| c.row as usize + 1)
        .max()
        .unwrap_or(0);
    const MAX_HEADER: usize = 6;
    if !(1..=MAX_HEADER).contains(&head) || table.cols < 3 || table.rows < 3 {
        return;
    }
    // Two possible continuation rows followed by two confirming records.
    let mut bands = [Band::default(); MAX_HEADER + 4];
    for cell in &table.cells {
        let Some(band) = bands.get_mut(cell.row as usize) else {
            continue;
        };
        if cell.header != ((cell.row as usize) < head) {
            return; // Preserve explicit row headers.
        }
        let s = cell.text.trim();
        if s.is_empty() {
            continue;
        }
        let letters = s.contains(char::is_alphabetic);
        let number = !letters && s.contains(|c: char| c.is_ascii_digit());
        band.filled += 1;
        band.words += usize::from(letters);
        band.unsuitable |=
            number || s.chars().count() > 60 || super::tables::missing_measurement(s);
        if cell.col == 0 {
            band.stub = letters;
        } else {
            band.values += 1;
            band.dashes += usize::from(matches!(s, "-" | "–" | "—" | "−"));
            band.numbers += usize::from(number);
            band.amounts += usize::from(number && s.contains(|c: char| "$€£¥₹%,.".contains(c)));
        }
    }
    let mut end = (1..head)
        .find(|&i| {
            let b = bands[i];
            let next = bands[i + 1];
            // A run of measurements interspersed with printed dashes
            // can be a record whose left label spans several rows.
            (b.stub && b.values >= 2 && 2 * b.amounts > b.values)
                || (b.amounts >= 2
                    && b.dashes > 0
                    && b.amounts + b.dashes + 1 >= b.values
                    && next.amounts >= 2
                    && next.values == b.values)
        })
        .unwrap_or(head);
    if end == head {
        // A corroborated key tier closes the header. It may still lose
        // a numeric record above, but must not absorb a text record below.
        if formula_header {
            return;
        }
        // A complete header followed by a text record and two amounts
        // also occurs in status reports. Require a sign of a broken label
        // or a group heading before absorbing any extra lines.
        if bands[head - 1].filled == table.cols as usize
            && !table
                .cells
                .iter()
                .any(|c| c.header && (c.colspan > 1 || c.text.trim_end().ends_with('-')))
        {
            return;
        }
        let periods = bands[head].numbers >= 2 && repeated_year_groups(table, head as u32);
        if periods {
            end += 2;
        } else {
            while end < head + 2 {
                let b = bands[end];
                if b.filled == 0 || b.unsuitable || 4 * b.words < 3 * b.filled {
                    break;
                }
                end += 1;
            }
        }
        if bands[end - 1].filled < 2
            || !bands[end..end + 2].iter().all(|b| {
                b.numbers >= 2
                    && (2 * b.numbers >= b.values || (periods && b.dashes + b.numbers == b.values))
            })
        {
            return;
        }
    }
    if end == head
        || table
            .cells
            .iter()
            .any(|c| c.row < end as u32 && c.rowspan > end as u32 - c.row)
    {
        return;
    }
    for c in &mut table.cells {
        c.header = c.row < end as u32;
    }
}

// In a vertical form every line has its own label. Promoting the first
// line to a column heading turns a real value into the title of the rest.
// Only handle a complete native label/value pair at the end of each row.
// The optional sparse leading column can carry an independent caption.
fn form_labels(ctx: &Ctx, table: &mut Element) {
    if table.evidence != Evidence::Layout
        || !(2..=3).contains(&table.cols)
        || table.rows < 3
        || u64::from(table.rows) * u64::from(table.cols) != table.cells.len() as u64
    {
        return;
    }
    let width = table.cols as usize;
    let field = width - 2;
    let mut labels = HashSet::new();
    let mut sparse = width == 2;
    for (i, row) in table.cells.chunks_exact(width).enumerate() {
        if row.iter().enumerate().any(|(j, c)| {
            c.row as usize != i
                || c.col as usize != j
                || c.rowspan != 1
                || c.colspan != 1
                || c.header != row[0].header
                || c.legend_col.is_some()
                || c.words.iter().any(|&id| {
                    let w = ctx.word(id);
                    w.origin != Origin::Native || w.hidden || w.rotated || w.reread
                })
        }) {
            return;
        }
        let label = row[field].text.trim();
        let value = row[field + 1].text.trim();
        if !label.ends_with([':', '：'])
            || !label.contains(char::is_alphabetic)
            || value.is_empty()
            || row[field].words.is_empty()
            || row[field + 1].words.is_empty()
            || !labels.insert(label)
        {
            return;
        }
        if field > 0 {
            let caption = row[0].text.trim();
            if caption.contains(char::is_numeric) || caption.ends_with([':', '：']) {
                return;
            }
            sparse |= caption.is_empty();
        }
    }
    if sparse {
        for c in &mut table.cells {
            c.header = c.col as usize == field;
        }
    }
}

// Check the same exclusions when comparing a proposed table with a grid
// and when claiming its words in the final layout.
fn eligible_field(field: &super::finder::Field, tables: &[Rect], figures: &[Rect]) -> bool {
    field.likely >= 0.5
        && !tables
            .iter()
            .any(|t| t.intersection_area(&field.bbox) > 0.5 * t.area().min(field.bbox.area()))
        && !figures
            .iter()
            .any(|f| f.intersection_area(&field.bbox) > 0.6 * field.bbox.area())
}

// Some fields extend beyond a drawn header. Compare against the entire
// measured body, and require a unique claim for every word within its bounds.
fn complete_records(ctx: &Ctx, table: &TableNode, available: &[bool]) -> bool {
    if !table.numeric(ctx) {
        return false;
    }
    let mut free = available.to_vec();
    for id in table.words() {
        if !std::mem::take(&mut free[id as usize]) {
            return false;
        }
    }
    !free.iter().zip(&ctx.page.words).any(|(&free, w)| {
        (free || (w.rotated && ctx.page.readable(w, false))) && table.bbox.contains_center(&w.bbox)
    })
}

fn from_table(ctx: &Ctx, page: u32, mut table: TableNode, tally: &mut Tally) -> Element {
    super::tables::annotated::restore(ctx, &mut table);
    super::tables::rates::reunite(ctx, &mut table);
    super::tables::refine::numbered_pairs(ctx, &mut table);
    super::tables::painted_rows::realign(ctx, &mut table);
    super::tables::bounds::align(ctx, &mut table);
    super::tables::hanging::reunite(ctx, &mut table);
    super::tables::row_bands::align(ctx, &mut table);
    let formula_header = super::tables::keys::restore(ctx, &mut table);
    let mut e = element(page, Role::Table, table.bbox);
    e.rows = table.rows;
    e.cols = table.cols;
    e.confidence = table.confidence;
    e.evidence = if table.modelled {
        Evidence::Model
    } else if table.ruled {
        Evidence::Ruling
    } else {
        Evidence::Layout
    };
    e.font_size = ctx.stats.body;
    let mut cells = table.cells.into_iter().peekable();
    while let Some(mut cell) = cells.next() {
        // Eligibility for a numeric join depends on the original pair.
        let source_pair: Option<[u32; 2]> = cell.words.as_slice().try_into().ok();
        // Rotated header text reads in the order it was written.
        let rotated = !cell.words.is_empty() && cell.words.iter().all(|id| ctx.word(*id).rotated);
        let mut composed = if rotated {
            cell.words.sort_unstable();
            super::text::Composed {
                text: cell
                    .words
                    .iter()
                    .map(|id| ctx.word(*id).text.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
                ..Default::default()
            }
        } else {
            // A leading key with a neighboring description can have a
            // detached raised note. Avoid folding two amount columns.
            let row_key = cell.col == 0
                && cell.colspan == 1
                && cell.rowspan == 1
                && cell.words.len() == 2
                && cells.peek().is_some_and(|next| {
                    next.row == cell.row
                        && next.col == 1
                        && next.rowspan == 1
                        && next
                            .words
                            .iter()
                            .filter(|&&id| {
                                let w = ctx.word(id);
                                w.origin == super::Origin::Native
                                    && !w.hidden
                                    && w.excluded.is_none()
                                    && w.text.chars().filter(|c| c.is_alphabetic()).take(2).count()
                                        == 2
                            })
                            .take(3)
                            .count()
                            == 3
                });
            compose_cell(ctx, &mut cell.words, row_key)
        };
        // Only a plain, single amount cell can lose its inserted space.
        // Keep the exact word list and decline any span or ordering ambiguity.
        if !cell.header
            && cell.col > 0
            && cell.rowspan == 1
            && cell.colspan == 1
            && composed.spans.is_empty()
            && let Some([a, b]) = source_pair.as_ref()
            && super::text::split_group(ctx.page, *a, *b)
        {
            let left = &ctx.word(*a).text;
            let right = &ctx.word(*b).text;
            if composed.text == format!("{left} {right}") {
                composed.text.remove(left.len());
            }
        }
        tally.hyphens_removed += composed.hyphens_removed;
        tally.hyphens_kept += composed.hyphens_kept;
        e.cells.push(Cell {
            legend_col: None,
            row: cell.row,
            col: cell.col,
            rowspan: cell.rowspan,
            colspan: cell.colspan,
            header: cell.header,
            text: composed.text,
            bbox: cell.rect,
            words: cell.words,
            spans: composed.spans,
        });
    }
    if !table.modelled {
        settle_body_boundary(&mut e, formula_header);
    }
    // Classify headers on the original grid. Separating a section label
    // from its first record can remove support for a multi-row heading.
    super::tables::printed_groups::restore(ctx, &mut e);
    if table.ruled && !table.modelled {
        super::tables::narrow::restore(ctx, &mut e);
    }
    if !table.modelled {
        super::tables::paired_rows::separate(ctx, &mut e);
        form_labels(ctx, &mut e);
        super::tables::notes::restore(ctx, &mut e);
        if !formula_header {
            timetable::restore(&mut e);
        }
    }
    for cell in &e.cells {
        e.words.extend(cell.words.iter().copied());
    }
    e.text = super::overprint::table_text(&e.cells);
    e
}

/// Merge rectangles that overlap or touch into regions.
fn merge_rects(rects: &[Rect], slack: f32) -> Vec<Rect> {
    merge_around(rects, slack, &[])
}

/// Keep a banner and a side panel separate when their enclosing box
/// would take several lines in the unpainted corner. The eligibility
/// mask has already removed covered text and words owned by other blocks.
fn prose_bands(ctx: &Ctx, available: &[bool], shapes: &[Rect]) -> Vec<Rect> {
    let page = ctx.page;
    let em = ctx.stats.body;
    if !(2..=64).contains(&shapes.len())
        || !(18..=4096).contains(&page.words.len())
        || em <= 0.0
        || !shapes.iter().any(|r| r.w > 0.5 * page.width)
        || !shapes.iter().any(|r| r.h > 0.25 * page.height)
    {
        return Vec::new();
    }
    let mut rows = Vec::new();
    let mut start = 0;
    for line in page.words.chunk_by(|a, b| a.line == b.line) {
        let base = start;
        start += line.len();
        let mut count = 0;
        let span = union_all(line.iter().enumerate().filter_map(|(i, word)| {
            if !available[base + i]
                || word.hidden
                || word.rotated
                || word.excluded.is_some()
                || word.size < 0.75 * em
                || word.size > 1.35 * em
                || !word.text.chars().any(char::is_alphabetic)
            {
                return None;
            }
            count += 1;
            Some(word.bbox)
        }));
        if count >= 6 && span.w >= 14. * em && span.h < 1.8 * em {
            rows.push(span);
        }
    }
    rows.windows(3)
        .filter(|lines| {
            lines.windows(2).all(|p| {
                (p[0].x - p[1].x).abs() <= 2. * em
                    && (0.65 * em..=2.2 * em).contains(&(p[1].cy() - p[0].cy()))
            })
        })
        .map(|lines| union_all(lines.iter().copied()))
        .collect()
}

fn merge_around(rects: &[Rect], slack: f32, protected: &[Rect]) -> Vec<Rect> {
    let mut regions: Vec<Rect> = Vec::new();
    for rect in rects
        .iter()
        .filter(|r| r.finite() && r.w > 0.0 && r.h > 0.0)
    {
        let mut merged = *rect;
        loop {
            let grown = merged.grow(slack);
            match regions.iter().position(|r| {
                if grown.overlap_x(r) <= 0.0 || grown.overlap_y(r) <= 0.0 {
                    return false;
                }
                if protected.is_empty() {
                    return true;
                }
                let bounds = merged.union(r);
                !protected.iter().any(|band| {
                    bounds.intersection_area(band) >= 0.95 * band.area()
                        && merged.intersection_area(band) == 0.0
                        && r.intersection_area(band) == 0.0
                })
            }) {
                Some(index) => merged = merged.union(&regions.swap_remove(index)),
                None => break,
            }
        }
        regions.push(merged);
    }
    regions
}

struct PageResult {
    elements: Vec<Element>,
    /// Flow identity per element; elements of one column share a flow.
    flows: Vec<u32>,
    /// Only a complete sheet of independently framed slides qualifies.
    framed: bool,
    route: Route,
}

/// Keep inset images beside their recognized text and illustrations by
/// their captions. Preserve the word slots, image bounds and text flows.
fn order_pictures(
    elements: &mut Vec<Element>,
    flows: &mut Vec<u32>,
    groups: &[(Rect, Rect)],
    backgrounds: &[Rect],
    ctx: &Ctx,
) {
    // A full sheet is the page background. A small stamp, on the other
    // hand, belongs by the reading it generated. Only attach an image to
    // an OCR paragraph wholly inside it, starting in its upper half.
    let small = |b: &Rect| b.area() < 0.1 * ctx.page.width * ctx.page.height;
    let insets = backgrounds.len() <= 64 && backgrounds.iter().any(small);
    if groups.is_empty() && !insets {
        return;
    }
    let mut order: Vec<_> = (0..elements.len()).map(|i| (i, 0i8, 0usize)).collect();
    if insets {
        for (i, b) in backgrounds.iter().enumerate().filter(|(_, b)| small(b)) {
            if let Some(at) = elements.iter().position(|e| {
                e.origin == Origin::Ocr
                    && e.role == Role::Paragraph
                    && e.bbox.area() > 0.
                    && e.bbox.cy() < b.cy()
                    && b.intersection_area(&e.bbox) >= 0.95 * e.bbox.area()
                    && !e.words.is_empty()
                    && e.words.iter().all(|&id| {
                        let word = ctx.word(id);
                        word.origin == Origin::Ocr && b.contains_center(&word.bbox)
                    })
            }) {
                order[i] = (at, -1, 0);
            }
        }
    }
    for &(group, label) in groups {
        let Some(caption) = elements
            .iter()
            .position(|e| e.role == Role::Caption && e.bbox.contains_center(&label))
        else {
            continue;
        };
        let mut panels: Vec<_> = elements
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                e.role == Role::Picture
                    && group.contains_center(&e.bbox)
                    && ctx
                        .page
                        .raster_regions
                        .iter()
                        .any(|r| r.bbox.intersection_area(&e.bbox) >= 0.9 * e.bbox.area())
            })
            .collect();
        panels.sort_by(|a, b| a.1.bbox.y.total_cmp(&b.1.bbox.y));
        let mut cursor = 0;
        while cursor < panels.len() {
            let bottom = panels[cursor].1.bbox.bottom();
            let count = panels[cursor..]
                .iter()
                .take_while(|(_, p)| p.bbox.y < bottom)
                .count()
                .max(1);
            panels[cursor..cursor + count].sort_by(|a, b| a.1.bbox.x.total_cmp(&b.1.bbox.x));
            cursor += count;
        }
        let side = if group.cy() < label.cy() { -1 } else { 1 };
        let mut rank = 0;
        for (index, panel) in panels {
            order[index] = (caption, side, rank);
            rank += 1;
            let rect = panel.bbox;
            let mut labels: Vec<_> = elements
                .iter()
                .enumerate()
                .filter(|(_, e)| {
                    if e.role != Role::Paragraph || e.origin != Origin::Native {
                        return false;
                    }
                    let b = e.bbox;
                    // A panel label printed between rows of screenshots.
                    let below = b.y - rect.bottom();
                    if group.contains_center(&b)
                        && (0.0..=2.0 * ctx.stats.body).contains(&below)
                        && rect.overlap_x(&b) >= 0.9 * b.w
                    {
                        return true;
                    }
                    // A printed leader joins an outside callout to its image.
                    ctx.page.rules.iter().any(|r| {
                        let y = r.cy();
                        r.h <= 1.5
                            && (rect.y..=rect.bottom()).contains(&y)
                            && (b.y..=b.bottom()).contains(&y)
                            && ((r.x < rect.x
                                && r.right() >= rect.x
                                && (b.right() - r.x).abs() <= ctx.stats.body)
                                || (r.right() > rect.right()
                                    && r.x <= rect.right()
                                    && (b.x - r.right()).abs() <= ctx.stats.body))
                    })
                })
                .collect();
            labels.sort_by(|a, b| a.1.bbox.y.total_cmp(&b.1.bbox.y));
            for (index, _) in labels {
                order[index] = (caption, side, rank);
                rank += 1;
            }
        }
    }
    let mut ordered: Vec<_> = order
        .into_iter()
        .zip(elements.drain(..).zip(flows.drain(..)))
        .collect();
    ordered.sort_by_key(|(key, _)| *key);
    for (_, (element, flow)) in ordered {
        elements.push(element);
        flows.push(flow);
    }
}

fn plain(ctx: &Ctx, ids: &[u32]) -> String {
    let words: Vec<&str> = ids.iter().map(|id| ctx.word(*id).text.as_str()).collect();
    words.join(" ")
}

fn captions(page: &PageInput, available: &[bool]) -> Vec<(Rect, bool)> {
    let mut captions: Vec<(Rect, bool)> = Vec::new();
    for (index, word) in page.words.iter().enumerate() {
        let label = word.text.trim_end_matches(['.', ':']).to_lowercase();
        let figure = matches!(label.as_str(), "figure" | "fig" | "abbildung" | "abb");
        let table = matches!(label.as_str(), "table" | "tabelle" | "tab");
        if !(figure || table) || !available[index] {
            continue;
        }
        let numbered = page
            .words
            .get(index + 1)
            .is_some_and(|next| next.text.chars().next().is_some_and(|c| c.is_ascii_digit()));
        let starts_line = !page.words.iter().any(|other| {
            other.bbox.overlap_y(&word.bbox) > 0.5 * word.bbox.h
                && other.bbox.right() <= word.bbox.x
                && word.bbox.x - other.bbox.right() < 2.0 * word.size
        });
        if numbered && starts_line {
            captions.push((word.bbox, figure));
        }
    }
    captions
}

fn in_flow(page: &PageInput) -> impl Fn(&Word) -> bool + '_ {
    let layer = page.has_hidden_ocr_layer();
    let visible = Rect::new(0.0, 0.0, page.width, page.height).grow(2.0);
    move |w| {
        !w.rotated && page.readable(w, layer) && w.bbox.finite() && visible.contains_center(&w.bbox)
    }
}

pub struct Survey {
    pub page: u32,
    pub sheet: Sheet,
    pub first: Vec<[f32; super::finder::FIRST]>,
}

pub fn survey(
    input: &DocumentInput,
    mut likely: impl FnMut(&Survey) -> Option<Vec<f32>>,
    mut beside: impl FnMut(u32, super::finder::Side) -> bool,
    mut same: impl FnMut(u32, super::finder::Joint) -> bool,
    mut found: impl FnMut(&Survey, Vec<super::finder::Field>),
) {
    let directions: Vec<_> = input.pages.iter().map(turns::direction).collect();
    let reading: Vec<_> = input
        .pages
        .iter()
        .zip(&directions)
        .map(|(p, &d)| turns::reading(p, d))
        .collect();
    let stats = DocStats::measure(reading.iter().map(|p| p.as_ref()));
    let views: Vec<_> = reading.iter().map(|p| p.as_ref()).collect();
    for (at, page) in reading.iter().enumerate() {
        let view = optical::Flow::from(page);
        let ctx = view.context(&input.fonts, &stats);
        let mut available: Vec<bool> = ctx.page.words.iter().map(in_flow(ctx.page)).collect();
        for id in super::numbering::line_numbers(
            &ctx,
            &available,
            super::numbering::nearby(&views, at, 2),
        ) {
            available[id as usize] = false;
        }
        let captions = captions(ctx.page, &available);
        let grids = grids(ctx.page, &captions);
        let sheet = Sheet::cut(&ctx, &available);
        let first = sheet.first(ctx.page, &grids, &captions);
        let survey = Survey {
            page: page.number,
            sheet,
            first,
        };
        if let Some(likely) = likely(&survey) {
            let fields = survey.sheet.fields(
                ctx.page,
                &grids,
                &likely,
                |side| beside(page.number, side),
                |joint| same(page.number, joint),
            );
            found(&survey, fields);
        }
    }
}

pub fn plans(
    input: &DocumentInput,
    boxes: &[(u32, Rect)],
    mut ditch: impl FnMut(usize, f32, f32, &super::tables::open::Ditch) -> Option<bool>,
    mut found: impl FnMut(
        usize,
        &super::tables::open::Plan,
        &[super::tables::open::Seam],
        &[super::tables::open::Crown],
    ),
) {
    let directions: Vec<_> = input.pages.iter().map(turns::direction).collect();
    let reading: Vec<_> = input
        .pages
        .iter()
        .zip(&directions)
        .map(|(p, &d)| turns::reading(p, d))
        .collect();
    let stats = DocStats::measure(reading.iter().map(|p| p.as_ref()));
    // Detection often asks about several boxes on the same scan.
    // Retain one fit while preserving callback and box order.
    let mut active = None;
    let mut current = None;
    for (at, (number, bbox)) in boxes.iter().enumerate() {
        if current != Some(*number) {
            let Some(page) = reading.iter().find(|p| p.number == *number) else {
                continue;
            };
            active = Some(optical::Flow::from(page));
            current = Some(*number);
        }
        let Some(view) = &active else {
            continue;
        };
        let ctx = view.context(&input.fonts, &stats);
        let flowing = in_flow(ctx.page);
        let inside: Vec<bool> = ctx
            .page
            .words
            .iter()
            .map(|word| flowing(word) && bbox.contains_center(&word.bbox))
            .collect();
        let sheet = Sheet::cut(&ctx, &inside);
        let all: Vec<usize> = (0..sheet.pieces.len()).collect();
        let real = |from: f32, to: f32, traits: &super::tables::open::Ditch| {
            ditch(at, from, to, traits).unwrap_or_else(|| super::judge::ditch(traits) > 0.5)
        };
        if let Some(plan) = super::tables::open::Plan::cut(&ctx, &sheet, &all, *bbox, real) {
            found(at, &plan, &plan.seams(&ctx), &plan.crowns(&ctx));
        }
    }
}

// A centered field value can happen to agree with the expected number.
// Look at the last physical line above it, including words outside the
// margin. A short aligned field label takes priority over the sequence.
fn field_above(page: &PageInput, slot: u32, word: &Word) -> bool {
    let visible = in_flow(page);
    let above = || {
        page.words.iter().enumerate().filter_map(|(i, w)| {
            (i != slot as usize && visible(w) && w.bbox.bottom() < word.bbox.y).then_some(w)
        })
    };
    let Some(last) = above().max_by(|a, b| a.bbox.bottom().total_cmp(&b.bbox.bottom())) else {
        return false;
    };
    let mut line = above()
        .filter(|w| (w.bbox.cy() - last.bbox.cy()).abs() <= 0.55 * w.bbox.h.max(last.bbox.h))
        .take(9)
        .collect::<Vec<_>>();
    if line.len() > 8 {
        return false;
    }
    let bounds = union_all(line.iter().map(|w| w.bbox));
    let close = |x: f32| (x - word.bbox.cx()).abs() <= 2. * word.size;
    if !close(bounds.cx()) && !close(bounds.x) && !close(bounds.right()) {
        return false;
    }
    if line.iter().any(|w| w.text.len() > 640) {
        return true;
    }
    line.sort_unstable_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
    let label = line
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    field_label(label.trim()) || label.contains(['$', '€', '£', '¥', '₹'])
}

// A centred folio can be only one normal line below the body. If flow
// reconstruction absorbed it, the later margin-row pass cannot see it.
// Require an isolated, native, bottommost counter on three consecutive
// sheets, in the same face and position and advancing with physical order.
fn bottom_counter(page: &PageInput, floor: f32) -> Option<(u32, i64, &Word)> {
    if page.regions.is_some() || page.unopened {
        return None;
    }
    let (slot, word) = page
        .words
        .iter()
        .enumerate()
        .filter(|(_, w)| {
            w.bbox.y > floor * page.height
                && w.origin == Origin::Native
                && !w.hidden
                && w.excluded.is_none()
                && !w.rotated
                && w.quarter_turns == 0
                && w.bbox.finite()
                && w.bbox.w > 0.
                && w.bbox.h > 0.
                && w.bbox.bottom() <= page.height
                && w.size.is_finite()
                && w.size > 0.
                && w.size <= 0.03 * page.height
                && (w.bbox.cx() - 0.5 * page.width).abs() <= 0.5 * w.size
                && !w.text.is_empty()
                && w.text.bytes().all(|b| b.is_ascii_digit())
        })
        .max_by(|a, b| a.1.bbox.bottom().total_cmp(&b.1.bbox.bottom()))?;
    let visible = in_flow(page);
    let r = word.bbox;
    if !visible(word)
        || page
            .words
            .iter()
            .enumerate()
            .any(|(i, w)| i != slot && visible(w) && w.bbox.bottom() >= r.y)
    {
        return None;
    }
    let (false, value) = numeral(&word.text)? else {
        return None;
    };
    Some((slot as u32, value, word))
}

fn flanked_counters(pages: &[&PageInput]) -> Vec<Option<u32>> {
    let mut counters = vec![None; pages.len()];
    if pages.len() < 3 {
        return counters;
    }
    let observed = pages
        .iter()
        .map(|p| bottom_counter(p, 0.89))
        .collect::<Vec<_>>();
    for (i, group) in observed.windows(3).enumerate() {
        let [
            Some((_, previous, left)),
            Some((slot, n, word)),
            Some((_, next, right)),
        ] = group
        else {
            continue;
        };
        if previous + 1 == *n
            && n + 1 == *next
            && !field_above(pages[i + 1], *slot, word)
            && [i, i + 1]
                .into_iter()
                .all(|j| pages[j].number.checked_add(1) == Some(pages[j + 1].number))
            && [left, right].into_iter().all(|other| {
                word.font == other.font
                    && (word.size - other.size).abs() <= 0.5
                    && (word.bbox.cx() - other.bbox.cx()).abs() < 0.25 * word.size
                    && (word.bbox.bottom() - other.bbox.bottom()).abs() < 0.25 * word.size
            })
        {
            counters[i + 1] = Some(*slot);
        }
    }
    counters
}

// Short runs of appendix leaves may move the printed number vertically.
// Only promote already separate, isolated paragraphs. Require two adjacent
// established folios on each side and one continuous physical sequence.
// A recovered number can never supply evidence for another recovery.
fn shifted_folios(pages: &[&PageInput], elements: &mut [Element], supported: &HashSet<usize>) {
    if pages.len() < 5 {
        return;
    }
    struct Counter<'a> {
        index: usize,
        page: u32,
        value: i64,
        word: &'a Word,
        height: f32,
        confirmed: bool,
    }
    let mut at = 0;
    let ends: Vec<_> = pages
        .iter()
        .map(|&page| {
            let start = at;
            while at < elements.len() && elements[at].page == page.number {
                at += 1;
            }
            let index = start
                + elements[start..at]
                    .iter()
                    .rposition(|e| e.role != Role::Hidden)?;
            let e = &elements[index];
            if !matches!(e.role, Role::PageNumber | Role::Paragraph)
                || e.words.len() != 1
                || e.stacked
                || e.text.len() > 5
                || !e.text.bytes().all(|c| c.is_ascii_digit())
                || e.bbox.y <= 0.86 * page.height
                || !e.spans.is_empty()
                || e.origin != Origin::Native
            {
                return None;
            }
            let (slot, value, word) = bottom_counter(page, 0.86)?;
            if slot != e.words[0] || e.text != word.text || !word.marks.is_empty() {
                return None;
            }
            let confirmed = e.role == Role::PageNumber;
            // A detached suffix cannot establish a second page's folio.
            if (confirmed && !supported.contains(&index))
                || (!confirmed && field_above(page, slot, word))
            {
                return None;
            }
            if !confirmed {
                let visible = in_flow(page);
                if page.words.iter().enumerate().any(|(i, w)| {
                    i != slot as usize
                        && visible(w)
                        && w.bbox.bottom() > word.bbox.y - 2. * word.size
                }) {
                    return None;
                }
            }
            Some(Counter {
                index,
                height: word.bbox.cy() / page.height,
                page: page.number,
                value,
                word,
                confirmed,
            })
        })
        .collect();
    for width in 5..=7 {
        for group in ends.windows(width) {
            let Some(first) = &group[0] else { continue };
            // A section boundary can move the margin. Require a matching pair
            // within each established section, not across sections. A run of
            // two or three displaced leaves must itself include a stable pair.
            let pair = |two: &[Option<Counter>]| matches!(two,[Some(a),Some(b)] if (a.height-b.height).abs() <= 0.012);
            if !pair(&group[..2])
                || !pair(&group[width - 2..])
                || (width > 5 && !group[2..width - 2].windows(2).any(pair))
            {
                continue;
            }
            if group.iter().enumerate().all(|(i, item)| {
                item.as_ref().is_some_and(|c| {
                    c.confirmed == (i < 2 || i >= width - 2)
                        && first.page.checked_add(i as u32) == Some(c.page)
                        && first.value + i as i64 == c.value
                        && first.word.font == c.word.font
                        && (first.word.size - c.word.size).abs() <= 0.5
                        && (first.word.bbox.cx() - c.word.bbox.cx()).abs() < 0.25 * c.word.size
                })
            }) {
                for c in group[2..width - 2].iter().flatten() {
                    elements[c.index].role = Role::PageNumber;
                }
            }
        }
    }
}

// Only split an exact, unstyled suffix from prose. Keep its original slot,
// and leave independent margin rows, index entries, tables and figures alone.
fn detach_counter(ctx: &Ctx, draft: &mut Draft, slot: u32) -> Option<Element> {
    if draft.role != Role::Paragraph
        || draft.complete_entry
        || draft.stacked
        || draft.words.len() < 2
        || draft.words.last() != Some(&slot)
    {
        return None;
    }
    let word = ctx.word(slot);
    let prefix = draft.text.strip_suffix(&word.text)?.strip_suffix(' ')?;
    if prefix.is_empty() || draft.spans.iter().any(|s| s.end as usize > prefix.len()) {
        return None;
    }
    draft.text.truncate(prefix.len());
    draft.words.pop();
    draft.bbox = union_all(draft.words.iter().map(|i| ctx.word(*i).bbox));
    let mut e = element(ctx.page.number, Role::PageNumber, word.bbox);
    e.text = word.text.clone();
    e.words.push(slot);
    e.font_size = word.size;
    Some(e)
}

fn page_elements(
    ctx: &Ctx,
    nearby: &[&PageInput],
    counter: Option<u32>,
    tally: &mut Tally,
    suspect_encoding: bool,
    titles: Option<&super::bookmarks::Bookmarks<'_>>,
) -> PageResult {
    let page = ctx.page;
    let number = page.number;
    let page_area = (page.width * page.height).max(1.0);
    let total = page.words.len();
    // A page whose text is almost all invisible carries an OCR layer: that
    // text is the only reading there is, but it is not the author's.
    // Words read from the page image by local OCR are likewise not the author's.
    let ocr_read = page.words.iter().any(|w| w.origin == Origin::Ocr);
    let ocr_layer = page.has_hidden_ocr_layer();
    let titles = titles.filter(|_| !ocr_layer && !ocr_read && page.regions.is_none());
    // Text placed outside the page box is in the file but not on the page.
    let visible = Rect::new(0.0, 0.0, page.width, page.height).grow(2.0);
    let in_flow = in_flow(page);
    let mut available: Vec<bool> = page.words.iter().map(&in_flow).collect();
    let mut taken = vec![false; total];
    let numbering = super::numbering::line_numbers(ctx, &available, nearby);
    for &id in &numbering {
        available[id as usize] = false;
        taken[id as usize] = true;
    }
    let mut atoms: Vec<Node> = Vec::new();
    let mut uncertain_tables: Vec<Rect> = Vec::new();

    // 1. Pictures: raster images first, since they bound what a grid can be.
    let mut figures: Vec<Rect> = Vec::new();
    let mut backgrounds: Vec<Rect> = Vec::new();
    let images: Vec<Rect> = page
        .images
        .iter()
        .filter(|r| r.finite() && r.w >= 14.0 && r.h >= 14.0)
        .copied()
        .collect();
    // Numbered native captions identify authored illustrations even when OCR
    // has read the pixels as text. Several panels may share one caption.
    let recognized: Vec<_> = page
        .raster_regions
        .iter()
        .filter(|r| r.status == RasterStatus::Recognized && r.bbox.area() < 0.6 * page_area)
        .map(|r| r.bbox)
        .collect();
    let mut captioned_images = Vec::new();
    let mut captioned_groups = Vec::new();
    if !recognized.is_empty() {
        let native: Vec<_> = (0..total as u32)
            .filter(|&i| {
                let w = ctx.word(i);
                available[i as usize] && w.origin == Origin::Native && !w.hidden
            })
            .collect();
        let native_lines = super::text::lines_from(ctx, &native);
        let captions: Vec<_> = native_lines
            .iter()
            .filter(|line| {
                let text = line.text(ctx);
                let label = text
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_end_matches('.')
                    .to_ascii_lowercase();
                matches!(label.as_str(), "figure" | "fig") && super::text::caption_like(&text)
            })
            .collect();
        for group in merge_rects(&recognized, 4.0 * ctx.stats.body) {
            if let Some(caption) = captions
                .iter()
                .filter_map(|line| {
                    let gap = (group.y - line.bbox.bottom()).max(line.bbox.y - group.bottom());
                    let (top, bottom) = if line.bbox.cy() < group.cy() {
                        (line.bbox.bottom(), group.y)
                    } else {
                        (group.bottom(), line.bbox.y)
                    };
                    (line.bbox.overlap_x(&group) > 0.0
                        && (-2.0..=6.0 * ctx.stats.body).contains(&gap)
                        && !native_lines.iter().any(|other| {
                            other.bbox.cy() > top
                                && other.bbox.cy() < bottom
                                && other.bbox.overlap_x(&group) > 0.0
                        }))
                    .then_some((gap, line.bbox))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
            {
                captioned_groups.push((group, caption.1));
                captioned_images.extend(
                    recognized
                        .iter()
                        .copied()
                        .filter(|r| group.contains_center(r)),
                );
            }
        }
    }
    for region in merge_rects(&images, 1.0) {
        if region.area() < 0.0015 * page_area {
            continue;
        }
        if region.area() >= 0.6 * page_area
            || (!captioned_images.iter().any(|r| region.contains_center(r))
                && page.raster_regions.iter().any(|r| {
                    r.status == RasterStatus::Recognized && region.contains_center(&r.bbox)
                }))
        {
            backgrounds.push(region);
        } else {
            figures.push(region);
        }
    }

    // Small clustered type can label a diagram. A sheet of fine print can
    // also be half the document's usual font size, so retain large regions
    // in the normal reading flow.
    let micro: Vec<Rect> = (0..total)
        .filter(|i| available[*i] && page.words[*i].size <= 0.55 * ctx.stats.body)
        .map(|i| page.words[i].bbox)
        .collect();
    let mut micro_regions: Vec<Rect> = Vec::new();
    for region in merge_rects(&micro, 1.2 * ctx.stats.body) {
        let count = micro.iter().filter(|m| region.contains_center(m)).count();
        if count >= 10 && region.area() >= 0.005 * page_area && region.area() < 0.6 * page_area {
            micro_regions.push(region);
        }
    }
    for region in &micro_regions {
        match figures
            .iter()
            .position(|f| f.intersection_area(region) > 0.3 * region.area().min(f.area()))
        {
            Some(index) => figures[index] = figures[index].union(region),
            None => figures.push(*region),
        }
    }

    let captions = captions(page, &available);
    let figure_caption = |bbox: &Rect| -> Option<bool> {
        captions
            .iter()
            .filter(|(anchor, _)| {
                anchor.x < bbox.right() && anchor.right() > bbox.x - ctx.stats.body
            })
            .filter_map(|(anchor, figure)| {
                let below = anchor.y - bbox.bottom();
                let above = bbox.y - anchor.bottom();
                let distance = if below >= -2.0 { below } else { above };
                (0.0 - 2.0..=6.0 * ctx.stats.body)
                    .contains(&distance)
                    .then_some((distance, *figure))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, figure)| figure)
    };

    // 2. Tables whose grid was drawn.
    let mut table_boxes: Vec<Rect> = Vec::new();
    let mut grids = grids(page, &captions);
    if let Some(regions) = &page.regions {
        // Decide before joining grids, measuring records or fitting ruled
        // tables. Independent table assignments keep their existing priority.
        grids.retain(|g| {
            if g.rows_only || g.rows < 4 || g.cols < 4 {
                return true;
            }
            let area = g.bbox.area();
            !regions.iter().any(|r| {
                r.kind == RegionKind::Picture
                    && r.bbox.area() < 0.6 * page_area
                    && r.bbox.area() >= 0.0015 * page_area
                    && r.bbox.intersection_area(&g.bbox) >= 0.95 * area
            }) || regions.iter().any(|r| {
                (r.spelled() || r.tabular())
                    && r.bbox.intersection_area(&g.bbox) > 0.5 * area.min(r.bbox.area())
            }) || figure_caption(&g.bbox) == Some(false)
                || !scales::plot(page, g, &available)
        });
    }
    let learned = page.regions.is_none() && !ocr_layer && !ocr_read;
    let sheet = learned.then(|| Sheet::cut(ctx, &available));
    let (likely, fields) = sheet
        .as_ref()
        .map(|sheet| sheet.judged(page, &grids, &captions))
        .unwrap_or_default();
    let mut expected = vec![1.0f32; total];
    if let Some(sheet) = &sheet {
        for (piece, likely) in sheet.pieces.iter().zip(&likely) {
            for &id in &piece.words {
                expected[id as usize] = *likely;
            }
        }
    }
    let mut owner = vec![None; total];
    if let Some(sheet) = &sheet {
        for (index, field) in fields.iter().enumerate() {
            for &id in field.pieces.iter().flat_map(|&at| &sheet.pieces[at].words) {
                owner[id as usize] = Some(index);
            }
        }
    }
    for region in page.regions.iter().flatten().filter(|r| r.spelled()) {
        if let Some(table) = super::tables::shaped::from_shape(ctx, region, &available) {
            for id in table.words() {
                available[id as usize] = false;
                taken[id as usize] = true;
            }
            table_boxes.push(table.bbox);
            atoms.push(Node::Table(table));
        }
    }
    // A price column may continue below the full grid. Resolve both
    // parts before independent text fields compete for the same labels.
    if let [grid] = grids.as_slice()
        && !ocr_layer
        && !ocr_read
        && table_boxes.is_empty()
        && figure_caption(&grid.bbox) != Some(true)
        && let Some(pair) = super::tables::settlement::read(ctx, grid, &available)
        && pair
            .iter()
            .all(|t| !figures.iter().any(|b| b.intersection_area(&t.bbox) > 0.))
    {
        // The two tables own parts of a single drawn grid. Keep the
        // original grid out of subsequent proposal passes even when its
        // blank lower span occupies most of the frame.
        table_boxes.push(grid.bbox);
        for table in pair {
            for id in table.words() {
                available[id as usize] = false;
                taken[id as usize] = true;
            }
            table_boxes.push(table.bbox);
            atoms.push(Node::Table(table));
        }
    }
    // An inferred field can run across two independent ruled tables
    // with a note between them. Neither grid owns the other's words.
    if learned && grids.len() <= 128 && fields.len() <= 64 {
        for field in &fields {
            let mut frames = grids.iter().filter(|g| {
                !g.rows_only
                    && !g.ambiguous
                    && g.rows >= 3
                    && g.cols >= 3
                    && g.bbox.intersection_area(&field.bbox) > 0.80 * g.bbox.area()
            });
            let (Some(mut a), Some(mut b), None) = (frames.next(), frames.next(), frames.next())
            else {
                continue;
            };
            if a.bbox.y > b.bbox.y {
                std::mem::swap(&mut a, &mut b);
            }
            let (u, v) = (a.bbox, b.bbox);
            let gap = v.y - u.bottom();
            if a.cols == b.cols
                || gap < 6.
                || gap > u.h.min(v.h) * 0.8
                || (u.x - v.x).abs() > 3.
                || (u.right() - v.right()).abs() > 3.
                || [u, v].iter().any(|r| {
                    figure_caption(r) == Some(true)
                        || figures
                            .iter()
                            .chain(&table_boxes)
                            .any(|f| r.intersection_area(f) > 0.)
                        || grids.iter().any(|g| {
                            !g.rows_only && g.bbox != *r && g.bbox.intersection_area(r) > 0.
                        })
                })
            {
                continue;
            }
            let between = Rect::from_edges(u.x, u.bottom(), u.right(), v.y);
            if !page.words.iter().zip(&available).any(|(w, &ok)| {
                ok && between.contains_center(&w.bbox)
                    && w.text.chars().filter(|c| c.is_alphabetic()).count() >= 3
            }) {
                continue;
            }
            let get = |g: &super::lattice::Grid| {
                let mut t = from_grid(ctx, g, &available)?;
                split_columns(ctx, &mut t);
                if finer(page, &t) {
                    split_rows(ctx, &mut t)
                }
                (t.filled() && complete_records(ctx, &t, &available)).then_some(t)
            };
            let (Some(top), Some(bottom)) = (get(a), get(b)) else {
                continue;
            };
            let ids = top.words().collect::<HashSet<_>>();
            if bottom.words().any(|id| ids.contains(&id)) {
                continue;
            }
            for t in [top, bottom] {
                for id in t.words() {
                    available[id as usize] = false;
                    taken[id as usize] = true;
                }
                table_boxes.push(t.bbox);
                atoms.push(Node::Table(t));
            }
        }
    }
    // A ruled header can govern many records without a single vertical
    // stroke below it. Claim the heading and records together, or neither.
    if table_boxes.is_empty()
        && let Some(table) = super::tables::strips::read(page, &grids, &available)
        && !figures
            .iter()
            .any(|b| b.intersection_area(&table.bbox) > 0.)
        && figure_caption(&table.bbox) != Some(true)
        && complete_records(ctx, &table, &available)
    {
        for id in table.words() {
            available[id as usize] = false;
            taken[id as usize] = true;
        }
        table_boxes.push(table.bbox);
        atoms.push(Node::Table(table));
    }
    let mut panel_labels = Vec::new();
    let proposed = table_boxes.len();
    for (index, grid) in grids.iter().enumerate() {
        // Resolve the preamble and record headings together, before
        // either the ruling reader or free-text segmentation claims them.
        if grids.len() == 1
            && !learned
            && proposed == 0
            && let Some(found) = super::tables::register::read(ctx, grid, &available)
            && figure_caption(&found.body.bbox) != Some(true)
            && !figures
                .iter()
                .any(|r| r.intersection_area(&found.body.bbox) > 0.)
        {
            for id in found
                .labels
                .iter()
                .flatten()
                .copied()
                .chain(found.body.words())
            {
                available[id as usize] = false;
                taken[id as usize] = true;
            }
            let bbox = found.body.bbox;
            panel_labels.extend(found.labels.into_iter().map(|v| (bbox, v)));
            // The grid is still occupied. Otherwise the later artwork
            // pass counts the letterhead frame and the logo a second time.
            table_boxes.push(grid.bbox);
            table_boxes.push(bbox);
            atoms.push(Node::Table(found.body));
            continue;
        }
        if table_boxes[..proposed]
            .iter()
            .any(|t| t.intersection_area(&grid.bbox) > 0.5 * grid.bbox.area())
        {
            continue;
        }
        let mut check_occupancy = false;
        let caption = figure_caption(&grid.bbox);
        if learned
            && caption != Some(true)
            && let Some(table) = std::iter::once(grid)
                .chain(grid.with_implied_edges.as_deref())
                .filter_map(|grid| super::tables::measured(ctx, grid, &available))
                .find(|table| {
                    // A single enclosing frame has no competing partition.
                    let rival = grids.iter().enumerate().any(|(j, g)| {
                        let b = table.bbox;
                        if j == index || g.bbox.intersection_area(&b) <= 0. {
                            return false;
                        }
                        let frame = g.bbox.grow(2.5);
                        !(g.rows == 1
                            && g.cols == 1
                            && frame.contains_point(b.x, b.y)
                            && frame.contains_point(b.right(), b.bottom()))
                    });
                    !rival
                        && !figures
                            .iter()
                            .chain(&table_boxes)
                            .any(|r| r.intersection_area(&table.bbox) > 0.)
                        && complete_records(ctx, table, &available)
                })
        {
            for id in table.words() {
                available[id as usize] = false;
                taken[id as usize] = true;
            }
            table_boxes.push(table.bbox);
            atoms.push(Node::Table(table));
            continue;
        }
        if let Some(sheet) = &sheet {
            let held: Vec<usize> = (0..total)
                .filter(|&i| available[i] && grid.bbox.contains_center(&page.words[i].bbox))
                .collect();
            let mean = held.iter().map(|&i| expected[i]).sum::<f32>() / held.len().max(1) as f32;
            // A form can have an entire column left blank for the reader.
            // For one band between rules with a numbered table caption, let
            // framed() verify the header gaps and repeated row alignment.
            let captioned_band = grid.rows_only && grid.rows == 1 && caption == Some(false);
            if !captioned_band && mean < if grid.rows_only { UNRULED } else { RULED } {
                // Multiline text in a drawn matrix can score as prose. Require
                // two physical axes and enough occupied rows before trusting it.
                if grid.rows_only
                    || grid.ambiguous
                    || grid.cols < 3
                    || grid.rows < 3
                    || grid.cells.len() < 12
                    || held.len() * 3 < 2 * grid.cells.len()
                {
                    continue;
                }
                check_occupancy = true;
            }
            let mut inside = vec![0usize; fields.len()];
            for field in held.iter().filter_map(|&i| owner[i]) {
                inside[field] += 1;
            }
            let (mut gathered, mut covered) = (0, 0);
            for (field, &inside) in fields.iter().zip(&inside) {
                if 2 * inside > held.len().min(field.words) {
                    gathered += field.words;
                    covered += inside;
                }
            }
            // Separate rules drawn below amounts in unrelated schedules
            // do not establish a tall table in just one numeric column.
            if grid.rows_only
                && grid.bbox.h > 2.5 * grid.bbox.w
                && fields
                    .iter()
                    .zip(&inside)
                    .filter(|(f, n)| {
                        **n >= 2
                            && f.bbox.w > 2.5 * grid.bbox.w
                            && f.bbox.h < 0.6 * grid.bbox.h
                            && f.bbox.overlap_x(&grid.bbox) > 0.65 * grid.bbox.w
                    })
                    .take(2)
                    .count()
                    == 2
            {
                continue;
            }
            if grid.rows_only && covered as f32 >= held.len() as f32 * COVERED {
                continue;
            }
            if gathered as f32 >= held.len() as f32 * WIDER {
                continue;
            }
            // Short horizontal rules can frame a strip through several
            // unrelated blocks. Check the aligned text before those rules
            // claim its words. A numbered caption supports the drawn grid.
            if grid.rows_only && caption.is_none() {
                let narrow = grid.bbox.h > 3.0 * grid.bbox.w
                    && grid.bbox.w < page.width / 3.0
                    && sheet.pieces.iter().any(|p| {
                        p.bbox.cy() >= grid.bbox.y
                            && p.bbox.cy() <= grid.bbox.bottom()
                            && p.bbox.overlap_x(&grid.bbox) > 0.0
                            && p.bbox.w > grid.bbox.w
                    });
                if narrow
                    || fields.iter().any(|f| {
                        f.words >= 6
                            && f.bbox.overlap_x(&grid.bbox) >= grid.bbox.w * 0.65
                            && f.bbox.w <= grid.bbox.w * 1.1
                            && f.bbox.intersection_area(&grid.bbox) > 0.5 * f.bbox.area()
                            && eligible_field(f, &table_boxes, &figures)
                            && f.pieces
                                .iter()
                                .flat_map(|&i| &sheet.pieces[i].words)
                                .all(|&id| available[id as usize])
                            && !super::tables::open::from_field(ctx, sheet, f).is_empty()
                    })
                {
                    continue;
                }
            }
        }
        if super::guide::disputed(page, &grid.bbox, &available) {
            continue;
        }
        let rivalled = super::guide::rivalled(page, &grid.bbox);
        if grid.rows_only && (rivalled || super::guide::crosses_tables(page, &grid.bbox)) {
            continue;
        }
        let pictured = page.regions.iter().flatten().any(|r| {
            r.kind == RegionKind::Picture
                && r.bbox.intersection_area(&grid.bbox) > 0.6 * grid.bbox.area()
        });
        // A grid the author captioned as a figure is a drawing of a table.
        if grid.bbox.area() < 0.25 * page_area && caption == Some(true) {
            match figures
                .iter()
                .position(|f| f.intersection_area(&grid.bbox) > 0.0)
            {
                Some(index) => figures[index] = figures[index].union(&grid.bbox),
                None => figures.push(grid.bbox),
            }
            continue;
        }
        if table_boxes
            .iter()
            .any(|t| t.intersection_area(&grid.bbox) > 0.5 * grid.bbox.area())
        {
            continue;
        }
        // Lines drawn over a picture annotate it; they are not a table.
        if figures
            .iter()
            .any(|f| f.intersection_area(&grid.bbox) > 0.6 * grid.bbox.area())
        {
            continue;
        }
        // Inside a drawn grid, rotated text is cell content (vertical headers).
        let usable: Vec<bool> = (0..total)
            .map(|i| {
                let w = &page.words[i];
                available[i]
                    || (w.rotated
                        && !taken[i]
                        && w.bbox.finite()
                        && visible.contains_center(&w.bbox)
                        && page.readable(w, ocr_layer))
            })
            .collect();
        if let Some(mut table) = from_grid(ctx, grid, &usable)
            .filter(|table| (!pictured || table.filled()) && !(rivalled && table.crowded(ctx)))
            .filter(|table| {
                !check_occupancy
                    || (table.filled()
                        && table
                            .cells
                            .iter()
                            .filter(|cell| !cell.words.is_empty())
                            .count()
                            * 3
                            >= table.cells.len() * 2)
            })
            .filter(|table| {
                !(learned
                    && table.crowded(ctx)
                    && fields.iter().any(|field| {
                        field.bbox.intersection_area(&grid.bbox) > 0.8 * grid.bbox.area()
                    }))
            })
        {
            split_columns(ctx, &mut table);
            if finer(page, &table) {
                split_rows(ctx, &mut table);
            }
            if let Some(mut body) = super::tables::paint::records(ctx, &table, &usable)
                && !grids
                    .iter()
                    .enumerate()
                    .any(|(other, g)| other != index && g.bbox.intersection_area(&body.bbox) > 0.0)
                && !figures
                    .iter()
                    .any(|f| f.intersection_area(&body.bbox) > 0.0)
            {
                super::tables::grouped::join(ctx, &mut table, &mut body, true);
            }
            for id in table.words() {
                available[id as usize] = false;
                taken[id as usize] = true;
            }
            table_boxes.push(table.bbox);
            let better = if learned && grid.rows_only {
                super::tables::open::rebuilt(ctx, &table)
            } else {
                Vec::new()
            };
            if better.is_empty() {
                atoms.push(Node::Table(table));
            } else {
                atoms.extend(better.into_iter().map(Node::Table));
            }
        }
    }
    // Only the native fast path has no supplied structure. Keep models,
    // itemized cells, drawn grids and captions ahead of these observations.
    let mut underlined_pair = Vec::new();
    if learned
        && let Some(pair) = super::tables::underlines::unclaimed(ctx, &available)
        && pair.iter().all(|t| {
            figure_caption(&t.bbox) != Some(true)
                && !figures
                    .iter()
                    .chain(&table_boxes)
                    .any(|b| b.intersection_area(&t.bbox) > 0.)
        })
    {
        for t in pair {
            for i in t.words() {
                available[i as usize] = false;
                taken[i as usize] = true;
            }
            underlined_pair.push(t.bbox);
            table_boxes.push(t.bbox);
            atoms.push(Node::Table(t));
        }
    }
    let schedules = super::tables::underlined::schedules(ctx, &available);
    if schedules.iter().all(|t| {
        figure_caption(&t.bbox) != Some(true)
            && !figures
                .iter()
                .chain(&table_boxes)
                .any(|b| b.intersection_area(&t.bbox) > 0.0)
    }) {
        for t in schedules {
            for id in t.words() {
                available[id as usize] = false;
                taken[id as usize] = true;
            }
            table_boxes.push(t.bbox);
            atoms.push(Node::Table(t));
        }
    }
    // A full-panel prediction can conflate two independent schedules.
    // Try the painted rows after spelled cells and ruled tables have priority.
    for (panel, schedules) in super::tables::schedules::panels(ctx, &available) {
        if figure_caption(&panel) == Some(true)
            || figures
                .iter()
                .chain(&table_boxes)
                .any(|b| b.intersection_area(&panel) > 0.0)
            || schedules
                .iter()
                .flat_map(|t| t.words())
                .any(|id| !available[id as usize])
        {
            continue;
        }
        if let Some(ids) = super::tables::schedules::side_heading(ctx, panel, &available) {
            for &id in &ids {
                available[id as usize] = false;
                taken[id as usize] = true;
            }
            panel_labels.push((schedules[0].bbox, ids));
        }
        for table in schedules {
            for id in table.words() {
                available[id as usize] = false;
                taken[id as usize] = true;
            }
            atoms.push(Node::Table(table));
        }
        table_boxes.push(panel);
    }
    let mut sections = Vec::new();
    for region in page.regions.iter().flatten().filter(|r| r.tabular()) {
        let smaller = |t: &Rect| 0.5 * t.area().min(region.bbox.area());
        if table_boxes
            .iter()
            .any(|t| t.intersection_area(&region.bbox) > smaller(t))
        {
            continue;
        }
        if let Some(table) = super::tables::shaped::from_shape(ctx, region, &available) {
            for id in table.words() {
                available[id as usize] = false;
                taken[id as usize] = true;
            }
            table_boxes.push(table.bbox);
            if region.spelled() {
                atoms.push(Node::Table(table));
            } else if let Some(parts) = super::tables::sections::divide(ctx, &table) {
                sections.extend(parts);
            } else {
                sections.push((Vec::new(), table));
            }
        }
    }
    // Let every predicted grid claim its own words first. A cropped
    // schedule may then borrow column evidence, never words, from a peer.
    if (2..=32).contains(&sections.len()) {
        for index in 0..sections.len() {
            if let Some(tail) = super::tables::continuation::complete(
                ctx,
                &sections[index].1,
                sections.iter().map(|(_, t)| t),
                &available,
            ) && let Some(last) = tail.last()
            {
                let table = &mut sections[index].1;
                table.rows = last.row + 1;
                table.bbox.h = last.rect.bottom() - table.bbox.y;
                table_boxes.push(table.bbox);
                for &id in tail.iter().flat_map(|c| &c.words) {
                    available[id as usize] = false;
                    taken[id as usize] = true;
                }
                table.cells.extend(tail);
            }
        }
    }
    // Do this after all predicted grids have claimed their own words.
    if sections.len() <= 32 {
        for (_, t) in &mut sections {
            let obstacles = figures
                .iter()
                .chain(&table_boxes)
                .copied()
                .chain(grids.iter().map(|g| g.bbox))
                .chain(
                    page.regions
                        .iter()
                        .flatten()
                        .filter(|r| {
                            r.tabular()
                                || matches!(r.kind, RegionKind::Picture | RegionKind::Footnote)
                        })
                        .map(|r| r.bbox),
                );
            if let Some(full) =
                super::tables::continuation::leading(ctx, t, &available, obstacles.clone()).or_else(
                    || {
                        let candidate =
                            super::tables::continuation::trailing(ctx, t, &available, obstacles)?;
                        let mut free = available.to_vec();
                        for id in t.words() {
                            free[id as usize] = true;
                        }
                        complete_records(ctx, &candidate, &free).then_some(candidate)
                    },
                )
            {
                for id in full.words() {
                    available[id as usize] = false;
                    taken[id as usize] = true;
                }
                table_boxes.push(full.bbox);
                *t = full;
            }
        }
    }
    for (title, part) in sections {
        if !title.is_empty() {
            panel_labels.push((part.bbox, title));
        }
        atoms.push(Node::Table(part));
    }

    if let Some(sheet) = &sheet {
        for field in &fields {
            if !eligible_field(field, &table_boxes, &figures) {
                continue;
            }
            let tables = super::tables::open::parallel(ctx, sheet, field, &grids, &available)
                .unwrap_or_else(|| {
                    super::tables::open::statements(ctx, sheet, field, &fields, &available)
                });
            for mut table in tables {
                super::tables::open::exclude_margin(ctx, &mut table);
                if !table.words().all(|id| available[id as usize]) {
                    continue;
                }
                for id in table.words() {
                    available[id as usize] = false;
                    taken[id as usize] = true;
                }
                table_boxes.push(table.bbox);
                atoms.push(Node::Table(table));
            }
        }
    }

    // A page made entirely of labels may yield no text field.
    if table_boxes.is_empty()
        && let Some(table) = (if learned {
            super::tables::paint::standalone(ctx, &available)
                .or_else(|| super::tables::framed::schedule(ctx, &available))
        } else {
            super::tables::contents::painted_index(ctx, &available)
        })
        && !figures
            .iter()
            .any(|r| r.intersection_area(&table.bbox) > 0.)
    {
        for id in table.words() {
            available[id as usize] = false;
            taken[id as usize] = true;
        }
        table_boxes.push(table.bbox);
        atoms.push(Node::Table(table));
    }
    // Keep native examples intact before a decorative path can claim their first rows.
    listings::take(ctx, &mut available, &mut atoms);

    // Vector figures, with the words drawn inside them. A single shape that
    // holds running text is a panel or frame around content, not a figure:
    // left in, it would glue everything it surrounds into one picture.
    let shapes: Vec<Rect> = page
        .drawings
        .iter()
        .filter(|d| {
            d.area() < 0.02 * page_area
                || (0..total)
                    .filter(|i| {
                        let w = &page.words[*i];
                        available[*i]
                            && w.size >= 0.7 * ctx.stats.body
                            && d.contains_center(&w.bbox)
                            && w.text.chars().any(char::is_alphabetic)
                    })
                    .count()
                    < 20
        })
        .copied()
        .collect();
    let bands = prose_bands(ctx, &available, &shapes);
    for region in merge_around(&shapes, 4.0, &bands) {
        let share = region.area() / page_area;
        if !(0.01..0.7).contains(&share) || region.w < 30.0 || region.h < 20.0 {
            continue;
        }
        if table_boxes
            .iter()
            .any(|t| t.intersection_area(&region) > 0.5 * region.area())
        {
            continue;
        }
        match figures
            .iter()
            .position(|f| f.intersection_area(&region) > 0.3 * region.area().min(f.area()))
        {
            Some(index) => figures[index] = figures[index].union(&region),
            None => figures.push(region),
        }
    }
    for region in page
        .regions
        .iter()
        .flatten()
        .filter(|r| r.kind == RegionKind::Picture)
    {
        let bbox = region.bbox;
        if bbox.area() < 0.0015 * page_area
            || bbox.area() >= 0.6 * page_area
            || table_boxes
                .iter()
                .any(|t| t.intersection_area(&bbox) > 0.5 * bbox.area())
        {
            continue;
        }
        figures.retain(|f| f.intersection_area(&bbox) <= 0.5 * f.area());
        figures.push(bbox);
    }
    let mut meaningful: Vec<Rect> = Vec::new();
    for region in figures.iter().copied() {
        let mut inside: Vec<u32> = (0..total as u32)
            .filter(|id| {
                let bbox = &ctx.word(*id).bbox;
                available[*id as usize]
                    && region.contains_center(bbox)
                    && !super::guide::titled(page, bbox)
            })
            .collect();
        let covered = inside.len();
        // A figure's edge never cuts a line of text: a word whose neighbour
        // on the same line lies outside belongs to that line, not the figure.
        let mut beside: Vec<u32> = (0..total as u32)
            .filter(|id| {
                let b = &ctx.word(*id).bbox;
                available[*id as usize]
                    && !region.contains_center(b)
                    && b.bottom() > region.y
                    && b.y < region.bottom()
            })
            .collect();
        loop {
            let leaving: Vec<u32> = inside
                .iter()
                .copied()
                .filter(|id| {
                    let w = ctx.word(*id);
                    beside.iter().any(|other| {
                        let o = ctx.word(*other);
                        let gap = (w.bbox.x - o.bbox.right()).max(o.bbox.x - w.bbox.right());
                        gap < 0.8 * w.size.max(o.size)
                            && (w.size - o.size).abs() <= 0.12 * w.size
                            && w.bbox.overlap_y(&o.bbox) > 0.6 * w.bbox.h.min(o.bbox.h)
                    })
                })
                .collect();
            if leaving.is_empty() {
                break;
            }
            inside.retain(|id| !leaving.contains(id));
            beside = leaving;
        }
        let crossing = covered - inside.len();
        let ink: f32 = inside.iter().map(|id| ctx.word(*id).bbox.area()).sum();
        let illustration = micro_regions
            .iter()
            .any(|m| m.intersection_area(&region) > 0.5 * m.area());
        let authored = captioned_images.iter().any(|r| region.contains_center(r));
        // Dense text over a shape is a framed or tinted text box, not a figure.
        if inside.len() > 25 && ink > 0.12 * region.area() && !illustration && !authored {
            continue;
        }
        if crossing >= 20 && crossing > inside.len() && !illustration && !authored {
            continue;
        }
        // A line or two of ordinary text on a low band is a heading or label
        // printed over decoration; the text belongs to the reading flow.
        if !inside.is_empty() && !authored {
            let mut sizes: Vec<f32> = inside.iter().map(|id| ctx.word(*id).size).collect();
            let size = super::geom::median(&mut sizes).max(1.0);
            let lines = super::text::lines_from(ctx, &inside).len();
            if lines <= 2 && region.h <= 6.0 * size && size >= 0.85 * ctx.stats.body {
                continue;
            }
        }
        for &id in &inside {
            available[id as usize] = false;
        }
        if region.area() >= 0.03 * page_area {
            meaningful.push(region);
        }
        atoms.push(Node::Figure(region, inside));
    }

    // 3. Whitespace segmentation of everything else.
    let free: Vec<u32> = (0..total as u32)
        .filter(|id| available[*id as usize])
        .collect();
    let horizontal: Vec<Rect> = page
        .rules
        .iter()
        .filter(|r| r.h <= 1.5 && r.w >= 6.0)
        .copied()
        .collect();
    // Only a complete, independently framed sheet can give emphasis
    // this extra meaning. Never infer it in a probe of a sub-column.
    let frames = if atoms.is_empty() && panel_labels.is_empty() {
        super::regions::handout_flows(ctx, &free)
    } else {
        None
    };
    let framed = frames.is_some();
    let mut nodes = frames.unwrap_or_else(|| {
        segment(
            ctx,
            &free,
            atoms,
            &horizontal,
            learned.then_some(expected.as_slice()),
        )
    });

    for (first, words) in panel_labels {
        let at = nodes
            .iter()
            .position(|n| matches!(n,Node::Table(t) if t.bbox==first))
            .unwrap_or(nodes.len());
        nodes.insert(at, Node::Flow(words));
    }
    let mut elements: Vec<Element> = Vec::new();
    let mut flows: Vec<u32> = Vec::new();
    let sheet = Rect::new(0.0, 0.0, page.width, page.height);
    for background in backgrounds.iter().chain(page.unopened.then_some(&sheet)) {
        elements.push(element(number, Role::Picture, *background));
        flows.push(u32::MAX);
    }
    let mut candidates = None;
    let mut nodes = nodes
        .into_iter()
        .enumerate()
        .collect::<std::collections::VecDeque<_>>();
    while let Some((flow, mut node)) = nodes.pop_front() {
        if let Node::Table(head) = &mut node
            && let Some((_, Node::Table(body))) = nodes.front_mut()
            && super::tables::grouped::join(ctx, head, body, false)
        {
            nodes.pop_front();
        }
        match node {
            Node::Flow(words) => {
                for mut draft in flow_with_bookmarks(ctx, &words, titles, framed) {
                    let folio = counter.and_then(|slot| detach_counter(ctx, &mut draft, slot));
                    // The following column may open with a lowercase name. A
                    // completed index entry cannot continue as prose there.
                    flows.push(if draft.complete_entry {
                        u32::MAX
                    } else {
                        flow as u32
                    });
                    elements.push(from_draft(number, draft, tally));
                    if let Some(e) = folio {
                        elements.push(e);
                        flows.push(u32::MAX);
                    }
                }
            }
            Node::Table(mut table) => {
                if underlined_pair.contains(&table.bbox) {
                    let mut e = from_table(ctx, number, table, tally);
                    super::tables::hanging::restore(ctx, &mut e, true);
                    elements.push(e);
                    flows.push(flow as u32);
                    continue;
                }
                if let Some(caption) = pleading::read(ctx, number, &table, tally) {
                    elements.extend(caption);
                    flows.extend([u32::MAX; 2]);
                    continue;
                }
                if !table.modelled {
                    if let Some(label) = elements.last()
                        && super::tables::columns::attach(ctx, &mut table, label)
                    {
                        elements.pop();
                        flows.pop();
                    }
                    super::tables::columns::regroup(ctx, &mut table);
                }
                let second = super::tables::ledger::separate(ctx, &mut table, &grids)
                    .or_else(|| super::tables::refine::separate_statement(ctx, &mut table));
                let replacement = if second.is_none() && compare::eligible(ctx, &table) {
                    candidates
                        .get_or_insert_with(|| {
                            compare::Candidates::read(ctx, &grids, &captions, &figures, &numbering)
                        })
                        .choose(ctx, &table)
                } else {
                    None
                };
                let mut emit = |part: TableNode| {
                    if part.confidence < 0.6 {
                        uncertain_tables.push(part.bbox);
                    }
                    let mut table = from_table(ctx, number, part, tally);
                    let next = super::tables::parallel::separate(ctx.page, &mut table);
                    super::tables::hanging::restore(ctx, &mut table, false);
                    elements.push(table);
                    flows.push(flow as u32);
                    if let Some(mut right) = next {
                        super::tables::hanging::restore(ctx, &mut right, false);
                        elements.push(right);
                        flows.push(flow as u32);
                    }
                };
                if let Some(parts) = replacement {
                    for part in parts {
                        emit(part);
                    }
                } else {
                    // Column segmentation can put a footer figure after the first
                    // column. It stays in the stream, below both panels.
                    let right = match (nodes.front(), nodes.get(1)) {
                        (Some((_, Node::Figure(image, _))), Some((_, Node::Table(companion))))
                            if image.y > table.bbox.bottom().max(companion.bbox.bottom()) =>
                        {
                            1
                        }
                        _ => 0,
                    };
                    if second.is_none()
                        && let Some((_, Node::Table(panel))) = nodes.get_mut(right)
                    {
                        if super::tables::rates::join(ctx, &mut table, panel) {
                            nodes.remove(right);
                        } else {
                            super::tables::twins::align(ctx, &mut table, panel);
                        }
                    }
                    emit(table);
                    if let Some(part) = second {
                        emit(part);
                    }
                }
            }
            Node::Reference(lines, continues) => {
                let refs = lines.iter().collect::<Vec<_>>();
                let content = super::text::compose(ctx, &refs, super::text::Join::Flow);
                // A continuation has its own box and word slots, but no
                // independent list marker. Only link adjacent fragments.
                let tail = elements
                    .last()
                    .is_some_and(|e| e.role == Role::ListItem && e.continues);
                let role = if tail {
                    Role::Paragraph
                } else {
                    Role::ListItem
                };
                let mut e = element(number, role, union_all(lines.iter().map(|l| l.bbox)));
                e.continues = continues
                    && !tail
                    && matches!(nodes.front(), Some((_, Node::Reference(_, false))));
                e.text = content.text;
                e.spans = content.spans;
                e.font_size =
                    super::geom::median(&mut lines.iter().map(|l| l.size).collect::<Vec<_>>());
                e.bold = lines.iter().all(|l| l.bold);
                e.words = lines.into_iter().flat_map(|l| l.words).collect();
                tally.hyphens_removed += content.hyphens_removed;
                tally.hyphens_kept += content.hyphens_kept;
                elements.push(e);
                flows.push(u32::MAX);
            }
            Node::Code(code) => {
                elements.push(*code);
                flows.push(u32::MAX);
            }
            Node::Figure(rect, words) => {
                let mut e = element(number, Role::Picture, rect);
                let composed = figure_text(ctx, &words);
                tally.hyphens_kept += composed.hyphens_kept;
                tally.hyphens_removed += composed.hyphens_removed;
                e.text = composed.text;
                e.spans = composed.spans;
                let mut sizes: Vec<f32> = words.iter().map(|id| ctx.word(*id).size).collect();
                e.font_size = super::geom::median(&mut sizes);
                e.words = words;
                elements.push(e);
                flows.push(flow as u32);
            }
        }
    }
    // 4. Words outside the reading flow stay in the model, out of the text.
    if !numbering.is_empty() {
        let bounds = union_all(numbering.iter().map(|id| ctx.word(*id).bbox));
        let mut e = element(number, Role::Footer, bounds);
        e.text = plain(ctx, &numbering);
        e.words = numbering;
        elements.push(e);
        flows.push(u32::MAX);
    }
    let sideways: Vec<u32> = (0..total as u32)
        .filter(|id| {
            let word = &page.words[*id as usize];
            word.rotated
                && (word.origin == Origin::Native
                    || (word.origin == Origin::Ocr && word.confidence >= 0.9))
                && !word.hidden
                && word.excluded.is_none()
                && !taken[*id as usize]
                && word.bbox.finite()
                && visible.contains_center(&word.bbox)
        })
        .collect();
    let body = union_all(
        elements
            .iter()
            .filter(|e| !e.words.is_empty())
            .map(|e| e.bbox),
    );
    for draft in super::aside::blocks(ctx, &sideways) {
        let label = draft.bbox.grow(2.0 * draft.size);
        if figures.iter().any(|f| f.intersection_area(&label) > 0.0) {
            continue;
        }
        for &id in &draft.words {
            taken[id as usize] = true;
        }
        let marginal = draft.bbox.right() <= body.x || draft.bbox.x >= body.right();
        let mut e = from_draft(number, draft, tally);
        if marginal {
            e.role = Role::Footer;
        }
        elements.push(e);
        flows.push(u32::MAX);
    }
    let leftover: Vec<u32> = (0..total as u32)
        .filter(|id| !in_flow(&page.words[*id as usize]) && !taken[*id as usize])
        .collect();
    if !leftover.is_empty() {
        let mut e = element(
            number,
            Role::Hidden,
            union_all(
                leftover
                    .iter()
                    .map(|id| ctx.word(*id).bbox)
                    .filter(Rect::finite),
            ),
        );
        e.text = plain(ctx, &leftover);
        e.words = leftover;
        elements.push(e);
        flows.push(u32::MAX);
    }
    for element in &mut elements {
        let words = element.words.iter().map(|&id| &page.words[id as usize]);
        let mut recognized = words.clone().filter(|w| w.origin == Origin::Ocr).peekable();
        if recognized.peek().is_some() {
            element.origin = Origin::Ocr;
            element.confidence = recognized.fold(element.confidence, |v, w| v.min(w.confidence));
        } else if words
            .clone()
            .any(|w| w.origin == Origin::OcrLayer || (w.hidden && page.readable(w, ocr_layer)))
        {
            element.origin = Origin::OcrLayer;
            element.confidence = element.confidence.min(0.8);
        }
    }

    order_pictures(
        &mut elements,
        &mut flows,
        &captioned_groups,
        &backgrounds,
        ctx,
    );
    // 5. Routing: where would intelligence earn its cost on this page?
    let alnum: usize = page
        .words
        .iter()
        .filter(|w| in_flow(w))
        .map(|w| w.text.chars().filter(|c| c.is_alphanumeric()).count())
        .sum();
    // Private-use code points are what a font without a Unicode mapping
    // yields. A few are symbol bullets; many mean the text cannot be trusted.
    let unmapped: usize = page
        .words
        .iter()
        .filter(|w| !w.hidden)
        .map(|w| {
            w.text
                .chars()
                .filter(|c| matches!(*c as u32, 0xE000..=0xF8FF | 0xF0000..=0x10FFFD))
                .count()
        })
        .sum();
    let replaced = page
        .words
        .iter()
        .any(|w| w.excluded == Some(Exclusion::Undecodable));
    let mut tier = Tier::Deterministic;
    let mut reasons = Vec::new();
    let mut regions = Vec::new();
    let raise = |tier: &mut Tier, to: Tier| {
        if *tier < to {
            *tier = to;
        }
    };
    let settled = page.residue.as_ref().is_some_and(Vec::is_empty);
    if page.unopened {
        raise(&mut tier, Tier::Review);
        reasons
            .push("the page is damaged and could not be opened; its content is missing".to_owned());
    } else if alnum < 16
        && !settled
        && !page
            .raster_regions
            .iter()
            .any(|r| r.status != RasterStatus::Unread)
    {
        raise(&mut tier, Tier::Ocr);
        reasons.push(if backgrounds.is_empty() && meaningful.is_empty() {
            "no usable text layer".to_owned()
        } else {
            "scanned or image-only page: no usable text layer".to_owned()
        });
    } else if page.bad_chars * 50 > page.text_chars.max(1) && !replaced {
        raise(&mut tier, Tier::Ocr);
        reasons.push("text layer contains undecodable characters".to_owned());
    } else if unmapped * 5 > alnum + unmapped && !replaced {
        raise(&mut tier, Tier::Ocr);
        reasons.push("much of the text uses a font with no Unicode mapping".to_owned());
    } else if ocr_layer || ocr_read || page.words.iter().any(|w| w.origin == Origin::OcrLayer) {
        raise(&mut tier, Tier::Review);
        if !replaced {
            reasons.push(if ocr_read {
                "text was read from the page image by local OCR".to_owned()
            } else {
                "text comes from an embedded OCR layer of unknown quality".to_owned()
            });
        }
    }
    if suspect_encoding {
        raise(&mut tier, Tier::Ocr);
        reasons.push(
            "Native words suggest a damaged font mapping. Check the original page with local OCR."
                .to_owned(),
        );
    }
    if replaced {
        raise(&mut tier, Tier::Review);
        reasons.push(recovery::report(page));
    }
    if page
        .words
        .iter()
        .any(|w| matches!(w.excluded, Some(Exclusion::OcrConflict(_))))
    {
        raise(&mut tier, Tier::Review);
        reasons.push("Local OCR disagrees with invisible text. Check the page image before quoting this reading.".to_owned());
    }
    if page
        .words
        .iter()
        .any(|w| w.excluded == Some(Exclusion::NoContrast))
    {
        raise(&mut tier, Tier::Review);
        reasons.push("Text with no visible contrast was retained outside the reading. Check the original page.".to_owned());
    }
    if page.has_covered_text() {
        raise(&mut tier, Tier::Review);
        reasons.push("A filled area covers source text. Check the visible page and keep the source evidence private.".to_owned());
    }
    for region in &page.raster_regions {
        let (needed, reason) = match (region.status, region.ruled) {
            (RasterStatus::Unread, _) => (Tier::Ocr, "image region has not been read by local OCR"),
            (_, true) => (
                Tier::Review,
                "ruled image region: verify the table cells against the source image",
            ),
            (RasterStatus::NoText, _) => (
                Tier::Vision,
                "local OCR found no text in the image region; inspect its visual content",
            ),
            (RasterStatus::Recognized, _) => (
                Tier::Review,
                "check recognized text against the source image",
            ),
            (RasterStatus::NativeCovered, _) => (
                Tier::Review,
                "OCR matched existing words; verify other image content against the source",
            ),
        };
        raise(&mut tier, needed);
        if !reasons.iter().any(|r| r == reason) {
            reasons.push(reason.to_owned());
        }
        regions.push(region.bbox);
    }
    if !meaningful.is_empty() {
        raise(&mut tier, Tier::Vision);
        reasons.push(format!(
            "{} figure(s) may carry information not in the text layer",
            meaningful.len()
        ));
        regions.extend(meaningful.iter().copied());
    }
    if !uncertain_tables.is_empty() {
        raise(&mut tier, Tier::Review);
        reasons.push("table rows or cell structure need confirmation".to_owned());
        regions.extend(uncertain_tables.iter().copied());
    }
    for notice in page.source_notices() {
        raise(&mut tier, Tier::Review);
        reasons.push(notice);
    }
    if reasons.is_empty() {
        reasons.push(if settled && page.words.is_empty() {
            "the page is blank".to_owned()
        } else {
            "native text layer reconstructed deterministically".to_owned()
        });
    }
    PageResult {
        elements,
        flows,
        framed,
        route: Route {
            page: number,
            tier,
            reasons,
            regions,
        },
    }
}

// A folio is evidence only in a sequence. In particular, a Roman-looking
// word or a number on a single sheet is not sufficient.
pub(super) fn numeral(token: &str) -> Option<(bool, i64)> {
    static ROMAN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"^m{0,3}(?:cm|cd|d?c{0,3})(?:xc|xl|l?x{0,3})(?:ix|iv|v?i{0,3})$")
            .unwrap()
    });
    let s = token.trim_matches(['(', ')', '[', ']', '-', '–', '—', '|', '·']);
    if s.is_empty() {
        return None;
    }
    if s.len() <= 5 && s.bytes().all(|b| b.is_ascii_digit()) {
        let value = s.parse().ok()?;
        return (value > 0).then_some((false, value));
    }
    let lower = s.to_ascii_lowercase();
    if !ROMAN.is_match(&lower) {
        return None;
    }
    let (mut value, mut previous) = (0, 0);
    for b in lower.bytes().rev() {
        let digit = match b {
            b'i' => 1,
            b'v' => 5,
            b'x' => 10,
            b'l' => 50,
            b'c' => 100,
            b'd' => 500,
            b'm' => 1000,
            _ => return None,
        };
        value += if digit < previous { -digit } else { digit };
        previous = digit;
    }
    Some((true, value))
}

struct PrintedNumber {
    label: String,
    roman: bool,
    value: i64,
    bare: bool,
}

fn printed_number(line: &str) -> Option<PrintedNumber> {
    let mut tokens: Vec<_> = line
        .trim_matches([' ', '-', '–', '—', '|', '·'])
        .split_whitespace()
        .collect();
    let (index, bare) = match tokens.as_slice() {
        [] => return None,
        [_] => (0, true),
        ["page", _] => (1, true),
        [_, "of", total] if numeral(total).is_some() => (0, true),
        ["page", _, "of", total] if numeral(total).is_some() => (1, true),
        [.., "page", _] => (tokens.len() - 1, false),
        [first, ..] if numeral(first).is_some() => (0, false),
        _ => (tokens.len() - 1, false),
    };
    let (roman, value) = numeral(tokens.remove(index))?;
    let label = tokens.join(" ");
    let label = label.trim_matches([' ', '-', '–', '—', '|', '·']);
    // A stable chapter heading may carry a separate folio. Do not mistake
    // the chapter number itself (or a form value) for that folio.
    let explicit_page = index > 0 && tokens.last() == Some(&"page");
    if !bare && (!label.contains(char::is_alphabetic) || (!explicit_page && field_label(label))) {
        return None;
    }
    Some(PrintedNumber {
        label: label.to_owned(),
        roman,
        value,
        bare,
    })
}

fn field_label(label: &str) -> bool {
    // A chapter label including its own number and subtitle can have
    // a separate page counter. Keep the entire label in the match.
    static TITLED: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"^(?:chapter|part|appendix)\s+[a-z0-9]+[:.\-–—]\s+\p{L}").unwrap()
    });
    if TITLED.is_match(label) {
        return false;
    }
    static FIELD: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(concat!(
            r"\b(?:exhibit|appendix|item|clause|section|schedule|article|figure|table|record|case|",
            r"date|control|id|identifier|form|serial|reference|ref|number|no|annex|attachment|",
            r"invoice)\b|\b(?:part|chapter)\W*$|§|№|\bn\.?[°º]"
        ))
        .unwrap()
    });
    FIELD.is_match(label) || answer(label)
}

fn answer(line: &str) -> bool {
    static ANSWER: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(concat!(
            r"\b(?:question|answer|response|status|value|amount|total|yes|none|unknown|true|false|",
            r"approved|denied|not applicable|n/a)\b|^(?:no|pass|fail|na|pending|[a-z])\W*$|[:=#]"
        ))
        .unwrap()
    });
    ANSWER.is_match(line)
}

// A curved scan can attach a short field label to a taller block.
// Check the ink beside a bare number even if that block was outside the
// margin band. Do not let a remote heading on the row veto a real folio.
fn labelled_value(page: &PageInput, bounds: Rect, slot: Option<usize>) -> bool {
    let preceding = |target: Rect, distance: f32, slot: Option<usize>| {
        let close = |w: &Word| {
            let b = w.bbox;
            w.origin == Origin::Ocr
                && w.excluded.is_none()
                && !w.hidden
                && !w.rotated
                && w.quarter_turns == 0
                && !w.text.trim().is_empty()
                && b.finite()
                && b.w > 0.0
                && b.h > 0.0
                && b.right() <= target.x
                && target.x - b.right() <= distance
                && b.overlap_y(&target) >= 0.45 * b.h.min(target.h)
        };
        // A taller adjacent line can be slightly closer than the field
        // name. Prefer the physical predecessor on this OCR observation.
        if let Some(i) = slot
            && i > 0
            && page.words[i - 1].line == page.words[i].line
            && close(&page.words[i - 1])
        {
            return Some((i - 1, &page.words[i - 1]));
        }
        page.words
            .iter()
            .enumerate()
            .filter(|(_, w)| close(w))
            .max_by(|(_, a), (_, b)| a.bbox.right().total_cmp(&b.bbox.right()))
    };
    let Some((mut index, mut label)) = preceding(bounds, 6.0 * bounds.h, slot) else {
        return false;
    };
    // OCR can give the field punctuation its own observation.
    if matches!(label.text.trim(), ":" | ".") {
        let Some(previous) = preceding(label.bbox, bounds.h, Some(index)) else {
            return false;
        };
        (index, label) = previous;
    }
    let mut key = label.text.trim().to_lowercase();
    if matches!(key.trim_end_matches(':'), "°" | "º") {
        let Some((_, previous)) = preceding(label.bbox, bounds.h, Some(index)) else {
            return false;
        };
        if !previous
            .text
            .trim()
            .trim_end_matches('.')
            .eq_ignore_ascii_case("n")
        {
            return false;
        }
        label = previous;
        key = String::from("n°");
    }
    if page.rules.iter().any(|r| {
        r.h > r.w
            && r.cx() > label.bbox.right()
            && r.cx() < bounds.x
            && r.y < bounds.bottom()
            && r.bottom() > bounds.y
    }) {
        return false;
    }
    // Do not use the open-ended "answer" heuristic for a single word.
    // Body text immediately above a real folio can also end in "a".
    matches!(
        key.trim_end_matches(['.', ':']),
        "№" | "n°"
            | "nº"
            | "n.°"
            | "n.º"
            | "no"
            | "#"
            | "ref"
            | "id"
            | "serial"
            | "identifier"
            | "record"
            | "number"
            | "form"
            | "exhibit"
            | "case"
            | "invoice"
            | "item"
            | "clause"
            | "section"
            | "article"
            | "§"
            | "amount"
            | "total"
    )
}

/// Shared by reconstruction and Studio. Coordinates are relative to the page;
/// physical input positions, not printed values or page IDs, measure distance.
pub(crate) struct MarginRow {
    full: String,
    number: Option<PrintedNumber>,
    y: f32,
    height: f32,
    left: f32,
    right: f32,
}

impl MarginRow {
    pub(crate) fn new(line: &str, bounds: Rect, page: &PageInput, slots: &[u32]) -> Option<Self> {
        let full = line.split_whitespace().collect::<Vec<_>>().join(" ");
        let lower = full.to_lowercase();
        let number = printed_number(&lower);
        let number_slot = || {
            let &[index] = slots else {
                return None;
            };
            let word = page.words.get(index as usize)?;
            (word.origin == Origin::Ocr && word.text.trim() == lower).then_some(index as usize)
        };
        if number.as_ref().is_some_and(|n| n.bare)
            && lower.bytes().all(|c| c.is_ascii_digit())
            && labelled_value(page, bounds, number_slot())
        {
            return None;
        }
        if number.is_none() && !lower.contains(char::is_alphabetic) {
            return None;
        }
        Some(Self {
            full,
            number,
            y: bounds.cy() / page.height,
            height: bounds.h / page.height,
            left: bounds.x / page.width,
            right: bounds.right() / page.width,
        })
    }

    /// A scanned running title can lose all or part of its outside folio.
    /// Ignore separated trailing digits for comparison only. Identifiers
    /// and form answers are ineligible even when the label repeats.
    pub(crate) fn footer_title(&self) -> Option<&str> {
        if self.y < 0.925 || self.height > 0.025 {
            return None;
        }
        let title = self
            .full
            .trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ');
        if self.full[title.len()..]
            .bytes()
            .filter(u8::is_ascii_digit)
            .count()
            > 5
            || (!self.full[title.len()..].is_empty() && !self.full[title.len()..].starts_with(' '))
            || !title.contains(char::is_alphabetic)
            || !title
                .chars()
                .all(|c| c.is_alphabetic() || matches!(c, ' ' | '-' | '’' | '\''))
            || field_label(&title.to_lowercase())
        {
            return None;
        }
        Some(title)
    }

    pub(crate) fn role(&self, text: &str) -> Role {
        if self.number.is_some()
            && printed_number(&text.trim().to_lowercase()).is_some_and(|n| n.bare)
        {
            Role::PageNumber
        } else if self.y < 0.5 {
            Role::Header
        } else {
            Role::Footer
        }
    }

    pub(crate) fn compatible(&self, other: &Self) -> bool {
        (self.y - other.y).abs() <= 0.012
            && self.height.min(other.height) >= 0.5 * self.height.max(other.height)
            && ((self.left - other.left).abs() < 0.045
                || (self.right - other.right).abs() < 0.045
                || (self.left + self.right - other.left - other.right).abs() < 0.065
                || (self.left + other.right - 1.0).abs() < 0.055
                || (self.right + other.left - 1.0).abs() < 0.055)
    }

    pub(crate) fn supported<'a>(
        &self,
        at: usize,
        count: usize,
        neighbour: impl Fn(usize) -> Option<&'a Self>,
    ) -> bool {
        // One sheet cannot show that a label repeats or its number advances.
        // A year, postal code or parenthesized count is not a page counter.
        if count == 1 {
            return self.number.as_ref().is_some_and(|n| {
                if n.roman {
                    return false;
                }
                if n.bare {
                    return self.full.chars().all(|c| c.is_ascii_digit())
                        || self.full.to_ascii_lowercase().starts_with("page ");
                }
                if self.y >= 0.1 || self.height > 0.02 || n.label.contains(char::is_numeric) {
                    return false;
                }
                let mut end = self.full.split_whitespace().rev();
                let Some(last) = end.next() else { return false };
                let Some(marker) = end.next() else {
                    return false;
                };
                last.bytes().all(|c| c.is_ascii_digit())
                    && matches!(
                        marker.to_ascii_lowercase().as_str(),
                        "page" | "pg" | "pg." | "|"
                    )
                    && n.label.split_whitespace().count() <= 14
                    && n.label.chars().filter(|c| c.is_alphabetic()).count() >= 4
            });
        }
        // A first folio may sit one line lower than the running header.
        // Only accept a bare counter on the outside edge corroborated by
        // three consecutive, independently printed and aligned neighbours.
        if self.full == "1"
            && self.left > 0.72
            && self.y < 0.1
            && self.height < 0.02
            && at + 3 < count
            && let Some(next) = neighbour(at + 1)
            && (0.0..0.022).contains(&(self.y - next.y))
            && (1..=3).all(|step| {
                neighbour(at + step).is_some_and(|p| {
                    p.full.parse::<usize>() == Ok(1 + step)
                        && p.full.len() == 1
                        && (p.right - self.right).abs() < 0.01
                        && (p.height - self.height).abs() < 0.004
                        && (p.y - next.y).abs() < 0.004
                })
            })
        {
            return true;
        }
        let mut aligned_folios = 0;
        let repeatable = !self.number.as_ref().is_some_and(|n| n.bare)
            && !field_label(&self.full.to_lowercase());
        let mut repeats = 0;
        let missing_counter = (repeatable && self.number.is_none() && self.y >= 0.925)
            .then(|| self.full.to_lowercase());
        let mut advances = [false; 9];
        for i in at.saturating_sub(16)..count.min(at + 17) {
            if i == at {
                continue;
            }
            let Some(other) = neighbour(i) else {
                continue;
            };
            // Opening pages often strip the footer back to a single number
            // at a different inset. Require two advancing physical neighbours.
            let loose_folio = self.y > 0.95
                && other.y > 0.95
                && self.number.as_ref().is_some_and(|n| n.bare)
                && self.height < 0.02;
            if !loose_folio && !self.compatible(other) {
                continue;
            };
            // The text layer can omit just the number on a repeated line.
            if repeatable
                && (self.full == other.full
                    || (other.y >= 0.925
                        && missing_counter.as_ref().is_some_and(|title| {
                            other
                                .number
                                .as_ref()
                                .is_some_and(|n| !n.bare && n.label == *title)
                        })))
            {
                repeats += 1;
            }
            let delta = i as i64 - at as i64;
            if let (Some(a), Some(b)) = (&self.number, &other.number)
                && a.roman == b.roman
                && b.value - a.value == delta
            {
                // Section titles can alternate across a spread. At the
                // foot of the page an advancing folio can be corroborated
                // even across a chapter boundary or a missing counter.
                if self.y >= 0.925
                    && other.y >= 0.925
                    && (a.bare || self.left < 0.16 || self.right > 0.84)
                {
                    aligned_folios += 1;
                }
                if delta.abs() <= 4 && a.label == b.label && a.bare == b.bare {
                    advances[(4 + delta) as usize] = true;
                }
            }
        }
        // The row at slot 4 must itself be part of the run. A two-page
        // document can only demonstrate one step; a singleton proves none.
        aligned_folios >= 2
            || repeats >= 2
            || (count == 2 && (advances[3] || advances[5]))
            || [1, 2].into_iter().any(|step| {
                (advances[4 - step] && (advances[4 + step] || advances[4 - 2 * step]))
                    || (advances[4 + step] && advances[4 + 2 * step])
            })
    }
}

fn margin_rows(
    page: &PageInput,
    elements: &[Element],
    start: usize,
) -> Vec<(MarginRow, Vec<usize>)> {
    let mut ids: Vec<_> = (0..elements.len())
        .filter(|&i| {
            let e = &elements[i];
            (e.bbox.bottom() < 0.11 * page.height || e.bbox.y > 0.89 * page.height)
                && !e.text.trim().is_empty()
        })
        .collect();
    ids.sort_by(|&a, &b| elements[a].bbox.cy().total_cmp(&elements[b].bbox.cy()));
    let mut rows = Vec::new();
    let mut remaining = ids.as_mut_slice();
    while let Some(&first) = remaining.first() {
        let b = elements[first].bbox;
        let n = remaining
            .iter()
            .skip(1)
            .take_while(|&&i| {
                let next = elements[i].bbox;
                next.cy() - b.cy() <= 0.55 * b.h.max(next.h)
            })
            .count()
            + 1;
        let (parts, tail) = remaining.split_at_mut(n);
        remaining = tail;
        if parts.len() > 8
            || parts.iter().any(|&i| {
                let e = &elements[i];
                !matches!(
                    e.role,
                    Role::Paragraph
                        | Role::Heading
                        | Role::ListItem
                        | Role::Footnote
                        | Role::Caption
                ) || e.text.contains(['\n', '\r'])
                    || e.text.len() > 640
            })
        {
            continue;
        }
        parts.sort_by(|&a, &b| elements[a].bbox.x.total_cmp(&elements[b].bbox.x));
        let bounds = parts.iter().fold(b, |r, &i| r.union(&elements[i].bbox));
        let line = parts
            .iter()
            .map(|&i| elements[i].text.trim())
            .collect::<Vec<_>>()
            .join(" ");
        if line.chars().count() <= 160
            && let Some(row) = MarginRow::new(
                &line,
                bounds,
                page,
                match parts {
                    [i] => &elements[*i].words,
                    _ => &[],
                },
            )
        {
            rows.push((row, parts.iter().map(|&i| start + i).collect()));
        }
    }
    rows.sort_by(|(a, _), (b, _)| a.y.total_cmp(&b.y));
    rows
}
pub(super) fn supported_header(table: &Element) -> bool {
    // A repeated prefix may be elided at a page join. Internal panel
    // headings can repeat too, with genuine records between them.
    let Some(last) = table.cells.iter().filter(|c| c.header).map(|c| c.row).max() else {
        return false;
    };
    if last.saturating_add(1) >= table.rows
        || table.cells.iter().any(|c| !c.header && c.row <= last)
    {
        return false;
    }
    let mut labels = 0;
    let mut labelled_columns = HashSet::new();
    for cell in table
        .cells
        .iter()
        .filter(|c| c.header && !c.text.trim().is_empty())
    {
        if cell.text.chars().any(char::is_numeric) {
            return false;
        }
        if cell.text.chars().any(char::is_alphabetic) {
            labels += 1;
            labelled_columns.insert(cell.col);
        }
    }
    labels >= 2
        && (table
            .cells
            .iter()
            .any(|c| c.header && (c.row > 0 || c.colspan > 1 || c.rowspan > 1))
            || table.cells.iter().any(|c| {
                !c.header
                    && labelled_columns.contains(&c.col)
                    && c.text.chars().any(char::is_numeric)
            }))
}

// The first row below a page break can look like a heading. A
// consecutive printed key in the same column is stronger evidence than
// the alphabetic content of the other cells. Still require aligned tracks.
fn numbered_records(first: &Element, second: &Element) -> bool {
    if first.evidence != Evidence::Layout
        || second.evidence != Evidence::Layout
        || first.cols < 3
        || first.rows < 4
        || second.rows < 3
        || second.cells.iter().any(|c| c.header && c.row != 0)
    {
        return false;
    }
    fn edge(t: &Element, start: u32) -> Option<u32> {
        let mut value: Option<u32> = None;
        let mut next = start;
        for c in t
            .cells
            .iter()
            .filter(|c| c.col == 0 && (start..start + 3).contains(&c.row))
        {
            let text = c.text.trim();
            if c.row != next
                || c.colspan != 1
                || c.rowspan != 1
                || (c.row != 0 && c.header)
                || text.starts_with('0')
                || !text.bytes().all(|v| v.is_ascii_digit())
            {
                return None;
            }
            let n = text.parse::<u32>().ok()?;
            if (1800..=2199).contains(&n)
                || value.is_some_and(|prev| prev.checked_add(1) != Some(n))
            {
                return None;
            }
            next += 1;
            value = Some(n);
        }
        value.filter(|_| next == start + 3)
    }
    let (Some(left), Some(right)) = (edge(first, first.rows - 3), edge(second, 0)) else {
        return false;
    };
    left.checked_add(3) == Some(right)
        && second
            .cells
            .iter()
            .filter(|c| {
                c.row == 0
                    && c.col > 0
                    && c.colspan == 1
                    && c.rowspan == 1
                    && c.text.contains(char::is_alphabetic)
            })
            .take(2)
            .count()
            == 2
}

// Matching gutters are weak evidence when the two sides print different
// periods over the same measures. A lone date (a lease, maturity or
// reporting date in a title) does not define a comparison axis.
pub(super) fn incompatible_periods(left: &Element, right: &Element) -> bool {
    fn periods(table: &Element) -> Option<Vec<(u32, u32, u16)>> {
        let mut rows = BTreeMap::<_, Vec<_>>::new();
        for c in table.cells.iter().filter(|c| c.header) {
            let label = c.text.trim();
            if label.len() == 4
                && let Ok(year @ 1800..=2199) = label.parse::<u16>()
            {
                rows.entry(c.row)
                    .or_default()
                    .push((c.col, c.colspan, year));
            }
        }
        let mut labels = rows
            .into_values()
            .find(|row| row.windows(2).any(|w| w[0].2 != w[1].2))?;
        labels.sort_unstable();
        Some(labels)
    }
    periods(left).is_some_and(|a| periods(right).is_some_and(|b| a != b))
}

fn continuing_columns(
    first: &Element,
    second: &Element,
    heights: &HashMap<u32, f32>,
    numbered: bool,
) -> bool {
    fn labels(c: &Cell) -> (u32, u32, u32, u32, &str) {
        (c.row, c.col, c.rowspan, c.colspan, &c.text)
    }
    let repeated = first
        .cells
        .iter()
        .filter(|c| c.header)
        .map(labels)
        .eq(second.cells.iter().filter(|c| c.header).map(labels));
    let labelled = |e: &Element| {
        e.cells
            .iter()
            .filter(|c| {
                c.header
                    && c.text.chars().any(char::is_alphabetic)
                    && !c.text.chars().any(char::is_numeric)
            })
            .take(2)
            .count()
            >= 2
    };
    if !repeated && incompatible_periods(first, second) {
        return false;
    }
    if repeated && !numbered && !(supported_header(first) && supported_header(second)) {
        return false;
    }
    if (!repeated || numbered)
        && ((!numbered && labelled(first) && labelled(second))
            || heights
                .get(&first.page)
                .is_some_and(|h| first.bbox.bottom() < 0.65 * h)
            || heights
                .get(&second.page)
                .is_some_and(|h| second.bbox.y > 0.35 * h))
    {
        return false;
    }
    let tracks = |e: &Element| {
        let mut boxes = vec![None::<Rect>; e.cols as usize];
        for c in &e.cells {
            if c.colspan != 1 || c.bbox.w <= 0.0 || c.header {
                continue;
            }
            let slot = &mut boxes[c.col as usize];
            *slot = Some(slot.map_or(c.bbox, |bbox| bbox.union(&c.bbox)));
        }
        boxes
    };
    let mut compared = 0;
    for (left, right) in tracks(first).into_iter().zip(tracks(second)) {
        if let (Some(l), Some(r)) = (left, right) {
            let delta = |x: f32, y: f32| {
                ((x - first.bbox.x) / first.bbox.w.max(1.0)
                    - (y - second.bbox.x) / second.bbox.w.max(1.0))
                .abs()
            };
            let shift = delta(l.x, r.x)
                .min(delta(l.cx(), r.cx()))
                .min(delta(l.right(), r.right()));
            if shift
                > (0.03 + first.font_size.max(second.font_size) / first.bbox.w.max(1.0)).min(0.1)
            {
                return false;
            }
            compared += 1;
        }
    }
    compared >= 2 || repeated
}

// OCR estimates type size from ink boxes. A tall line in an equation or
// table can look like a heading on size alone. Use the same block judge
// as searchable scans, keeping independent section and display cues.
fn retain_ocr_role(line: &Element, body: f32) -> bool {
    let text = line.text.trim();
    // The heading judge uses capitalisation. Preserve the rules for
    // scripts where those features are unavailable.
    if text
        .chars()
        .any(|c| c.is_alphabetic() && !c.is_uppercase() && !c.is_lowercase())
    {
        return true;
    }
    if line.role != Role::Heading || text::leader(text) || text::caption_like(text) {
        return false;
    }
    let numbered = text::section_number(text)
        && text
            .split_once(char::is_whitespace)
            .is_some_and(|(_, title)| title.trim_start().starts_with(char::is_uppercase));
    let display = line.font_size >= 1.5 * body.max(1.0)
        && text.starts_with(char::is_uppercase)
        && !text::sentence_end(text)
        && text
            .split_whitespace()
            .filter(|w| w.chars().all(char::is_alphabetic))
            .take(3)
            .count()
            == 3;
    numbered || display
}

#[test]
fn scan_headings_need_support_beyond_ink_height() {
    let mut line = element(1, Role::Heading, Rect::new(10.0, 20.0, 250.0, 21.0));
    line.origin = Origin::Ocr;
    line.font_size = 18.0;
    line.text = "US$ 1445 332 10".into();
    assert!(!retain_ocr_role(&line, 10.0));
    line.text = "County election results".into();
    assert!(retain_ocr_role(&line, 10.0));
    line.font_size = 10.0;
    line.text = "2.6 Results".into();
    assert!(retain_ocr_role(&line, 10.0));
    line.role = Role::Paragraph;
    assert!(!retain_ocr_role(&line, 10.0));
    line.text = "فصل جديد".into();
    assert!(retain_ocr_role(&line, 10.0));
}

// Scans can use the same symbol to introduce a succession of
// sections. Check its repeated position before changing any roles. Line
// height alone is weak evidence near lists, figures and table cells.
fn scan_series(elements: &[Element], index: usize) -> bool {
    let line = &elements[index];
    let size = line.font_size;
    let marker = |e: &Element| {
        let (first, rest) = e.text.trim().split_once(char::is_whitespace)?;
        let mut chars = first.chars();
        let c = chars.next()?;
        (chars.next().is_none()
            && !c.is_alphanumeric()
            && !matches!(c, '-' | '+' | '*' | '•' | '(' | ')' | '|' | '=')
            && rest.trim().starts_with(char::is_uppercase)
            && rest
                .split_whitespace()
                .filter(|s| s.chars().any(char::is_alphabetic))
                .take(3)
                .count()
                == 3)
            .then_some(c)
    };
    let Some(c) = marker(line) else { return false };
    if size <= 0.0 {
        return false;
    }
    let mut above = 0;
    let mut below = 0;
    let mut top = line.bbox.y;
    let mut bottom = line.bbox.bottom();
    let near = |e: &Element| {
        e.page == line.page
            && e.origin == Origin::Ocr
            && e.role == Role::Heading
            && (e.bbox.x - line.bbox.x).abs() <= 0.5 * size
            && (e.font_size - size).abs() <= 0.15 * size
            && marker(e) == Some(c)
    };
    for e in elements[..index].iter().rev().take(32).filter(|e| near(e)) {
        if e.bbox.bottom() + size <= top {
            top = e.bbox.y;
            above += 1;
        }
    }
    for e in elements[index + 1..].iter().take(32).filter(|e| near(e)) {
        if e.bbox.y >= bottom + size {
            bottom = e.bbox.bottom();
            below += 1;
        }
    }
    above + below >= 2
}

// A printed title can be the only prominent text on a cover. A running
// label in a dense body column must also have corroboration below it.
fn scan_opener(elements: &[Element], i: usize, body: f32, width: f32) -> bool {
    let line = &elements[i];
    let s = line.font_size;
    let text = line.text.trim();
    if !text.starts_with(char::is_uppercase)
        || text::caption_like(text)
        || text::leader(text)
        || text::sentence_end(text)
        || text.split_whitespace().nth(1).is_none()
        || text.chars().filter(|c| c.is_alphabetic()).nth(3).is_none()
    {
        return false;
    }
    let Some(after) = elements.get(i + 1).filter(|x| x.page == line.page) else {
        return false;
    };
    let gap = after.bbox.y - line.bbox.bottom();
    if !(0.0..=3.0 * s).contains(&gap)
        || s <= 0.0
        || after.font_size <= 0.0
        || !matches!(after.role, Role::Paragraph | Role::ListItem | Role::Heading)
    {
        return false;
    }
    let aligned = (line.bbox.x - after.bbox.x).abs() <= s;
    let centered =
        (line.bbox.cx() - width * 0.5).abs() < s && (after.bbox.cx() - line.bbox.cx()).abs() < s;
    let display = s >= 1.15 * body && s >= 1.2 * after.font_size;
    let separated = elements[..i].last().is_none_or(|prev| {
        prev.page != line.page
            || prev.role == Role::Picture
            || line.bbox.y >= prev.bbox.bottom() + s
    });
    (display && centered && separated)
        || (line.bold
            && aligned
            && separated
            && after.role == Role::Paragraph
            && !after.bold
            && after.text.chars().count() > 2 * text.chars().count()
            && line.bbox.w < after.bbox.w
            && display)
}

pub fn reconstruct(input: &DocumentInput) -> Document {
    observe(input, |_, _| {})
}

pub fn observe(
    input: &DocumentInput,
    mut record: impl FnMut(&Element, &super::traits::Traits),
) -> Document {
    let directions: Vec<_> = input.pages.iter().map(turns::direction).collect();
    let reading: Vec<_> = input
        .pages
        .iter()
        .zip(&directions)
        .map(|(p, &d)| turns::reading(p, d))
        .collect();
    let stats = DocStats::measure(reading.iter().map(|p| p.as_ref()));
    let body = stats.body;
    let mut tally = Tally::default();
    let mut elements: Vec<Element> = Vec::new();
    let mut flows: Vec<(u32, u32)> = Vec::new();
    let mut routing = Vec::new();
    let mut margins = Vec::new();
    let views: Vec<&PageInput> = reading.iter().map(|page| page.as_ref()).collect();
    let typed = super::typewriter::pages(&views, &input.fonts);
    let fonts = super::typewriter::code_fonts(&views, &input.fonts);
    let proportional: Vec<Font> = input
        .fonts
        .iter()
        .map(|font| Font {
            mono: false,
            ..font.clone()
        })
        .collect();
    let suspect_fonts = decoding::suspect_fonts(input);
    let bookmarks = super::bookmarks::by_page(&input.outline);
    let counters = flanked_counters(&views);
    let mut sections = HashSet::new();
    for (at, ((page, typed), counter)) in reading.iter().zip(typed).zip(counters).enumerate() {
        let view = optical::Flow::from(page);
        let ctx = view.context(if typed { &proportional } else { &fonts }, &stats);
        let mut result = page_elements(
            &ctx,
            super::numbering::nearby(&views, at, 2),
            counter,
            &mut tally,
            !decoding::suspect_slots(page, &suspect_fonts).is_empty(),
            bookmarks.get(&page.number),
        );
        let prose = view.context(&proportional, &stats);
        if let Some(starts) = testimony::refine(
            &prose,
            &mut result,
            &input.fonts,
            super::numbering::nearby(&views, at, 6),
        ) {
            sections.extend(starts.into_iter().map(|word| (page.number, word)));
        }
        super::examples::notebook(&mut result.elements, &mut result.flows);
        bands::order(page, &mut result);
        let start = elements.len();
        for (index, (mut e, flow)) in result.elements.into_iter().zip(result.flows).enumerate() {
            e.id = format!("p{}-e{index}", page.number);
            elements.push(e);
            // Keep frame IDs distinct through cell grouping above. At
            // paragraph continuation a slide ends the flow, even if
            // the next panel or page begins with a lowercase letter.
            flows.push((page.number, if result.framed { u32::MAX } else { flow }));
        }
        margins.push(margin_rows(page, &elements[start..], start));
        routing.push(result.route);
    }
    let heights: HashMap<u32, f32> = reading.iter().map(|p| (p.number, p.height)).collect();
    let page_count = input.pages.len();

    // Compare complete physical rows, including labels split from their values.
    let mut anchored_folios = HashSet::new();
    for (at, rows) in margins.iter().enumerate() {
        for (row, indices) in rows {
            let supported = row.supported(at, page_count, |i| {
                // Rows are sorted by vertical centre. Only the nearest baseline
                // on a physical page can corroborate this one.
                let others = &margins[i];
                let k = others.partition_point(|(other, _)| other.y < row.y);
                others[k.saturating_sub(1)..others.len().min(k + 1)]
                    .iter()
                    .map(|(other, _)| other)
                    .min_by(|a, b| (a.y - row.y).abs().total_cmp(&(b.y - row.y).abs()))
            });
            if supported {
                for &index in indices {
                    let e = &mut elements[index];
                    e.role = row.role(&e.text);
                    if e.role == Role::PageNumber {
                        anchored_folios.insert(index);
                    }
                }
            }
        }
    }

    shifted_folios(&views, &mut elements, &anchored_folios);
    let sheets: HashMap<u32, (f32, f32)> = input
        .pages
        .iter()
        .map(|page| (page.number, (page.width, page.height)))
        .collect();
    let words: HashMap<u32, &[Word]> = reading
        .iter()
        .map(|page| (page.number, page.words.as_slice()))
        .collect();
    let faces: Vec<u32> = elements
        .iter()
        .map(|element| {
            let mut fonts: BTreeMap<u32, usize> = BTreeMap::new();
            for word in &element.words {
                if let Some(word) = words
                    .get(&element.page)
                    .and_then(|words| words.get(*word as usize))
                {
                    *fonts.entry(word.font).or_default() += word.text.len();
                }
            }
            fonts
                .into_iter()
                .max_by_key(|(_, letters)| *letters)
                .map_or(u32::MAX, |(font, _)| font)
        })
        .collect();
    let guided: HashSet<u32> = input
        .pages
        .iter()
        .filter(|page| page.regions.is_some())
        .map(|page| page.number)
        .collect();
    let supported: HashSet<usize> = elements
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            (e.origin == Origin::Ocr
                && e.role == Role::Heading
                && !guided.contains(&e.page)
                && (scan_series(&elements, i)
                    || scan_opener(&elements, i, body, sheets[&e.page].0)))
            .then_some(i)
        })
        .collect();
    for (index, traits) in super::traits::measure(&elements, &sheets, &faces, body, |_| true) {
        let element = &mut elements[index];
        record(element, &traits);
        if guided.contains(&element.page)
            || (element.role == Role::Heading
                && element
                    .words
                    .first()
                    .is_some_and(|&i| sections.contains(&(element.page, i))))
            || (element.origin == Origin::Ocr
                && (supported.contains(&index) || retain_ocr_role(element, body)))
        {
            continue;
        }
        let likely = super::judge::heading(&traits);
        if likely > HEADING && element.role != Role::Heading {
            element.role = Role::Heading;
            element.level = None;
        } else if likely <= HEADING && element.role == Role::Heading {
            // Markdown has no font size. A display line can retain emphasis
            // when the heading judge leaves it out of the section tree.
            element.display =
                element.origin == Origin::Ocr && element.font_size >= 1.15 * body.max(1.0);
            element.role = if text::list_marker(&element.text).is_some() {
                Role::ListItem
            } else {
                Role::Paragraph
            };
        }
    }

    let mut start = 0;
    for page in &reading {
        let end = start
            + elements[start..]
                .iter()
                .take_while(|e| e.page == page.number)
                .count();
        if page.regions.is_none() {
            super::outline::reconcile(&mut elements[start..end], &faces[start..end], &page.rules);
        }
        if let Some(items) = bookmarks.get(&page.number) {
            items.apply(&mut elements[start..end]);
        }
        start = end;
    }

    let declared = elements
        .iter()
        .filter(|e| e.evidence == Evidence::Declared)
        .count();
    // A rich, multi-level outline is the author's own list of headings. A
    // body-size line it does not name, smaller than every heading it does
    // name, is a lead-in label.
    let floor = elements
        .iter()
        .filter(|e| e.evidence == Evidence::Declared)
        .map(|e| e.font_size)
        .fold(f32::INFINITY, f32::min);
    let deep = input.outline.iter().any(|o| o.level >= 2);
    if declared >= 8 && deep {
        for e in elements.iter_mut().filter(|e| {
            e.role == Role::Heading
                && e.evidence != Evidence::Declared
                && e.font_size <= 1.05 * body
                && e.font_size < 0.95 * floor
                && !text::section_number(&e.text)
        }) {
            e.role = Role::Paragraph;
            e.level = None;
        }
    }

    // Heading levels from recurring sizes; the largest rare size at the start
    // of the document is its title.
    let rounded = |size: f32| (size * 2.0).round() / 2.0;
    let mut uses: HashMap<i32, usize> = HashMap::new();
    for e in elements
        .iter()
        .filter(|e| e.role == Role::Heading && e.level.is_none())
    {
        if e.font_size >= 1.15 * body {
            *uses.entry((e.font_size * 2.0).round() as i32).or_default() += 1;
        }
    }
    let mut sizes: Vec<f32> = uses.keys().map(|k| *k as f32 / 2.0).collect();
    sizes.sort_by(|a, b| b.total_cmp(a));
    let largest = sizes.first().copied();
    let title_index = elements.iter().position(|e| {
        e.role == Role::Heading
            && e.level.is_none()
            && e.page <= 2
            && page_count >= 2
            && Some(rounded(e.font_size)) == largest
            && e.font_size >= 1.5 * body
            && uses
                .get(&((e.font_size * 2.0).round() as i32))
                .copied()
                .unwrap_or(0)
                <= 2
    });
    if let Some(index) = title_index {
        elements[index].role = Role::Title;
    }
    // Establish repeated display styles before numbering or title grouping can
    // turn one heading into two apparent witnesses.
    super::outline::repeated_headings(&mut elements, &faces);
    super::outline::grade(&mut elements, page_count, title_index.is_some());

    super::typewriter::callouts(&mut elements);

    // A paragraph cut by a column or page break continues in the next one.
    let mut break_words = HashSet::new();
    let body_indices: Vec<usize> = (0..elements.len())
        .filter(|&i| !elements[i].role.furniture())
        .collect();
    for pair in body_indices.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if flows[a] == flows[b] || flows[a].1 == u32::MAX || flows[b].1 == u32::MAX {
            continue;
        }
        let (first, second) = (&elements[a], &elements[b]);
        if matches!(first.role, Role::Paragraph | Role::ListItem)
            && second.role == Role::Paragraph
            && (first.font_size - second.font_size).abs() <= 0.5
            && !terminal(&first.text)
            && !sentence_end(&first.text)
            && first.text.chars().count() >= 40
            && (second.text.chars().next().is_some_and(char::is_lowercase)
                || first.text.ends_with([',', '-'])
                || solid(&first.text, &second.text))
        {
            let last = first.text.split_whitespace().next_back().unwrap_or("");
            let next = second.text.split_whitespace().next().unwrap_or("");
            if ends_with_break_hyphen(last) {
                if keep_hyphen(&stats, last, false, next) {
                    tally.hyphens_kept += 1;
                } else {
                    elements[a].text.pop();
                    let len = elements[a].text.len() as u32;
                    for span in &mut elements[a].spans {
                        span.end = span.end.min(len);
                        span.start = span.start.min(span.end);
                    }
                    tally.hyphens_removed += 1;
                }
                elements[a].tight = true;
                // A fragment may itself spell a common short word. Keep the
                // original slots even if a later expansion splits a block.
                if let Some(&slot) = elements[a].words.last() {
                    break_words.insert((elements[a].page, slot));
                }
                if let Some(&slot) = elements[b].words.first() {
                    break_words.insert((elements[b].page, slot));
                }
            }
            elements[a].continues = true;
        }
    }

    // A table that fills the end of one page and resumes at the top of the
    // next with the same columns is one table.
    for pair in body_indices.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (first, second) = (&elements[a], &elements[b]);
        if first.role == Role::Table
            && second.role == Role::Table
            && second.page == first.page + 1
            && first.cols == second.cols
            && first.cols >= 2
            && (first.bbox.x - second.bbox.x).abs() <= 0.04 * first.bbox.w.max(1.0) + 6.0
            && (first.bbox.w - second.bbox.w).abs() <= 0.1 * first.bbox.w.max(1.0)
        {
            let numbered = numbered_records(first, second);
            if continuing_columns(first, second, &heights, numbered) {
                elements[a].continues = true;
                if numbered {
                    for c in elements[b].cells.iter_mut().filter(|c| c.row == 0) {
                        c.header = false;
                    }
                }
            }
        }
    }

    // Exact accounting: every word once, every character once.
    let mut seen: Vec<Vec<u8>> = input
        .pages
        .iter()
        .map(|p| vec![0u8; p.words.len()])
        .collect();
    let page_index: HashMap<u32, usize> = input
        .pages
        .iter()
        .enumerate()
        .map(|(i, p)| (p.number, i))
        .collect();
    fields::separate(
        &mut elements,
        &body_indices,
        &views,
        &page_index,
        &input.fonts,
    );
    if directions.iter().any(|d| *d != 0) {
        for element in &mut elements {
            let Some(&i) = page_index.get(&element.page) else {
                continue;
            };
            let view = |r| turns::display(r, &reading[i], directions[i]);
            element.bbox = view(element.bbox);
            for cell in &mut element.cells {
                cell.bbox = view(cell.bbox);
            }
        }
        for (i, route) in routing.iter_mut().enumerate() {
            for rect in &mut route.regions {
                *rect = turns::display(*rect, &reading[i], directions[i]);
            }
        }
    }
    // The bar outlines are in displayed coordinates. Keep ordinary table
    // reconstruction and cross-page continuation independent of them.
    panels::expand(&mut elements, &input.pages, &page_index, &input.fonts);
    bars::expand(&mut elements, &input.pages, &page_index, &input.fonts);
    detail::expand(&mut elements, &input.pages, &page_index);
    facets::expand(&mut elements, &input.pages, &page_index, &input.fonts);
    totals::expand(&mut elements, &input.pages, &page_index, &input.fonts);
    titles::expand(&mut elements, &input.pages, &page_index, &input.fonts);
    // Only settled paragraph owners may supply or receive spacing evidence.
    for group in elements.chunk_by_mut(|a, b| a.page == b.page) {
        if let Some(&i) = page_index.get(&group[0].page)
            && directions[i] == 0
        {
            spacing::restore(&input.pages[i], group, &input.fonts, &break_words);
        }
    }
    let mut chars_out = 0u64;
    for e in &elements {
        let Some(&page) = page_index.get(&e.page) else {
            continue;
        };
        let refs: Box<dyn Iterator<Item = &u32>> = if e.cells.is_empty() {
            chars_out += non_space_chars(&e.text);
            Box::new(e.words.iter())
        } else {
            chars_out += e
                .cells
                .iter()
                .map(|c| non_space_chars(&c.text))
                .sum::<u64>();
            Box::new(e.cells.iter().flat_map(|c| c.words.iter()))
        };
        for &word in refs {
            if let Some(count) = seen[page].get_mut(word as usize) {
                *count = count.saturating_add(1);
            }
        }
    }
    let chars_in: u64 = input
        .pages
        .iter()
        .flat_map(|p| p.words.iter())
        .map(|w| non_space_chars(&w.text))
        .sum();

    for (order, e) in elements.iter_mut().enumerate() {
        e.order = order as u32;
    }
    let mut roles = BTreeMap::new();
    for e in &elements {
        *roles.entry(e.role.name().to_owned()).or_insert(0u32) += 1;
    }
    let mut tiers = BTreeMap::new();
    for route in &routing {
        *tiers.entry(route.tier.name().to_owned()).or_insert(0u32) += 1;
    }
    let pages = input
        .pages
        .iter()
        .zip(&routing)
        .map(|(p, r)| PageSummary {
            number: p.number,
            width: p.width,
            height: p.height,
            words: p.words.len() as u32,
            tier: r.tier,
        })
        .collect();
    Document {
        schema: SCHEMA.to_owned(),
        reading_figures: Vec::new(),
        format: input.format.clone(),
        stats: Stats {
            pages: page_count as u32,
            words: input.pages.iter().map(|p| p.words.len() as u32).sum(),
            elements: elements.len() as u32,
            body_font_size: body,
            line_pitch: stats.pitch,
            unassigned_words: seen.iter().flatten().filter(|c| **c == 0).count() as u32,
            duplicated_words: seen.iter().flatten().filter(|c| **c > 1).count() as u32,
            chars_in,
            chars_out,
            hyphens_removed: tally.hyphens_removed,
            hyphens_kept: tally.hyphens_kept,
            roles,
            tiers,
        },
        pages,
        elements,
        routing,
    }
}

#[test]
fn infer_the_boundary_between_wrapped_labels_and_amounts() {
    fn read(header: u32, span: u32, first: &str) -> Vec<bool> {
        let mut t = element(1, Role::Table, Rect::default());
        t.cols = 3;
        t.rows = 4;
        for (i, text) in [
            first, "East", "West", "Period", "Net", "Tax", "Parts", "$30.00", "$5.00", "Labor",
            "$20.00", "$3.00",
        ]
        .iter()
        .enumerate()
        {
            let row = i as u32 / 3;
            if span > 1 && (2..1 + span).contains(&row) && i % 3 == 0 {
                continue;
            }
            t.cells.push(Cell {
                legend_col: None,
                row,
                col: i as u32 % 3,
                rowspan: if i == 3 { span } else { 1 },
                colspan: 1,
                header: row < header,
                text: text.to_string(),
                bbox: Rect::default(),
                words: vec![],
                spans: vec![],
            });
        }
        settle_body_boundary(&mut t, false);
        t.cells
            .iter()
            .filter(|c| c.col == 1)
            .map(|c| c.header)
            .collect()
    }
    assert_eq!(read(1, 1, ""), [true, true, false, false]);
    assert_eq!(read(3, 1, "Item"), [true, true, false, false]);
    assert_eq!(read(1, 2, ""), [true, false, false, false]);
    assert_eq!(read(1, 1, "Item"), [true, false, false, false]);
}

#[cfg(test)]
mod scan_role_tests {
    use super::*;

    fn line(text: &str, y: f32) -> Element {
        let mut e = element(1, Role::Heading, Rect::new(36., y, 180., 14.));
        e.origin = Origin::Ocr;
        e.text = text.into();
        e.font_size = 14.;
        e
    }

    #[test]
    fn separated_symbol_openers_require_same_page_and_alignment() {
        let mut page = [
            line("◆ Terms of delivery", 20.),
            line("◆ Time of payment", 90.),
            line("◆ Method of collection", 160.),
        ];
        for i in 0..page.len() {
            assert!(scan_series(&page, i));
        }
        page[2].page = 2;
        assert!(!scan_series(&page, 0));
        page[2].page = 1;
        page[2].bbox.x += 20.;
        assert!(!scan_series(&page, 1));
        for (i, entry) in page.iter_mut().enumerate() {
            entry.bbox.x = 40.;
            entry.bbox.y = i as f32 * 15.;
        }
        assert!(!scan_series(&page, 1));
    }

    #[test]
    fn larger_opener_needs_space_and_a_compatible_column() {
        let mut head = line("Monthly summary", 40.);
        head.bold = true;
        let mut body = line(
            "This paragraph gives the exact amount received for every order.",
            60.,
        );
        body.role = Role::Paragraph;
        body.font_size = 10.;
        body.bbox.w = 410.;
        let mut page = [head, body];
        assert!(scan_opener(&page, 0, 10., 610.));
        page[1].bbox.x = 265.;
        assert!(!scan_opener(&page, 0, 10., 610.));
        page[1].bbox.x = 36.;
        page[1].bbox.y = 25.;
        assert!(!scan_opener(&page, 0, 10., 610.));
    }
}
