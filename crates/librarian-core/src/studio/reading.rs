//! Produce a transcript or an edition. Keep review diagnostics out of both.
use super::lists::selection;
use super::{Block, Element, Layer, Role, SourceMap};
use std::fmt::Write;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Edition {
    Transcript,
    Reading,
}

// Only the projection creates physical block boundaries. In particular a CR,
// blank line or tab in a label must not start a second Markdown construct.
fn literal(text: &str) -> String {
    literal_line(text, true)
}

fn literal_line(text: &str, at_start: bool) -> String {
    escape_line(text, at_start, false)
}

fn alt(text: &str) -> String {
    let label = text.split_whitespace().collect::<Vec<_>>().join(" ");
    escape_line(&label, false, true)
}

fn escape_line(text: &str, at_start: bool, image_alt: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut leading = at_start;
    let mut digits = false;
    let mut ws = 0usize;
    while let Some(ch) = chars.next() {
        match ch {
            '\r' | '\n' => {
                if ch == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push_str("<br>");
            }
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '|' => out.push_str("&#124;"),
            // Break GFM autolink triggers, not every period in a citation.
            '@' if image_alt => out.push_str("&#64;"),
            // Email detection can run on decoded body text nodes. Keep the
            // separator in its own node rather than relying on an entity.
            '@' => out.push_str("<span>@</span>"),
            ':' if chars.peek() == Some(&'/') => out.push_str("&#58;"),
            '.' if ws >= 3 => out.push_str("&#46;"),
            '\\' | '[' | ']' | '*' | '_' | '`' | '~' | '#' => {
                out.push('\\');
                out.push(ch);
            }
            '-' | '+' | '=' if leading => {
                out.push('\\');
                out.push(ch);
            }
            '.' | ')' if digits && chars.peek().is_none_or(|c| c.is_whitespace()) => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
        digits = (leading || digits) && ch.is_ascii_digit();
        leading &= ch.is_whitespace();
        ws = if matches!(ch, 'W' | 'w') { ws + 1 } else { 0 };
    }
    out
}

const ITALIC: u8 = 1;
const BOLD: u8 = 2;
const CODE: u8 = 4;
const SUP: u8 = 8;

struct Run {
    start: usize,
    end: usize,
    style: u8,
}

// Resolve overlapping byte ranges before trimming, escaping or normalizing
// line breaks. A separate count for each face retains nested combinations.
fn runs(text: &str, mut events: Vec<(usize, u8, bool)>, base: u8) -> Vec<Run> {
    events.push((text.len(), 0, false));
    events.sort_unstable();
    let mut active = [0usize; 4];
    let mut result: Vec<Run> = Vec::new();
    let mut start = 0;
    for (end, mask, open) in events {
        let mut style = base;
        for (count, bit) in active.iter_mut().zip([ITALIC, BOLD, CODE, SUP]) {
            if *count != 0 {
                style |= bit;
            }
            if mask & bit != 0 {
                if open {
                    *count += 1;
                } else {
                    *count -= 1;
                }
            }
        }
        let part = &text[start..end];
        let core = part.trim();
        if !core.is_empty() {
            let a = end - part.trim_start().len();
            let b = a + core.len();
            if let Some(last) = result
                .last_mut()
                .filter(|r| r.style == style && (style & SUP == 0 || r.end == a))
            {
                last.end = b;
            } else {
                result.push(Run {
                    start: a,
                    end: b,
                    style,
                });
            }
        }
        start = end;
    }
    result
}

fn ticks(text: &str) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    "`".repeat(longest + 1)
}

fn inline(out: &mut String, text: &str, style: u8, isolated: bool, at_start: bool) {
    // Adjacent delimiter runs and intraword punctuation have ambiguous
    // flanking. Use fixed inline tags there, never tags from the document.
    let face = style & (BOLD | ITALIC);
    let mark = if isolated && style & CODE == 0 {
        match face {
            ITALIC => "*",
            BOLD => "**",
            3 => "***",
            _ => "",
        }
    } else {
        ""
    };
    let bold = mark.is_empty() && face & BOLD != 0;
    let italic = mark.is_empty() && face & ITALIC != 0;
    out.push_str(mark);
    if bold {
        out.push_str("<strong>");
    }
    if italic {
        out.push_str("<em>");
    }
    if style & CODE == 0 {
        if style & SUP != 0 {
            out.push_str("<sup>");
        }
        out.push_str(&literal_line(text, at_start));
        if style & SUP != 0 {
            out.push_str("</sup>");
        }
    } else if !isolated || text.contains(['\r', '\n']) {
        out.push_str("<code>");
        out.push_str(&literal_line(text, at_start));
        out.push_str("</code>");
    } else {
        let fence = ticks(text);
        let pad = if text.starts_with('`') || text.ends_with('`') {
            " "
        } else {
            ""
        };
        let _ = write!(out, "{fence}{pad}{text}{pad}{fence}");
    }
    if italic {
        out.push_str("</em>");
    }
    if bold {
        out.push_str("</strong>");
    }
    out.push_str(mark);
}

