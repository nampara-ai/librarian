//! Recover OCR bullets from neighboring lines with two distinct left edges.
//! The source paragraph stays intact; only the reading projection loses ink.
use super::{Block, Layer, from_words};
use crate::layout::ListMarker;
use crate::layout::{DocumentInput, Evidence, Origin, PageInput, Rect, Role, Word};
use std::collections::{BTreeMap, HashSet};

// A paired shape can be an answer on a form. Keep the actual character
// in editable text, including when a scan is split into list items.
pub(super) fn selection(c: char) -> bool {
    matches!(
        c,
        '▪' | '▫'
            | '●'
            | '○'
            | '◦'
            | '■'
            | '□'
            | '◼'
            | '◻'
            | '◆'
            | '◇'
            | '☐'
            | '☑'
            | '☒'
            | '✓'
            | '✔'
            | '✗'
            | '✘'
    )
}

struct Line {
    key: u32,
    body_key: u32,
    count: usize,
    field: bool,
    right: f32,
    colon: bool,
    square: Option<Rect>,
    block: usize,
    slot: usize,
    byte: usize,
    first: Rect,
    body: Rect,
    marker: Option<char>,
    height: f32,
    capital: bool,
    terminal: bool,
    boundary: bool,
    item: bool,
    wrap: bool,
}

fn marker(words: &[&Word], h: f32, optical: bool) -> Option<char> {
    let [head, next, ..] = words else { return None };
    let mut chars = head.text.trim().chars();
    let c = chars.next()?;
    if chars.next().is_some() || !"DdanOo•●○◦▪▫■□◼◻".contains(c) {
        return None;
    }
    let a = head.bbox;
    let b = next.bbox;
    // A surviving square can be taller than every lowercase word in the row.
    let h = if optical { h.max(a.h.min(1.8 * h)) } else { h };
    let indent = (b.x - a.x) / h;
    let gap = (b.x - a.right()) / h;
    if !(1.0..=4.0).contains(&indent)
        || !(0.35..=2.8).contains(&gap)
        || !(0.2..=1.5).contains(&(a.w / h))
        || (a.cy() - b.cy()).abs() > 0.55 * h
    {
        return None;
    }
    if optical {
        // The image, not the following word's case, decides. Ordinary word
        // spacing after a body-column article is not a hanging indent.
        return (indent >= 1.35 && gap >= 0.55 && (0.4..=1.6).contains(&(a.h / h))).then_some(c);
    }
    if c.is_ascii() {
        // Initials, formulas and detached punctuation are weak evidence even
        // when the first two boxes happen to have a large gap.
        let token = next.text.trim();
        if !token.starts_with(char::is_alphabetic)
            || token
                .chars()
                .filter(|ch| ch.is_alphabetic())
                .take(2)
                .count()
                < 2
            || gap < 0.55
            || !(0.45..=1.5).contains(&(a.h / h))
            || (c == 'a'
                && (gap < 0.8
                    || !token.starts_with(char::is_uppercase)
                    || !(0.65..=1.4).contains(&(a.w / a.h))))
        {
            return None;
        }
    }
    Some(c)
}

// Verify the entire slot-to-text mapping before proposing any split. Keep
// the parser's spaces and dehyphenation rather than recomposing each line.
// An initial such as "A." can be mistaken for a list label by layout.
// Only let a pair of initials participate in an optically confirmed run.
fn initials(text: &str) -> bool {
    text.split_whitespace()
        .take(2)
        .take_while(|s| s.len() == 2 && s.as_bytes()[0].is_ascii_uppercase() && s.ends_with('.'))
        .count()
        == 2
}

fn on_row(first: Rect, r: Rect) -> bool {
    (r.cy() - first.cy()).abs() <= 0.55 * first.h.max(r.h)
}

// A low OCR box can miss the row center. Require ordinary row anchors on
// both sides so an exception cannot itself anchor another exception.
fn low_box(first: Rect, left: Rect, word: &Word, right: Rect, optical: bool) -> bool {
    let r = word.bbox;
    // OCR can include a low comma in a short box. Still require two
    // independent, closely spaced neighbors on the measured baseline.
    let overlap = if optical && word.text.ends_with([',', ';']) {
        r.h / 4.0
    } else {
        r.h / 3.0
    };
    let h = left.h.max(right.h);
    let gap = 0.0..=1.5 * h;
    let overlaps = |a: Rect| a.bottom().min(r.bottom()) - a.y.max(r.y) >= overlap;
    r.h <= 0.75 * first.h
        && r.h < left.h.min(right.h)
        && r.cy() > left.cy().max(right.cy())
        && on_row(first, left)
        && on_row(first, right)
        && (left.cy() - right.cy()).abs() <= 0.25 * h
        && gap.contains(&(r.x - left.right()))
        && gap.contains(&(right.x - r.right()))
        && overlaps(left)
        && overlaps(right)
}

#[derive(Clone, Copy, PartialEq)]
enum Reading {
    Probe,
    Optical,
    Drawn,
}

