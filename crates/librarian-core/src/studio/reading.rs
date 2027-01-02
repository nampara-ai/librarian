//! Preserve the transcript. Mark unresolved table amounts in Reading.
//! Detailed review evidence belongs in the receipt.
mod positions;
pub(super) use positions::selection_ranges;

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
    escape_linked(text, at_start, image_alt, |_, _| {})
}

// Record boundaries before escaping. A consumed CRLF has no interior
// boundary in the emitted <br>, even when a caller requests one.
fn escape_linked(
    text: &str,
    at_start: bool,
    image_alt: bool,
    mut mark: impl FnMut(usize, usize),
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut offset = 0;
    let mut leading = at_start;
    let mut digits = false;
    let mut ws = 0usize;
    while let Some(ch) = chars.next() {
        mark(offset, out.len());
        offset += ch.len_utf8();
        match ch {
            '\r' | '\n' => {
                if ch == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                    offset += 1;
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
    mark(offset, out.len());
    out
}

use crate::layout::render::marks::{
    BOLD, CODE, HIGHLIGHT, ITALIC, STRUCK, SUP, UNDERLINE, close_marks, mark_style, open_marks,
    segments,
};

struct Run {
    start: usize,
    end: usize,
    style: u8,
}

// A separate count for each face retains nested combinations.
fn runs(text: &str, events: Vec<(usize, u8, bool)>, base: u8, respect_gaps: bool) -> Vec<Run> {
    let mut result: Vec<Run> = Vec::new();
    let mut interrupted = 0;
    for (start, end, style) in segments(text.len(), events, base) {
        let part = &text[start..end];
        let core = part.trim();
        if !core.is_empty() {
            let a = end - part.trim_start().len();
            let b = a + core.len();
            if let Some(last) = result.last_mut().filter(|r| {
                r.style == style && style & interrupted == 0 && (style & SUP == 0 || r.end == a)
            }) {
                last.end = b;
            } else {
                result.push(Run {
                    start: a,
                    end: b,
                    style,
                });
            }
            interrupted = 0;
        } else if respect_gaps && !part.is_empty() {
            // A blank inserted between marked letters carries no original
            // ink. A style event without any intervening text is not a gap.
            interrupted |= (STRUCK | UNDERLINE | HIGHLIGHT | BOLD | ITALIC) & !style;
        }
    }
    result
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
    open_marks(out, style);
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
        let fence = crate::layout::render::ticks(text, 1);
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
    close_marks(out, style);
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

fn list_label(map: &SourceMap, b: &Block, text: &str) -> (Option<u32>, String, String) {
    let shape = selection_prefix(map, b, text);
    let number = ordinal(text)
        .filter(|_| shape.is_none())
        .and_then(|(digits, _)| digits.parse::<u32>().ok());
    let label = number.map_or_else(|| "-".to_owned(), |n| format!("{n}."));
    (
        number,
        label,
        shape.map_or_else(String::new, |v| format!("{v} ")),
    )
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

// In new native imports a font-size and baseline transition can mark
// the end of the word, even when it contains date separators. Its UTF-8
// interval must also be present on the composed surface.
fn printed_suffix(
    word: &crate::layout::Word,
    spans: &[crate::layout::Span],
    at: usize,
) -> Option<usize> {
    let [tail] = word.scripts.as_slice() else {
        return None;
    };
    let offset = tail.start as usize;
    let end = tail.end as usize;
    if tail.lowered
        || offset == 0
        || offset >= end
        || end != word.text.len()
        || !word.text.is_char_boundary(offset)
        || word.origin != crate::layout::Origin::Native
        || word.hidden
        || word.rotated
        || word.leftward
        || word.quarter_turns != 0
        || word.excluded.is_some()
        || word.reread
        || word.has_glyph_readings()
        || word.native_measurements.is_some()
        || word.superscript_start.is_some()
        || word.size <= 0.
        || word.baseline <= 0.
        || word.bbox.area() <= 0.
    {
        return None;
    }
    let a = at.checked_add(offset)?;
    let b = at.checked_add(end)?;
    let k = spans.partition_point(|s| s.end as usize <= a);
    let s = spans.get(k)?;
    (s.start as usize == a
        && s.end as usize == b
        && s.superscript
        && !s.subscript
        && !s.strikeout
        && !s.overprint
        && !s.code
        && s.link.is_none())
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
    let ordered = e.spans.windows(2).all(|w| w[0].end <= w[1].start);
    for (&slot, range) in block.element.words.iter().zip(ranges) {
        let Some(word) = page.words.get(slot as usize) else {
            continue;
        };
        let Some(offset) = digit_suffix(word).or_else(|| {
            if !ordered
                || page
                    .links
                    .iter()
                    .any(|l| l.rect.contains_center(&word.bbox))
            {
                return None;
            }
            printed_suffix(word, &e.spans, range.start)
        }) else {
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

fn contents_row(map: &SourceMap, elements: &[Projected<'_>]) -> Option<super::contents::Leader> {
    if let [(e, b)] = elements
        && e.role == Role::ListItem
        && b.layer == Layer::Contents
        && e.spans.is_empty()
        && (!b.edited || super::contents::locators::appended(map, b))
        && let Some(row) = super::contents::compact_leader(item_body(map, b, &e.text))
    {
        return Some(row);
    }
    None
}

fn body_part<'a>(map: &SourceMap, e: &'a Element, block: &Block) -> (usize, &'a str) {
    let part = if e.role == Role::ListItem {
        item_body(map, block, &e.text)
    } else {
        e.text.trim()
    };
    let from = e.text.trim_end().len() - part.len();
    (from, part)
}

fn styled(map: &SourceMap, elements: &[Projected<'_>], reading: bool, illustrated: bool) -> String {
    if reading && let Some(leader) = contents_row(map, elements) {
        return literal_line(&leader.row, true);
    }
    let mut text = String::new();
    let mut events = Vec::new();
    // Heading syntax already supplies the display weight. Preserve semantic
    // emphasis and code without wrapping every heading in bold delimiters.
    let role = elements[0].0.role;
    let heading = matches!(role, Role::Title | Role::Heading);
    for (index, &(e, block)) in elements.iter().enumerate() {
        if index > 0 && crate::layout::render::continuation_space(elements[index - 1].0, e) {
            text.push(' ');
        }
        let (from, part) = body_part(map, e, block);
        let mut measured = None;
        let prose = reading && e.typewritten_prose();
        for span in &e.spans {
            let marks = mark_style(span);
            if !reading && !span.superscript && marks == 0 {
                continue;
            }
            let (a, b) = (span.start as usize, span.end as usize);
            if a >= b || e.text.get(a..b).is_none() {
                continue;
            }
            let mut style = if reading {
                (u8::from(illustrated && span.italic) * ITALIC)
                    | (u8::from(illustrated && span.bold && !heading) * BOLD)
                    | (u8::from(span.code && !prose) * CODE)
            } else {
                0
            };
            style |= marks;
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
    let edited = elements.iter().any(|(_, b)| b.edited);
    for run in runs(&text, events, base, edited) {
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

pub(super) fn valid_grid(e: &Element) -> bool {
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

impl Block {
    /// The page editor may keep the printed grid when every cell is back at
    /// its original text and position. This says nothing about style or
    /// ownership of individual characters after an edit.
    pub fn keeps_printed_grid(&self) -> bool {
        let e = &self.element;
        if !self.edited
            || self.removed
            || e.role != Role::Table
            || e.origin != crate::layout::Origin::Native
            || self.original_cells.is_empty()
            || self.source_bbox() != Some(e.bbox)
            || !valid_grid(e)
        {
            return false;
        }
        let mut found = 0;
        for cell in &e.cells {
            if let Some(first) = self.original_cells.get(&(cell.row, cell.col)) {
                if cell.text != first.text {
                    return false;
                }
                found += 1;
            }
        }
        found == self.original_cells.len()
    }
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

// A separate raised mark must have an exact style range and an adjacent
// baseline in this cell. A smaller type size by itself could be a second line.
fn raised_word(
    page: &super::PageInput,
    cell: &crate::layout::Cell,
    i: usize,
    word: &crate::layout::Word,
    at: usize,
) -> bool {
    let spans = &cell.spans;
    let Some(s) = spans.get(spans.partition_point(|s| s.end as usize <= at)) else {
        return false;
    };
    if !s.superscript || s.start as usize != at || s.end as usize != at + word.text.len() {
        return false;
    }
    let visible = |w: &crate::layout::Word| {
        w.origin == crate::layout::Origin::Native
            && w.excluded.is_none()
            && !w.hidden
            && !w.rotated
            && !w.leftward
            && w.quarter_turns == 0
            && !w.reread
            && !w.has_glyph_readings()
            && w.measured_runs().is_empty()
            && w.superscript_start.is_none()
            && w.size > 0.
            && w.baseline > 0.
            && w.bbox.area() > 0.
            && cell.bbox.grow(1.).contains_center(&w.bbox)
            && !page.links.iter().any(|l| l.rect.contains_center(&w.bbox))
    };
    visible(word)
        && [i.checked_sub(1), Some(i + 1)]
            .into_iter()
            .flatten()
            .any(|j| {
                let Some(main) = cell
                    .words
                    .get(j)
                    .and_then(|&id| page.words.get(id as usize))
                else {
                    return false;
                };
                let gap = if j < i {
                    word.bbox.x - main.bbox.right()
                } else {
                    main.bbox.x - word.bbox.right()
                };
                visible(main)
                    && main.text.chars().any(char::is_alphanumeric)
                    && ((main.line == word.line
                        && crate::layout::raised_digits(
                            &word.text,
                            word.size,
                            main.size,
                            gap,
                            main.baseline - word.baseline,
                        ))
                        || (j < i && crate::layout::raised_mark(main, word)))
            })
}

/// Evidence for a warning on the current revision, without any cell text.
/// An address is always the physical, zero-based top left of a cell.
#[derive(Debug, serde::Serialize)]
#[serde(tag = "scope", rename_all = "snake_case")]
pub enum ReferenceCheck {
    Cells {
        cells: Vec<[u32; 2]>,
    },
    /// A missing history cannot establish that a current span was always absent.
    Table,
}

impl SourceMap {
    pub fn needs_table_reference_check(&self, block: &Block) -> bool {
        self.table_reference_check(block).is_some()
    }

    /// Page notices and inspector navigation must agree, including equal-text edits.
    pub fn table_reference_check(&self, block: &Block) -> Option<ReferenceCheck> {
        let e = &block.element;
        if !block.edited || e.role != Role::Table {
            return None;
        }
        let Some(page) = e
            .page
            .checked_sub(1)
            .and_then(|i| self.input.pages.get(i as usize))
            .filter(|p| p.number == e.page)
        else {
            return Some(ReferenceCheck::Table);
        };
        // A deserialized edit or a malformed source grid may already have
        // lost every span. Never infer a reassuring empty list in that case.
        if block.original_cells.is_empty() {
            return Some(ReferenceCheck::Table);
        }
        let mut cells = Vec::new();
        let mut found = 0usize;
        for cell in &e.cells {
            let Some(history) = block.original_cells.get(&(cell.row, cell.col)) else {
                continue;
            };
            found += 1;
            let mut source = 0usize;
            for &slot in &cell.words {
                let Some(w) = page.words.get(slot as usize) else {
                    return Some(ReferenceCheck::Table);
                };
                source += w.scripts.len() + usize::from(w.superscript_start.is_some());
            }
            // Both editions require one surviving source measurement per
            // event pair. Detached markers need the unedited original.
            let expected = source.max(
                history
                    .spans
                    .iter()
                    .filter(|s| s.superscript || s.subscript)
                    .count(),
            );
            if expected != 0
                && cell_suffixes(block, page, cell, false)
                    .is_none_or(|events| events.len() / 2 < expected)
            {
                cells.push([cell.row, cell.col]);
            }
        }
        if found != block.original_cells.len() {
            return Some(ReferenceCheck::Table);
        }
        cells.sort_unstable();
        if !cells.is_empty() && !valid_grid(e) {
            return Some(ReferenceCheck::Table);
        }
        (!cells.is_empty()).then_some(ReferenceCheck::Cells { cells })
    }
}

fn cell_suffixes(
    block: &Block,
    page: &super::PageInput,
    cell: &crate::layout::Cell,
    reading: bool,
) -> Option<Vec<(usize, u8, bool)>> {
    let edited = block.cell_replaced(cell);
    if block.element.origin != crate::layout::Origin::Native || block.element.page != page.number {
        return None;
    }
    let source = if edited {
        Some(block.original_cells.get(&(cell.row, cell.col))?)
    } else {
        None
    };
    let initial = source.map_or(cell.text.as_str(), |s| s.text.as_str());
    // Only use a binary lookup on disjoint source ranges. Overprints
    // and conflicting styles do not establish a raised reference.
    let ordered = cell.spans.iter().any(|s| s.superscript)
        && cell.spans.iter().all(|s| {
            s.start < s.end
                && !s.overprint
                && !s.strikeout
                && !s.code
                && !s.subscript
                && s.link.is_none()
        })
        && cell.spans.windows(2).all(|p| p[0].end <= p[1].start);
    // A detached note also needs the position of its neighbor. Use
    // it only on the original grid, not across a manual replacement.
    let separate = reading && ordered && !edited;
    if !ordered
        && !cell.words.iter().any(|&id| {
            page.words
                .get(id as usize)
                .is_some_and(|w| w.superscript_start.is_some())
        })
    {
        return None;
    }
    let mut at = 0;
    let mut events = Vec::new();
    for (i, &slot) in cell.words.iter().enumerate() {
        let word = page.words.get(slot as usize)?;
        if i > 0 {
            if initial.as_bytes().get(at) != Some(&b' ') {
                return None;
            }
            at += 1;
        }
        if !initial.get(at..)?.starts_with(&word.text) {
            return None;
        }
        let from = at;
        at += word.text.len();
        let position = if let Some(history) = source {
            let Some(pos) = history.position(from, at) else {
                continue;
            };
            let end = pos.checked_add(word.text.len())?;
            if !ordered
                || cell.text.get(pos..end)? != word.text
                || cell.text[..pos]
                    .chars()
                    .next_back()
                    .is_some_and(|ch| !ch.is_whitespace())
                || cell.text[end..]
                    .chars()
                    .next()
                    .is_some_and(|ch| !ch.is_whitespace())
            {
                continue;
            }
            pos
        } else {
            from
        };
        let offset = digit_suffix(word)
            .filter(|_| !edited)
            .or_else(|| {
                if ordered {
                    printed_suffix(word, &cell.spans, position)
                } else {
                    None
                }
            })
            .or_else(|| (separate && raised_word(page, cell, i, word, position)).then_some(0));
        if let Some(offset) = offset
            && cell.bbox.grow(1.).contains_center(&word.bbox)
            && !page
                .links
                .iter()
                .any(|link| link.rect.contains_center(&word.bbox))
        {
            events.push((position + offset, SUP, true));
            events.push((position + word.text.len(), SUP, false));
        }
    }
    (at == initial.len()).then_some(events)
}

// Cell spans refer to the current composed text. Measured superscripts
// refer to source words, so only those offsets require exact replay.
fn cell_reading(
    block: &Block,
    page: &super::PageInput,
    cell: &crate::layout::Cell,
    html: bool,
    reading: bool,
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
    // A cell can have an exact edit even when a damaged or oversized grid
    // could not retain its per-cell history. Preserve gaps conservatively.
    let edited = block.cell_replaced(cell);
    let mut events = cell_suffixes(block, page, cell, reading).unwrap_or_default();
    for span in &cell.spans {
        let style = mark_style(span);
        let (a, b) = (span.start as usize, span.end as usize);
        if style != 0 && a < b && cell.text.get(a..b).is_some() {
            events.push((a, style, true));
            events.push((b, style, false));
        }
    }
    if events.is_empty() {
        return escape(&cell.text);
    }
    let mut out = String::new();
    let mut at = 0;
    for run in runs(&cell.text, events, 0, edited) {
        out.push_str(&escape(&cell.text[at..run.start]));
        open_marks(&mut out, run.style);
        if run.style & SUP != 0 {
            out.push_str("<sup>");
        }
        out.push_str(&escape(&cell.text[run.start..run.end]));
        if run.style & SUP != 0 {
            out.push_str("</sup>");
        }
        close_marks(&mut out, run.style);
        at = run.end;
    }
    out.push_str(&escape(&cell.text[at..]));
    out
}

fn table<'a>(
    b: &'a Block,
    page: &super::PageInput,
    reading: bool,
    link: &mut Option<TableLink<'a>>,
    cell_asset: Option<CellPublisher<'_>>,
    review: Option<&crate::records::AmountReview>,
    leaders: Option<&crate::records::leaders::Cells>,
) -> String {
    let render_cell = |cell: &crate::layout::Cell, html| {
        let mut body = if let Some(run) = leaders.and_then(|cs| cs.dots.get(&(cell.row, cell.col)))
        {
            ".".repeat(usize::from(run.count))
        } else if leaders.is_some_and(|cs| cs.dashes.contains_key(&(cell.row, cell.col))) {
            let mut label = cell.clone();
            label.text = label.text.replacen(" - ", " -- ", 1);
            label.words.clear();
            cell_reading(b, page, &label, html, reading)
        } else {
            cell_reading(b, page, cell, html, reading)
        };
        if review.is_some_and(|r| cell.words.iter().any(|w| r.words.binary_search(w).is_ok())) {
            body.insert_str(0, "Unverified amount · ");
        }
        body
    };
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
            out.push_str(&render_cell(cell, false));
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
            cell.spans.clear();
            cell.words.clear();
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
            |cell| render_cell(cell, true),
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
            render_cell(cell, false)
        };
    }
    // Multiline headings and merged cells already took the HTML path.
    // cell_reading has escaped the source and inserted trusted inline marks.
    // Treating its output as printed text again exposes those marks.
    crate::layout::render::pipe_table(
        &safe,
        u32::from(!first_is_data),
        reading && !first_is_data,
        |_, _, _| {},
        |_, fragment| fragment.to_owned(),
    )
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

/// Single-use transcript for editors that treat page comments as delimiters.
/// Discontinuous lists also need an empty HTML comment to restart numbering.
/// Check the emitted block bodies before they are mixed with those separators.
/// A literal comment opener in a code block must still prevent publication.
pub fn editor_transcript(map: &SourceMap) -> Option<String> {
    if map.input.pages.is_empty()
        || !map
            .input
            .pages
            .iter()
            .enumerate()
            .all(|(i, p)| p.number as usize == i + 1)
    {
        return None;
    }
    let mut ambiguous = false;
    let markdown = project_linked(
        map,
        Edition::Transcript,
        None,
        |_| true,
        None,
        None,
        |_, body, _| ambiguous |= body.contains("<!--"),
    );
    (!ambiguous).then_some(markdown)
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
    linked_ranges(map, edition, page, |_, _, _| {})
}

fn linked_ranges(
    map: &SourceMap,
    edition: Edition,
    page: u32,
    mut record: impl FnMut(usize, &str, &[Projected<'_>]),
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
            record(start, body.trim_end(), elements);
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
    let mut index_names = if reading {
        crate::layout::render::index_labels(
            map.blocks
                .iter()
                .enumerate()
                .filter(|(i, b)| included[*i] && b.visible() && !moved.contains(i))
                .map(|(i, b)| (i, joins.get(&i).unwrap_or(&b.element))),
        )
    } else {
        Default::default()
    };
    let mut blocks = map.blocks.iter().enumerate().peekable();
    let mut paragraph = Vec::new();
    let mut expected: Option<&str> = None;
    // For each list depth retain the body column and last printed ordinal.
    let mut columns: Vec<(usize, Option<u32>)> = Vec::new();
    let mut table_link = None;
    let review = if reading {
        crate::records::amount_review(map, only_page)
    } else {
        Vec::new()
    };
    for p in &map.input.pages {
        let leaders = if reading && only_page.is_none_or(|n| n == p.number) {
            crate::records::leaders::current(p, map.blocks.iter())
        } else {
            Default::default()
        };
        let amounts = review
            .binary_search_by_key(&p.number, |r| r.page)
            .ok()
            .map(|i| &review[i]);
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
                Role::Code => crate::layout::render::code_block(e, true),
                Role::Table => {
                    let body = table(
                        b,
                        p,
                        reading,
                        &mut table_link,
                        cell_asset,
                        amounts,
                        leaders.get(&e.id),
                    );
                    if amounts.is_some_and(|r| r.incomplete) {
                        format!("Amount review incomplete on page {}.\n\n{body}", p.number)
                    } else {
                        body
                    }
                }
                Role::ListItem => {
                    let (number, label, shape) = list_label(map, b, text);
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
                    format!("{}{label} {}{content}", " ".repeat(start), shape)
                }
                Role::Paragraph => {
                    paragraph.push((e, b));
                    if reading && e.continues {
                        expected = b.continuation.as_deref();
                        continue;
                    }
                    if paragraph.len() == 1
                        && let Some(label) = index_names.remove(&index)
                    {
                        label
                    } else {
                        render(&paragraph)
                    }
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