// Combine continued paragraphs before projecting: a tight join can complete
// an autolink prefix, a list marker, or one continuous italic word.
/// Keep the printed ordinal when a list starts above one or is
/// interrupted by indented examples, illustrations, or page breaks.
fn ordinal(text: &str) -> Option<(&str, &str)> {
    let (digits, body) = text.split_once(". ")?;
    if digits.len() > 9
        || (digits.len() > 1 && digits.starts_with('0'))
        || digits.is_empty()
        || body.trim().is_empty()
        || !digits.bytes().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    Some((digits, body.trim_start()))
}

// A separately recovered selection can precede a printed number. Only
// strip a number from the editable text if it will be the emitted marker.
fn selection_prefix<'a>(map: &'a SourceMap, block: &Block, text: &str) -> Option<&'a str> {
    let slot = block.marker?;
    let page = map
        .input
        .pages
        .get(block.element.page.checked_sub(1)? as usize)?;
    let word = page.words.get(slot as usize)?;
    let mark = word.text.trim();
    let after_label = ordinal(text).map_or(text, |(_, body)| body);
    (word.excluded.is_none()
        && mark.chars().count() == 1
        && mark.starts_with(selection)
        && !after_label.starts_with(selection))
    .then_some(mark)
}

/// Item text after the label that the Markdown marker replaces. Always a
/// suffix of the trimmed text, so style offsets can be shifted to match.
fn item_body<'a>(map: &SourceMap, b: &Block, text: &'a str) -> &'a str {
    let text = text.trim();
    if let Some((_, body)) = ordinal(text)
        && selection_prefix(map, b, text).is_none()
    {
        return body;
    }
    let mut chars = text.chars();
    let bullet = match chars.next() {
        // A recovered marker is already outside the text. Whatever leads the
        // body then is printed content, unless an editor typed a bullet.
        Some('•' | '-') => b.marker.is_none() || b.edited,
        // Only consume unmistakable decorative bullets. Preserve paired
        // symbol shapes, private font codes and dashes with possible meaning.
        Some('‣' | '⁃' | '*' | '·' | '➢' | '►' | '▶' | '❖' | '➤') => {
            b.marker.is_none() && b.layer == Layer::Content
        }
        _ => false,
    };
    let rest = chars.as_str();
    let body = rest.trim_start();
    // Without a space the sign belongs to the word: -5, *note, —Smith.
    if bullet && !body.is_empty() && body.len() < rest.len() {
        body
    } else {
        text
    }
}

// Keep the original block beside the projection (including any reading joins).
type Projected<'a> = (&'a Element, &'a Block);

fn digit_suffix(word: &crate::layout::Word) -> Option<usize> {
    let offset = word.superscript_start? as usize;
    (word.origin == crate::layout::Origin::Native
        && word.excluded.is_none()
        && !word.hidden
        && !word.rotated
        && word.quarter_turns == 0
        && offset > 0
        && offset < word.text.len()
        && word.text.get(offset..)?.bytes().all(|c| c.is_ascii_digit()))
    .then_some(offset)
}

fn measured_suffixes(map: &SourceMap, (e, block): Projected<'_>) -> Vec<(usize, usize)> {
    use crate::layout::Origin;
    if block.edited || e.origin != Origin::Native || e.text != block.element.text {
        return Vec::new();
    }
    let Some(ranges) = super::clean::ranges(map, block) else {
        return Vec::new();
    };
    // ranges checked the page and replayed the original slots in order.
    let page = &map.input.pages[block.element.page as usize - 1];
    let mut suffixes = Vec::new();
    for (&slot, range) in block.element.words.iter().zip(ranges) {
        let Some(word) = page.words.get(slot as usize) else {
            continue;
        };
        let Some(offset) = digit_suffix(word) else {
            continue;
        };
        if e.text.get(range.clone()) != Some(word.text.as_str()) {
            continue;
        }
        let start = range.start + offset;
        if !e.spans.iter().any(|s| {
            (s.code || s.link.is_some())
                && (s.start as usize) < range.end
                && (s.end as usize) > start
        }) {
            suffixes.push((start, range.end));
        }
    }
    suffixes
}