fn lines(page: &PageInput, b: &Block, block: usize, reading: Reading) -> Option<Vec<Line>> {
    let probe = reading == Reading::Probe;
    let optical = probe || page.markers_checked;
    let e = &b.element;
    if b.layer != Layer::Content
        || b.edited
        || b.removed
        || b.indent.is_some()
        || b.caption_id.is_some()
        || e.level.is_some()
        || !(e.role == Role::Paragraph
            || (e.role == Role::ListItem && (probe || (page.markers_checked && initials(&e.text)))))
        || e.evidence == Evidence::Declared
        || !e.cells.is_empty()
        || e.words.is_empty()
    {
        return None;
    }
    let mut words = Vec::with_capacity(e.words.len());
    let mut offsets = Vec::with_capacity(e.words.len());
    let mut rest = e.text.as_str();
    for &slot in &e.words {
        let w = page.words.get(slot as usize)?;
        let r = w.bbox;
        if w.rotated
            || w.excluded.is_some()
            || w.text.trim().is_empty()
            || match reading {
                Reading::Drawn => w.hidden || w.origin != Origin::Native,
                _ => !(w.hidden || matches!(w.origin, Origin::Ocr | Origin::OcrLayer)),
            }
            || !(r.w > 0.0 && r.h > 0.0 && r.right().is_finite() && r.bottom().is_finite())
        {
            return None;
        }
        rest = rest.trim_start();
        offsets.push(e.text.len() - rest.len());
        if probe && b.marker == Some(slot) && words.is_empty() {
            words.push(w);
            continue;
        }
        let token = w.text.trim();
        rest = rest.strip_prefix(token).or_else(|| {
            let stem = token.strip_suffix(['-', '‐', '\u{ad}'])?;
            if stem.is_empty() {
                return None;
            }
            rest.strip_prefix(stem)
        })?;
        words.push(w);
    }
    if !rest.trim().is_empty() {
        return None;
    }
    let mut result = Vec::new();
    let mut start = 0;
    while start < words.len() {
        let first = words[start].bbox;
        let mut end = start + 1;
        while let Some(w) = words.get(end) {
            let r = w.bbox;
            let left = words[end - 1].bbox;
            if !on_row(first, r)
                && !words
                    .get(end + 1)
                    .is_some_and(|next| low_box(first, left, w, next.bbox, optical))
            {
                break;
            }
            if r.x < left.x {
                return None;
            }
            end += 1;
        }
        let row = &words[start..end];
        // A short first word is a poor ruler for the marker and the line pitch.
        let mut heights: Vec<_> = row.iter().map(|w| w.bbox.h).collect();
        let height = *heights
            .select_nth_unstable_by(row.len() / 2, f32::total_cmp)
            .1;
        let boundary = start == 0 || e.text[..offsets[start]].ends_with(char::is_whitespace);
        let limit = offsets.get(end).copied().unwrap_or(e.text.len());
        let text = e.text[offsets[start]..limit].trim_end();
        let mark = marker(row, height, optical).filter(|_| {
            boundary
                && ((probe && b.marker == Some(e.words[start]))
                    || text.chars().nth(1).is_some_and(char::is_whitespace))
        });
        let skip = usize::from(mark.is_some());
        let body = row[skip];
        let terminal = text
            .trim_end_matches(['”', '’', '"', ')', ']'])
            .ends_with(['.', '?', '!', ':', ';']);
        result.push(Line {
            key: e.words[start],
            body_key: e.words[start + skip],
            count: row.len() - skip,
            right: row.last()?.bbox.right(),
            // Dotted leaders and blanks often belong to forms. A literal
            // parenthesized ellipsis in prose does not make it a field.
            field: text.contains("___")
                || (text.contains("...") && text.replace("(...)", "").contains("...")),
            colon: text.ends_with(':'),
            square: None,
            block,
            slot: start,
            byte: offsets[start],
            first,
            body: body.bbox,
            marker: mark,
            height,
            capital: body.text.trim().starts_with(char::is_uppercase),
            terminal,
            boundary,
            item: false,
            wrap: false,
        });
        start = end;
    }
    Some(result)
}

