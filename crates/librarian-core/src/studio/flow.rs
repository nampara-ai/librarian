//! Recover missed line wraps without rewriting source text or moving blocks.
use super::{Block, Layer};
use crate::layout::{DocumentInput, Element, Evidence, Origin, PageInput, Rect, Role};
use regex::Regex;
use std::sync::LazyLock;

struct Line {
    block: usize,
    area: Rect,
    origin: Origin,
    words: usize,
}

struct Join {
    left: usize,
    right: usize,
    tight: bool,
    note: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pass {
    /// Links saved in the map.
    Stitch,
    /// Reading only. Wraps interrupted by one footnote.
    Notes,
    /// Reading only. Wraps whose next row lost its left edge.
    Clipped,
}

pub(super) fn stitch(input: &DocumentInput, blocks: &mut [Block]) {
    for join in joins(input, blocks, Pass::Stitch) {
        let e = &mut blocks[join.left].element;
        e.continues = true;
        e.tight = join.tight;
    }
}

/// Original block indices. Only the Reading renderer may buffer `note` until
/// immediately after `after` and continue `left` with the indicated spacing.
pub(super) struct Bridge {
    pub(super) left: usize,
    pub(super) tight: bool,
    pub(super) note: usize,
    pub(super) after: usize,
}

/// Original indices of adjacent paragraphs to continue with a space. Only the
/// Reading renderer may use them. The saved links and segmentation stay put.
pub(super) fn reading_wraps(input: &DocumentInput, blocks: &[Block]) -> Vec<(usize, usize)> {
    joins(input, blocks, Pass::Clipped)
        .into_iter()
        .map(|join| (join.left, join.right))
        .collect()
}

pub(super) fn reading_plan(input: &DocumentInput, blocks: &[Block]) -> Vec<Bridge> {
    if !blocks
        .iter()
        .any(|b| b.visible() && b.element.role == Role::Footnote)
    {
        return Vec::new();
    }
    let mut plan = Vec::new();
    for join in joins(input, blocks, Pass::Notes) {
        let Some(note) = join.note else { continue };
        // Follow only actual paragraph links. Never seek forward to an
        // unrelated sentence just because it ends with punctuation.
        let mut after = join.right;
        for (i, b) in blocks.iter().enumerate().skip(after + 1) {
            if !blocks[after].element.continues || b.removed {
                break;
            }
            if !b.visible() {
                continue;
            }
            if blocks[after]
                .continuation
                .as_deref()
                .is_some_and(|id| id != b.element.id)
                || !prose(b)
                || b.element.page != blocks[join.right].element.page
            {
                break;
            }
            after = i;
        }
        let last = &blocks[after].element;
        if !last.continues
            && last
                .text
                .trim_end()
                .trim_end_matches(['”', '’', '"', '\'', ')', ']'])
                .ends_with(['.', '!', '?', '…'])
        {
            plan.push(Bridge {
                left: join.left,
                tight: join.tight,
                note,
                after,
            });
        }
    }
    plan
}

fn joins(input: &DocumentInput, blocks: &[Block], pass: Pass) -> Vec<Join> {
    let mut result = Vec::new();
    let mut lines = Vec::new();
    let mut references = false;
    let mut obstacles = std::collections::BTreeMap::<u32, Vec<Rect>>::new();
    for b in blocks.iter().filter(|b| b.visible()) {
        let e = &b.element;
        if matches!(
            e.role,
            Role::Picture | Role::Caption | Role::Table | Role::ListItem | Role::Code
        ) && let Some(source) = b.source_bbox()
        {
            // Lines come from source words. Editing the canvas must not obstruct
            // a wrap elsewhere or uncover one that the original artwork blocked.
            obstacles.entry(e.page).or_default().push(source);
        }
    }
    for (i, b) in blocks.iter().enumerate() {
        // Running matter, backing scans and the original pieces behind
        // replacement blocks do not participate in the reading sequence.
        if !b.visible() && !b.removed {
            continue;
        }
        let e = &b.element;
        if b.visible() && matches!(e.role, Role::Title | Role::Heading) && b.layer == Layer::Content
        {
            references = matches!(
                e.text.trim().trim_end_matches(':').to_lowercase().as_str(),
                "references"
                    | "bibliography"
                    | "works cited"
                    | "literature cited"
                    | "selected bibliography"
            );
        }
        if pass == Pass::Notes
            && b.visible()
            && b.layer == Layer::Content
            && !b.edited
            && e.role == Role::Footnote
            && !e.text.trim().is_empty()
            // A destination rectangle is not evidence of a printed note.
            && b.source_bbox().is_some_and(|r| r.finite() && r.w > 0.0 && r.h > 0.0)
        {
            continue;
        }
        let start = lines.len();
        let objects = obstacles.get(&e.page).map_or(&[][..], Vec::as_slice);
        if references || append(input, b, i, objects, pass, &mut lines).is_none() {
            repair(input, blocks, &lines[..start], pass, &mut result);
            lines.clear();
        }
    }
    repair(input, blocks, &lines, pass, &mut result);
    result
}

fn page(input: &DocumentInput, number: u32) -> Option<&PageInput> {
    input
        .pages
        .get(number.checked_sub(1)? as usize)
        .filter(|p| {
            p.number == number
                && p.width.is_finite()
                && p.height.is_finite()
                && p.width > 0.0
                && p.height > 0.0
        })
}

fn prose(b: &Block) -> bool {
    !b.edited && body(b)
}

// Track the original position across journal replay. A moved block or a
// rewritten paragraph must never supply evidence for a new join.
#[derive(Debug, Clone, Copy, Default)]
pub(super) enum Position {
    #[default]
    Original,
    Source {
        index: usize,
        corrections: u8,
    },
    Changed,
}

impl Position {
    pub(super) fn bind(&mut self, index: usize) {
        if matches!(self, Self::Original) {
            *self = Self::Source {
                index,
                corrections: 0,
            };
        }
    }