fn styled(map: &SourceMap, elements: &[Projected<'_>], reading: bool, illustrated: bool) -> String {
    if reading
        && let [(e, b)] = elements
        && e.role == Role::ListItem
        && b.layer == Layer::Contents
        && e.spans.is_empty()
        && (!b.edited || super::contents::locators::appended(map, b))
        && let Some(row) = super::contents::compact_leader(item_body(map, b, &e.text))
    {
        return literal_line(&row, true);
    }
    let mut text = String::new();
    let mut events = Vec::new();
    // Heading syntax already supplies the display weight. Preserve semantic
    // emphasis and code without wrapping every heading in bold delimiters.
    let role = elements[0].0.role;
    let heading = matches!(role, Role::Title | Role::Heading);
    for (index, &(e, block)) in elements.iter().enumerate() {
        if index > 0 && !elements[index - 1].0.tight {
            text.push(' ');
        }
        let part = if e.role == Role::ListItem {
            item_body(map, block, &e.text)
        } else {
            e.text.trim()
        };
        let from = e.text.trim_end().len() - part.len();
        let mut measured = None;
        for span in &e.spans {
            if !reading && !span.superscript {
                continue;
            }
            let (a, b) = (span.start as usize, span.end as usize);
            if a >= b || e.text.get(a..b).is_none() {
                continue;
            }
            let mut style = if reading {
                (u8::from(illustrated && span.italic) * ITALIC)
                    | (u8::from(illustrated && span.bold && !heading) * BOLD)
                    | (u8::from(span.code) * CODE)
            } else {
                0
            };
            // Never clip a measured suffix or infer one from the digits alone.
            if span.superscript
                && a >= from
                && b <= from + part.len()
                && measured
                    .get_or_insert_with(|| measured_suffixes(map, (e, block)))
                    .binary_search(&(a, b))
                    .is_ok()
            {
                style |= SUP;
            }
            let a = a.max(from);
            let b = b.min(from + part.len());
            if a < b && style != 0 {
                events.push((text.len() + (a - from), style, true));
                events.push((text.len() + (b - from), style, false));
            }
        }
        text.push_str(part);
    }
    let base = if illustrated && role == Role::Caption {
        ITALIC
    } else {
        0
    };
    if events.is_empty() && base == 0 {
        return literal_line(&text, !heading);
    }
    let mut out = String::new();
    let mut cursor = 0;
    for run in runs(&text, events, base) {
        out.push_str(&literal_line(
            &text[cursor..run.start],
            !heading && cursor == 0,
        ));
        let isolated = (run.start == 0 || text[..run.start].ends_with(char::is_whitespace))
            && (run.end == text.len() || text[run.end..].starts_with(char::is_whitespace));
        // Runs contain non-whitespace. Only the first can follow just
        // indentation; embedded breaks become <br>, not Markdown lines.
        // Keep captions on their existing per-run escaping policy.
        let at_start = role == Role::Caption
            || (!heading && cursor == 0 && text[..run.start].trim().is_empty());
        inline(
            &mut out,
            &text[run.start..run.end],
            run.style,
            isolated,
            at_start,
        );
        cursor = run.end;
    }
    out.push_str(&literal_line(&text[cursor..], !heading && cursor == 0));
    out
}

fn valid_grid(e: &Element) -> bool {
    let size = u64::from(e.rows) * u64::from(e.cols);
    if !(1..=1_000_000).contains(&size) || e.cells.is_empty() {
        return false;
    }
    let mut occupied = vec![false; size as usize];
    for c in &e.cells {
        if c.row >= e.rows
            || c.col >= e.cols
            || !(1..=e.rows - c.row).contains(&c.rowspan)
            || !(1..=e.cols - c.col).contains(&c.colspan)
        {
            return false;
        }
        for row in c.row..c.row + c.rowspan {
            let start = (row * e.cols + c.col) as usize;
            let slots = &mut occupied[start..start + c.colspan as usize];
            if slots.contains(&true) {
                return false;
            }
            slots.fill(true);
        }
    }
    occupied.iter().all(|&slot| slot)
}

// Keep the bands separate: a continuation may repeat only the column labels.
fn header(e: &Element) -> Option<Vec<Vec<String>>> {
    let two_rows = e.cells.iter().any(|c| c.header && c.row == 1);
    if e.cells
        .iter()
        .any(|c| (c.header && c.row > 1) || (two_rows && c.row <= 1 && !c.header))
    {
        return None;
    }
    let mut bands = vec![Vec::new(); if two_rows { 2 } else { 1 }];
    for cell in &e.cells {
        let Some(labels) = bands.get_mut(cell.row as usize) else {
            break; // The validated copy is sorted by row and column.
        };
        labels.push(cell.text.split_whitespace().collect::<Vec<_>>().join(" "));
    }
    bands
        .iter()
        .all(|row| row.iter().any(|s| !s.is_empty()))
        .then_some(bands)
}

struct TableLink<'a> {
    left: &'a Block,
    labels: Vec<Vec<String>>,
}

type CellPublisher<'a> = &'a dyn Fn(&Block, u32, u32) -> Option<String>;