// Lowercase ink can be much shorter than a square. Use nearby row medians
// and the closer line pitch as bounded floors, without feeding estimates
// back into the neighborhood. Both optical passes need the same geometry.
fn prepare_columns(rows: &mut [Line]) {
    let mut scales = Vec::with_capacity(rows.len());
    for (i, r) in rows.iter().enumerate() {
        let mut heights = [0.0; 7];
        let mut len = 0;
        let mut pitch = f32::INFINITY;
        for n in &rows[i.saturating_sub(3)..(i + 4).min(rows.len())] {
            let dy = (n.first.cy() - r.first.cy()).abs();
            if dy <= 16.0 * r.height && (n.first.x - r.first.x).abs() <= 5.0 * r.height {
                heights[len] = n.height;
                len += 1;
                if dy > 0.6 * r.height {
                    pitch = pitch.min(dy);
                }
            }
        }
        heights[..len].sort_unstable_by(f32::total_cmp);
        let mut scale = heights[len / 2].max(r.first.h);
        if pitch <= 5.5 * r.height {
            scale = scale.max(pitch / 3.0);
        }
        scales.push(scale.clamp(r.height, 1.8 * r.height));
    }
    for (r, scale) in rows.iter_mut().zip(scales) {
        r.height = scale;
    }

    // Two widely spaced articles must not validate each other's second
    // words as a body column. Require independent support for dropping 'a'.
    let mut articles = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        if r.marker != Some('a') {
            continue;
        }
        let aligned = |x: f32, y: f32| (x - y).abs() <= 0.5 * r.height;
        let mut gutter = false;
        let mut body = false;
        let mut following = false;
        for n in &rows[i.saturating_sub(6)..(i + 7).min(rows.len())] {
            if n.marker == Some('a') || (n.body.cy() - r.first.cy()).abs() > 20.0 * r.height {
                continue;
            }
            body |= aligned(n.body.x, r.first.x);
            following |= aligned(n.body.x, r.body.x);
            gutter |=
                n.marker.is_some() && aligned(n.first.x, r.first.x) && aligned(n.body.x, r.body.x);
        }
        // A lead-in can share the gutter while the next line wraps under
        // the body. Keep this ambiguous probe only for a wide, square
        // candidate. Projecting it still requires ink and a matching pair.
        let hanging = r.body.x - r.first.right() >= r.height
            && (0.75..=1.35).contains(&(r.first.w / r.first.h))
            && rows.get(i + 1).is_some_and(|n| {
                n.marker.is_none()
                    && aligned(n.body.x, r.body.x)
                    && (n.body.cy() - r.body.cy()).abs() < 4.0 * r.height
            });
        if !gutter && (!following || (body && !hanging)) {
            articles.push(i);
        }
    }
    for i in articles {
        let r = &mut rows[i];
        r.marker = None;
        r.body = r.first;
        r.body_key = r.key;
        r.count += 1;
        r.capital = false;
    }
}

fn column_len(rows: &[Line]) -> usize {
    let first = &rows[0];
    let h = first.height;
    1 + rows
        .windows(2)
        .take_while(|pair| {
            let r = &pair[1];
            let scale = pair[0].height.max(r.height);
            // On a skewed scan the far end of a column can move by more
            // than half a letter. Require local agreement as well as a
            // bounded overall displacement. A new indent still breaks it.
            let limit = h.max(r.height);
            let drift = (r.body.x - first.body.x).abs();
            let aligned = drift <= 0.5 * limit
                || (drift <= limit && (r.body.x - pair[0].body.x).abs() <= 0.5 * scale);
            (0.6..=4.0).contains(&((r.body.cy() - pair[0].body.cy()) / scale))
                && (0.5..=2.0).contains(&(r.height / h))
                && aligned
        })
        .count()
}

const MAX_PROBES: usize = 128;

// A heading can separate two columns of prose with the same hanging
// margin. Borrow only the position of the gutter. This is a search window,
// never a positive marker. The image and a second square are still required.
fn earlier_gutter(page: &PageInput, probes: &[ListMarker], first: &Line) -> Option<f32> {
    let h = first.height;
    let mut gaps = Vec::new();
    for probe in probes {
        let body = page.words.get(probe.body as usize)?.bbox;
        let center = probe.bbox.x + probe.bbox.w * 0.5;
        let gap = body.x - center;
        if (body.x - first.body.x).abs() <= 0.5 * h
            && first.body.cy() - body.cy() > h
            && (1.0..=3.0).contains(&(gap / h))
            && (0.7..=1.5).contains(&(probe.bbox.h / (1.1 * h + 4.0)))
        {
            gaps.push(gap);
        }
    }
    if gaps.len() < 2 {
        return None;
    }
    gaps.sort_unstable_by(f32::total_cmp);
    let median = gaps[gaps.len() / 2];
    (gaps
        .iter()
        .filter(|&&x| (x - median).abs() <= 0.4 * h)
        .take(2)
        .count()
        == 2)
        .then_some(median)
}