    pub(super) fn revise(&mut self, before: &str, after: &str) {
        let Self::Source { corrections, .. } = self else {
            return;
        };
        // Preserve at most two short spelling repairs. Spaces, punctuation,
        // numbers and capital letters belong to the layout or reading evidence.
        if before == after {
            return;
        }
        let mut a = before.split_inclusive(char::is_whitespace);
        let mut b = after.split_inclusive(char::is_whitespace);
        loop {
            let (x, y) = match (a.next(), b.next()) {
                (Some(x), Some(y)) => (x, y),
                (None, None) => return,
                _ => {
                    *self = Self::Changed;
                    return;
                }
            };
            if x == y {
                continue;
            }
            if *corrections >= 2 || !small_repair(x, y) {
                *self = Self::Changed;
                return;
            }
            *corrections += 1;
        }
    }
}

fn small_repair(a: &str, b: &str) -> bool {
    let same = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    let a = &a.as_bytes()[same..];
    let b = &b.as_bytes()[same..];
    let end = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    [a, b]
        .into_iter()
        .all(|s| s.len() - end <= 3 && s[..s.len() - end].iter().all(u8::is_ascii_lowercase))
}

pub(super) fn adjacent(a: &Block, b: &Block) -> bool {
    match (a.source_position, b.source_position) {
        (Position::Original, Position::Original) => true,
        (Position::Source { index: a, .. }, Position::Source { index: b, .. }) => {
            a.checked_add(1) == Some(b)
        }
        _ => false,
    }
}

fn body(b: &Block) -> bool {
    let e = &b.element;
    b.visible()
        && b.layer == Layer::Content
        && b.indent.is_none()
        && b.marker.is_none()
        && b.caption_id.is_none()
        && b.crop.is_none()
        && e.role == Role::Paragraph
        && e.evidence == Evidence::Layout
        && e.level.is_none()
        && !e.bold
        && !e.words.is_empty()
        && !e.text.trim().is_empty()
        && e.cells.is_empty()
        && e.image_asset.is_none()
        && !e.spans.iter().any(|s| s.code)
        && !e.text.contains(['\n', '\r', '\t', '\u{2028}', '\u{2029}'])
        && !entry(&e.text)
}

// Layout ordered the word references. Recover line boxes from overlap;
// miner line IDs and scaled OCR font sizes are unreliable.
fn append(
    input: &DocumentInput,
    b: &Block,
    index: usize,
    objects: &[Rect],
    pass: Pass,
    lines: &mut Vec<Line>,
) -> Option<()> {
    if !body(b) {
        return None;
    }
    let e = &b.element;
    let p = page(input, e.page)?;
    if pass == Pass::Clipped {
        if matches!(b.source_position, Position::Changed)
            || (b.edited && matches!(b.source_position, Position::Original))
        {
            return None;
        }
    } else if b.edited {
        return None;
    }
    let start = lines.len();
    for &id in &e.words {
        let w = p.words.get(id as usize)?;
        let r = w.bbox;
        let origin = if w.hidden && w.origin == Origin::Native {
            Origin::OcrLayer
        } else {
            w.origin
        };
        if origin == Origin::Model
            || w.rotated
            || w.quarter_turns != 0
            || w.excluded.is_some()
            || !r.finite()
            || !(r.w > 0.0 && r.h > 0.0)
            || !r.right().is_finite()
            || !r.bottom().is_finite()
            || !(0.0..=p.width).contains(&r.cx())
            || !(0.0..=p.height).contains(&r.cy())
            || origin == Origin::Ocr
                && (!(0.5..=1.0).contains(&w.confidence) || w.text.trim().is_empty())
        {
            return None;
        }
        if let Some(line) = lines.last_mut().filter(|l| l.block == index) {
            let a = line.area;
            if line.origin != origin {
                return None;
            }
            if a.overlap_y(&r) >= 0.45 * a.h.min(r.h) {
                if r.x - a.right() > 3.0 * a.h.max(r.h) || r.right() < a.right() - 0.5 * a.h {
                    return None;
                }
                line.area = a.union(&r);
                line.words += 1;
                continue;
            }
            if r.cy() <= a.cy() {
                return None;
            }
        }
        lines.push(Line {
            block: index,
            area: r,
            origin,
            words: 1,
        });
    }
    if lines[start..]
        .iter()
        .any(|l| objects.iter().any(|r| r.intersection_area(&l.area) > 0.0))
    {
        return None;
    }
    Some(())
}

// Dates in prose are not author signatures. Require an adjacent initial,
// a parenthesized publication year or an explicitly punctuated author/date.
fn entry(text: &str) -> bool {
    static PREFIX: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"^(?:[•▪◦†‡*§¶]|[-–—+]\s|\[(?:\d+|[a-zA-Z])\]|",
            r"\(?(?:\d+(?:\.\d+)*|[a-zA-Z]|[ivxlcdmIVXLCDM]+)[.)](?:\s|$)|",
            r"\d{1,3}\s|(?i:fig(?:ure)?|table|plate|exhibit)\.?\s+\d|",
            r"\p{Lu}[\p{L}’'\-]+(?:,\s+\p{Lu}\.|,?\s+\(\d{4}[a-z]?\)|,\s+\d{4}\.))"
        ))
        .expect("entry prefix")
    });
    PREFIX.is_match(text.trim_start())
}