// A cell has source slots but no style spans. Replay the whole reading,
// including the separators, before using a measured glyph offset. If that
// fails the cell keeps the ordinary literal projection.
fn cell_reading(
    block: &Block,
    page: &super::PageInput,
    cell: &crate::layout::Cell,
    source_row: u32,
    html: bool,
) -> String {
    let escape = |s: &str| {
        if html {
            crate::layout::render::escape_html(s)
                .replace("\r\n", "\n")
                .replace(['\r', '\n'], "<br>")
        } else {
            literal(s)
        }
    };
    let project = || -> Option<String> {
        if block.element.origin != crate::layout::Origin::Native
            || block.element.page != page.number
            || (block.edited && block.original_cells.is_empty())
            || block.original_cells.contains_key(&(source_row, cell.col))
            || !cell.words.iter().any(|&id| {
                page.words
                    .get(id as usize)
                    .is_some_and(|w| w.superscript_start.is_some())
            })
        {
            return None;
        }
        let mut at = 0;
        let mut marked = 0;
        let mut text = String::new();
        for (i, &slot) in cell.words.iter().enumerate() {
            let word = page.words.get(slot as usize)?;
            if i > 0 {
                if cell.text.as_bytes().get(at) != Some(&b' ') {
                    return None;
                }
                at += 1;
            }
            if !cell.text.get(at..)?.starts_with(&word.text) {
                return None;
            }
            if let Some(offset) = digit_suffix(word)
                && cell.bbox.grow(1.).contains_center(&word.bbox)
                && !page
                    .links
                    .iter()
                    .any(|link| link.rect.contains_center(&word.bbox))
            {
                text.push_str(&escape(&cell.text[marked..at + offset]));
                text.push_str("<sup>");
                text.push_str(&word.text[offset..]);
                text.push_str("</sup>");
                marked = at + word.text.len();
            }
            at += word.text.len();
        }
        if at != cell.text.len() || marked == 0 {
            return None;
        }
        text.push_str(&escape(&cell.text[marked..]));
        Some(text)
    };
    project().unwrap_or_else(|| escape(&cell.text))
}

fn table<'a>(
    b: &'a Block,
    page: &super::PageInput,
    reading: bool,
    link: &mut Option<TableLink<'a>>,
    cell_asset: Option<CellPublisher<'_>>,
) -> String {
    let e = &b.element;
    let previous = link.take();
    if !valid_grid(e) {
        if e.cells.is_empty() {
            return literal(e.text.trim());
        }
        let mut out = String::new();
        for (index, cell) in e.cells.iter().enumerate() {
            if index != 0 {
                out.push_str(" &#124; ");
            }
            out.push_str(&literal(&cell.text));
        }
        return out;
    }
    let mut safe = e.clone();
    safe.cells.sort_by_key(|c| (c.row, c.col));
    let mut data_only = false;
    if b.visible()
        && !b.edited
        && !e.id.trim().is_empty()
        && e.cols >= 2
        && let Some(mut labels) = header(&safe)
    {
        // A complete two-row heading stands on its own, even on a linked page.
        if let [first] = labels.as_slice()
            && let Some(prev) = previous
            && prev.left.element.page.checked_add(1) == Some(e.page)
            && prev.left.element.cols == e.cols
            && prev.left.element.id != e.id
            && prev
                .left
                .continuation
                .as_deref()
                .is_none_or(|id| id == e.id)
        {
            data_only = !prev.labels.contains(first);
            // Compare later pages to the original headings, not a data row.
            labels = prev.labels;
        }
        if e.continues {
            *link = Some(TableLink { left: b, labels });
        }
    }
    if data_only {
        for cell in &mut safe.cells {
            cell.header = false;
        }
    }
    // The layout renderer escapes HTML itself. Keep multiple header bands
    // in HTML too, so a header line break isn't flattened or double escaped.
    let html = e
        .cells
        .iter()
        .any(|c| c.rowspan > 1 || c.colspan > 1 || (c.header && c.row > 0));
    // Retain the original grid for linkage, Transcript and subsequent edits.
    // Omit explicit overrides from both image substitution and text warnings.
    let symbols = if reading && !html {
        super::table_art::symbols(page, b)
    } else {
        Vec::new()
    };
    for slot in &symbols {
        let cell = &mut safe.cells[slot.row as usize * e.cols as usize + slot.col as usize];
        if !cell.header {
            cell.text = if cell.text.trim().is_empty() {
                "No reliable reading"
            } else {
                "Symbol not transcribed"
            }
            .to_owned();
        }
    }
    // Continuations with line breaks also use HTML. Apply any symbol
    // warnings before rendering them, while the source row still matches.
    if html || (data_only && safe.cells.iter().any(|c| c.text.contains(['\r', '\n']))) {
        return crate::layout::render::html_table(
            &safe,
            |_, _, _| {},
            |cell| cell_reading(b, page, cell, cell.row, true),
        );
    }
    // The common renderer supplies the empty heading after source lookup.
    let first_is_data = !safe.cells.iter().any(|c| c.header);
    // Rows with authored cells are absent from the sorted source slots.
    // Use the original address even when an earlier row was overridden.
    let validated = |row: u32, col: u32| {
        symbols
            .binary_search_by_key(&(row, col), |s| (s.row, s.col))
            .is_ok()
    };
    for cell in &mut safe.cells {
        cell.text = if (cell.row > 0 || first_is_data)
            && !cell.header
            && let Some(publish) = cell_asset
            && validated(cell.row, cell.col)
            && let Some(path) = publish(b, cell.row, cell.col).and_then(destination)
        {
            format!("![Symbol]({path})")
        } else {
            cell_reading(b, page, cell, cell.row, false)
        };
    }
    let options = crate::layout::RenderOptions {
        reading_edition: reading,
        ..crate::layout::RenderOptions::plain()
    };
    crate::layout::render::table(&safe, options, |_, _, _| {})
}