fn probe_columns(
    page: &PageInput,
    rows: &mut [Line],
    out: &mut Vec<ListMarker>,
    extra: &mut Vec<ListMarker>,
) {
    prepare_columns(rows);
    let mut start = 0;
    while start < rows.len() && out.len() < MAX_PROBES {
        let end = start + column_len(&rows[start..]);
        let run = &rows[start..end];
        let before = start.checked_sub(1).map(|i| &rows[i]);
        start = end;
        if run.len() < 2 {
            continue;
        }
        let h = run[0].height;
        let margin = run.iter().find(|r| r.marker.is_some()).map(|r| r.first.x);
        // Without a surviving glyph, require an actual nearby change of
        // margin, or repeated separated starts in a freestanding column.
        let neighbor = [(before, &run[0]), (rows.get(end), &run[run.len() - 1])]
            .into_iter()
            .find_map(|(other, edge)| {
                let n = other?;
                let dx = (edge.body.x - n.first.x) / h;
                ((1.35..=3.2).contains(&dx) && (edge.body.cy() - n.first.cy()).abs() <= 5.0 * h)
                    .then_some(n.first.x)
            });
        let mut borrowed = None;
        // A colon can fall at a wrap within a sentence. Only search
        // there for a long line continued inside the same paragraph.
        // A freestanding label cannot lend support for a borrowed margin.
        let paragraph = |i: usize| {
            let r = &run[i];
            r.slot == 0
                && !r.field
                && r.count >= 3
                && (!r.colon
                    || (r.count >= 5
                        && run.get(i + 1).is_some_and(|next| {
                            next.block == r.block && !next.field && next.count >= 3
                        })))
        };
        let x = match margin.or(neighbor) {
            Some(x) => x,
            None => {
                let spaced = run
                    .windows(2)
                    .filter(|p| {
                        p[1].slot == 0
                            && p[1].body.cy() - p[0].body.cy() >= 2.1 * h
                            && !p[0].terminal
                    })
                    .take(2)
                    .count();
                let fragments = run
                    .iter()
                    .filter(|r| {
                        r.slot == 0 && !r.capital && !r.terminal && (2..=6).contains(&r.count)
                    })
                    .take(3)
                    .count();
                if spaced < 2 && fragments < 3 {
                    if (0..run.len()).filter(|&i| paragraph(i)).take(2).count() < 2 {
                        continue;
                    }
                    let Some(gap) = earlier_gutter(page, out, &run[0]) else {
                        continue;
                    };
                    borrowed = Some(gap);
                }
                run[0].body.x - 2.1 * h
            }
        };
        let target = if borrowed.is_some() {
            &mut *extra
        } else {
            &mut *out
        };
        for (i, r) in run.iter().enumerate() {
            if !r.boundary || target.len() >= MAX_PROBES {
                continue;
            }
            let (cx, cy) = if let Some(gap) = borrowed {
                if !paragraph(i) {
                    continue;
                }
                (r.body.x - gap, r.body.cy())
            } else if r.marker.is_some() {
                (r.first.x + r.first.w * 0.5, r.first.cy())
            } else {
                (x + 0.45 * h, r.body.cy())
            };
            let pad = 0.55 * h + 2.0;
            let bbox = Rect::from_edges(
                (cx - pad).max(0.0),
                (cy - pad).max(0.0),
                (cx + pad).min(r.body.x).min(page.width),
                (cy + pad).min(page.height),
            );
            if bbox.finite() && bbox.w >= 0.7 * h && bbox.h >= 0.7 * h {
                target.push(ListMarker {
                    first: r.key,
                    body: r.body_key,
                    bbox,
                });
            }
        }
    }
}

/// Search windows only. Re-read the visible slots, including markers omitted
/// from projected list text, without also probing their evidence copies.
pub fn candidates(map: &super::SourceMap) -> BTreeMap<u32, Vec<ListMarker>> {
    let mut result = BTreeMap::new();
    let mut blocks = map.blocks.iter().enumerate().peekable();
    for page in &map.input.pages {
        let mut rows = Vec::new();
        let mut probes = Vec::new();
        let mut extra = Vec::new();
        while blocks
            .peek()
            .is_some_and(|(_, b)| b.element.page == page.number)
        {
            let Some((i, b)) = blocks.next() else { break };
            if page.markers_checked || !b.visible() || probes.len() >= MAX_PROBES {
                continue;
            }
            if let Some(group) = lines(page, b, i, Reading::Probe) {
                rows.extend(group);
            } else {
                probe_columns(page, &mut rows, &mut probes, &mut extra);
                rows.clear();
            }
        }
        probe_columns(page, &mut rows, &mut probes, &mut extra);
        // Give existing probes first claim on the bounded page budget.
        probes.extend(extra.into_iter().take(MAX_PROBES - probes.len()));
        if probes.len() >= 2 {
            result.insert(page.number, probes);
        }
    }
    result
}

fn supported_pair(rows: &[Line], a: Rect, b: Rect, phrases: bool) -> bool {
    let first = &rows[0];
    let last = &rows[rows.len() - 1];
    let h = first.height.max(last.height);
    // A longer passage can be one wrapped paragraph between marked
    // starts. Never extend this exception across a separate text block.
    let single_paragraph = rows.len() <= 12
        && first.slot == 0
        && last.slot == 0
        && first.count >= 5
        && last.count >= 5
        && first.block != last.block
        && rows[..rows.len() - 1]
            .iter()
            .all(|r| r.block == first.block);
    if (rows.len() > 8 && !single_paragraph)
        || b.cy() - a.cy() > 20.0 * h
        || (a.x - b.x).abs() > 0.45 * h
        || !(0.7..=1.4).contains(&(a.h / b.h))
        || rows.iter().any(|r| r.field)
        || rows[1..rows.len() - 1].iter().any(|r| r.marker.is_some())
    {
        return false;
    }
    let prose = rows.iter().any(|r| r.count >= 6)
        || rows
            .windows(2)
            .any(|p| !p[0].terminal && p[1].square.is_none() && p[0].count + p[1].count >= 8);
    if rows.iter().any(|r| r.colon) || rows.len() > 3 {
        return prose && !(first.colon && last.colon && first.count.max(last.count) < 5);
    }
    first.count.max(last.count) >= 3 || prose || (phrases && first.count >= 2 && last.count >= 2)
}