fn repair(
    input: &DocumentInput,
    blocks: &[Block],
    lines: &[Line],
    pass: Pass,
    result: &mut Vec<Join>,
) {
    for i in 1..lines.len() {
        let (a, b) = (lines[i - 1].block, lines[i].block);
        if a == b || blocks[a].element.continues || blocks[a].element.tight {
            continue;
        }
        let left = &blocks[a].element;
        let right = &blocks[b].element;
        let mut between = (a + 1..b).filter(|&j| blocks[j].visible());
        let note = between.next();
        if (pass == Pass::Notes) != note.is_some() || between.next().is_some() {
            continue;
        }
        let tail = left.text.trim_end();
        let head = right.text.trim_start();
        let tight = tail.ends_with(['-', '‐', '\u{ad}']);
        let open = if tight {
            tail.chars().rev().nth(1).is_some_and(char::is_alphabetic)
        } else {
            tail.trim_end_matches(['”', '’', '"', '\'', ')', ']'])
                .ends_with(|c: char| c.is_alphanumeric() || matches!(c, ',' | ';'))
        };
        // A superscript or OCR-flattened note number after sentence punctuation
        // does not reopen the sentence. A date or amount may still be open.
        let before_number = tail.trim_end_matches(char::is_numeric).trim_end();
        if !open
            || before_number.ends_with(['.', '!', '?', '…', ':'])
            || !(head.starts_with(char::is_lowercase) && wrap(input, blocks, lines, i, pass)
                || pass == Pass::Stitch && evenly_set(input, blocks, lines, i))
        {
            continue;
        }
        // Never rejoin a reviewer's split, whose suffix has a user ID. Never
        // fuse a hyphenated stem to a word that may have lost its first letters.
        if pass == Pass::Clipped
            && (tight
                || right.id.starts_with("user-")
                || left.id.starts_with("user-")
                || b != a + 1
                || !adjacent(&blocks[a], &blocks[b])
                || blocks[a].continuation.is_some()
                || tail.split_whitespace().take(5).count() < 5
                || head.split_whitespace().take(3).count() < 3
                || face(left, tail.len() - 1) != face(right, right.text.len() - head.len()))
        {
            continue;
        }
        if let Some(n) = note {
            let foot = &blocks[n].element;
            let Some(area) = blocks[n].source_bbox() else {
                continue;
            };
            let last = lines[i - 1].area;
            if foot.role != Role::Footnote
                || foot.page != left.page
                || right.page == left.page
                || area.y < last.bottom()
                || area.x >= last.right()
                || area.right() <= last.x
                || !(tight || tail.ends_with(char::is_alphabetic) || tail.ends_with(','))
                || tail.split_whitespace().take(5).count() < 5
                || head.split_whitespace().take(3).count() < 3
            {
                continue;
            }
        }
        result.push(Join {
            left: a,
            right: b,
            tight,
            note,
        });
    }
}

