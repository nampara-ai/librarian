//! Page-local figure proposals. A scan is a backing surface, not a figure boundary.
use crate::layout::{Element, Origin, PageInput, Rect, Role};
use regex::Regex;
use std::sync::LazyLock;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct Figure {
    pub bbox: Rect,
    pub caption: Rect,
    pub label: String,
    pub title: String,
    pub words: Vec<u32>,
    pub caption_words: Vec<u32>,
}

struct Line {
    rect: Rect,
    ids: Vec<u32>,
    text: String,
    stop: bool,
}

// Source line IDs can restart in every OCR region or table cell. Group by
// vertical centre first, then split at visual gutters, retaining source slots.
fn lines(page: &PageInput) -> Vec<Line> {
    let mut ids: Vec<_> = page
        .words
        .iter()
        .enumerate()
        .filter_map(|(i, w)| {
            let b = w.bbox;
            (w.excluded.is_none()
                && w.origin != Origin::Model
                && !w.rotated
                && b.finite()
                && b.w > 0.0
                && b.h > 0.0
                && b.h < page.height * 0.1
                && !w.text.trim().is_empty())
            .then_some(i as u32)
        })
        .collect();
    let rect = |i: u32| page.words[i as usize].bbox;
    ids.sort_by(|&a, &b| rect(a).cy().total_cmp(&rect(b).cy()));
    let mut out = Vec::new();
    let mut pending = ids.as_mut_slice();
    while let Some(&first) = pending.first() {
        let base = rect(first);
        let n = pending.partition_point(|&i| rect(i).cy() <= base.cy() + base.h * 0.55);
        let (group, rest) = pending.split_at_mut(n);
        pending = rest;
        group.sort_by(|&a, &b| rect(a).x.total_cmp(&rect(b).x));
        let mut row = &group[..];
        while let Some(&i) = row.first() {
            let mut r = rect(i);
            let mut count = 1;
            for &j in &row[1..] {
                let b = rect(j);
                if b.x - r.right() > 2.4 * base.h {
                    break;
                }
                r = r.union(&b);
                count += 1;
            }
            let group = &row[..count];
            let text = group
                .iter()
                .map(|&j| page.words[j as usize].text.trim())
                .collect::<Vec<_>>()
                .join(" ");
            out.push(Line {
                rect: r,
                ids: group.to_vec(),
                text,
                stop: false,
            });
            row = &row[count..];
        }
    }
    out
}

static LABEL: LazyLock<Regex> = LazyLock::new(|| {
    // Match OCR confusions in place; the capture and source slots stay verbatim.
    Regex::new(r"(?i)^\[?\s*((?:f[il1]g\s*ur[e©]|fig)\.?\s*[0-9]+(?:\s*[-‐‑–.]\s*[0-9]+)*)(?:$|[.:;–—\s-]+(.*)$)").unwrap()
});
pub(super) fn caption_parts(text: &str) -> Option<(&str, &str)> {
    let parts = LABEL.captures(text.trim())?;
    let title = parts.get(2).map_or("", |m| m.as_str().trim());
    (!REFERENCE.is_match(title)).then_some((parts.get(1)?.as_str(), title))
}

static REFERENCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:shows?|illustrates?|depicts?|demonstrates?|presents?|contains?|gives?|provides?|represents?|compares?|lists?|displays?|explains?|describes?|summarizes?|is|was|has|can|will|and|or|above|below|in|on|of)\b").unwrap()
});
static STEP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\(?[0-9]{1,3}[.)]?\s+\p{L}").unwrap());