fn confirmed(rows: &mut [Line], hits: &BTreeMap<u32, &ListMarker>) {
    prepare_columns(rows);
    for r in rows.iter_mut() {
        let Some(hit) = hits.get(&r.key) else {
            continue;
        };
        let b = hit.bbox;
        let h = r.height.max(b.h);
        if !r.boundary
            || hit.body != r.body_key
            || !b.finite()
            || !(0.45..=1.9).contains(&(b.h / r.height))
            || !(0.7..=1.4).contains(&(b.w / b.h))
            || !(0.25..=2.9).contains(&((r.body.x - b.right()) / h))
            || (b.cy() - r.body.cy()).abs() > 0.65 * h
            || (r.marker.is_some() && !b.contains_center(&r.first))
        {
            continue;
        }
        r.square = Some(b);
        r.height = h;
    }
    let mut rest = rows;
    while !rest.is_empty() {
        let len = column_len(rest);
        let (run, tail) = rest.split_at_mut(len);
        rest = tail;
        let phrases = run
            .iter()
            .filter(|r| r.square.is_some() && !r.field && !r.colon && !r.capital && r.count >= 2)
            .take(3)
            .count()
            == 3;
        let mut previous: Option<(usize, Rect)> = None;
        for i in 0..run.len() {
            let Some(b) = run[i].square else { continue };
            let Some((j, a)) = previous.replace((i, b)) else {
                continue;
            };
            if supported_pair(&run[j..=i], a, b, phrases) {
                run[j].item = true;
                run[i].item = true;
            }
        }
        let column_edge = run.iter().map(|r| r.right).fold(0.0, f32::max);
        // Corroboration does not imply ownership of every intervening row.
        // Even a merged OCR block can contain a missed item or nested prose.
        for i in 1..run.len() {
            let prev = &run[i - 1];
            let r = &run[i];
            let step = (r.body.cy() - prev.body.cy()) / prev.height.max(r.height);
            // Hidden text boxes can cover only a letter's ink. A normal
            // printed baseline step can exceed three such x-heights.
            // Admit that pitch only under a measured, full line with no
            // new marker. A short label cannot claim the following prose.
            let width = column_edge - prev.body.x;
            let full_line = width >= 15.0 * prev.height
                && prev.right + r.body.w.min(width * 0.17) + width * 0.06 >= column_edge;
            let natural = full_line
                && step <= 3.2
                && (!prev.terminal || step <= 2.85)
                && (!prev.colon || prev.count >= 5);
            run[i].wrap = (prev.item || prev.wrap)
                && !r.field
                && r.square.is_none()
                && r.marker.is_none()
                && (natural
                    || (!prev.colon
                        && step <= 2.35
                        && (!r.boundary
                            || (!prev.terminal && (!r.capital || step <= 2.0))
                            || (r.block == prev.block && step <= 1.9))));
        }
    }
}

fn classify(rows: &mut [Line]) {
    let mut start = 0;
    while start < rows.len() {
        // Group by the text column first: the first surviving square may be
        // several items into the run, and wraps may have their own blocks.
        let first = &rows[start];
        let h = first.height;
        let mut margin = first.marker.map(|_| first.first.x);
        let mut end = start + 1;
        while let Some(row) = rows.get(end) {
            let step = (row.body.cy() - rows[end - 1].body.cy()) / h;
            if !(0.6..=4.0).contains(&step)
                || !(0.5..=1.8).contains(&(row.height / h))
                || (row.body.x - first.body.x).abs() > 0.45 * h
            {
                break;
            }
            if row.marker.is_some()
                && (row.first.x - *margin.get_or_insert(row.first.x)).abs() > 0.4 * h
            {
                break;
            }
            end += 1;
        }
        if let Some(x) = margin {
            let at_margin = |r: &Line| (r.first.x - x).abs() <= 0.4 * h;
            let inset = start > 0 && at_margin(&rows[start - 1]);
            let framed = inset || rows.get(end).is_some_and(at_margin);
            classify_run(&mut rows[start..end], inset, framed);
        }
        start = end;
    }
}

fn classify_run(run: &mut [Line], inset: bool, framed: bool) {
    // An article never establishes a list. Only accept it in the marker
    // column of an independently anchored run, at a plausible item break.
    let Some(anchor) = run.iter().find(|r| matches!(r.marker, Some(c) if c != 'a')) else {
        return;
    };
    let h = anchor.height;
    let mut marks = 0;
    let mut starts = 0;
    let mut repeated = false;
    let mut glyph = false;
    let mut seen = [false; 128];
    let mut hanging = false;
    let begins_item = |rows: &[Line], i: usize| {
        let row = &rows[i];
        if i == 0 {
            row.boundary && row.capital && (row.slot == 0 || inset)
        } else {
            let prev = &rows[i - 1];
            let step = (row.body.cy() - prev.body.cy()) / h;
            let separate = row.block != prev.block;
            row.boundary
                && row.capital
                && ((prev.terminal && (separate || step >= 1.85)) || (separate && step >= 2.25))
        }
    };
    for (i, row) in run.iter().enumerate() {
        let begins = begins_item(run, i);
        if let Some(c) = row.marker {
            if c == 'a' && !begins {
                return;
            }
            marks += 1;
            if !c.is_ascii() {
                glyph = true;
            } else if c != 'a' {
                repeated |= seen[c as usize];
                seen[c as usize] = true;
            }
        } else if !begins && i > 0 && run[i - 1].marker.is_some() {
            hanging = true;
        }
        starts += usize::from(begins || row.marker.is_some());
    }
    let supported = (marks >= 2
        && (glyph || (repeated && (marks >= 3 || hanging)) || (starts >= 3 && starts > marks)))
        || (marks == 1 && starts >= 3 && (framed || glyph) && anchor.capital);
    if !supported {
        return;
    }
    let mut active = false;
    for i in 0..run.len() {
        let row = &run[i];
        let item = row.marker.is_some() || begins_item(run, i);
        if !item && i > 0 && (row.body.cy() - run[i - 1].body.cy()) > 2.5 * h {
            active = false;
        }
        run[i].item = item;
        run[i].wrap = active && !item;
        active |= item;
    }
}