// Bold and italic at a byte offset.
fn face(e: &Element, at: usize) -> (bool, bool) {
    e.spans
        .iter()
        .filter(|s| (s.start as usize..s.end as usize).contains(&at))
        .fold((false, false), |f, s| (f.0 || s.bold, f.1 || s.italic))
}

// Lost letters move the left edge of one row inward. The next row of the same
// paragraph must return to the margin with the same leading, and the shifted
// row must still reach the right edge. `wrap` rejects a first-line indent.
fn clipped(lines: &[Line], i: usize) -> bool {
    let (a, next) = (lines[i - 1].area, &lines[i]);
    let b = next.area;
    let Some(below) = lines.get(i + 1).filter(|l| l.block == next.block) else {
        return false;
    };
    let h = (a.h + b.h) * 0.5;
    let pitch = below.area.cy() - b.cy();
    b.x - a.x > 0.65 * h
        && b.x - a.x <= 1.6 * h
        && pitch > 0.0
        && (below.area.x - a.x).abs() <= 0.65 * h
        && a.right() - b.right() <= 3.0 * h
        && (b.cy() - a.cy() - pitch).abs() <= 0.2 * pitch
}

// Compare with a bounded neighborhood, not a page-wide margin that could
// belong to another column. Exclude the proposed gap from the pitch sample.
fn wrap(input: &DocumentInput, blocks: &[Block], lines: &[Line], i: usize, pass: Pass) -> bool {
    let number = |l: &Line| blocks[l.block].element.page;
    let (prev, next) = (&lines[i - 1], &lines[i]);
    let (a, b) = (prev.area, next.area);
    let h = (a.h + b.h) * 0.5;
    if prev.origin != next.origin || a.h.min(b.h) < 0.6 * a.h.max(b.h) || a.w < 10.0 * h {
        return false;
    }
    // The embedded book path can have an entire line in a single box.
    // For new sources require independent word positions and a local pitch.
    let embedded = prev.origin == Origin::OcrLayer;
    if !embedded && (prev.words < 3 || next.words < 2 || a.h.min(b.h) < 0.75 * a.h.max(b.h)) {
        return false;
    }
    let cross = number(prev) != number(next);
    // Consider only rows whose left edge fails the ordinary test below. An
    // aligned pair without a saved link may have been separated in review.
    let rescue = pass == Pass::Clipped;
    if rescue && (cross || !clipped(lines, i)) {
        return false;
    }
    if cross {
        let (Some(p), Some(q)) = (page(input, number(prev)), page(input, number(next))) else {
            return false;
        };
        if p.number.checked_add(1) != Some(q.number)
            || a.bottom() < 0.75 * p.height
            || b.y > 0.25 * q.height
            || (p.width - q.width).abs() > 0.05 * p.width
            || (a.x - b.x).abs() > 2.0 * h
        {
            return false;
        }
    } else if !rescue && (a.x - b.x).abs() > 0.65 * h {
        return false;
    }

    let mut edge = a.right();
    let mut pitches = [0.0_f32; 8];
    let mut count = 0;
    for before in [true, false] {
        let anchor = if before { prev } else { next };
        let mut last = anchor.area;
        let mut next_width = anchor.area.w;
        let initial_count = count;
        for distance in 1..=4 {
            let Some(row) = (if before {
                i.checked_sub(distance + 1)
            } else {
                i.checked_add(distance)
            })
            .and_then(|j| lines.get(j)) else {
                break;
            };
            let r = row.area;
            let step = if before {
                last.cy() - r.cy()
            } else {
                r.cy() - last.cy()
            };
            if number(row) != number(anchor)
                || row.origin != anchor.origin
                || (r.x - anchor.area.x).abs() > 2.0 * h
                || !(0.65 * h..=1.55 * h).contains(&r.h)
                || !(0.65 * h..=2.4 * h).contains(&step)
            {
                break;
            }
            // A new first-line indent or a hanging entry is not a wrap.
            if distance == 1
                && (anchor.area.x - r.x).abs() > 0.75 * h
                && (cross || row.block == anchor.block)
            {
                return false;
            }
            next_width = next_width.max(r.right() - anchor.area.x);
            edge = edge.max(a.x + next_width);
            pitches[count] = step;
            count += 1;
            last = r;
        }
        if cross && (count == initial_count || (!before && next_width < 0.8 * a.w)) {
            return false;
        }
    }
    edge = edge.max(a.x + b.w);
    let spare = edge - a.right();
    if spare > (0.12 * (edge - a.x)).min(3.0 * h)
        && (cross || !embedded || !word_overflows(input, blocks, lines, i, spare))
    {
        return false;
    }
    if count == 0 && (!embedded || b.w < 0.85 * a.w) {
        return false;
    }
    if cross {
        return true;
    }
    pitches[..count].sort_unstable_by(f32::total_cmp);
    let limit = if count == 0 {
        1.65 * h
    } else {
        (1.25 * pitches[(count - 1) / 2]).min(2.1 * h)
    };
    (0.7 * h..=limit).contains(&(b.cy() - a.cy()))
}