fn code(text: &str) -> String {
    let mut fence = ticks(text);
    while fence.len() < 3 {
        fence.push('`');
    }
    format!("{fence}\n{text}\n{fence}")
}

// The publisher supplies a relative path, not an already encoded URI.
fn destination(name: String) -> Option<String> {
    let mut path = String::new();
    for component in name.split('/') {
        if matches!(component, "" | "." | "..") || component.contains('\\') {
            return None;
        }
        if !path.is_empty() {
            path.push('/');
        }
        for byte in component.bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
                path.push(char::from(byte));
            } else {
                let _ = write!(path, "%{byte:02X}");
            }
        }
    }
    Some(path)
}

/// Image filenames come only from a local publisher, never from the PDF.
pub fn markdown(
    map: &SourceMap,
    edition: Edition,
    asset: impl Fn(&Block) -> Option<String>,
) -> String {
    markdown_filtered(map, edition, asset, |_| true)
}

/// A publisher can omit a verified low-ink image from the derivative only.
/// It records every omitted ID in the receipt.
pub fn markdown_filtered(
    map: &SourceMap,
    edition: Edition,
    asset: impl Fn(&Block) -> Option<String>,
    include: impl Fn(&Block) -> bool,
) -> String {
    project(map, edition, Some(&asset), include, None, None)
}

/// Like `markdown_filtered`, with original symbols for illustrated Reading tables.
/// Supply unencoded relative paths keyed by the block's zero-based source grid.
pub fn markdown_with_cells(
    map: &SourceMap,
    edition: Edition,
    asset: impl Fn(&Block) -> Option<String>,
    include: impl Fn(&Block) -> bool,
    cell_asset: impl Fn(&Block, u32, u32) -> Option<String>,
) -> String {
    project(map, edition, Some(&asset), include, Some(&cell_asset), None)
}

/// Structural Markdown for offline reading and indexing. Transcript retains
/// page markers and unverified figure text. Reading summarizes hidden and
/// optically inferred figure labels with a word count.
pub fn text_markdown(
    map: &SourceMap,
    edition: Edition,
    include: impl Fn(&Block) -> bool,
) -> String {
    project(map, edition, None, include, None, None)
}

/// Text-only projection of one original page. Keep a transcript marker even
/// for a blank page. A page boundary always terminates the preview.
pub fn page_markdown(map: &SourceMap, edition: Edition, page: u32) -> String {
    render_page(map, edition, page, |_, _, _| {})
}

/// Half-open UTF-8 byte interval in the returned page Markdown. Block IDs
/// follow rendering order, not necessarily their order in the source map.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ReadingRange {
    pub start: usize,
    pub end: usize,
    pub blocks: Vec<String>,
}

/// Like `page_markdown`, with links for emitted bodies only. Page markers,
/// separators and bodies without unambiguous page-local IDs are unlinked.
pub fn page_markdown_ranges(
    map: &SourceMap,
    edition: Edition,
    page: u32,
) -> (String, Vec<ReadingRange>) {
    let mut eligible = std::collections::BTreeMap::new();
    for b in map.blocks.iter().filter(|b| b.element.page == page) {
        let id = b.element.id.as_str();
        let visible = b.visible() || (edition == Edition::Transcript && b.layer == Layer::Running);
        eligible
            .entry(id)
            .and_modify(|unique| *unique = false)
            .or_insert(visible && !b.removed && !id.trim().is_empty());
    }
    let mut ranges = Vec::new();
    let markdown = render_page(map, edition, page, |start, body, elements| {
        // A tight list can pop a separator, and the final trim can remove
        // whitespace. Neither can reach the last non-whitespace byte.
        let end = start + body.trim_end().len();
        if start < end
            && elements
                .iter()
                .all(|(e, _)| e.page == page && eligible.get(e.id.as_str()) == Some(&true))
        {
            ranges.push(ReadingRange {
                start,
                end,
                blocks: elements.iter().map(|(e, _)| e.id.clone()).collect(),
            });
        }
    });
    (markdown, ranges)
}

