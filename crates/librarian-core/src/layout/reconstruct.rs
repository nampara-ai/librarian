//! Orchestration: per-page segmentation, document-level passes (page furniture,
//! declared headings, heading levels, continuation) and exact accounting.
mod compare;
mod fields;
mod optical;
use super::blocks::{Draft, cell_text, figure_text, flow_blocks, flow_with_bookmarks};
use super::finder::Sheet;
use super::geom::union_all;
use super::guide::finer;
use super::labels::Label;
use super::lattice::grids;
use super::regions::Node;
use super::tables::refine::{split_columns, split_rows};
use super::tables::{TableNode, from_grid};
use super::text::{
    Ctx, DocStats, Join, Line, ends_with_break_hyphen, keep_hyphen, non_space_chars, sentence_end,
    solid, terminal,
};
use super::*;
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

const HEADING: f32 = 0.45;
const RULED: f32 = 0.1;
const UNRULED: f32 = 0.3;
const WIDER: f32 = 1.03;
const COVERED: f32 = 0.9;
const HAIR: f32 = 0.0007;

pub(super) fn element(page: u32, role: Role, bbox: Rect) -> Element {
    Element {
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
        formula: None,
        rows: 0,
        cols: 0,
        chart: None,
        continues: false,
        tight: false,
        stacked: false,
        contents: false,
        repeated: false,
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

fn contents_entry(
    ctx: &Ctx,
    page: u32,
    entry: &super::contents::Entry,
    tally: &mut Tally,
) -> Element {
    let lines: Vec<&Line> = entry.lines.iter().collect();
    let composed = text::compose(ctx, &lines, Join::Flow);
    tally.hyphens_kept += composed.hyphens_kept;
    tally.hyphens_removed += composed.hyphens_removed;
    let area = union_all(lines.iter().map(|line| line.bbox));
    let mut e = element(page, Role::ListItem, area);
    e.text = composed.text;
    e.spans = composed.spans;
    e.level = Some(entry.level);
    e.font_size = lines[0].size;
    e.bold = lines.iter().all(|line| line.bold);
    e.words = lines.iter().flat_map(|line| line.words.clone()).collect();
    e.contents = true;
    e.evidence = Evidence::Geometry;
    e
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

/// The head or the foot of a page that runs over the pages. Lines one above the
/// other are one element, and the number of the page is one of its own.
fn running_lines(ctx: &Ctx, foot: bool, tally: &mut Tally) -> Vec<Element> {
    let lines = ctx.stats.running.get(&ctx.page.number);
    let mut stacks: Vec<(Vec<u32>, Rect, bool)> = Vec::new();
    for line in lines.into_iter().flatten().filter(|line| line.foot == foot) {
        let area = union_all(line.words.iter().map(|id| ctx.word(*id).bbox));
        let above = stacks
            .iter_mut()
            .rev()
            .find(|(_, over, counter)| !counter && !line.counter && over.overlap_x(&area) > 0.0);
        match above {
            Some((words, over, _)) => {
                words.extend(&line.words);
                *over = over.union(&area);
            }
            None => stacks.push((line.words.clone(), area, line.counter)),
        }
    }
    stacks.sort_by(|a, b| a.1.y.total_cmp(&b.1.y).then(a.1.x.total_cmp(&b.1.x)));
    let mut elements = Vec::new();
    for (words, _, counter) in stacks {
        for draft in flow_blocks(ctx, &words) {
            let mut e = from_draft(ctx.page.number, draft, tally);
            e.role = match (counter, foot) {
                (true, _) => Role::PageNumber,
                (false, true) => Role::Footer,
                (false, false) => Role::Header,
            };
            elements.push(e);
        }
    }
    elements
}

/// Whether the last line of a paragraph breaks off for want of room: the first
/// word of the next page does not fit behind it.
fn overflows(first: &Element, second: &Element, words: &HashMap<u32, &[Word]>) -> bool {
    let word = |e: &Element, id: &u32| words.get(&e.page)?.get(*id as usize);
    let of = |e: &Element| -> Vec<Rect> {
        let words = e.words.iter().filter_map(|id| word(e, id));
        words.map(|w| w.bbox).collect()
    };
    let (above, below) = (of(first), of(second));
    let (Some(start), Some(last), Some(next)) = (above.first(), above.last(), below.first()) else {
        return false;
    };
    let size = first.font_size.max(1.0);
    let lines = last.y > start.bottom() && below.last().is_some_and(|w| w.y > next.bottom());
    let open = first
        .text
        .ends_with(|c: char| c.is_alphanumeric() || ")’”".contains(c));
    // Blocks on one page can be apart for another reason.
    lines
        && open
        && second.page > first.page
        && first.bold == second.bold
        && second.text.starts_with(char::is_alphanumeric)
        && text::list_marker(&second.text).is_none()
        && !text::section_number(&second.text)
        && last.right() + 0.25 * size + next.w > first.bbox.right()
}

/// Parts of one region that turned out to be no headings are one block again.
/// The line on which the file set the second apart begins a new line.
fn rejoin(elements: &mut Vec<Element>, flows: &mut Vec<(u32, u32)>, parted: &HashSet<(u32, u32)>) {
    let mut kept: Vec<Element> = Vec::with_capacity(elements.len());
    let mut places = Vec::with_capacity(flows.len());
    for (element, place) in elements.drain(..).zip(flows.drain(..)) {
        let first = element.words.first().map(|&word| (element.page, word));
        let cut = first.is_some_and(|first| parted.contains(&first));
        match kept.last_mut() {
            Some(above)
                if cut
                    && places.last() == Some(&place)
                    && above.role == element.role
                    && !matches!(element.role, Role::Title | Role::Heading) =>
            {
                above.text.push('\n');
                let shift = above.text.len() as u32;
                above.text.push_str(&element.text);
                above
                    .spans
                    .extend(element.spans.into_iter().map(|span| Span {
                        start: span.start + shift,
                        end: span.end + shift,
                        ..span
                    }));
                above.bbox = above.bbox.union(&element.bbox);
                above.words.extend(element.words);
                above.bold &= element.bold;
            }
            _ => {
                kept.push(element);
                places.push(place);
            }
        }
    }
    *elements = kept;
    *flows = places;
}

/// Whether the type that the file sets over a photograph is text of the page: titles
/// and sentences, not the small labels of a map.
fn set_over(ctx: &Ctx, words: &[u32]) -> bool {
    if words.is_empty() || (words.iter()).any(|id| ctx.word(*id).origin != Origin::Native) {
        return false;
    }
    let body = ctx.stats.body;
    let (mut text, mut all) = (0, 0);
    for line in super::text::lines_from(ctx, words) {
        let letters = line.text(ctx).chars().filter(|c| c.is_alphabetic()).count();
        // Chinese and Japanese lines have no blanks between their words.
        let sentence =
            line.size >= 0.8 * body && letters >= 12 && line.words.len().max(letters / 6) >= 5;
        let title = line.size >= 1.3 * body && letters >= 4;
        text += if sentence || title { letters } else { 0 };
        all += letters;
    }
    text > 0 && 5 * text >= 3 * all
}

fn picture(ctx: &Ctx, bbox: Rect, words: Vec<u32>, tally: &mut Tally) -> Element {
    let mut e = element(ctx.page.number, Role::Picture, bbox);
    let composed = figure_text(ctx, &words);
    tally.hyphens_kept += composed.hyphens_kept;
    tally.hyphens_removed += composed.hyphens_removed;
    e.text = composed.text;
    e.spans = composed.spans;
    let mut sizes: Vec<f32> = words.iter().map(|id| ctx.word(*id).size).collect();
    e.font_size = super::geom::median(&mut sizes);
    e.words = words;
    e
}

/// Many words that fill their place are a text. The lettering of a drawing is
/// sparse.
fn dense(ctx: &Ctx, words: &[u32], place: &Rect) -> bool {
    let ink: f32 = words.iter().map(|id| ctx.word(*id).bbox.area()).sum();
    words.len() > 25 && ink > 0.12 * place.area()
}

/// Keep currency rows in the body. Column names may extend onto one or
/// two lines above a stable run of numeric rows, even in an unruled table.
fn settle_body_boundary(table: &mut Element, grouped: bool) {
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
        // A complete header followed by a text record and two amounts
        // also occurs in status reports. Require a sign of a broken label
        // or a group heading before absorbing any extra lines.
        if bands[head - 1].filled == table.cols as usize
            && !grouped
            && !table
                .cells
                .iter()
                .any(|c| c.header && c.text.trim_end().ends_with('-'))
        {
            return;
        }
        while end < head + 2 {
            let b = bands[end];
            if b.filled == 0 || b.unsuitable || 4 * b.words < 3 * b.filled {
                break;
            }
            end += 1;
        }
        if bands[end - 1].filled < 2
            || !bands[end..end + 2]
                .iter()
                .all(|b| b.numbers >= 2 && 2 * b.numbers >= b.values)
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
    // A repaired column span supplies no new evidence about body rows.
    let grouped = table.cells.iter().any(|c| c.header && c.colspan > 1);
    super::tables::tiers::restore(ctx, &mut table);
    super::tables::spans::spread(ctx, &mut table);
    super::tables::bounds::align(ctx, &mut table);
    let mut e = element(page, Role::Table, table.bbox);
    e.rows = table.rows;
    e.cols = table.cols;
    e.confidence = table.confidence;
    e.evidence = if table.modelled && table.words().any(|id| super::tags::celled(ctx.page, id)) {
        Evidence::Declared
    } else if table.modelled {
        Evidence::Model
    } else if table.ruled {
        Evidence::Ruling
    } else {
        Evidence::Layout
    };
    e.font_size = ctx.stats.body;
    for cell in table.cells {
        // Rotated header text reads in the order it was written.
        let rotated = !cell.words.is_empty() && cell.words.iter().all(|id| ctx.word(*id).rotated);
        let composed = if rotated {
            let mut ids = cell.words.clone();
            ids.sort_unstable();
            super::text::Composed {
                text: ids
                    .iter()
                    .map(|id| ctx.word(*id).text.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
                ..Default::default()
            }
        } else {
            cell_text(ctx, &cell.words)
        };
        tally.hyphens_removed += composed.hyphens_removed;
        tally.hyphens_kept += composed.hyphens_kept;
        e.cells.push(Cell {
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
        settle_body_boundary(&mut e, grouped);
        // Classify headers on the original grid. Separating a section label
        // from its first record can remove support for a multi-row heading.
        super::tables::printed_groups::restore(ctx, &mut e);
        super::tables::paired_rows::separate(ctx, &mut e);
    }
    let mut rows: BTreeMap<u32, Vec<&str>> = BTreeMap::new();
    for cell in &e.cells {
        rows.entry(cell.row).or_default().push(&cell.text);
        e.words.extend(cell.words.iter().copied());
    }
    e.text = rows
        .values()
        .map(|cells| cells.join(" | "))
        .collect::<Vec<_>>()
        .join("\n");
    e
}

/// Merge rectangles that overlap or touch into regions.
fn merge_rects(rects: &[Rect], slack: f32) -> Vec<Rect> {
    let mut regions: Vec<Rect> = Vec::new();
    for rect in rects
        .iter()
        .filter(|r| r.finite() && r.w > 0.0 && r.h > 0.0)
    {
        let mut merged = *rect;
        loop {
            let grown = merged.grow(slack);
            match regions
                .iter()
                .position(|r| grown.overlap_x(r) > 0.0 && grown.overlap_y(r) > 0.0)
            {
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
    /// The blocks of the regions of the layout model, by their first word: what
    /// the type alone makes of one, and whether the model saw it as one with the
    /// block above it.
    typed: Vec<(u32, Role, bool)>,
    route: Route,
}

/// A numbered illustration interrupts the surrounding columns. Keep its
/// panel rows and attached labels at the caption, retaining each source box.
fn order_captioned_panels(
    elements: &mut Vec<Element>,
    flows: &mut Vec<u32>,
    groups: &[(Rect, Rect)],
    ctx: &Ctx,
) {
    if groups.is_empty() {
        return;
    }
    let mut order: Vec<_> = (0..elements.len()).map(|i| (i, 0i8, 0usize)).collect();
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
        let Some((label, rest)) = super::labels::label(&word.text) else {
            continue;
        };
        if label == Label::Other || !available[index] {
            continue;
        }
        let rest = rest.trim_start_matches(['.', ':']);
        let numbered = if rest.is_empty() {
            page.words
                .get(index + 1)
                .is_some_and(|next| super::labels::number(&next.text))
        } else {
            super::labels::number(rest)
        };
        let starts_line = !page.words.iter().any(|other| {
            other.bbox.overlap_y(&word.bbox) > 0.5 * word.bbox.h
                && other.bbox.right() <= word.bbox.x
                && word.bbox.x - other.bbox.right() < 2.0 * word.size
        });
        if numbered && starts_line {
            captions.push((word.bbox, label == Label::Figure));
        }
    }
    captions
}

pub(super) fn in_flow(page: &PageInput) -> impl Fn(&Word) -> bool + '_ {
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
    for page in &reading {
        let view = optical::Flow::from(page);
        let ctx = view.context(&input.fonts, &stats);
        let mut available: Vec<bool> = ctx.page.words.iter().map(in_flow(ctx.page)).collect();
        for id in super::numbering::line_numbers(&ctx, &available) {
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

fn page_elements(
    ctx: &Ctx,
    tally: &mut Tally,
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
    let numbering = super::numbering::line_numbers(ctx, &available);
    let running = ctx.stats.running.get(&number).into_iter().flatten();
    for &id in numbering.iter().chain(running.flat_map(|line| &line.words)) {
        available[id as usize] = false;
        taken[id as usize] = true;
    }
    let mut atoms: Vec<Node> = Vec::new();
    let mut uncertain_tables: Vec<Rect> = Vec::new();

    // 0. Charts whose data was read from the drawing.
    let open: Vec<bool> = page
        .words
        .iter()
        .zip(available.iter().zip(&taken))
        .map(|(w, (&free, &taken))| {
            free || (w.rotated
                && !taken
                && w.bbox.finite()
                && visible.contains_center(&w.bbox)
                && page.readable(w, ocr_layer))
        })
        .collect();
    let drawn = super::charts::claim(ctx, &open);
    for (at, chart) in drawn.iter().enumerate() {
        for &id in chart.title.iter().chain(&chart.words) {
            available[id as usize] = false;
            taken[id as usize] = true;
        }
        atoms.push(Node::Chart(chart.whole(ctx), at));
    }
    // Rules, shades and shapes of a chart are not those of a table or a figure.
    let charted = |r: &Rect| {
        drawn
            .iter()
            .any(|d| d.rect.intersection_area(&r.grow(0.5)) > 0.5 * r.grow(0.5).area())
    };

    let listed = super::contents::claim(ctx, &available);
    for (at, list) in listed.iter().enumerate() {
        for line in list.entries.iter().flat_map(|entry| &entry.lines) {
            for &id in &line.words {
                available[id as usize] = false;
                taken[id as usize] = true;
            }
        }
        atoms.push(Node::Contents(list.rect, at));
    }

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
                let first = text.split_whitespace().next().unwrap_or("");
                super::labels::label(first).is_some_and(|(label, _)| label == Label::Figure)
                    && super::text::caption_like(&text)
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
        if region.area() < 0.0015 * page_area || charted(&region) {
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
    let grids = grids(page, &captions);
    // A few words read in a logo or a chart do not make the page a scan.
    let read = page
        .words
        .iter()
        .filter(|w| w.origin == Origin::Ocr)
        .count();
    let learned = page.regions.is_none() && !ocr_layer && 2 * read <= page.words.len();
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
    for region in super::tags::tables(page) {
        if let Some(table) = super::tables::shaped::declared(ctx, &region, &available) {
            for id in table.words() {
                available[id as usize] = false;
                taken[id as usize] = true;
            }
            table_boxes.push(table.bbox);
            atoms.push(Node::Table(table));
        }
    }
    let declared = table_boxes.len();
    for region in page.regions.iter().flatten().filter(|r| r.spelled()) {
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
    let proposed = table_boxes.len();
    for (index, grid) in grids.iter().enumerate() {
        if table_boxes[..proposed]
            .iter()
            .any(|t| t.intersection_area(&grid.bbox) > 0.5 * grid.bbox.area())
            // Rules that cut through a table the author declared frame the page.
            || table_boxes[..declared].iter().any(|t| {
                t.intersection_area(&grid.bbox) > 0.1 * t.area().min(grid.bbox.area())
            })
            || charted(&grid.bbox)
        {
            continue;
        }
        let mut check_occupancy = false;
        let mut wider: Vec<usize> = Vec::new();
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
        let drawn = grid.solid && grid.rows >= 2 && grid.cols >= 2;
        if let Some(sheet) = &sheet {
            let held: Vec<usize> = (0..total)
                .filter(|&i| available[i] && grid.bbox.contains_center(&page.words[i].bbox))
                .collect();
            let mean = held.iter().map(|&i| expected[i]).sum::<f32>() / held.len().max(1) as f32;
            // A form can have an entire column left blank for the reader.
            // For one band between rules with a numbered table caption, let
            // framed() verify the header gaps and repeated row alignment.
            let captioned_band = grid.rows_only && grid.rows == 1 && caption == Some(false);
            if !drawn && !captioned_band && mean < if grid.rows_only { UNRULED } else { RULED } {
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
            for (index, (field, &inside)) in fields.iter().zip(&inside).enumerate() {
                if 2 * inside > held.len().min(field.words) {
                    gathered += field.words;
                    covered += inside;
                    if inside < field.words {
                        wider.push(index);
                    }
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
            if !drawn && gathered as f32 >= held.len() as f32 * WIDER {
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
        if grid.rows_only && (rivalled || super::guide::crosses_tables(page, &grid.bbox))
            || super::panes::straddles(page, &grid.bbox)
        {
            continue;
        }
        let pictured = page.regions.iter().flatten().any(|r| {
            r.kind.pictorial() && r.bbox.intersection_area(&grid.bbox) > 0.6 * grid.bbox.area()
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
        // A drawn grid with text in its cells lies on a background.
        let printed = drawn
            && 2 * grid
                .cells
                .iter()
                .filter(|cell| {
                    (0..total)
                        .any(|i| available[i] && cell.rect.contains_center(&page.words[i].bbox))
                })
                .count()
                > grid.cells.len();
        if !printed
            && figures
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
                        field.bbox.intersection_area(&grid.bbox) > 0.6 * grid.bbox.area()
                    }))
            })
        {
            split_columns(ctx, &mut table);
            if grid.stacked || finer(page, &table) {
                split_rows(ctx, &mut table);
            }
            super::tables::packed::unpack(ctx, &mut table);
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
            if let Some(sheet) = &sheet
                && grid.solid
            {
                let free = |id: u32| {
                    let at = &page.words[id as usize].bbox;
                    available[id as usize]
                        && !grids.iter().enumerate().any(|(other, g)| {
                            // One row of boxes is a row of this table, not a rival.
                            other != index
                                && (g.rows > 1 || g.cols == 1)
                                && g.bbox.contains_center(at)
                        })
                };
                let readings: Vec<_> = wider
                    .iter()
                    .flat_map(|&field| super::tables::open::from_field(ctx, sheet, &fields[field]))
                    .collect();
                super::tables::widen::widen(ctx, &mut table, &readings, &free);
                super::tables::widen::crowned(ctx, &mut table, &free);
                if super::tables::widen::partial(ctx, &table, &readings, &free) {
                    continue;
                }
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
    let mut panel_labels = Vec::new();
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
            if let Some(full) = super::tables::continuation::leading(ctx, t, &available, obstacles)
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
                if !table.words().all(|id| available[id as usize])
                    || super::tags::prose(page, table.words())
                {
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
    if learned
        && table_boxes.is_empty()
        && let Some(table) = super::tables::paint::standalone(ctx, &available)
            .or_else(|| super::tables::framed::schedule(ctx, &available))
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
    if let Some(sheet) = &sheet {
        for field in sheet.aligned(&fields, &available) {
            if !eligible_field(&field, &table_boxes, &figures) {
                continue;
            }
            for table in super::tables::open::from_field(ctx, sheet, &field) {
                if table.words().any(|id| !available[id as usize])
                    || super::tags::prose(page, table.words())
                {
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
    if let Some(sheet) = &sheet {
        for atom in &mut atoms {
            let Node::Table(table) = atom else {
                continue;
            };
            if table.ruled || table.modelled {
                continue;
            }
            let bbox = table.bbox;
            // The added words can lie inside the box that the table had.
            for id in super::tables::tail::extend(ctx, sheet, table, &available) {
                available[id as usize] = false;
                taken[id as usize] = true;
            }
            for held in table_boxes.iter_mut().filter(|held| **held == bbox) {
                *held = table.bbox;
            }
        }
    }
    // The page layout model saw the page as a reader does: what it calls a
    // picture is one, and a scan behind the text is not.
    let panes = if super::panes::ordered(ctx.page) {
        atoms.retain(|atom| {
            let Node::Table(table) = atom else {
                return true;
            };
            let refuted = super::panes::refuted(ctx, table);
            if refuted {
                for id in table.words() {
                    available[id as usize] = in_flow(&page.words[id as usize]);
                    taken[id as usize] = false;
                }
                table_boxes.retain(|bbox| *bbox != table.bbox);
            }
            !refuted
        });
        let charts: Vec<Rect> = drawn.iter().map(|chart| chart.rect).collect();
        super::panes::cut(ctx, &available, &charts)
    } else {
        Vec::new()
    };
    let paned = !panes.is_empty();
    for &id in panes.iter().flat_map(|pane| &pane.words) {
        available[id as usize] = false;
    }
    // Vector figures, with the words drawn inside them. A single shape that
    // holds running text is a panel or frame around content, not a figure:
    // left in, it would glue everything it surrounds into one picture.
    let shapes: Vec<Rect> = page
        .drawings
        .iter()
        .filter(|d| !charted(d))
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
    for region in merge_rects(&shapes, 4.0) {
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
    for region in page.regions.iter().flatten().filter(|r| r.kind.pictorial()) {
        let bbox = region.bbox;
        if bbox.area() < 0.0015 * page_area
            || bbox.area() >= 0.6 * page_area
            || charted(&bbox)
            || table_boxes
                .iter()
                .any(|t| t.intersection_area(&bbox) > 0.5 * bbox.area())
        {
            continue;
        }
        figures.retain(|f| f.intersection_area(&bbox) <= 0.5 * f.area());
        figures.push(bbox);
    }
    if paned {
        backgrounds.clear();
        figures = panes
            .iter()
            .filter(|pane| pane.kind.pictorial())
            .map(|pane| pane.drawn)
            .collect();
    }
    // Lettering that was read inside an image stays with it. Dense text there is
    // text of the page, and so is type that the file prints over an image, and
    // all text of a page that is a scan.
    if !paned && page.typed() {
        backgrounds.retain(|image| {
            let inside: Vec<u32> = (0..total as u32)
                .filter(|&id| available[id as usize] && image.contains_center(&ctx.word(id).bbox))
                .collect();
            let lettered = image.area() < 0.6 * page_area
                && !inside.is_empty()
                && (inside.iter()).all(|id| ctx.word(*id).origin == Origin::Ocr)
                && !table_boxes.iter().any(|t| t.intersection_area(image) > 0.0)
                && !dense(ctx, &inside, image);
            if lettered {
                captioned_images.push(*image);
                figures.push(*image);
            }
            !lettered
        });
    }
    let mut meaningful: Vec<Rect> = Vec::new();
    let mut grounds: Vec<Rect> = Vec::new();
    if paned {
        let large = |figure: &&Rect| figure.area() >= 0.03 * page_area;
        meaningful.extend(figures.iter().filter(large));
    }
    for region in figures.iter().copied().filter(|_| !paned) {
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
        let illustration = micro_regions
            .iter()
            .any(|m| m.intersection_area(&region) > 0.5 * m.area());
        let authored = captioned_images.iter().any(|r| region.contains_center(r));
        // Dense text over a shape is a framed or tinted text box, not a figure.
        if dense(ctx, &inside, &region) && !illustration && !authored {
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
        let photograph = images
            .iter()
            .any(|r| r.intersection_area(&region) > 0.5 * region.area());
        if region.area() >= 0.03 * page_area {
            meaningful.push(region);
        }
        if photograph && !illustration && !authored && set_over(ctx, &inside) {
            grounds.push(region);
            continue;
        }
        for &id in &inside {
            available[id as usize] = false;
        }
        atoms.push(Node::Figure(region, inside));
    }

    // 2.5 Displayed mathematical formulas (fractions, radicals, display operators)
    // with separate marginal equation labels, kept atomic before column splitting.
    let (formulas, uncertain_formulas) = super::math::extract_display_formulas(
        ctx,
        &mut available,
        &mut taken,
        &table_boxes,
        &figures,
    );
    for formula in formulas {
        atoms.push(Node::Formula(Box::new(formula)));
    }

    // 3. Whitespace segmentation of everything else.
    let mut free: Vec<u32> = (0..total as u32)
        .filter(|id| available[*id as usize])
        .collect();
    // The regions of the layout model name the head and the foot themselves.
    let [head, foot] = [false, true].map(|foot| {
        if paned {
            Vec::new()
        } else {
            super::margin::row(ctx, &free, &atoms, foot)
        }
    });
    free.retain(|id| !head.contains(id) && !foot.contains(id));
    let horizontal: Vec<Rect> = page
        .rules
        .iter()
        .filter(|r| r.h <= 1.5 && r.w >= 6.0)
        .copied()
        .collect();
    let mut nodes = if paned {
        super::panes::arrange(ctx, &panes, &free, atoms, &horizontal)
    } else {
        super::panels::segment(
            ctx,
            &free,
            atoms,
            &horizontal,
            learned.then_some(expected.as_slice()),
        )
    };
    super::margin::place(ctx, &mut nodes, head, false);
    super::margin::place(ctx, &mut nodes, foot, true);

    for (first, words) in panel_labels {
        let at = nodes
            .iter()
            .position(|n| matches!(n,Node::Table(t) if t.bbox==first))
            .unwrap_or(nodes.len());
        nodes.insert(at, Node::Flow(words));
    }
    let mut elements = running_lines(ctx, false, tally);
    let mut flows: Vec<u32> = vec![u32::MAX; elements.len()];
    let mut typed: Vec<(u32, Role, bool)> = Vec::new();
    let sheet = Rect::new(0.0, 0.0, page.width, page.height);
    for background in backgrounds.iter().chain(page.unopened.then_some(&sheet)) {
        elements.push(element(number, Role::Picture, *background));
        flows.push(u32::MAX);
    }
    let mut candidates = None;
    let mut nodes = nodes.into_iter().enumerate().peekable();
    while let Some((flow, mut node)) = nodes.next() {
        if let Node::Table(head) = &mut node
            && let Some((_, Node::Table(body))) = nodes.peek_mut()
            && super::tables::grouped::join(ctx, head, body, false)
        {
            nodes.next();
        }
        while let Node::Table(above) = &mut node
            && let Some((_, Node::Table(below))) = nodes.peek_mut()
            && super::tables::resumed::resume(ctx, above, below)
        {
            nodes.next();
        }
        match node {
            Node::Flow(words) => {
                for draft in flow_with_bookmarks(ctx, &words, titles) {
                    elements.push(from_draft(number, draft, tally));
                    flows.push(flow as u32);
                }
            }
            Node::Table(mut table) => {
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
                    elements.push(from_table(ctx, number, part, tally));
                    flows.push(flow as u32);
                };
                if let Some(parts) = replacement {
                    for part in parts {
                        emit(part);
                    }
                } else {
                    emit(table);
                    if let Some(part) = second {
                        emit(part);
                    }
                }
            }
            Node::Chart(_, at) => {
                let chart = &drawn[at];
                let mut lines = vec![(Role::Caption, None, &chart.title)];
                lines.push((Role::Picture, Some(chart.rect), &chart.words));
                for (role, rect, words) in lines {
                    if rect.is_none() && words.is_empty() {
                        continue;
                    }
                    let composed = figure_text(ctx, words);
                    tally.hyphens_kept += composed.hyphens_kept;
                    tally.hyphens_removed += composed.hyphens_removed;
                    let mut sizes: Vec<f32> = words.iter().map(|id| ctx.word(*id).size).collect();
                    let area = union_all(words.iter().map(|id| ctx.word(*id).bbox));
                    let mut e = element(number, role, rect.unwrap_or(area));
                    e.text = composed.text;
                    e.spans = composed.spans;
                    e.font_size = super::geom::median(&mut sizes);
                    e.words = words.clone();
                    if role == Role::Picture {
                        let data = super::charts::noted(ctx, chart);
                        e.evidence = Evidence::Geometry;
                        e.confidence = data.confidence;
                        e.chart = Some(Box::new(data));
                    }
                    elements.push(e);
                    flows.push(flow as u32);
                }
            }
            Node::Contents(_, at) => {
                for entry in &listed[at].entries {
                    elements.push(contents_entry(ctx, number, entry, tally));
                    flows.push(flow as u32);
                }
            }
            Node::Formula(node) => {
                let mut e = element(number, Role::Formula, node.bbox);
                e.text = node.literal_text;
                e.font_size = node.font_size;
                e.words = node.words;
                if !node.formula.rules.is_empty() {
                    e.evidence = Evidence::Ruling;
                }
                e.formula = Some(node.formula);
                elements.push(e);
                flows.push(flow as u32);
            }
            Node::Figure(rect, words) => {
                elements.push(picture(ctx, rect, words, tally));
                flows.push(flow as u32);
            }
            // Boxes are unpacked after the segmentation.
            Node::Panel(..) => {}
            Node::Pane(at, rect) => {
                let pane = &panes[at];
                let mut blocks = Vec::new();
                if pane.kind.pictorial() {
                    blocks.push(picture(ctx, rect, pane.words.clone(), tally));
                } else {
                    for part in pane.blocks(ctx) {
                        let first = part.draft.words.first();
                        typed.extend(first.map(|&word| (word, part.typed, part.cut)));
                        blocks.push(from_draft(number, part.draft, tally));
                    }
                }
                for mut e in blocks {
                    e.evidence = Evidence::Model;
                    e.confidence = pane.score;
                    elements.push(e);
                    flows.push(flow as u32);
                }
            }
        }
    }
    let [removed, kept] = super::resumed::join(ctx, &mut elements, &mut flows);
    tally.hyphens_removed += removed;
    tally.hyphens_kept += kept;
    // A photograph under text comes before that text.
    for ground in grounds {
        let over = |e: &Element| !e.words.is_empty() && ground.contains_center(&e.bbox);
        let at = elements.iter().position(over).unwrap_or(0);
        elements.insert(at, element(number, Role::Picture, ground));
        flows.insert(at, u32::MAX);
    }
    // 4. Words outside the reading flow stay in the model, out of the text.
    for e in running_lines(ctx, true, tally) {
        elements.push(e);
        flows.push(u32::MAX);
    }
    if !numbering.is_empty() {
        let bounds = union_all(numbering.iter().map(|id| ctx.word(*id).bbox));
        let mut e = element(number, Role::Footer, bounds);
        let numbers: Vec<&str> = numbering.iter().map(|id| &*ctx.word(*id).text).collect();
        e.text = numbers.join("\n");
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
        // Sideways text at a figure is mostly the label of an axis. In a script
        // that is written in both directions it can be the caption of a picture.
        let letters = || draft.words.iter().flat_map(|&id| ctx.word(id).text.chars());
        let part = if letters().any(super::turns::ideographic) {
            let half = 0.5 * draft.bbox.area();
            figures
                .iter()
                .any(|f| f.intersection_area(&draft.bbox) >= half)
        } else {
            let label = draft.bbox.grow(2.0 * draft.size);
            figures.iter().any(|f| f.intersection_area(&label) > 0.0)
        };
        if part || charted(&draft.bbox) {
            continue;
        }
        for &id in &draft.words {
            taken[id as usize] = true;
        }
        let marginal = draft.bbox.right() <= body.x || draft.bbox.x >= body.right();
        let mut e = from_draft(number, draft, tally);
        // A tab or a stamp along the side names the page as a running head does.
        if marginal {
            e.role = Role::Header;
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

    order_captioned_panels(&mut elements, &mut flows, &captioned_groups, ctx);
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
        reasons.push(if ocr_read {
            "text was read from the page image by local OCR".to_owned()
        } else {
            "text comes from an embedded OCR layer of unknown quality".to_owned()
        });
    }
    let restored: Vec<&Word> = page
        .words
        .iter()
        .filter(|w| w.excluded.is_none() && !w.hidden)
        .filter(|w| {
            let font = ctx.fonts.get(w.font as usize);
            font.is_some_and(|f| f.restored.is_some())
        })
        .collect();
    let by = |way: Restoration| {
        let found = restored
            .iter()
            .filter_map(|w| ctx.fonts[w.font as usize].restored);
        let found = found.filter(move |r| r.by == way);
        found.map(|r| r.certainty).reduce(f32::min)
    };
    if let Some(least) = by(Restoration::Shapes) {
        raise(&mut tier, Tier::Review);
        reasons.push(format!(
            "the text layer gives wrong characters for a font; they were restored from the shapes of its letters with a certainty of {:.0} percent",
            100.0 * least
        ));
    } else if by(Restoration::CodePage).is_some() {
        raise(&mut tier, Tier::Review);
        reasons.push("the text layer gives wrong characters for a font; its words fit a language when they are read with another code page".to_owned());
    } else if !restored.is_empty() {
        reasons.push("the text layer gives wrong characters for a font; they were restored from the glyph names of the font".to_owned());
    }
    let unread = |w: &&&Word| w.text.contains(char::REPLACEMENT_CHARACTER);
    let unread: Vec<Rect> = restored.iter().filter(unread).map(|w| w.bbox).collect();
    if !unread.is_empty() {
        raise(&mut tier, Tier::Ocr);
        reasons.push("some characters of a restored font could not be told apart".to_owned());
        regions.extend(unread);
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
    let covers = page.cover_notices();
    if !covers.is_empty() {
        raise(&mut tier, Tier::Review);
        reasons.extend(covers);
    }
    let notes = |w: &&Word| w.excluded == Some(Exclusion::Notation);
    let notes = page.words.iter().filter(notes).count();
    if notes > 0 {
        raise(&mut tier, Tier::Vision);
        reasons.push(format!(
            "{notes} sign(s) of musical notation are not in the text"
        ));
    }
    let strange = |w: &&Word| w.excluded == Some(Exclusion::Doubtful);
    let strange = page.words.iter().filter(strange).count();
    if strange > 0 {
        raise(&mut tier, Tier::Review);
        reasons.push(format!(
            "{strange} single character(s) of another script were read with doubt and are not in the text"
        ));
    }
    if page.doubtful > 0 && tier < Tier::Ocr {
        let read = page.words.iter().filter(|w| in_flow(w));
        let most = page.doubtful as usize * 2 > read.count();
        raise(&mut tier, if most { Tier::Ocr } else { Tier::Review });
        reasons.push(format!(
            "{} word(s) use a font whose characters do not spell words of a known language; its character table may be wrong",
            page.doubtful
        ));
    }
    let scored = || {
        let read = page.words.iter().filter(|w| w.origin == Origin::Ocr);
        let whole = read.filter(|w| w.excluded.is_none() && w.text.chars().count() > 1);
        whole.map(|w| w.confidence)
    };
    let (weak, read) = (scored().filter(|c| *c < 0.8).count(), scored().count());
    if weak >= 8 && weak * 4 > read {
        raise(&mut tier, Tier::Review);
        reasons.push(format!(
            "local OCR was unsure of {weak} of {read} words; compare them with the page image"
        ));
    }
    if page.missed > 0 {
        let most = page.missed as usize * 4 > read;
        raise(&mut tier, if most { Tier::Vision } else { Tier::Review });
        reasons.push(format!(
            "{} line(s) in images look like text, but local OCR could not read them",
            page.missed
        ));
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
    if !uncertain_formulas.is_empty() {
        raise(&mut tier, Tier::Review);
        reasons.push(
            "mathematical expression structure or symbol identity needs confirmation".to_owned(),
        );
        regions.extend(uncertain_formulas.iter().copied());
    }
    if let Some(notice) = page.widget_notice() {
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
        typed,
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
        // A separate page export has no neighbouring evidence. Accept a
        // decimal folio or a small running head with an outer page number.
        // The same field-label protection applies even on a single sheet.
        if count == 1 {
            return self.number.as_ref().is_some_and(|n| {
                !n.roman
                    && ((n.bare
                        && (self.full.chars().all(|c| c.is_ascii_digit())
                            || self.full.to_ascii_lowercase().starts_with("page ")))
                        || (!n.bare
                            && self.y < 0.1
                            && self.height <= 0.02
                            && !n.label.contains(char::is_numeric)
                            && n.label.split_whitespace().count() <= 14
                            && n.label.chars().filter(|c| c.is_alphabetic()).count() >= 4))
            });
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
    // A line close above the text, at its margin and in its size, belongs to it.
    let heads = |line: &Element, text: &Element| {
        let size = line.font_size.max(1.0);
        line.bbox.bottom() < 0.11 * page.height
            && text.bbox.bottom() >= 0.11 * page.height
            && !text.role.furniture()
            && !text.words.is_empty()
            && (text.font_size - line.font_size).abs() <= 0.05 * size
            && (text.bbox.x - line.bbox.x).abs() <= 0.5 * size
            && (0.0..=0.9 * size).contains(&(text.bbox.y - line.bbox.bottom()))
    };
    let mut ids: Vec<_> = (0..elements.len())
        .filter(|&i| {
            let e = &elements[i];
            (e.bbox.bottom() < 0.11 * page.height || e.bbox.y > 0.89 * page.height)
                && !e.text.trim().is_empty()
                && !elements.iter().any(|other| heads(e, other))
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
                        | Role::Header
                        | Role::Footer
                        | Role::PageNumber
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

fn continuing_columns(first: &Element, second: &Element, heights: &HashMap<u32, f32>) -> bool {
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
    if repeated && !(supported_header(first) && supported_header(second)) {
        return false;
    }
    if !repeated
        && ((labelled(first) && labelled(second))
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

pub(super) fn normalized(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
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
    let document = observe(input, |_, _| {});
    let mut document = if document.stats.accounted() {
        document
    } else {
        simplified(input, document)
    };
    super::sums::prove(&mut document);
    super::sums::note(&mut document, input);
    document
}

/// Pages that lost or doubled a word are laid out once more from their words
/// alone, without lines, shading, tags, charts and model regions. The rest of
/// the file keeps its layout. A document that still does not add up is
/// returned as it was, and the caller refuses it.
pub(super) fn simplified(input: &DocumentInput, first: Document) -> Document {
    let index: HashMap<u32, usize> = (input.pages.iter().enumerate())
        .map(|(i, p)| (p.number, i))
        .collect();
    let mut seen: Vec<Vec<u8>> = (input.pages.iter())
        .map(|p| vec![0; p.words.len()])
        .collect();
    let mut written = vec![0u64; input.pages.len()];
    for e in &first.elements {
        let Some(&page) = index.get(&e.page) else {
            continue;
        };
        let mut note = |text: &str, words: &[u32]| {
            written[page] += non_space_chars(text);
            for &word in words {
                if let Some(count) = seen[page].get_mut(word as usize) {
                    *count = count.saturating_add(1);
                }
            }
        };
        if e.cells.is_empty() {
            note(&e.text, &e.words);
        } else {
            e.cells.iter().for_each(|c| note(&c.text, &c.words));
        }
    }
    let doubled = |i: &usize| seen[*i].iter().any(|count| *count != 1);
    let mut faulty: Vec<usize> = (0..input.pages.len()).filter(doubled).collect();
    if faulty.is_empty() {
        faulty = (0..input.pages.len())
            .filter(|&i| {
                let words = input.pages[i].words.iter();
                words.map(|w| non_space_chars(&w.text)).sum::<u64>() != written[i]
            })
            .collect();
    }
    let mut plain = input.clone();
    for &i in &faulty {
        bare(&mut plain.pages[i]);
    }
    let mut document = observe(&plain, |_, _| {});
    if faulty.is_empty() || !document.stats.accounted() {
        return first;
    }
    let faulty: Vec<u32> = faulty.iter().map(|&i| input.pages[i].number).collect();
    for route in &mut document.routing {
        if faulty.contains(&route.page) {
            route.doubt(SIMPLIFIED);
        }
    }
    let listed = &mut document.stats.simplified_pages;
    listed.extend(faulty);
    listed.sort_unstable();
    listed.dedup();
    let mut tiers = BTreeMap::new();
    for route in &document.routing {
        *tiers.entry(route.tier.name().to_owned()).or_insert(0u32) += 1;
    }
    document.stats.tiers = tiers;
    document
}

const SIMPLIFIED: &str = "the word accounting failed with the lines and shading of this page; it was laid out from its words alone";
const FAILED: &str = "the layout program failed on this page; it was laid out from its words alone";

impl Route {
    fn doubt(&mut self, reason: &str) {
        if self.tier == Tier::Deterministic {
            self.tier = Tier::Review;
        }
        self.reasons.push(reason.to_owned());
    }
}

/// Leaves a page only its words and pictures.
fn bare(page: &mut PageInput) {
    page.rules.clear();
    page.fills.clear();
    page.tones.clear();
    page.frames.clear();
    page.charts.clear();
    page.tags.clear();
    page.regions = None;
    page.words.iter_mut().for_each(|w| w.tag = None);
}

thread_local!(static GUARDED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

/// Whether this thread is laying out a page. A panic there costs the page its
/// layout and not the file, so a panic hook must not end the program.
pub fn guarded() -> bool {
    GUARDED.get()
}

fn guard<T>(work: impl FnOnce() -> T) -> Option<T> {
    let before = GUARDED.replace(true);
    let done = catch_unwind(AssertUnwindSafe(work));
    GUARDED.set(before);
    done.ok()
}

/// Lays out one page. If the program fails, the page is laid out from its
/// words alone, and if that fails as well, each of its lines is a paragraph.
/// The second value says whether it failed.
fn page_result(
    ctx: &Ctx,
    tally: &mut Tally,
    titles: Option<&super::bookmarks::Bookmarks<'_>>,
) -> (PageResult, bool) {
    let attempt = |ctx: &Ctx| {
        guard(|| {
            let mut tally = Tally::default();
            (page_elements(ctx, &mut tally, titles), tally)
        })
    };
    let first = attempt(ctx);
    let failed = first.is_none();
    let done = first.or_else(|| {
        let mut page = ctx.page.clone();
        bare(&mut page);
        attempt(&Ctx {
            page: &page,
            observed: None,
            whole: &[],
            fonts: ctx.fonts,
            stats: ctx.stats,
        })
    });
    let mut result = match done {
        Some((result, own)) => {
            tally.hyphens_removed += own.hyphens_removed;
            tally.hyphens_kept += own.hyphens_kept;
            result
        }
        None => {
            let elements = page_lines(ctx);
            PageResult {
                flows: vec![0; elements.len()],
                elements,
                typed: Vec::new(),
                route: Route {
                    page: ctx.page.number,
                    tier: Tier::Review,
                    reasons: Vec::new(),
                    regions: Vec::new(),
                },
            }
        }
    };
    if failed {
        result.route.doubt(FAILED);
    }
    (result, failed)
}

/// The words of a page in the order of the file, a paragraph for each line.
pub(super) fn page_lines(ctx: &Ctx) -> Vec<Element> {
    let page = ctx.page;
    let in_flow = in_flow(page);
    let mut lines: Vec<(bool, Vec<u32>)> = Vec::new();
    for (id, word) in (0u32..).zip(&page.words) {
        let shown = in_flow(word);
        match lines.last_mut() {
            Some((same, line))
                if *same == shown && {
                    let last = ctx.word(line[line.len() - 1]);
                    !shown || last.bbox.overlap_y(&word.bbox) > 0.5 * word.bbox.h
                } =>
            {
                line.push(id);
            }
            _ => lines.push((shown, vec![id])),
        }
    }
    lines
        .into_iter()
        .map(|(shown, words)| {
            let role = if shown { Role::Paragraph } else { Role::Hidden };
            let boxes = words.iter().map(|id| ctx.word(*id).bbox);
            let bbox = union_all(boxes.filter(Rect::finite));
            let mut e = element(page.number, role, bbox);
            e.text = plain(ctx, &words);
            e.font_size = ctx.word(words[0]).size;
            e.origin = ctx.word(words[0]).origin;
            e.words = words;
            e
        })
        .collect()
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
    let mut stats = DocStats::measure(reading.iter().map(|p| p.as_ref()));
    let body = stats.body;
    let mut tally = Tally::default();
    let mut simplified_pages = Vec::new();
    let mut elements: Vec<Element> = Vec::new();
    let mut flows: Vec<(u32, u32)> = Vec::new();
    let mut routing = Vec::new();
    let mut margins = Vec::new();
    let mut typeset: HashMap<(u32, u32), Role> = HashMap::new();
    let mut parted: HashSet<(u32, u32)> = HashSet::new();
    let views: Vec<&PageInput> = reading.iter().map(|page| page.as_ref()).collect();
    stats.running = super::running::find(&views, &stats);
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
    let bookmarks = super::bookmarks::by_page(&input.outline);
    for (page, typed) in reading.iter().zip(typed) {
        let joined = super::thousands::joined(page, &stats);
        if let Some(joined) = &joined
            && let Some(lines) = stats.running.get_mut(&page.number)
        {
            for line in lines {
                joined.enter(&mut line.words);
            }
        }
        let sheet = joined.as_ref().map_or(page.as_ref(), |j| &j.page);
        let view = optical::Flow::of(sheet, matches!(page, Cow::Borrowed(_)));
        let ctx = view.context(if typed { &proportional } else { &fonts }, &stats);
        let (mut result, failed) = page_result(&ctx, &mut tally, bookmarks.get(&page.number));
        if failed {
            simplified_pages.push(page.number);
        }
        if let Some(joined) = &joined {
            for element in &mut result.elements {
                joined.restore(element, &page.words);
            }
            for (word, ..) in &mut result.typed {
                *word = joined.first(*word);
            }
        }
        for (word, role, cut) in result.typed {
            typeset.insert((page.number, word), role);
            if cut {
                parted.insert((page.number, word));
            }
        }
        let start = elements.len();
        for (index, (mut e, flow)) in result.elements.into_iter().zip(result.flows).enumerate() {
            e.id = format!("p{}-e{index}", page.number);
            elements.push(e);
            flows.push((page.number, flow));
        }
        margins.push(margin_rows(page, &elements[start..], start));
        routing.push(result.route);
    }
    let heights: HashMap<u32, f32> = reading.iter().map(|p| (p.number, p.height)).collect();
    let page_count = input.pages.len();

    super::running::pictures(&views, &mut elements);

    // Compare complete physical rows, including labels split from their values.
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
                    if !e.role.furniture() {
                        e.role = row.role(&e.text);
                    }
                }
            }
        }
    }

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
    // The judge knows a block by the role its type suggests, not by the one the
    // layout model gave it.
    let given: Vec<Role> = elements.iter().map(|e| e.role).collect();
    let letters = |element: &Element| -> String {
        let letters = element.text.chars().filter(|c| c.is_alphabetic());
        letters.flat_map(char::to_lowercase).collect()
    };
    let mut running: HashMap<String, usize> = HashMap::new();
    for element in elements.iter().filter(|e| e.role == Role::Header) {
        *running.entry(letters(element)).or_default() += 1;
    }
    for element in elements.iter_mut() {
        if element.role.furniture() {
            // The type of a page header that may be a title is weighed as well,
            // unless the line runs on over the pages.
            let mut pages = reading.iter().filter(|page| page.number == element.page);
            if element.role == Role::Header
                && element.evidence == Evidence::Model
                && running[&letters(element)] == 1
                && pages.any(|page| super::panes::titled(page, element))
            {
                element.role = Role::Paragraph;
            }
            continue;
        }
        let word = element.words.first().map(|&word| (element.page, word));
        if let Some(role) = word.and_then(|word| typeset.get(&word)) {
            element.role = *role;
        }
    }
    let measured = super::traits::measure(&elements, &sheets, &faces, body, |e| !e.contents);
    for (element, role) in elements.iter_mut().zip(given) {
        element.role = role;
    }
    for (index, traits) in measured {
        let element = &mut elements[index];
        record(element, &traits);
        if element.evidence == Evidence::Model
            && matches!(
                element.role,
                Role::Paragraph | Role::Heading | Role::Caption | Role::Header
            )
            && let Some(page) = reading.iter().find(|page| page.number == element.page)
            && let Some(heads) = super::panes::heads(page, element, super::judge::heading(&traits))
        {
            if heads {
                element.role = Role::Heading;
            } else if element.role == Role::Heading {
                element.role = if text::caption_like(&element.text) {
                    Role::Caption
                } else {
                    Role::Paragraph
                };
            }
            continue;
        }
        if guided.contains(&element.page)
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
        start = end;
    }

    // Headings the author declared in the bookmarks outrank typography.
    // Track claimed elements so duplicate titles on one page never overwrite each other.
    let mut claimed = vec![false; elements.len()];
    // Without bookmarks a printed list of contents names headings. How far it
    // sets an entry in says less of its level than the type of the heading.
    let printed = if input.outline.len() < 4 {
        super::contents::outline(&elements, page_count as u32)
    } else {
        Vec::new()
    };
    let declared = input.outline.iter().map(|item| (item, true));
    for (item, bookmark) in declared.chain(printed.iter().map(|item| (item, false))) {
        let want = normalized(&item.title);
        if want.len() < 3 {
            continue;
        }
        let want_stripped = normalized(super::hierarchy::strip_leading_marker(&item.title));
        let best = elements
            .iter()
            .enumerate()
            .filter(|&(idx, e)| !claimed[idx] && e.page == item.page && !e.role.furniture())
            .filter(|(_, e)| matches!(e.role, Role::Paragraph | Role::Heading | Role::ListItem))
            .filter(|(_, e)| !e.contents)
            .filter(|(_, e)| {
                let have = normalized(&e.text);
                if have == want
                    || (have.len() >= 4
                        && have.len() * 10 >= want.len() * 6
                        && (want.ends_with(&have) || want.starts_with(&have)))
                    || (want.len() * 10 >= have.len() * 7 && have.ends_with(&want))
                {
                    return true;
                }
                let have_stripped = normalized(super::hierarchy::strip_leading_marker(&e.text));
                want_stripped.len() >= 4
                    && have_stripped.len() >= 4
                    && (have_stripped == want_stripped
                        || (have_stripped.len() * 10 >= want_stripped.len() * 7
                            && (want_stripped.starts_with(&have_stripped)
                                || want_stripped.ends_with(&have_stripped))))
            })
            .min_by(|a, b| {
                let exact_a = normalized(&a.1.text) == want;
                let exact_b = normalized(&b.1.text) == want;
                let distance = |e: &Element| item.y.map_or(0.0, |y| (e.bbox.y - y).abs());
                exact_b
                    .cmp(&exact_a)
                    .then_with(|| distance(a.1).total_cmp(&distance(b.1)))
            })
            .map(|(index, _)| index);
        if let Some(index) = best {
            claimed[index] = true;
            elements[index].role = Role::Heading;
            if bookmark {
                elements[index].level = Some(item.level.clamp(1, 16));
                elements[index].evidence = Evidence::Declared;
            }
        }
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
    let mut title_index = elements.iter().position(|e| {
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
    super::outline::detect_headings(&mut elements, page_count);
    super::counting::entitle(&mut elements, &mut flows, &mut title_index);
    super::hierarchy::merge_split_headings(&mut elements, &mut flows, &mut title_index);
    if !super::hierarchy::bookmarked(&elements) {
        super::outline::rank(&mut elements, page_count, title_index.is_some());
    }
    rejoin(&mut elements, &mut flows, &parted);
    let title_index = elements.iter().position(|e| e.role == Role::Title);

    // A paragraph cut by a column or page break continues in the next one.
    let body_indices: Vec<usize> = (0..elements.len())
        .filter(|&i| !elements[i].aside())
        .collect();
    for pair in body_indices.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if flows[a] == flows[b] || flows[a].1 == u32::MAX || flows[b].1 == u32::MAX {
            continue;
        }
        let (first, second) = (&elements[a], &elements[b]);
        if matches!(first.role, Role::Paragraph | Role::ListItem)
            && !first.contents
            && second.role == Role::Paragraph
            && (first.font_size - second.font_size).abs() <= 0.5
            && !terminal(&first.text)
            && !sentence_end(&first.text)
            && first.text.chars().count() >= 40
            && (second.text.chars().next().is_some_and(char::is_lowercase)
                || first.text.ends_with([',', '-'])
                || solid(&first.text, &second.text)
                || overflows(first, second, &words))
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
            && continuing_columns(first, second, &heights)
        {
            elements[a].continues = true;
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
            if let Some(chart) = &mut element.chart {
                let r = element.bbox;
                chart.frame = librarian_charts::Frame::new(r.x, r.y, r.right(), r.bottom());
            }
            if let Some(formula) = &mut element.formula {
                formula.map_rects(view);
            }
        }
        for (i, route) in routing.iter_mut().enumerate() {
            for rect in &mut route.regions {
                *rect = turns::display(*rect, &reading[i], directions[i]);
            }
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
        // A stroke may end past the edge of the paper; the element does not.
        if let Some(&page) = page_index.get(&e.page) {
            let page = &input.pages[page];
            let sheet = Rect::new(0.0, 0.0, page.width, page.height);
            // The words end where their ink ends. A box around them leaves the
            // ink a hair of paper, half a point on a sheet of letter size.
            let printed = !matches!(e.role, Role::Table | Role::Picture | Role::Hidden);
            if printed && super::panes::ordered(page) {
                e.bbox = e.bbox.grow(HAIR * sheet.area().sqrt());
            }
            e.bbox = e.bbox.within(&sheet).unwrap_or(e.bbox);
        }
    }
    let hierarchy = super::hierarchy::settle(input, &mut elements, title_index);
    let references = super::references::resolve(input, &elements, &hierarchy);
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
        hierarchy: (!hierarchy.nodes.is_empty()).then_some(hierarchy),
        references,
        sums: Vec::new(),
        invoice: None,
        signatures: Vec::new(),
        earlier: Vec::new(),
        format: input.format.clone(),
        stats: Stats {
            pages: page_count as u32,
            words: input.pages.iter().map(|p| p.words.len() as u32).sum(),
            elements: elements.len() as u32,
            body_font_size: body,
            line_pitch: stats.pitch,
            unassigned_words: seen.iter().flatten().filter(|c| **c == 0).count() as u32,
            duplicated_words: seen.iter().flatten().filter(|c| **c > 1).count() as u32,
            simplified_pages,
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