fn project(
    page: &PageInput,
    source: &Block,
    rows: &[Line],
    ids: &mut HashSet<String>,
) -> Vec<Block> {
    let e = &source.element;
    let mut parts = Vec::new();
    let mut start = 0;
    while start < rows.len() {
        let line = &rows[start];
        let mut end = start + 1;
        while end < rows.len() && !rows[end].item && rows[end].wrap == (line.item || line.wrap) {
            end += 1;
        }
        let stop = rows.get(end).map_or(e.words.len(), |r| r.slot);
        let limit = rows.get(end).map_or(e.text.len(), |r| r.byte);
        let mut text = e.text[line.byte..limit].trim_end();
        let role = if line.item {
            if let Some(c) = line.marker.filter(|&c| !selection(c)) {
                text = text[c.len_utf8()..].trim_start();
            }
            Role::ListItem
        } else {
            Role::Paragraph
        };
        let mut id = format!("{}-list-{}", e.id, line.slot);
        while !ids.insert(id.clone()) {
            id.push('_');
        }
        let mut part = from_words(page, id, role, e.words[line.slot..stop].to_vec());
        part.text = text.to_owned();
        part.bold = e.bold;
        let skipped = e.text[line.byte..limit].trim_end().len() - text.len();
        let offset = (line.byte + skipped) as u32;
        for span in &e.spans {
            let mut clipped = span.clone();
            clipped.start = span.start.saturating_sub(offset);
            clipped.end = span.end.saturating_sub(offset).min(text.len() as u32);
            if clipped.start < clipped.end {
                part.spans.push(clipped);
            }
        }
        let mut item = Block::new(part, Layer::Content);
        if line.item && line.marker.is_some_and(|c| !selection(c)) {
            item.marker = Some(e.words[line.slot]);
        }
        parts.push(item);
        start = end;
    }
    parts
}

// Only join projected fragments. Both contributing paragraphs remain evidence.
fn append_wrap(item: &mut Block, fragment: Block) {
    let dst = &mut item.element;
    let src = fragment.element;
    if !dst.text.ends_with(['-', '‐', '\u{ad}']) {
        dst.text.push(' ');
    }
    let offset = dst.text.len() as u32;
    dst.text.push_str(&src.text);
    for mut span in src.spans {
        span.start = span.start.saturating_add(offset);
        span.end = span.end.saturating_add(offset);
        dst.spans.push(span);
    }
    dst.words.extend(src.words);
    dst.bbox = dst.bbox.union(&src.bbox);
    dst.confidence = dst.confidence.min(src.confidence);
}

fn regular(b: &Block) -> bool {
    let e = &b.element;
    b.layer == Layer::Content
        && !b.edited
        && !b.removed
        && b.marker.is_none()
        && b.indent.is_none()
        && b.caption_id.is_none()
        && b.crop.is_none()
        && b.continuation.is_none()
        && !e.continues
        && !e.tight
        && e.level.is_none()
        && e.evidence == Evidence::Layout
        && e.cells.is_empty()
        && !e.words.is_empty()
        && matches!(e.role, Role::ListItem | Role::Paragraph)
}

// Layout accepts (digits) followed by whitespace. Require the complete
// subscriber number too, not just an ordinal followed by a quantity.
fn telephone(text: &str) -> bool {
    let Some((area, rest)) = text
        .trim_start()
        .strip_prefix('(')
        .and_then(|s| s.split_once(')'))
    else {
        return false;
    };
    let digits = |s: &str| s.len() == 3 && s.bytes().all(|c| c.is_ascii_digit());
    let Some((exchange, tail)) = rest.trim_start().split_once(['-', '‐', '‑', '–']) else {
        return false;
    };
    digits(area)
        && digits(exchange.trim_end())
        && tail
            .trim_start()
            .bytes()
            .take_while(u8::is_ascii_digit)
            .count()
            == 4
}