fn barriers(rows: &mut [Line], page: &PageInput, illustrated: bool) {
    // A book with a consistent caption convention can contain diagrams of
    // numbered operations. Short labels separated from body text inside
    // those diagrams do not constrain the crop like full lines of prose.
    let mut heights: Vec<_> = rows
        .iter()
        .filter(|r| r.rect.w > page.width * 0.52 && r.text.split_whitespace().count() >= 7)
        .map(|r| r.rect.h)
        .collect();
    heights.sort_by(f32::total_cmp);
    let body = heights
        .get(heights.len() / 2)
        .copied()
        .unwrap_or(page.height * 0.013);
    // A tall OCR box must not increase its own allowance for paragraph spacing.
    let continues = |p: Rect, b: Rect, citation: bool| {
        let h = p.h.min(b.h);
        // Parenthetical references have little ink. Bound the extra spacing by the body height.
        let gap = if citation { (h * 1.5).min(body) } else { h };
        (0.65..1.5).contains(&(b.h / p.h))
            && (p.x - b.x).abs() < 1.5 * h
            && b.y - p.bottom() < gap
            && b.cy() > p.cy() + 0.5 * h
    };
    let mut previous = None;
    for row in rows.iter_mut() {
        let b = row.rect;
        let mut n = 0;
        let mut flowing = 0;
        let mut numeric = 0;
        for token in row.text.split_whitespace() {
            n += 1;
            flowing += usize::from(token.starts_with(char::is_lowercase));
            numeric += usize::from(token.starts_with(|c: char| c.is_ascii_digit()));
        }
        // A leftmost number alone is weak evidence in a grid of names and values.
        let sentence = flowing >= 2 && row.text.ends_with(['.', '?', '!']);
        let step = STEP.is_match(&row.text)
            && n >= 3
            && numeric == 1
            && (flowing >= 1
                || row
                    .text
                    .split_whitespace()
                    .next()
                    .is_some_and(|s| s.ends_with(['.', ')'])));
        let extended = n >= 6 && flowing * 2 > n && b.w >= page.width * 0.32;
        let prose = if illustrated {
            let body_sized = b.h >= 0.92 * body;
            let wide = b.w >= page.width * 0.52;
            (wide || body_sized && !step) && extended
                || (sentence || step) && (wide || body_sized && b.w >= page.width * 0.32)
        } else {
            sentence || step || extended
        };
        let tail = previous.is_some_and(|p| continues(p, b, false))
            && (flowing > 0 || row.text.ends_with(['.', '?', '!']));
        let label = LABEL.is_match(&row.text);
        row.stop = prose || tail || label || b.cy() > page.height * 0.955;
        previous = (prose && !label).then_some(b);
    }
    if illustrated {
        // A list of names may lack lowercase words. Require a short, aligned
        // ending and a break below it before treating the pair as body text.
        static CITATION: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"\([^()]*\p{N}[^()]*\)\s*\p{P}?$").unwrap());
        for i in 1..rows.len() {
            let (a, b) = (&rows[i - 1], &rows[i]);
            let reference = CITATION.is_match(&b.text) && a.text.split_whitespace().count() >= 6;
            if a.stop && b.stop
                || a.rect.h < (if reference { 0.85 } else { 0.92 }) * body
                || a.rect.w < page.width * 0.52
                || b.rect.w >= page.width * 0.32
                || !continues(a.rect, b.rect, reference)
                || rows
                    .get(i + 1)
                    .is_some_and(|next| next.rect.y - b.rect.bottom() < body)
                || LABEL.is_match(&a.text)
                || LABEL.is_match(&b.text)
                || STEP.is_match(&a.text)
            {
                continue;
            }
            let words = a.text.split_whitespace();
            let final_word = b.text.split_whitespace().count() == 1
                && b.text.starts_with(char::is_alphabetic)
                && b.text.ends_with(['.', '?', '!'])
                && words.filter(|s| s.starts_with(char::is_lowercase)).count() >= 2;
            if reference || final_word {
                rows[i - 1].stop = true;
                rows[i].stop = true;
            }
        }
        // Keep section headings and the last short line of a paragraph
        // outside an adjacent diagram, including first lines after a gap.
        for i in 1..rows.len() {
            let (a, b) = (&rows[i - 1], &rows[i]);
            if a.stop
                || !b.stop
                || LABEL.is_match(&b.text)
                || a.rect.h < 0.85 * body
                || (a.rect.x - b.rect.x).abs() > body
                || b.rect.w < page.width * 0.54
                || b.rect.y - a.rect.bottom() > 2.3 * body
                || a.rect.cy() >= b.rect.cy()
            {
                continue;
            }
            rows[i - 1].stop = true;
        }
    }
}