// A scanned column can split at a name, a long word or the last word of a
// sentence. Require measurements from the same open sentence, independently
// of OCR paragraph breaks. Never infer this link across pages or user edits.
fn evenly_set(input: &DocumentInput, blocks: &[Block], lines: &[Line], i: usize) -> bool {
    let (prev, next) = (&lines[i - 1], &lines[i]);
    let left = &blocks[prev.block].element;
    let right = &blocks[next.block].element;
    let (a, b) = (prev.area, next.area);
    let h = (a.h + b.h) * 0.5;
    let tail = left.text.trim_end();
    let head = right.text.trim_start();
    let completes = |s: &str| {
        s.trim_end()
            .trim_end_matches(['”', '’', '"', '\'', ')', ']'])
            .ends_with(['.', '!', '?'])
    };
    let token = head.split_whitespace().next().unwrap_or_default();
    let capitals = |s: &str| !s.contains(char::is_lowercase);
    let same_case = capitals(token) == tail.split_whitespace().rev().take(2).all(capitals);
    if prev.origin != Origin::OcrLayer
        || prev.origin != next.origin
        || left.page != right.page
        || prev.words < 3
        || a.w < 10.0 * h
        || !tail.ends_with(|c: char| c.is_alphabetic() || c == ',')
        || !(head.starts_with(char::is_lowercase)
            || head.starts_with(char::is_uppercase) && same_case)
        || head.split_whitespace().take(6).any(|s| s.ends_with(':'))
        || face(left, tail.len() - 1) != face(right, right.text.len() - head.len())
    {
        return false;
    }
    let Some(word) =
        page(input, left.page).and_then(|p| p.words.get(*right.words.first()? as usize))
    else {
        return false;
    };
    if word.text.trim() != token {
        return false;
    }

    let gap = b.cy() - a.cy();
    let aligned = |r: Rect| (r.x - a.x).abs() <= 0.5 * h && (0.65 * h..=1.55 * h).contains(&r.h);
    // A short final word may have no ascenders or descenders. Use the
    // taller box for a coarse limit, then compare measured line intervals.
    if !aligned(b) || !(0.8 * h..=2.1 * a.h.max(b.h)).contains(&gap) {
        return false;
    }
    let mut edge = a.right().max(b.right());
    let mut samples = [0usize; 2];
    for (side, n) in samples.iter_mut().enumerate() {
        let mut last = if side == 0 { i - 1 } else { i };
        for _ in 0..4 {
            let j = if side == 0 {
                last.wrapping_sub(1)
            } else {
                last + 1
            };
            let Some(line) = lines.get(j) else { break };
            let e = &blocks[line.block].element;
            let pitch = (line.area.cy() - lines[last].area.cy()).abs();
            if e.page != left.page
                || line.origin != prev.origin
                || !aligned(line.area)
                || (pitch - gap).abs() > 0.20 * pitch
            {
                break;
            }
            if line.block != lines[last].block {
                let earlier = line.block.min(lines[last].block);
                let later = line.block.max(lines[last].block);
                if later != earlier + 1 || completes(&blocks[earlier].element.text) {
                    break;
                }
            }
            edge = edge.max(line.area.right());
            *n += 1;
            last = j;
        }
    }

    // At least three independent line intervals must support this spacing.
    // A solitary closing word can use the final space on the previous line.
    let width = edge - a.x;
    if samples[0] == 0 || samples[0] + samples[1] < 3 || width < 12.0 * h {
        return false;
    }
    let spare = edge - a.right();
    if samples[1] == 0 {
        return completes(head) && (spare <= 0.5 * h || word.bbox.w + 0.65 * h >= spare);
    }
    b.w >= 0.72 * width && a.w >= 0.72 * width && (spare <= 0.5 * h || word.bbox.w >= spare)
}