fn incidental_marker(page: &[Block], i: usize) -> bool {
    let b = &page[i];
    let e = &b.element;
    if e.role != Role::ListItem || !regular(b) {
        return false;
    }
    let text = e.text.trim();
    if telephone(text) {
        return true;
    }
    let Some(label) = text
        .strip_prefix('*')
        .filter(|s| s.starts_with(char::is_whitespace))
    else {
        return false;
    };
    // A lone star beside an imprint is ambiguous. Preserve repeated stars
    // and prose; require independent contact or copyright evidence.
    let label = label.trim_start();
    let mut imprint = label.starts_with('©')
        || label
            .split_whitespace()
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case("copyright"));
    let name = !label.ends_with(['!', '?', ':', ';'])
        && label.split_whitespace().count() <= 8
        && label
            .split_whitespace()
            .filter(|word| word.starts_with(char::is_uppercase))
            .count()
            >= 2;
    if !imprint && !name {
        return false;
    }
    for other in &page[i.saturating_sub(4)..(i + 5).min(page.len())] {
        if std::ptr::eq(other, b) || !regular(other) {
            continue;
        }
        let n = &other.element;
        if n.role == Role::ListItem && n.text.trim_start().starts_with('*') {
            return false;
        }
        let h = e.font_size.max(n.font_size);
        if (n.bbox.x - e.bbox.x).abs() <= 4.0 * h && (n.bbox.cy() - e.bbox.cy()).abs() <= 10.0 * h {
            imprint |= telephone(&n.text) || n.text.contains('©');
        }
    }
    imprint
}

// A pN-eI identifier always names the parser's original word ownership.
// Give a separate ID to the field an operator can edit before it gains
// words from other elements. Replay uses the stored IDs of existing maps.
pub(super) fn preserve_source(b: &mut Block, suffix: &str, ids: &mut HashSet<String>) -> Block {
    let mut raw = b.clone();
    raw.layer = Layer::Evidence;
    b.element.id.push_str(suffix);
    while !ids.insert(b.element.id.clone()) {
        b.element.id.push('_');
    }
    raw
}

// Some PDF authors draw a dot at the start of each item instead of
// including it in the text layer. Match a repeated margin within a
// paragraph. A continuation has the same left edge but no dot.
fn drawn_items(page: &PageInput, source: &Block, block: usize, dots: &[Rect]) -> Option<Vec<Line>> {
    if dots.len() < 2
        || !regular(source)
        || source.element.role != Role::Paragraph
        || source.element.origin != Origin::Native
    {
        return None;
    }
    let mut rows = lines(page, source, block, Reading::Drawn)?;
    if rows.len() < 2 || rows.len() > 256 {
        return None;
    }
    let start = rows.first()?.first;
    let mut anchor: Option<Rect> = None;
    let mut n = 0;
    let mut last = None;
    for row in &mut rows {
        let first = row.first;
        let h = row.height;
        if row.field
            || row.marker.is_some()
            || (first.x - start.x).abs() > 0.5 * h
            || last.is_some_and(|prev: f32| !(0.8 * h..=2.8 * h).contains(&(first.cy() - prev)))
        {
            return None;
        }
        last = Some(first.cy());
        let mut aligned = dots.iter().filter(|dot| {
            (0.12 * h..=0.62 * h).contains(&dot.h)
                && (0.28 * h..=2.2 * h).contains(&(first.x - dot.right()))
                && (dot.cy() - first.cy()).abs() <= 0.43 * h
        });
        if let Some(&dot) = aligned.next() {
            if !row.boundary
                || aligned.next().is_some()
                || anchor.is_some_and(|a| {
                    (a.cx() - dot.cx()).abs() > 0.2 * h || (a.h - dot.h).abs() > 0.22 * a.h
                })
            {
                return None;
            }
            anchor = Some(dot);
            row.item = true;
            n += 1;
        } else if anchor.is_some() {
            row.wrap = true;
        } else {
            return None;
        }
    }
    (n >= 2).then_some(rows)
}

pub(super) fn recover(input: &DocumentInput, blocks: &mut Vec<Block>) {
    let mut ids: HashSet<_> = blocks.iter().map(|b| b.element.id.clone()).collect();
    let mut demote = HashSet::new();
    let mut replacements = std::collections::BTreeMap::<usize, Vec<Block>>::new();
    let mut base = 0;
    for page in &input.pages {
        let count = blocks[base..]
            .iter()
            .take_while(|b| b.element.page == page.number)
            .count();
        // Layout labels exist even on pages with no optical candidates.
        let slice = &blocks[base..base + count];
        for i in 0..count {
            if incidental_marker(slice, i) {
                demote.insert(base + i);
            }
        }
        if (2..=2048).contains(&page.drawings.len()) {
            let dots: Vec<_> = page
                .drawings
                .iter()
                .copied()
                .filter(|r| r.finite() && r.h > 0. && (0.75 * r.h..=1.33 * r.h).contains(&r.w))
                .collect();
            for (i, b) in slice.iter().enumerate() {
                if let Some(rows) = drawn_items(page, b, base + i, &dots) {
                    replacements.insert(base + i, project(page, b, &rows, &mut ids));
                }
            }
        }
        if page.markers_checked && page.list_markers.len() < 2 {
            base += count;
            continue;
        }
        let hits: BTreeMap<_, _> = page.list_markers.iter().map(|m| (m.first, m)).collect();
        let mut flush = |rows: &mut Vec<Line>| {
            if page.markers_checked {
                confirmed(rows, &hits);
            } else {
                classify(rows);
            }
            let mut owner: Option<usize> = None;
            for group in rows.chunk_by(|a, b| a.block == b.block) {
                if !group[0].wrap && !group.iter().any(|r| r.item) {
                    owner = None;
                    continue;
                }
                let index = group[0].block;
                let mut parts = project(page, &blocks[index], group, &mut ids);
                if group[0].wrap
                    && let Some(item) = owner
                        .and_then(|i| replacements.get_mut(&i))
                        .and_then(|v| v.last_mut())
                {
                    append_wrap(item, parts.remove(0));
                }
                if let Some(last) = parts.last() {
                    owner = (last.element.role == Role::ListItem).then_some(index);
                }
                replacements.insert(index, parts);
            }
            rows.clear();
        };
        let mut rows = Vec::new();
        for (i, b) in blocks[base..base + count].iter().enumerate() {
            if !b.visible() {
                continue;
            }
            if let Some(mut group) = lines(page, b, base + i, Reading::Optical) {
                rows.append(&mut group);
            } else {
                flush(&mut rows);
            }
        }
        flush(&mut rows);
        base += count;
    }
    if replacements.is_empty() && demote.is_empty() {
        return;
    }
    for (i, mut b) in std::mem::take(blocks).into_iter().enumerate() {
        if let Some(parts) = replacements.remove(&i) {
            b.layer = Layer::Evidence;
            blocks.push(b);
            blocks.extend(parts);
        } else {
            if demote.contains(&i) {
                blocks.push(preserve_source(&mut b, "-body", &mut ids));
                b.element.role = Role::Paragraph;
            }
            blocks.push(b);
        }
    }
}