// Keep the label's line scale separate from a multi-line caption envelope.
fn captions(rows: &mut [Line], width: f32) -> Vec<(Figure, f32)> {
    let mut out = Vec::new();
    let mut listed = 0;
    for i in 0..rows.len() {
        let (head, rest) = rows.split_at_mut(i + 1);
        let row = &head[i];
        let Some(parts) = LABEL.captures(&row.text) else {
            continue;
        };
        let mut title = parts.get(2).map_or("", |m| m.as_str()).trim().to_owned();
        let mut caption = row.rect;
        let mut ids = row.ids.clone();
        if title.is_empty()
            && let Some(next) = rest.first_mut()
        {
            let b = next.rect;
            let h = caption.h;
            if b.cy() > caption.cy() + 0.55 * h
                && b.y - caption.bottom() < 1.25 * h
                && ((b.x - caption.x).abs() < 2.0 * h || (b.cx() - caption.cx()).abs() < 2.5 * h)
                && (0.55..1.6).contains(&(b.h / h))
                && !LABEL.is_match(&next.text)
                && !STEP.is_match(&next.text)
                && next.text.contains(char::is_alphabetic)
                && (!next.stop || b.w < width * 0.6 || b.h <= 1.1 * h)
            {
                title.clone_from(&next.text);
                caption = caption.union(&b);
                ids.extend_from_slice(&next.ids);
                next.stop = true;
            }
        }
        if REFERENCE.is_match(&title) || title.len() > 300 {
            continue;
        }
        let folio = rest.first().is_some_and(|r| {
            r.rect.overlap_y(&row.rect) > 0.4 * row.rect.h
                && r.rect.x > row.rect.right()
                && r.text.chars().all(|c| c.is_ascii_digit())
        });
        if folio || title.contains("...") || title.contains(". . .") || title.contains('…') {
            listed += 1;
            continue;
        }
        out.push((
            Figure {
                bbox: Rect::default(),
                caption,
                label: parts[1].to_owned(),
                title,
                words: Vec::new(),
                caption_words: ids,
            },
            row.rect.h,
        ));
        if out.len() > 24 {
            return Vec::new();
        }
    }
    // List entries leave line spacing, not room for another illustration.
    let dense = out
        .windows(2)
        .filter(|pair| {
            let a = pair[0].0.caption;
            let b = pair[1].0.caption;
            a.overlap_x(&b) > 0.0 && b.y - a.bottom() < 2.0 * pair[0].1.min(pair[1].1)
        })
        .count();
    if listed >= 2 && listed >= out.len() || dense > 0 && dense * 2 >= out.len() {
        return Vec::new();
    }
    out
}