fn render_page(
    map: &SourceMap,
    edition: Edition,
    page: u32,
    record: impl FnMut(usize, &str, &[Projected<'_>]),
) -> String {
    project_linked(
        map,
        edition,
        None,
        |b| b.element.page == page,
        None,
        Some(page),
        record,
    )
}

// No publisher means text only. A publisher returning None still requests
// the illustrated edition's source-page fallback.
type Publisher<'a> = &'a dyn Fn(&Block) -> Option<String>;

/// Reading-only line joins. Offsets refer to the unmodified block text,
/// and word slots to its original page. An editor can always inspect both.
#[derive(serde::Serialize)]
pub struct LineJoin<'a> {
    pub page: u32,
    pub block: &'a str,
    pub words: [u32; 2],
    pub byte_offset: usize,
}

#[path = "hyphens.rs"]
mod hyphens;
pub use hyphens::{HyphenChange, JoinSide};

/// Compatibility view: internal ASCII deletions only, as in earlier receipts.
pub fn line_joins(map: &SourceMap) -> Vec<LineJoin<'_>> {
    hyphen_changes(map, Edition::Reading, |_| true)
        .into_iter()
        .filter(|c| c.left.block == c.right.block && c.original == Some('-') && c.output.is_none())
        .map(|c| LineJoin {
            page: c.left.page,
            block: c.left.block,
            words: [c.left.word, c.right.word],
            byte_offset: c.left.byte_offset,
        })
        .collect()
}

/// Use the same edition and block selector as the exported projection.
pub fn hyphen_changes(
    map: &SourceMap,
    edition: Edition,
    include: impl Fn(&Block) -> bool,
) -> Vec<HyphenChange<'_>> {
    plan(map, edition, include).changes
}

#[derive(Default)]
struct Plan<'a> {
    included: Vec<bool>,
    joins: std::collections::BTreeMap<usize, Element>,
    deferred: std::collections::BTreeMap<usize, &'a Block>,
    moved: std::collections::BTreeSet<usize>,
    list_tails: std::collections::BTreeMap<usize, usize>,
    changes: Vec<HyphenChange<'a>>,
}

fn plan(map: &SourceMap, edition: Edition, include: impl Fn(&Block) -> bool) -> Plan<'_> {
    let mut plan = Plan {
        included: map.blocks.iter().map(include).collect(),
        ..Plan::default()
    };
    if edition == Edition::Reading {
        for bridge in super::flow::reading_plan(&map.input, &map.blocks) {
            if !(bridge.left..=bridge.after).all(|i| !map.blocks[i].visible() || plan.included[i])
                || plan.deferred.contains_key(&bridge.after)
            {
                continue;
            }
            let mut left = map.blocks[bridge.left].element.clone();
            left.continues = true;
            left.tight = bridge.tight;
            plan.joins.insert(bridge.left, left);
            plan.moved.insert(bridge.note);
            plan.deferred.insert(bridge.after, &map.blocks[bridge.note]);
        }
        for (left, right) in super::flow::reading_wraps(&map.input, &map.blocks) {
            if plan.included[left]
                && plan.included[right]
                && !plan.joins.contains_key(&left)
                && !plan.deferred.contains_key(&left)
            {
                let mut link = map.blocks[left].element.clone();
                link.continues = true;
                plan.joins.insert(left, link);
            }
        }
    }
    hyphens::apply(map, edition, &mut plan);
    // Both original blocks participate in the reading range. Only the
    // separate emission of the continuation has to be suppressed.
    plan.moved.extend(plan.list_tails.values().copied());
    plan
}

/// Synthetic pictures own source labels independently of the caption or alt.
/// Cover art has no caption link; identify it by the stable ID from covers.rs
/// rather than repeating the text of ordinary uncaptioned pictures.
fn figure_words(out: &mut String, block: &Block, page: &super::PageInput, reading: bool) {
    use crate::layout::Origin;

    let Some(crop) = block.crop else { return };
    let e = &block.element;
    if e.image_asset.is_some()
        || !super::edit::positive(crop)
        || e.words.is_empty()
        || (block.caption_id.is_none() && e.id != format!("p{}-cover-art", e.page))
    {
        return;
    }
    // Automatic crops can own words by center. Require whole words after a
    // crop or when an edited picture lacks its journal-derived source binding.
    let strict = !block.uses_automatic_crop();
    let mut text = String::new();
    let mut previous = None;
    let mut omitted = 0usize;
    for &id in &e.words {
        let Some(word) = page.words.get(id as usize) else {
            continue;
        };
        let value = word.text.trim();
        let r = word.bbox;
        if value.is_empty()
            || !super::edit::positive(r)
            || (strict
                && (r.x < crop.x
                    || r.y < crop.y
                    || r.right() > crop.right()
                    || r.bottom() > crop.bottom()))
        {
            continue;
        }
        if reading && (word.hidden || word.origin != Origin::Native) {
            omitted += 1;
            continue;
        }
        if !text.is_empty() {
            text.push(if previous == Some(word.line) {
                ' '
            } else {
                '\n'
            });
        }
        text.push_str(value);
        previous = Some(word.line);
    }
    if !text.is_empty() {
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(if reading {
            "> **Figure labels**\n>\n> "
        } else {
            "> **Unverified figure text**\n>\n> "
        });
        out.push_str(&literal(&text));
    }
    if omitted > 0 {
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        let noun = if omitted == 1 { "word" } else { "words" };
        let _ = write!(
            out,
            "> The source transcript retains {omitted} optically inferred or hidden label {noun} for this figure."
        );
    }
}

