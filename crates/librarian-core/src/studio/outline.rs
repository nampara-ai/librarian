//! Read-only heading projection for editable bundles. Run before dropping word refs.
use crate::layout::{Document, DocumentInput, Element, Evidence, Origin, PageInput, Role, Word};
use std::collections::{BTreeMap, BTreeSet};

fn median(mut values: Vec<f32>) -> f32 {
    values.retain(|v| v.is_finite() && *v > 0.0);
    let mid = values.len() / 2;
    if values.is_empty() {
        return 0.0;
    }
    *values.select_nth_unstable_by(mid, f32::total_cmp).1
}

#[derive(Clone, Copy, Default)]
struct Scale {
    height: f32,
    advance: f32,
    size: f32,
}

impl Scale {
    fn measure<'a>(words: impl Iterator<Item = &'a Word>) -> Self {
        let mut heights = Vec::new();
        let mut advances = Vec::new();
        let mut sizes = Vec::new();
        for w in words {
            if w.rotated || w.excluded.is_some() || !w.text.contains(char::is_alphabetic) {
                continue;
            }
            heights.push(w.bbox.h);
            let len = w.text.chars().count();
            if len >= 3 {
                advances.push(w.bbox.w / len as f32);
            }
            sizes.push(w.size);
        }
        Self {
            height: median(heights),
            advance: median(advances),
            size: median(sizes),
        }
    }

    fn relative(self, body: Self, e: &Element, scan: bool) -> f32 {
        let ratio = |x: f32, base: f32| (base > 0.0 && x > 0.0).then(|| (x / base).clamp(0.4, 4.0));
        let size = ratio(self.size, body.size).or_else(|| ratio(e.font_size, body.size));
        let height = ratio(self.height, body.height);
        if !scan {
            return size.or(height).unwrap_or(1.0);
        }
        // OCR often fits a different synthetic font to every word. Prefer ink
        // height, with a bounded correction from horizontal character pitch.
        let pitch = ratio(self.advance, body.advance);
        let h = height.or(pitch).or(size).unwrap_or(1.0);
        let geometry = h + 0.3 * (pitch.unwrap_or(h) - h).clamp(-0.4, 0.4);
        geometry + 0.2 * (size.unwrap_or(h) - geometry).clamp(-0.5, 0.5)
    }
}