// Bound each side independently. Never use a reconstructed table as a box:
// it can contain several pictures, their captions and intervening prose.
fn side(
    page: &PageInput,
    rows: &[Line],
    art: &[Rect],
    margins: &[Rect],
    cap: Rect,
    line_height: f32,
    above: bool,
) -> Option<(f32, Rect)> {
    let h = line_height.min(page.height * 0.018);
    let mut left = 0.0_f32;
    let mut right = page.width;
    for row in rows {
        let b = row.rect;
        if b.overlap_y(&cap) > 0.4 * b.h {
            if b.right() < cap.x {
                left = left.max((b.right() + cap.x) * 0.5);
            } else if b.x > cap.right() {
                right = right.min((b.x + cap.right()) * 0.5);
            }
        }
    }
    let mut top = if above {
        page.height * 0.006
    } else {
        cap.bottom() + 0.15 * h
    };
    let mut bottom = if above {
        cap.y - 0.15 * h
    } else {
        page.height * 0.975
    };
    // Allow a line of overhang above peripheral callouts, but never past
    // a detected running head, footer, caption or paragraph.
    if above {
        let edge = top + 2.0 * h;
        for row in rows.iter().filter(|r| {
            !r.stop
                && r.rect.y < edge
                && r.rect.bottom() < cap.y
                && r.rect.right() > left
                && r.rect.x < right
        }) {
            top = top.min((row.rect.y - row.rect.h).max(0.0));
        }
    }
    for b in rows
        .iter()
        .filter(|r| r.stop)
        .map(|r| r.rect)
        .chain(margins.iter().copied())
    {
        if b.right() <= left || b.x >= right || cap.contains_center(&b) {
            continue;
        }
        if above && b.cy() < cap.y {
            top = top.max(b.bottom() + 0.2 * h);
        } else if !above && b.cy() > cap.bottom() {
            bottom = bottom.min(b.y - 0.2 * h);
        }
    }
    let band = Rect::from_edges(left, top, right, bottom);
    if band.h < 2.8 * h || band.w < 5.0 * h {
        return None;
    }
    let distance = |b: Rect| {
        if above {
            cap.y - b.bottom()
        } else {
            b.y - cap.bottom()
        }
    };
    if let Some(b) = art
        .iter()
        .copied()
        .filter(|b| {
            b.h >= 2.5 * h
                && b.w >= 5.0 * h
                && b.intersection_area(&band) >= b.area() * 0.95
                && distance(*b).abs() < 5.0 * h
                && b.grow(2.0 * h).overlap_x(&cap) > 0.0
        })
        .max_by(|a, b| a.area().total_cmp(&b.area()))
    {
        return Some((
            12.0 - distance(b).abs() / h,
            Rect::from_edges(
                left.max(b.x),
                top.max(b.y),
                right.min(b.right()),
                bottom.min(b.bottom()),
            ),
        ));
    }
    let mut ink = 0;
    let mut nearest = band.h;
    for r in rows.iter().filter(|r| band.contains_center(&r.rect)) {
        ink += 1;
        nearest = nearest.min(distance(r.rect));
    }
    // A few empty lines can be ordinary section spacing. A large empty field
    // is meaningful even with no OCR hits (line art or a photograph).
    if band.h < (if ink >= 2 { 3.5 } else { 6.0 }) * h {
        return None;
    }
    let mut score = (band.h / h).min(18.0) / 6.0;
    if ink >= 2 && nearest < 5.0 * h {
        score += 2.0;
    }
    if above {
        score += 0.5;
    }
    Some((score, band))
}

/// Rectangles are top-left PDF points. Both index lists address `page.words`.
pub(super) fn convention(input: &crate::layout::DocumentInput) -> Option<bool> {
    // Learn placement only from unambiguous pages with an embedded scan.
    // "true" means the graphic appears above the caption.
    let (mut above, mut below) = (0, 0);
    for page in input.pages.iter().filter(|p| {
        p.images
            .iter()
            .any(|r| r.area() >= p.width * p.height * 0.72)
    }) {
        if !page
            .words
            .iter()
            .any(|w| w.text.trim_start_matches('[').starts_with(['F', 'f']) && w.text.len() <= 24)
        {
            continue;
        }
        let regions = locate(page, &[], None);
        let up = regions
            .iter()
            .filter(|f| f.bbox.cy() < f.caption.cy())
            .count();
        let down = regions.len() - up;
        if up > 0 && down == 0 {
            above += 1;
        }
        if down > 0 && up == 0 {
            below += 1;
        }
        if above + below >= 64 {
            break;
        }
    }
    if above >= 5 && above >= 4 * below {
        Some(true)
    } else if below >= 5 && below >= 4 * above {
        Some(false)
    } else {
        None
    }
}

// A faint rule or control can look like the start of a footnote. When
// words are isolated across a gutter, preserve the barrier unless the
// remaining evidence is only short, nonnumeric OCR fragments.
fn scattered_marks(page: &PageInput, e: &Element) -> bool {
    if e.bbox.bottom() >= page.height * 0.85 || e.bbox.w >= page.width * 0.52 {
        return false;
    }
    let mut words = Vec::with_capacity(e.words.len());
    for &id in &e.words {
        let Some(w) = page.words.get(id as usize) else {
            return false;
        };
        if !(w.hidden || matches!(w.origin, Origin::Ocr | Origin::OcrLayer))
            || w.excluded.is_some()
            || w.rotated
            || !w.bbox.finite()
            || w.bbox.w <= 0.0
            || w.bbox.h <= 0.0
            || !e.bbox.contains_center(&w.bbox)
            || w.text.contains(char::is_numeric)
            || w.text.chars().filter(|c| c.is_alphabetic()).count() > 2
        {
            return false;
        }
        words.push(w);
    }
    words.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
    // The line finder already splits at 2.4 heights. Here require at
    // least twice that separation even using the entire row's height.
    words
        .windows(2)
        .any(|p| p[1].bbox.x - p[0].bbox.right() > 4.8 * e.bbox.h)
        && words
            .iter()
            .any(|w| w.text.chars().all(|c| !c.is_alphanumeric()))
}