// Resolve stable links independently of reading order. Native placements can
// lack links: use only an immediately following, aligned caption for an empty
// illustrated label. Never use proximity as evidence for deleting text.
fn picture_labels<'a>(
    blocks: &'a [Block],
    plan: &Plan<'_>,
    illustrated: bool,
) -> std::collections::HashMap<usize, &'a str> {
    use std::collections::{HashMap, HashSet};

    let mut captions = HashMap::new();
    let mut claims = HashMap::new();
    let mut labels = HashSet::new();
    let mut repeated = HashSet::new();
    for (i, b) in blocks.iter().enumerate() {
        let e = &b.element;
        if let Some(id) = b.caption_id.as_deref() {
            *claims.entry(id).or_insert(0usize) += 1;
        }
        if e.role != Role::Caption || !plan.included[i] || !b.visible() {
            continue;
        }
        captions.insert(e.id.as_str(), i);
        if let Some((label, _)) = super::figures::caption_parts(&e.text) {
            let key = (e.page, label.to_ascii_lowercase());
            if !labels.insert(key.clone()) {
                repeated.insert(key);
            }
        }
    }
    let mut result = HashMap::new();
    for (i, b) in blocks.iter().enumerate() {
        let e = &b.element;
        if e.role != Role::Picture
            || !plan.included[i]
            || !b.visible()
            || ((b.edited || e.image_asset.is_some()) && (illustrated || !b.inherited_alt))
            || illustrated != e.text.trim().is_empty()
        {
            continue;
        }
        let j = if let Some(id) = b.caption_id.as_deref() {
            let Some(&j) = captions.get(id) else { continue };
            if claims.get(id) != Some(&1) {
                continue;
            }
            j
        } else {
            let Some(next) = blocks.get(i + 1) else {
                continue;
            };
            let c = &next.element;
            if !illustrated
                || !super::flow::adjacent(b, next)
                || c.role != Role::Caption
                || !next.visible()
                || !plan.included[i + 1]
                || claims.contains_key(c.id.as_str())
                || c.words.is_empty()
                || !e.words.is_empty()
                || b.crop != Some(e.bbox)
            {
                continue;
            }
            let gap = c.bbox.y - e.bbox.bottom();
            if !(0.0..=2.0 * c.bbox.h).contains(&gap)
                || e.bbox.overlap_x(&c.bbox) < 0.8 * e.bbox.w.min(c.bbox.w)
            {
                continue;
            }
            i + 1
        };
        let cap = &blocks[j];
        if cap.element.page != e.page
            || (cap.edited && !b.inherited_alt)
            || plan.joins.contains_key(&j)
        {
            continue;
        }
        let Some((label, title)) = super::figures::caption_parts(&cap.element.text) else {
            continue;
        };
        if illustrated {
            if !repeated.contains(&(e.page, label.to_ascii_lowercase())) {
                result.insert(i, label);
            }
        } else if e.text.trim() == label || e.text.trim() == title {
            result.insert(i, label);
        }
    }
    result
}

fn project(
    map: &SourceMap,
    edition: Edition,
    asset: Option<Publisher<'_>>,
    include: impl Fn(&Block) -> bool,
    cell_asset: Option<CellPublisher<'_>>,
    only_page: Option<u32>,
) -> String {
    project_linked(
        map,
        edition,
        asset,
        include,
        cell_asset,
        only_page,
        |_, _, _| {},
    )
}