fn bounds(page: &PageInput, slot: u32) -> Option<Rect> {
    let w = page.words.get(slot as usize)?;
    let r = w.bbox;
    (!w.rotated && w.excluded.is_none() && r.w > 0.0 && r.h > 0.0).then_some(r)
}

// Use the printed body column, not the left edge of the item's union box.
// Number recovery can restore a separately owned period between the two.
fn body_column(page: &PageInput, b: &Block) -> Option<Rect> {
    let e = &b.element;
    let label = e.text.split_whitespace().next()?;
    let glyph = label.chars().count() == 1 && !label.starts_with(char::is_alphanumeric);
    if !glyph && !label.ends_with(['.', ')']) {
        return None;
    }
    let (&head, rest) = e.words.split_first()?;
    let first = bounds(page, head)?;
    let (&second, tail) = rest.split_first()?;
    let split_dot = label.ends_with('.') && page.words.get(second as usize)?.text.trim() == ".";
    let body = bounds(page, if split_dot { *tail.first()? } else { second })?;
    let h = body.h.max(first.h);
    ((0.6..=5.0).contains(&((body.x - first.x) / h)) && (first.cy() - body.cy()).abs() <= 0.55 * h)
        .then_some(body)
}

fn wraps(page: &PageInput, item: &Block, next: &Block) -> bool {
    let a = &item.element;
    let b = &next.element;
    let end = a.text.trim_end_matches(['”', '’', '"', ')', ']']);
    if a.page != b.page
        || a.bold != b.bold
        || !b.text.starts_with(char::is_lowercase)
        || end.ends_with(['.', '?', '!', ':', ';'])
        || a.text.len().saturating_add(b.text.len()) >= u32::MAX as usize
    {
        return false;
    }
    let (Some(body), Some(last), Some(start)) = (
        body_column(page, item),
        a.words.last().and_then(|&slot| bounds(page, slot)),
        b.words.first().and_then(|&slot| bounds(page, slot)),
    ) else {
        return false;
    };
    let h = body.h.max(last.h);
    (0.5..=1.8).contains(&(start.h / h))
        && (start.x - body.x).abs() <= 0.45 * h
        && (b.bbox.x - body.x).abs() <= 0.45 * h
        && (0.6..=2.35).contains(&((start.cy() - last.cy()) / h))
        && last.right() - body.x >= 8.0 * h
}

// Run after numbered::recover and sections::promote, before flow::stitch.
// Only inherited/decimal items need this pass; optical items own their wraps.
pub(super) fn join_wraps(input: &DocumentInput, blocks: &mut Vec<Block>) {
    let mut ids: HashSet<_> = blocks.iter().map(|b| b.element.id.clone()).collect();
    let mut owner: Option<usize> = None;
    let mut archived = false;
    for mut b in std::mem::take(blocks) {
        if b.layer == Layer::Evidence {
            blocks.push(b);
            continue;
        }
        let eligible = regular(&b) && !b.element.text.contains(['\n', '\r', '\t']);
        if eligible
            && b.element.role == Role::Paragraph
            && let Some(i) = owner
            && let Some(page) = input.pages.get(b.element.page.saturating_sub(1) as usize)
            && page.number == b.element.page
            && wraps(page, &blocks[i], &b)
        {
            if !archived {
                let source = preserve_source(&mut blocks[i], "-wrapped", &mut ids);
                blocks.push(source);
                archived = true;
            }
            append_wrap(&mut blocks[i], b.clone());
            b.layer = Layer::Evidence;
            blocks.push(b);
            continue;
        }
        owner = (eligible && b.element.role == Role::ListItem).then_some(blocks.len());
        archived = false;
        blocks.push(b);
    }
}