pub(super) fn locate(
    page: &PageInput,
    elements: &[Element],
    preferred: Option<bool>,
) -> Vec<Figure> {
    if !page.width.is_finite()
        || !page.height.is_finite()
        || page.width <= 0.0
        || page.height <= 0.0
        || page.words.len() > 20_000
        || elements.len() > 4096
        || page.images.len() + page.drawings.len() > 20_000
        || page.words.iter().any(|w| w.text.len() > 4096)
    {
        return Vec::new();
    }
    let mut rows = lines(page);
    if rows.iter().any(|r| {
        matches!(
            r.text.to_ascii_lowercase().as_str(),
            "list of figures" | "table of figures" | "contents" | "table of contents"
        )
    }) {
        return Vec::new();
    }
    barriers(&mut rows, page, preferred.is_some());
    let (mut figures, heights): (Vec<_>, Vec<_>) =
        captions(&mut rows, page.width).into_iter().unzip();
    let scan = preferred.is_some()
        && page
            .images
            .iter()
            .any(|r| r.area() >= page.width * page.height * 0.72);
    let mut margins = Vec::new();
    let mut scan_margins = Vec::new();
    for e in elements {
        let b = e.bbox;
        if !(b.finite() && b.h > 0.0 && b.w > 0.0) {
            continue;
        }
        if matches!(e.role, Role::Header | Role::Footer | Role::PageNumber)
            || e.role == Role::Footnote && (e.words.len() >= 3 || b.y > page.height * 0.85)
        {
            margins.push(b);
            if scan && !(e.role == Role::Footnote && scattered_marks(page, e)) {
                scan_margins.push(b);
            }
        }
    }
    let art: Vec<_> = page
        .images
        .iter()
        .chain(&page.drawings)
        .copied()
        .chain(
            elements
                .iter()
                .filter(|e| e.role == Role::Picture)
                .map(|e| e.bbox),
        )
        .filter(|b| b.finite() && b.h < page.height * 0.92)
        .collect();
    let mut choices = Vec::new();
    for (i, f) in figures.iter().enumerate() {
        for above in [true, false] {
            let bounds = if scan && preferred == Some(above) {
                &scan_margins
            } else {
                &margins
            };
            if let Some((score, b)) = side(page, &rows, &art, bounds, f.caption, heights[i], above)
                && (preferred.is_none_or(|side| side == above) || score >= 7.0)
            {
                choices.push((score, i, b));
            }
        }
    }
    // Resolve one-sided anchors first. In a stack each assignment can leave
    // the next caption with just one possible band, in either direction.
    while !choices.is_empty() {
        let mut count = vec![0; figures.len()];
        for &(_, i, _) in &choices {
            count[i] += 1;
        }
        choices.sort_by(|a, b| {
            let rank = |score: f32, i: usize| (score >= 7.0, count[i] == 1);
            rank(a.0, a.1)
                .cmp(&rank(b.0, b.1))
                .then(a.0.total_cmp(&b.0))
        });
        let (_, i, b) = choices.pop().unwrap();
        choices.retain(|&(_, j, other)| i != j && b.intersection_area(&other) == 0.0);
        let f = &mut figures[i];
        f.bbox = b;
        for (j, w) in page.words.iter().enumerate() {
            if w.excluded.is_none() && w.origin != Origin::Model && b.contains_center(&w.bbox) {
                f.words.push(j as u32);
            }
        }
    }
    figures.retain(|f| f.bbox.h > 0.0);
    figures
}