fn key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn roman(s: &str) -> bool {
    !s.is_empty() && s.len() <= 8 && s.chars().all(|c| "ivxlcdmIVXLCDM".contains(c))
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Section {
    Division,
    Roman,
    Letter,
    Decimal(u8),
}

impl Section {
    fn level(self) -> u8 {
        match self {
            Self::Division | Self::Roman => 1,
            Self::Letter => 2,
            Self::Decimal(n) => n,
        }
    }
}

// Only a complete division label can override a trailing folio. In particular,
// a label followed by a leader or another number is still a contents entry.
fn division_id(kind: &str, id: &str) -> bool {
    matches!(
        kind.to_ascii_lowercase().as_str(),
        "article" | "count" | "exhibit" | "section" | "schedule"
    ) && (roman(id)
        || (id.len() == 1 && id.starts_with(|c: char| c.is_ascii_uppercase()))
        || depth(id).is_some())
}

fn section(s: &str) -> Option<(Section, &str)> {
    let (prefix, rest) = s.split_once(char::is_whitespace)?;
    let rest = rest.trim_start();
    let (id, title) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    if division_id(prefix, id.trim_end_matches(['.', ':'])) {
        return Some((Section::Division, title.trim_start()));
    }
    let token = prefix.strip_suffix('.').unwrap_or(prefix);
    let family = if let Some(n) = depth(token) {
        if n == 1 && token == prefix {
            return None;
        }
        Section::Decimal(n)
    } else if token != prefix && token.bytes().all(|b| b.is_ascii_uppercase()) {
        if roman(token) {
            Section::Roman
        } else if token.len() == 1 {
            Section::Letter
        } else {
            return None;
        }
    } else {
        return None;
    };
    Some((family, rest))
}

// Return the entry without its printed folio. Collect matches only on pages
// with multiple entries, but reject individual trailing folios everywhere.
fn entry(s: &str) -> Option<&str> {
    if s.split_whitespace().count() == 2 && section(s.trim()).is_some_and(|(_, t)| t.is_empty()) {
        return None;
    }
    let (title, tail) = s
        .trim()
        .rsplit_once(|c: char| c.is_whitespace() || ".…".contains(c))?;
    let title = title.trim_end_matches(|c: char| c.is_whitespace() || ".…".contains(c));
    (title.contains(char::is_alphabetic) && (tail.parse::<u32>().is_ok() || roman(tail)))
        .then_some(title)
}

// Some scans emit the division label and title as separate elements.
fn division(s: &str) -> Option<&str> {
    let mut tokens = s.splitn(2, char::is_whitespace);
    let kind = tokens.next()?.to_lowercase();
    if !matches!(
        kind.as_str(),
        "chapter" | "appendix" | "part" | "book" | "volume"
    ) {
        return None;
    }
    let rest = tokens.next()?.trim_start();
    let id = rest
        .split([' ', '\n', '\t', ':', '.', '—', '–', '-'])
        .next()?;
    let valid = id.parse::<u32>().is_ok()
        || roman(id)
        || (kind == "appendix" && id.len() == 1 && id.starts_with(char::is_alphabetic));
    valid.then(|| {
        rest[id.len()..].trim_start_matches(|c: char| c.is_whitespace() || ":.—–-".contains(c))
    })
}

fn plausible(s: &str) -> bool {
    if s.is_empty()
        || s.len() > 512
        || s.chars().count() > 130
        || s.split_whitespace().count() > 16
        || s.chars().filter(|c| c.is_alphabetic()).take(2).count() < 2
        || s.starts_with(['•', '▪', '●', '[', '*', '-', '–', '—'])
        || s.ends_with(['.', ',', ';', '-', '…'])
        || s.contains(['@', '©', '®', '=', '|', '\t'])
    {
        return false;
    }
    let lower = s.to_lowercase();
    let first = lower
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .trim_end_matches(['.', ':']);
    !matches!(
        first,
        "fig"
            | "figure"
            | "table"
            | "plate"
            | "chart"
            | "illustration"
            | "source"
            | "isbn"
            | "issn"
            | "copyright"
            | "publisher"
            | "published"
            | "printed"
            | "doi"
    ) && ![
        "...",
        "…",
        "http:",
        "https:",
        "www.",
        "doi.org",
        "all rights reserved",
        "university press",
        " et al.",
        ". ",
    ]
    .iter()
    .any(|part| {
        lower.contains(*part) && (*part != ". " || !first.chars().all(|c| c.is_ascii_digit()))
    }) && !lower
        .split_whitespace()
        .any(|t| t.starts_with('(') && t.trim_matches(['(', ')', ',']).parse::<u16>().is_ok())
}

fn depth(s: &str) -> Option<u8> {
    let token = s.split_whitespace().next()?.trim_end_matches('.');
    let mut n = 0;
    for part in token.split('.') {
        if part.len() > 3 || part.parse::<u16>().is_err() || n == 6 {
            return None;
        }
        n += 1;
    }
    Some(n)
}

// A line broken out of a paragraph can have both generous leading and
// unusually tall ink. Check the join before using either as style evidence.
fn prose(s: &str, next: Option<&Element>, after: f32, ratio: f32) -> bool {
    let words = s.split_whitespace().count();
    let long = words > 8 || s.chars().count() > 56;
    let joins = next.is_some_and(|n| {
        matches!(n.role, Role::Paragraph | Role::Hidden | Role::Heading)
            && n.text.trim_start().starts_with(char::is_lowercase)
    });
    if joins && (long || after < 0.75 || ratio < 1.2) {
        return true;
    }
    let clause = s.contains([',', ';', '—']) || s.contains(" – ");
    let sentence_case = s
        .split_whitespace()
        .skip(1)
        .filter(|w| w.starts_with(char::is_uppercase))
        .take(2)
        .count()
        < 2;
    (long && (sentence_case || clause || ratio < 1.25))
        || (words >= 6 && sentence_case && (clause || s.ends_with(['!', '?'])))
}

struct Candidate {
    order: u32,
    page: u32,
    ratio: f32,
    number: Option<u8>,
    native: Option<u8>,
    strong: bool,
}

// A heading can have the same weight as the prose. Require the opening
// gap to stand out against the following full-width lines of continuous
// text. This is intentionally stricter than promoting any short first line.
fn separated_opening(page: &PageInput, rows: &[&Element]) -> bool {
    let [e, a, b, ..] = rows else { return false };
    // A scanned illustration can account for most of the words below
    // a selectable opening. Use only the opening's own type and spacing.
    let unit = (a.bbox.h + b.bbox.h) * 0.5;
    if unit <= 0.0
        || [e, a, b].iter().any(|line| {
            line.words.is_empty()
                || line.words.iter().any(|&id| {
                    page.words.get(id as usize).is_none_or(|w| {
                        w.origin != Origin::Native || w.rotated || w.hidden || w.excluded.is_some()
                    })
                })
        })
    {
        return false;
    }
    let words = e.text.split_whitespace().collect::<Vec<_>>();
    let lead = a.bbox.y - e.bbox.bottom();
    let line = b.bbox.y - a.bbox.bottom();
    e.role == Role::Paragraph
        && e.origin == Origin::Native
        && !e.continues
        && (2..=7).contains(&words.len())
        && words
            .first()
            .is_some_and(|w| w.starts_with(char::is_uppercase))
        && words
            .last()
            .is_some_and(|w| w.starts_with(char::is_uppercase))
        && words.iter().all(|word| {
            word.chars().all(|c| c.is_alphabetic() || c == '-')
                || word.strip_suffix('.').is_some_and(|w| {
                    (2..=3).contains(&w.len()) && w.chars().all(|c| c.is_ascii_lowercase())
                })
        })
        && e.bbox.y < 0.2 * page.height
        && e.bbox.h <= 1.5 * unit
        && e.bbox.w < a.bbox.w * 0.6
        && (0.0..unit).contains(&line)
        && lead >= 1.5 * unit
        && lead > 2.0 * line
        && lead < 4.0 * unit
        && a.text.starts_with(char::is_uppercase)
        && b.text.starts_with(char::is_lowercase)
        && [a, b].iter().all(|p| {
            p.role == Role::Paragraph
                && p.origin == Origin::Native
                && (p.bbox.x - e.bbox.x).abs() <= unit
                && p.bbox.w > page.width * 0.65
                && p.bbox.h < 1.6 * unit
                && p.text.split_whitespace().take(8).count() == 8
                && (p.font_size - e.font_size).abs() < unit * 0.15
        })
}

// The contents reconstruction may decline the page (e.g. a masthead
// precedes it). Its heading is still identifiable from the leader rows.
fn directory_heading(rows: &[&Element], i: usize) -> bool {
    let e = rows[i];
    i <= 2
        && super::contents::is_title(&e.text)
        && rows[i + 1..]
            .iter()
            .take(5)
            .filter(|row| {
                (row.text.contains("...") || row.text.contains('…')) && entry(&row.text).is_some()
            })
            .count()
            >= 3
}

/// Keys are original reading orders, not positions in the projected edition.
pub fn infer(input: &DocumentInput, doc: &Document) -> BTreeMap<u32, u8> {
    let mut result = BTreeMap::new();
    let mut pages: BTreeMap<u32, Vec<&Element>> = BTreeMap::new();
    let figures: BTreeSet<_> = doc
        .reading_figures
        .iter()
        .flat_map(|f| f.source_orders.iter().copied())
        .collect();
    for e in &doc.elements {
        if e.role == Role::Title || e.evidence == Evidence::Declared {
            result.insert(e.order, e.level.unwrap_or(1).clamp(1, 6));
        }
        if !figures.contains(&e.order)
            && !e.text.trim().is_empty()
            && !matches!(
                e.role,
                Role::Header | Role::Footer | Role::PageNumber | Role::Picture
            )
        {
            pages.entry(e.page).or_default().push(e);
        }
    }
    let mut profiles = BTreeMap::new();
    let mut margins = BTreeMap::<String, BTreeSet<u32>>::new();
    let mut contents = BTreeMap::new();
    let mut directories = BTreeSet::new();
    for page in &input.pages {
        let Some(rows) = pages.get(&page.number) else {
            continue;
        };
        let scale = Scale::measure(page.words.iter());
        profiles.insert(page.number, scale);
        let mut entries = Vec::new();
        for e in rows {
            if edge(e, page.height) && e.text.len() <= 512 {
                let k = key(e
                    .text
                    .trim_matches(|c: char| c.is_numeric() || c.is_whitespace()));
                margins.entry(k).or_default().insert(page.number);
            }
            for line in e.text.lines().filter(|line| line.len() <= 512) {
                if let Some(title) = entry(line) {
                    entries.push(title);
                }
            }
        }
        if entries.len() >= 3 && entries.len() * 3 >= rows.len() {
            directories.insert(page.number);
            for title in entries {
                contents.entry(key(title)).or_insert(page.number);
                if let Some(rest) = division(title).filter(|s| !s.is_empty()) {
                    contents.entry(key(rest)).or_insert(page.number);
                }
            }
        }
    }
    // Give each page one vote so dense indexes cannot dominate the baseline.
    let global = Scale {
        height: median(profiles.values().map(|s| s.height).collect()),
        advance: median(profiles.values().map(|s| s.advance).collect()),
        size: median(profiles.values().map(|s| s.size).collect()),
    };
    let mut candidates = Vec::new();
    let mut scans = Vec::new();
    let mut chapters = false;
    let mut anchors = BTreeMap::<_, BTreeSet<u32>>::new();
    let mut pending = Vec::new();
    for page in &input.pages {
        let Some(rows) = pages.get(&page.number) else {
            continue;
        };
        let local = profiles[&page.number];
        let body = if page.words.len() >= 80 && local.height > 0.0 {
            local
        } else {
            global
        };
        let unit = body
            .height
            .max(0.7 * body.size.min(body.height * 2.0))
            .max(1.0);
        let left = median(
            rows.iter()
                .filter(|e| e.role == Role::Paragraph && e.text.len() >= 60)
                .map(|e| e.bbox.x)
                .collect(),
        );
        let directory = directories.contains(&page.number);
        let scan_page = page
            .words
            .iter()
            .filter(|w| w.hidden || matches!(w.origin, Origin::OcrLayer | Origin::Ocr))
            .count()
            > page.words.len() / 2;
        let mut pair = None;
        for (i, &e) in rows.iter().enumerate() {
            let s = e.text.trim();
            let label = division(s);
            let paired = pair == Some(i);
            let prev = i.checked_sub(1).map(|j| rows[j]);
            let next = rows.get(i + 1).copied();
            if s.len() > 512 {
                continue;
            }
            if i <= 2
                && matches!(e.role, Role::Paragraph | Role::Heading)
                && e.evidence == Evidence::Layout
                && !e.words.is_empty()
                && e.words.iter().all(|&id| {
                    page.words
                        .get(id as usize)
                        .is_some_and(|w| !w.rotated && w.excluded.is_none())
                })
                && ((directory && directory_heading(rows, i))
                    || (!directory
                        && i == 0
                        && (e.role == Role::Heading
                            || scan_page
                            || e.origin != Origin::Native
                            || e.font_size >= body.size * 1.15)
                        && margins.get(&key(s)).is_none_or(|pages| pages.len() < 2)
                        && separated_opening(page, rows)))
            {
                let level = if e.role == Role::Heading && !scan_page && e.origin == Origin::Native {
                    e.level.unwrap_or(1).clamp(1, 6)
                } else {
                    1
                };
                result.entry(e.order).or_insert(level);
                continue;
            }
            let marker = section(s);
            // Preserve the parser's typography on born-digital pages. Vertical
            // gaps are unreliable between columns, and a captioned spread can
            // have no following prose. Discard isolated chart values. A free-
            // standing chapter numeral has its own display style and title.
            if e.role == Role::Heading
                && e.evidence == Evidence::Layout
                && e.origin == Origin::Native
                && !scan_page
                && !e.words.is_empty()
                && e.words.iter().all(|&id| {
                    page.words.get(id as usize).is_some_and(|w| {
                        w.origin == Origin::Native
                            && !w.hidden
                            && !w.rotated
                            && w.excluded.is_none()
                    })
                })
            {
                let size = e.font_size;
                let large = size >= body.size * 1.32;
                let numbered = s.trim_end_matches('.').parse::<u16>().is_ok()
                    && large
                    && next.is_some_and(|n| n.role == Role::Heading);
                let label = s.chars().filter(|c| c.is_alphabetic()).take(2).count() == 2
                    && !s.contains(['\t', '©', '…'])
                    && !s.contains("...")
                    && !s.ends_with(['-', ','])
                    && s.split_whitespace().take(24).count() < 24
                    && (size <= 0. || size >= 0.86 * body.size);
                if numbered || label {
                    let explicit = marker.and_then(|(kind, _)| match kind {
                        Section::Decimal(depth) if depth > 1 => Some(depth),
                        _ => None,
                    });
                    // Respect the calibrated whole-document hierarchy level from the parser;
                    // overriding with raw decimal depth collapses 1.1 into a sibling of 1. when
                    // a document title or part shifts chapters down by one or more levels.
                    let level = e.level.or(explicit).unwrap_or(1).clamp(1, 6);
                    result.entry(e.order).or_insert(level);
                }
                continue;
            }
            let title = marker.map_or(s, |(_, t)| t.strip_suffix('.').unwrap_or(t));
            if !matches!(e.role, Role::Heading | Role::Paragraph | Role::Hidden)
                || e.continues
                || prev.is_some_and(|p| p.continues)
                || !plausible(if title.is_empty() { s } else { title })
                || (entry(s).is_some() && label != Some(""))
            {
                continue;
            }
            let words = || e.words.iter().filter_map(|&id| page.words.get(id as usize));
            if words().any(|w| w.excluded.is_some() || w.rotated) {
                continue;
            }
            let scan = scan_page
                || e.role == Role::Hidden
                || e.origin != Origin::Native
                || words().any(|w| w.hidden || w.origin != Origin::Native);
            let native_level = e
                .level
                .filter(|&l| !scan && e.role == Role::Heading && (1..=6).contains(&l));
            let ratio = Scale::measure(words()).relative(body, e, scan);
            let before = prev.map_or(e.bbox.y, |p| e.bbox.y - p.bbox.bottom()) / unit;
            let after = next.map_or(page.height, |n| n.bbox.y) / unit - e.bbox.bottom() / unit;
            // A later index can name an operator or code result. It is
            // insufficient by itself to promote a lowercase token in native
            // body type. Multiword titles and display cues still count.
            let listed = contents.get(&key(s)).is_some_and(|&from| {
                let token = !s.contains(char::is_whitespace)
                    && s.chars()
                        .find(|c| c.is_alphabetic())
                        .is_some_and(char::is_lowercase);
                from < page.number
                    || !token
                    || scan
                    || e.role == Role::Heading
                    || e.bold
                    || ratio >= 1.12
                    || marker.is_some()
                    || label.is_some()
            });
            let margin = edge(e, page.height);
            let repeated = margin
                && margins
                    .get(&key(
                        s.trim_matches(|c: char| c.is_numeric() || c.is_whitespace())
                    ))
                    .is_some_and(|hits| hits.len() > 1);
            let opener = !directory
                && i <= 2
                && e.bbox.cy() < page.height * 0.58
                && rows[..i]
                    .iter()
                    .all(|p| edge(p, page.height) || p.text.len() < 12)
                && (!margin || ratio >= 1.45 || listed || rows.len() == 1);
            let title_like = label.is_some_and(|rest| {
                rest.is_empty() || !rest.starts_with(char::is_lowercase) || listed || ratio >= 1.4
            });
            if title_like
                && opener
                && (!repeated || ratio >= 1.6)
                && (i == 0 || before >= 0.8)
                && after >= -0.25
                && (after >= 0.6 || ratio >= 1.25 || listed || rows.len() == 1)
            {
                chapters = true;
                result.entry(e.order).or_insert(native_level.unwrap_or(1));
                if label == Some("") && after < 10.0 {
                    pair = Some(i + 1);
                }
                continue;
            }
            if paired
                && !directory
                && (ratio >= 1.3 || listed || e.evidence == Evidence::Declared)
                && after >= 0.3
                && e.bbox.cy() < page.height * 0.7
            {
                let level = prev
                    .and_then(|p| result.get(&p.order))
                    .copied()
                    .unwrap_or(1);
                result
                    .entry(e.order)
                    .or_insert(native_level.unwrap_or(level));
                continue;
            }
            if result.contains_key(&e.order)
                || label.is_some()
                || repeated
                || (directory && !(i == 0 && ratio >= 1.3))
                || before < -0.25
                || after < -0.25
                || (!listed && native_level.is_none() && prose(title, next, after, ratio))
            {
                continue;
            }
            let heading = e.role == Role::Heading;
            let native = heading && !scan;
            let bold = !scan && e.bold;
            let number = depth(s);
            let center_offset = (e.bbox.cx() - page.width * 0.5).abs();
            let centered = center_offset < 1.5 * unit && e.bbox.w < page.width * 0.67;
            let aligned = (e.bbox.x - left).abs() < 2.5 * unit
                || center_offset < 2.5 * unit
                || next.is_some_and(|n| (n.bbox.x - e.bbox.x).abs() < 2.5 * unit);
            let body_follows = next.is_some_and(|n| {
                matches!(n.role, Role::Paragraph | Role::Hidden)
                    && n.text.split_whitespace().take(8).count() >= 8
            });
            let crowded = rows[i.saturating_sub(3)..(i + 4).min(rows.len())]
                .iter()
                .filter(|r| r.text.split_whitespace().take(7).count() < 7)
                .count()
                >= 5;
            let spaced = before >= 0.65 && after >= 0.12 && before >= after * 0.65;
            let display = bold || centered || ratio >= 1.12;
            let short = title.split_whitespace().count() <= 7 && title.chars().count() <= 60;
            let citation = title.contains(['§', '¶'])
                || title
                    .split_whitespace()
                    .any(|w| w.eq_ignore_ascii_case("v.") || w.eq_ignore_ascii_case("vs."));
            let clause = marker.is_some()
                && title
                    .split_whitespace()
                    .any(|w| w.eq_ignore_ascii_case("shall") || w.eq_ignore_ascii_case("must"));
            if !listed && (citation || clause) {
                continue;
            }
            // Keep explicit hierarchies out of the typography fit. A marker alone
            // is not evidence: require separation and a title rather than a clause.
            if let Some((family, _)) = marker {
                let simple = family == Section::Decimal(1);
                let caps = !title.contains(char::is_lowercase);
                let isolated = before >= 0.4 && after >= 0.08;
                let adjacent = [prev, next].into_iter().flatten().any(|r| {
                    r.role == Role::ListItem
                        || (r.text.len() <= 512
                            && section(r.text.trim()).is_some_and(|(f, _)| f == family))
                });
                if directory
                    || (!listed
                        && (ratio < 0.88
                            || (!native && !short && !display)
                            || (margin && !(i == 0 && display && (body_follows || centered)))
                            || (crowded && !body_follows)
                            || (adjacent && !display && !native)
                            || (!title.is_empty()
                                && !title.starts_with(char::is_uppercase)
                                && !native)
                            || (s.ends_with('.')
                                && !caps
                                && title
                                    .split_whitespace()
                                    .skip(1)
                                    .any(|w| w.starts_with(char::is_lowercase))
                                && !bold
                                && !centered)
                            || (simple && !display && !native)))
                {
                    continue;
                }
                let style = (family, scan, centered, bold, (ratio * 5.0).round() as u8);
                let level = family.level();
                if listed
                    || (native && (display || isolated || native_level.is_some()))
                    || (display && before >= 0.25 && after >= 0.0 && (short || body_follows))
                    || (!simple && isolated && aligned && short && body_follows && (caps || spaced))
                {
                    anchors.entry(style).or_default().insert(e.page);
                    result.insert(e.order, level);
                } else if short && aligned && body_follows && before >= 0.25 && after >= 0.0 {
                    pending.push((style, e.page, e.order, level));
                }
                continue;
            }
            if (margin && !listed && ratio < 1.4)
                || (crowded && !body_follows && !listed)
                || (!aligned && !native && !listed && ratio < 1.55)
                || (s.starts_with(char::is_lowercase) && !listed && !bold && ratio < 1.35)
                || (e.role == Role::Hidden && !listed && !(body_follows && ratio >= 1.3))
                || (!body_follows && !listed && !native && ratio < 1.45)
            {
                continue;
            }
            let strong = (listed && (heading || ratio >= 1.06 || spaced))
                || (native && (bold || ratio >= 1.08 || number.is_some() || spaced))
                || (ratio >= 1.23 && (spaced || (heading && before >= 0.35)))
                || (!scan
                    && short
                    && body_follows
                    && ratio >= 0.95
                    && after >= 0.1
                    && before >= 0.45
                    && (bold || (centered && spaced)))
                || (body_follows && spaced && (bold || number.is_some_and(|n| n > 1)));
            if strong || (heading && aligned && spaced && body_follows && ratio >= 1.06) {
                let target = if scan { &mut scans } else { &mut candidates };
                target.push(Candidate {
                    order: e.order,
                    page: e.page,
                    ratio,
                    number,
                    strong,
                    native: native_level,
                });
            }
        }
    }
    // Weak rows cannot establish a family by repeating within a list.
    for (style, page, order, level) in pending {
        if anchors
            .get(&style)
            .is_some_and(|pages| pages.len() > 1 || !pages.contains(&page))
        {
            result.entry(order).or_insert(level);
        }
    }
    rank(candidates, chapters, &mut result);
    rank_scans(scans, chapters, &mut result);
    result
}

fn edge(e: &Element, height: f32) -> bool {
    height > 0.0 && (e.bbox.cy() < height * 0.1 || e.bbox.cy() > height * 0.9)
}

// Fit section and subsection scales separately from openers. Use medians
// in ratio space so isolated display sizes cannot create additional tiers.
fn scan_split(styles: &[&Candidate]) -> Option<f32> {
    if styles.len() < 4 {
        return None;
    }
    let trim = styles.len().div_ceil(10) - 1;
    let seed = (styles[trim].ratio * styles[styles.len() - 1 - trim].ratio).sqrt();
    let mut cut = styles.partition_point(|r| r.ratio < seed);
    for _ in 0..12 {
        let (small, large) = styles.split_at(cut);
        let low = small.get(small.len() / 2)?.ratio;
        let high = large.get(large.len() / 2)?.ratio;
        let boundary = (low * high).sqrt();
        let next = styles.partition_point(|r| r.ratio < boundary);
        if next == cut {
            let supported = |group: &[&Candidate]| {
                group.len() >= styles.len().div_ceil(10)
                    && group.iter().any(|r| r.page != group[0].page)
            };
            return (high >= low * 1.1 && supported(small) && supported(large)).then_some(boundary);
        }
        cut = next;
    }
    None
}

fn rank_scans(rows: Vec<Candidate>, chapters: bool, result: &mut BTreeMap<u32, u8>) {
    let mut styles: Vec<_> = rows.iter().filter(|r| r.strong && r.ratio > 1.0).collect();
    styles.sort_by(|a, b| a.ratio.total_cmp(&b.ratio));
    let split = scan_split(&styles);
    let base = 1 + u8::from(chapters);
    // For weak candidates, require a similar strong style on another page.
    // Index the end of each page run to avoid scanning a dense band per row.
    let mut ends = vec![styles.len(); styles.len()];
    for i in (1..styles.len()).rev() {
        ends[i - 1] = if styles[i - 1].page == styles[i].page {
            ends[i]
        } else {
            i
        };
    }
    for row in &rows {
        if !row.strong {
            let mut i = styles.partition_point(|r| r.ratio * 1.1 < row.ratio);
            if styles.get(i).is_some_and(|r| r.page == row.page) {
                i = ends[i];
            }
            if !styles.get(i).is_some_and(|r| r.ratio <= row.ratio * 1.1) {
                continue;
            }
        }
        let level = base + u8::from(split.is_some_and(|cut| row.ratio < cut));
        result
            .entry(row.order)
            .or_insert(row.number.filter(|&n| n > 1).unwrap_or(level));
    }
}

// Native styles without explicit levels can still use finer size bands.
fn rank(mut rows: Vec<Candidate>, chapters: bool, result: &mut BTreeMap<u32, u8>) {
    rows.sort_by(|a, b| b.ratio.total_cmp(&a.ratio));
    let existing_min = result.values().copied().min();
    let mut level = (1 + u8::from(chapters)).max(existing_min.map_or(1, |m| (m + 1).min(6)));
    let mut rest = rows.as_slice();
    while let Some(first) = rest.first() {
        let count = rest.partition_point(|r| r.ratio * 1.12 >= first.ratio);
        let (group, tail) = rest.split_at(count);
        let recurring = group.iter().any(|r| r.page != first.page);
        for row in group {
            if row.strong || recurring {
                let inferred = row
                    .native
                    .or(row.number.filter(|&n| n > 1))
                    .unwrap_or(level);
                result.entry(row.order).or_insert(inferred);
            }
        }
        if recurring || rows.len() <= 4 {
            level = (level + 1).min(6);
        }
        rest = tail;
    }
}