fn project_linked(
    map: &SourceMap,
    edition: Edition,
    asset: Option<Publisher<'_>>,
    include: impl Fn(&Block) -> bool,
    cell_asset: Option<CellPublisher<'_>>,
    only_page: Option<u32>,
    mut record: impl FnMut(usize, &str, &[Projected<'_>]),
) -> String {
    let mut emit = |out: &mut String, body: &str, sources: &[Projected<'_>]| {
        record(out.len(), body, sources);
        out.push_str(body);
    };
    let reading = edition == Edition::Reading;
    let illustrated = asset.is_some();
    let cell_asset = cell_asset.filter(|_| reading && illustrated);
    let render = |elements: &[Projected<'_>]| styled(map, elements, reading, illustrated);
    let mut out = String::new();
    let plan = plan(map, edition, include);
    let labels = picture_labels(&map.blocks, &plan, illustrated);
    let Plan {
        included,
        joins,
        deferred,
        moved,
        list_tails,
        ..
    } = plan;
    let mut blocks = map.blocks.iter().enumerate().peekable();
    let mut paragraph = Vec::new();
    let mut expected: Option<&str> = None;
    // For each list depth retain the body column and last printed ordinal.
    let mut columns: Vec<(usize, Option<u32>)> = Vec::new();
    let mut table_link = None;
    for p in &map.input.pages {
        if !reading && only_page.is_none_or(|n| n == p.number) {
            let _ = write!(out, "<!-- page {} -->\n\n", p.number);
            columns.clear();
        }
        while blocks
            .peek()
            .is_some_and(|(_, b)| b.element.page == p.number)
        {
            let (index, b) = blocks.next().expect("peeked");
            // Filtering a visible block must not create a new table edge.
            if b.visible() && (b.element.role != Role::Table || !included[index]) {
                table_link = None;
            }
            if moved.contains(&index) {
                continue;
            }
            if !included[index]
                || b.removed
                || !(b.visible() || (!reading && b.layer == Layer::Running))
            {
                continue;
            }
            let e = joins.get(&index).unwrap_or(&b.element);
            let text = e.text.trim();
            if text.is_empty()
                && !matches!(e.role, Role::Picture | Role::Table)
                && (illustrated || e.role != Role::Code || e.text.is_empty())
            {
                continue;
            }
            // A page turn belongs to its original successor. A user edit may
            // have inserted, removed or moved a paragraph at that boundary.
            if !paragraph.is_empty()
                && (e.role != Role::Paragraph || expected.is_some_and(|id| id != e.id))
            {
                emit(&mut out, &render(&paragraph), &paragraph);
                out.push_str("\n\n");
                paragraph.clear();
            }
            if !matches!(e.role, Role::ListItem | Role::Picture) {
                columns.clear();
            }
            let mut body = match e.role {
                Role::Picture => match asset {
                    None if labels.contains_key(&index) => String::new(),
                    None => literal(text),
                    Some(asset) => {
                        let path = asset(b).and_then(destination);
                        let escape: fn(&str) -> String = if path.is_some() { alt } else { literal };
                        let label = if let Some(label) = labels.get(&index) {
                            escape(label)
                        } else if text.is_empty() {
                            format!("Image on page {}", p.number)
                        } else {
                            escape(text)
                        };
                        match path {
                            Some(path) => format!("![{label}]({path})"),
                            None => format!("[{label}](source.pdf#page={})", p.number),
                        }
                    }
                },
                Role::Title | Role::Heading => {
                    let level = super::navigation::heading_level(e);
                    format!("{} {}", "#".repeat(level as usize), render(&[(e, b)]))
                }
                Role::Code => code(&e.text),
                Role::Table => table(b, p, reading, &mut table_link, cell_asset),
                Role::ListItem => {
                    let shape = selection_prefix(map, b, text);
                    let number = ordinal(text)
                        .filter(|_| shape.is_none())
                        .and_then(|(digits, _)| digits.parse::<u32>().ok());
                    let label = number.map_or_else(|| "-".to_owned(), |n| format!("{n}."));
                    let depth = usize::from(b.indent.unwrap_or(0)).min(6).min(columns.len());
                    let start = columns[..depth].last().map_or(0, |&(column, _)| column);
                    // CommonMark counts siblings from the first ordinal even
                    // across blank lines. Terminate a discontinuous list at
                    // its own depth, outside the linked passage ranges.
                    let previous = columns.get(depth).and_then(|&(_, n)| n);
                    if previous.zip(number).is_some_and(|(prev, n)| prev + 1 != n) {
                        let _ = write!(out, "{:start$}<!-- -->\n\n", "");
                    } else if !columns.is_empty()
                        && (depth < columns.len() || number.is_none_or(|n| n == 1))
                    {
                        out.pop();
                    }
                    columns.truncate(depth);
                    columns.push((start + label.len() + 1, number));
                    let content = if let Some(&j) = list_tails.get(&index) {
                        let tail = &map.blocks[j];
                        paragraph.push((e, b));
                        paragraph.push((joins.get(&j).unwrap_or(&tail.element), tail));
                        render(&paragraph)
                    } else {
                        render(&[(e, b)])
                    };
                    format!(
                        "{}{label} {}{content}",
                        " ".repeat(start),
                        shape.map_or_else(String::new, |v| format!("{v} "))
                    )
                }
                Role::Paragraph => {
                    paragraph.push((e, b));
                    if reading && e.continues {
                        expected = b.continuation.as_deref();
                        continue;
                    }
                    render(&paragraph)
                }
                _ => render(&[(e, b)]),
            };
            if e.role == Role::Picture && (!illustrated || !reading) {
                figure_words(&mut body, b, p, reading);
            }
            if !body.trim().is_empty() {
                // An omitted illustration did not interrupt the list.
                if e.role == Role::Picture {
                    columns.clear();
                }
                let single = [(e, b)];
                let sources = if paragraph.is_empty() {
                    &single[..]
                } else {
                    &paragraph[..]
                };
                emit(&mut out, body.trim_end(), sources);
                out.push_str("\n\n");
                if let Some(note) = deferred.get(&index) {
                    columns.clear();
                    let sources = [(&note.element, *note)];
                    emit(&mut out, &render(&sources), &sources);
                    out.push_str("\n\n");
                }
            }
            paragraph.clear();
        }
    }
    if !paragraph.is_empty() {
        emit(&mut out, &render(&paragraph), &paragraph);
    }
    out.truncate(out.trim_end().len());
    out.push('\n');
    out
}