// A long first word can leave a ragged line even in a continuous paragraph.
// Require matching internal leading on both sides, not just a plausible gap.
fn word_overflows(
    input: &DocumentInput,
    blocks: &[Block],
    lines: &[Line],
    i: usize,
    spare: f32,
) -> bool {
    let (prev, next) = (&lines[i - 1], &lines[i]);
    let (Some(above), Some(below)) = (
        i.checked_sub(2).and_then(|j| lines.get(j)),
        lines.get(i + 1),
    ) else {
        return false;
    };
    let (a, b) = (prev.area, next.area);
    let h = (a.h + b.h) * 0.5;
    if above.block != prev.block
        || below.block != next.block
        || next.words < 2
        || spare > a.w / 3.0
        || !blocks[prev.block]
            .element
            .text
            .trim_end()
            .ends_with(char::is_alphabetic)
    {
        return false;
    }
    let gap = b.cy() - a.cy();
    for (row, pitch) in [
        (above.area, a.cy() - above.area.cy()),
        (below.area, below.area.cy() - b.cy()),
    ] {
        if (row.x - a.x).abs() > 0.65 * h
            || (row.x - b.x).abs() > 0.65 * h
            || !(0.65 * h..=1.55 * h).contains(&row.h)
            || !(0.65 * h..=2.4 * h).contains(&pitch)
            || (gap - pitch).abs() > 0.2 * pitch
        {
            return false;
        }
    }
    // Reject whole-line OCR boxes and leave room for box measurement error.
    let e = &blocks[next.block].element;
    let Some(word) = page(input, e.page).and_then(|p| p.words.get(*e.words.first()? as usize))
    else {
        return false;
    };
    e.text.split_whitespace().next() == Some(word.text.trim()) && word.bbox.w > spare + 0.5 * h
}
