use super::{Element, Evidence, Origin, Role};
use std::collections::BTreeMap;

const LONG: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Counter {
    Roman,
    Letter,
    Digits,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Opening,
    Section(usize, usize, usize, usize, bool, bool, bool, bool),
}

struct Label {
    word: Option<String>,
    counter: Option<Counter>,
    depth: usize,
}

fn roman(text: &str) -> bool {
    !text.is_empty() && text.len() <= 5 && text.chars().all(|c| "IVXLC".contains(c))
}

fn short_number(text: &str) -> bool {
    (1..=3).contains(&text.len()) && text.chars().all(|c| c.is_ascii_digit())
}

// A calendar heading may look like a named section. Different weekdays
// with the same type must not acquire different ranks on first sight.
fn calendar_heading(text: &str) -> bool {
    let mut words = text.split_whitespace();
    let (Some(first), Some(day), Some(third)) = (words.next(), words.next(), words.next()) else {
        return false;
    };
    match words.next() {
        None => super::text::month_day_year(first, day, third),
        Some(year) => {
            words.next().is_none()
                && super::text::month_day_year(third, day, year)
                && [
                    "Monday",
                    "Tuesday",
                    "Wednesday",
                    "Thursday",
                    "Friday",
                    "Saturday",
                    "Sunday",
                ]
                .iter()
                .any(|day| first.eq_ignore_ascii_case(day))
        }
    }
}

fn label(text: &str, romans: bool) -> Label {
    let mut words = text.split_whitespace();
    let first = words.next().unwrap_or("");
    let head = first
        .trim_start_matches(['(', '§'])
        .trim_end_matches(['.', ')', ':']);
    let parts: Vec<&str> = head.split('.').collect();
    let single = head.len() == 1 && head.chars().all(|c| c.is_ascii_uppercase());
    let marked = first.len() > head.len();
    let counter = if parts.iter().all(|part| short_number(part)) {
        Some(Counter::Digits)
    } else if (head.len() > 1 && roman(head) && marked)
        || (single && marked && "IVX".contains(head) && (romans || head == "I"))
    {
        Some(Counter::Roman)
    } else if single && marked {
        Some(Counter::Letter)
    } else {
        None
    };
    let depth = if counter == Some(Counter::Digits) {
        parts.len()
    } else {
        1
    };
    let number = words
        .next()
        .map(|next| next.trim_end_matches(['.', ':', ',', '—', '–', '-']));
    let named = counter.is_none()
        && first.chars().count() >= 4
        && first.chars().all(char::is_alphabetic)
        && first.chars().next().is_some_and(char::is_uppercase)
        && number.is_some_and(|n| short_number(n) || roman(n))
        && !calendar_heading(text);
    Label {
        word: named.then(|| first.to_lowercase()),
        counter,
        depth,
    }
}

fn capitals(text: &str) -> bool {
    let mut letters = text.chars().filter(|c| c.is_alphabetic()).peekable();
    letters.peek().is_some() && letters.all(char::is_uppercase)
}

// A display line can have the wrong role in isolation. Check the physical
// transition between consecutive blocks before assigning outline levels.
fn numbered_line(text: &str) -> Option<u16> {
    let first = text.split_whitespace().next()?.strip_suffix('.')?;
    if !short_number(first) || first.starts_with('0') {
        return None;
    }
    first.parse().ok()
}

// A short caption-like phrase set off in the same type as the body
// needs both whitespace and evidence from the following content.
fn paragraph_intro(
    before: &Element,
    line: &Element,
    following: &[Element],
    above: f32,
    below: f32,
) -> bool {
    let after = &following[0];
    let text = line.text.trim();
    let size = line.font_size;
    if line.role != Role::Paragraph || line.bbox.h > 1.5 * size || !(0.0..=3.0).contains(&below) {
        return false;
    }
    if after.role == Role::Heading {
        return after.bbox.x > line.bbox.x + size
            && after.bbox.right() < line.bbox.right() - size
            && covered(after, |s| s.underline)
            && capitals(&after.text)
            && text.split_whitespace().take(2).all(capitals);
    }
    if above < 0.75 || below < 0.5 {
        return false;
    }
    let aligned = (line.bbox.x - after.bbox.x).abs() <= 1.5 * size;
    if after.role == Role::ListItem
        && aligned
        && text.ends_with(['?', ':', '？', '：'])
        && (line.bold || covered(line, |s| s.italic))
        && following
            .get(1)
            .is_some_and(|e| e.page == line.page && e.role == Role::ListItem)
    {
        return true;
    }
    let label = text.trim_end_matches([':', '：']);
    let count = label.chars().count();
    if !(2..=60).contains(&count)
        || !label
            .chars()
            .all(|c| c.is_alphabetic() || c.is_whitespace())
    {
        return false;
    }
    let named = label
        .split_whitespace()
        .filter(|w| w.starts_with(char::is_uppercase))
        .count()
        >= 2
        && label
            .split_whitespace()
            .all(|w| w.starts_with(char::is_uppercase) || w.chars().count() <= 3);
    // On searchable scans the overlay's font size varies by word.
    // Look for a short isolated label introducing body text or a list.
    let isolated = above >= 1.5 && below >= 1.25;
    if matches!(before.role, Role::Paragraph | Role::Heading)
        && after.text.chars().nth(count).is_some()
    {
        if isolated && after.role == Role::ListItem && named && after.bbox.x > line.bbox.x {
            return true;
        }
        if capitals(label)
            && count >= 4
            && after.role == Role::Paragraph
            && (isolated
                || (label.len() < text.len() && above >= 1.5 && after.bbox.x > line.bbox.x))
        {
            return true;
        }
    }
    after.role == Role::Paragraph
        && aligned
        && below >= 0.75
        && after.text.chars().nth((2 * count).max(35)).is_some()
        && (named || (count <= 16 && text.chars().all(super::text::wide)))
}

// A background picture can precede all the text of a page. Resolve the
// opener from its own whitespace and the prose below it.
fn opens_page(line: &Element, body: &Element) -> bool {
    let size = line.font_size;
    if line.role != Role::Paragraph
        || body.role != Role::Paragraph
        || line.evidence != Evidence::Layout
        || size <= 0.0
        || body.font_size <= 0.0
        || line.bbox.h > 1.5 * size
        || size < body.font_size * 0.95
        || (line.bbox.x - body.bbox.x).abs() > size
        || line.bbox.w * 2.0 > body.bbox.w
        || !(size..=3.0 * size).contains(&(body.bbox.y - line.bbox.bottom()))
        || line.text.ends_with('.')
        || !line.text.starts_with(char::is_uppercase)
        || body.text.chars().nth(35).is_none()
    {
        return false;
    }
    let mut names = 0;
    for word in line.text.split_whitespace() {
        let letters = word.strip_suffix('.').unwrap_or(word);
        if letters.is_empty() || !letters.chars().all(char::is_alphabetic) {
            return false;
        }
        if word.starts_with(char::is_uppercase) {
            names += 1;
        } else if letters.chars().count() > 3 {
            return false;
        }
    }
    names >= 2
}

// Each column gets a separate reading run. Look for matching labels on
// one row, each above a distinct, aligned body in a different type size.
fn panel(page: &[Element], i: usize) -> bool {
    let line = &page[i];
    let size = line.font_size;
    let Some(body) = page.get(i + 1) else {
        return false;
    };
    line.origin == Origin::Native
        && line.evidence == Evidence::Layout
        && size > 0.0
        && line.bbox.h <= 3.0 * size
        && body.role == Role::Paragraph
        && (body.bbox.x - line.bbox.x).abs() <= size
        && (0.0..=3.0 * size).contains(&(body.bbox.y - line.bbox.bottom()))
        && (body.font_size - size).abs() > 0.1 * size
        && line.text.starts_with(char::is_alphabetic)
        && !super::text::sentence_end(&line.text)
        && !super::text::leader(&line.text)
}

// A chart title can start well to the left of its first plotted value.
// Require several smaller, numeric annotations under the title. A sibling
// chart in the same face and row supplies the other half of the evidence.
fn chart_panel(page: &[Element], i: usize) -> bool {
    let [head, a, b, c, ..] = &page[i..] else {
        return false;
    };
    let size = head.font_size;
    let annotation = |entry: &Element| {
        entry.role == Role::Paragraph
            && entry.origin == Origin::Native
            && entry.font_size * 1.5 < size
            && entry.bbox.y >= head.bbox.bottom()
            && (head.bbox.x..=head.bbox.right()).contains(&entry.bbox.cx())
            && entry.text.chars().any(|ch| ch.is_ascii_digit())
    };
    head.role == Role::Paragraph
        && head.origin == Origin::Native
        && head.evidence == Evidence::Layout
        && head.bbox.h <= 3.0 * size
        && head.text.starts_with(char::is_alphabetic)
        && !super::text::sentence_end(&head.text)
        && !super::text::leader(&head.text)
        && (0.0..=3.0 * size).contains(&(a.bbox.y - head.bbox.bottom()))
        && [a, b, c].iter().all(|entry| annotation(entry))
        // A stack of amounts may belong to one column of a ledger.
        // Look past possible y-axis ticks for a value across the plot.
        && page[i + 1..].iter().take(16)
            .take_while(|entry| annotation(entry))
            .any(|entry| (entry.bbox.cx() - a.bbox.cx()).abs() > 2.0 * size)
}

fn step(line: &Element) -> Option<u16> {
    let end = line.text.find(|c: char| !c.is_ascii_digit())?;
    let (prefix, rest) = line.text.split_at(end);
    if !short_number(prefix)
        || !rest.trim_start().starts_with(['-', '–', ':'])
        || !rest.contains(char::is_alphabetic)
    {
        return None;
    }
    prefix.parse().ok()
}

fn list_pair(a: &str, b: &str) -> bool {
    let (Some(left), Some(right)) = (a.chars().next(), b.chars().next()) else {
        return false;
    };
    if super::text::list_marker(b).is_none() {
        return false;
    }
    if left.is_ascii_lowercase() {
        right.is_ascii_lowercase()
            && (left as u8).abs_diff(right as u8) == 1
            && a.as_bytes().get(1) == b.as_bytes().get(1)
    } else {
        !left.is_alphanumeric() && left == right
    }
}

// A single-column table can arrive as two paragraphs. Require rules
// spanning both blocks above, between and below them, plus a caption.
fn column_label(rest: &[Element], rules: &[super::Rect]) -> bool {
    let [line, body, caption, ..] = rest else {
        return false;
    };
    let size = line.font_size;
    if caption.role != Role::Caption
        || body.role != Role::Paragraph
        || line.bbox.h > 1.5 * size
        || line.bbox.bottom() > body.bbox.y
        || body.bbox.bottom() > caption.bbox.y
        || (line.bbox.x - body.bbox.x).abs() > size
        || (body.font_size - size).abs() > 0.1 * size
    {
        return false;
    }
    let width = line.bbox.union(&body.bbox);
    let rule = |lo: f32, hi: f32| {
        rules.iter().any(|r| {
            r.h <= 1.5 && r.x <= width.x && r.right() >= width.right() && (lo..=hi).contains(&r.y)
        })
    };
    rule(line.bbox.y - size, line.bbox.y)
        && rule(line.bbox.bottom(), body.bbox.y)
        && rule(body.bbox.bottom(), caption.bbox.y)
}

// Use the original decisions as anchors so a new guess cannot propagate.
// Respect bookmarks (applied later) and explicit model classifications.
pub(super) fn reconcile(page: &mut [Element], faces: &[u32], rules: &[super::Rect]) {
    let first = page
        .iter()
        .position(|e| !e.role.furniture() && !e.text.is_empty());
    for i in 0..page.len() {
        if matches!(page[i].role, Role::Heading | Role::Paragraph)
            && page[i].evidence == Evidence::Layout
            && page[i].font_size > 0.0
            && column_label(&page[i..], rules)
        {
            page[i].role = Role::Paragraph;
            page[i].level = None;
            page[i].evidence = Evidence::Ruling;
        }
    }
    let mut changes = Vec::new();
    let mut panels = false;
    for (i, line) in page.iter().enumerate() {
        if line.evidence != Evidence::Layout || line.font_size <= 0.0 {
            continue;
        }
        let size = line.font_size;
        let mut near = (i.saturating_sub(4)..(i + 5).min(page.len())).filter(|&j| {
            (page[j].bbox.x - line.bbox.x).abs() < size * 0.5
                && (page[j].font_size - size).abs() < size * 0.05
        });
        if line.role == Role::Heading {
            if super::text::list_marker(&line.text).is_some()
                && near
                    .any(|j| page[j].role == Role::ListItem && list_pair(&line.text, &page[j].text))
            {
                changes.push((i, Role::ListItem));
            }
            continue;
        }
        if line.role != Role::Paragraph || line.origin != Origin::Native || faces[i] == u32::MAX {
            continue;
        }
        if line.bold && step(line).is_some() {
            // Require three consecutive counters in reading order. The
            // other two must already be headings in this face.
            let steps: Vec<_> = near
                .filter(|&j| {
                    faces[i] == faces[j]
                        && page[j].bold
                        && (j == i || page[j].role == Role::Heading)
                })
                .filter_map(|j| step(&page[j]).map(|n| (j, n)))
                .collect();
            if steps
                .windows(3)
                .any(|w| w[0].0 <= i && i <= w[2].0 && w[0].1 + 1 == w[1].1 && w[1].1 + 1 == w[2].1)
            {
                changes.push((i, Role::Heading));
                continue;
            }
        }
        let chart = chart_panel(page, i);
        if (chart || panel(page, i))
            && (i.saturating_sub(32)..(i + 33).min(page.len())).any(|j| {
                let other = &page[j];
                (chart
                    || other.role == Role::Heading
                    || (other.role == Role::Paragraph && size < page[i + 1].font_size))
                    && line.bold == other.bold
                    && faces[i] == faces[j]
                    && (other.font_size - size).abs() < size * 0.05
                    && (other.bbox.y - line.bbox.y).abs() < size * 0.5
                    && (line.bbox.right() + size < other.bbox.x
                        || other.bbox.right() + size < line.bbox.x)
                    && (if chart {
                        chart_panel(page, j)
                    } else {
                        panel(page, j)
                    })
                    && (page[i + 1].font_size - page[j + 1].font_size).abs() < size * 0.1
            })
        {
            changes.push((i, Role::Heading));
            panels = true;
        }
    }
    if let Some(i) = first
        && let Some(next) = page.get(i + 1)
    {
        let line = &page[i];
        if opens_page(line, next) {
            changes.push((i, Role::Heading));
        }
        // A short kicker above a large, full-width headline on a panelled slide.
        if panels
            && line.role == Role::Heading
            && next.role == Role::Paragraph
            && line.evidence == Evidence::Layout
            && next.evidence == Evidence::Layout
            && line.font_size > 0.0
            && next.bbox.h <= 3.0 * next.font_size
            && next.font_size > 1.5 * line.font_size
            && next.bbox.w > 2.0 * line.bbox.w
            && (line.bbox.x - next.bbox.x).abs() < line.font_size
            && (0.0..=2.0 * next.font_size).contains(&(next.bbox.y - line.bbox.bottom()))
            && page.iter().all(|e| e.font_size <= next.font_size)
        {
            changes.push((i, Role::Paragraph));
            changes.push((i + 1, Role::Heading));
        }
    }
    for (i, role) in changes {
        page[i].role = role;
        page[i].level = None;
    }
}

fn title_groups(elements: &mut [Element]) {
    // Three or more short centered lines of capitals at a shared
    // pitch form a title stack. Preserve their separate printed labels.
    for group in elements.chunk_by_mut(|a, b| {
        a.page == b.page
            && a.evidence == Evidence::Layout
            && b.evidence == Evidence::Layout
            && a.origin == Origin::Native
            && b.origin == Origin::Native
            && (a.bbox.cx() - b.bbox.cx()).abs() < 0.5 * a.font_size
            && (a.font_size - b.font_size).abs() < 0.1 * a.font_size
            && (0.0..a.font_size).contains(&(b.bbox.y - a.bbox.bottom()))
            && matches!(a.role, Role::Paragraph | Role::ListItem | Role::Heading)
            && matches!(b.role, Role::Paragraph | Role::ListItem | Role::Heading)
            && capitals(&a.text)
            && capitals(&b.text)
    }) {
        if group.len() >= 3
            && group.iter().any(|e| e.role == Role::Paragraph)
            && group.iter().all(|e| {
                !e.text
                    .trim_start()
                    .starts_with(['•', '☑', '☐', '▪', '◦', '-'])
            })
            && group.iter().all(|e| {
                e.bbox.h <= 1.25 * e.font_size
                    && !e.text.ends_with(['.', ','])
                    && e.role != Role::Heading
                    && !e.text.contains('\u{fffd}')
            })
            && group
                .iter()
                .any(|e| (e.bbox.w - group[0].bbox.w).abs() > 2.0 * e.font_size)
        {
            for e in group {
                e.role = Role::Heading;
                e.level = None;
            }
        }
    }
}

// A numbered label can look like a list marker even when its peers
// are section headings. Require two consecutive numbers, each followed
// by its own longer paragraph, and a heading already in this sequence.
fn numbered_series(elements: &mut [Element]) {
    let mut last: Option<(usize, u16)> = None;
    for i in 0..elements.len().saturating_sub(1) {
        let line = &elements[i];
        let Some(n) = numbered_line(&line.text) else {
            if !matches!(line.role, Role::Paragraph | Role::ListItem) {
                last = None;
            }
            continue;
        };
        let previous = last.take();
        let next = &elements[i + 1];
        let size = line.font_size;
        if !matches!(line.role, Role::Heading | Role::ListItem)
            || line.evidence != Evidence::Layout
            || line.continues
            || size <= 0.0
            || line.bbox.h > 1.5 * size
            || !super::text::section_number(&line.text)
            || super::text::sentence_end(&line.text)
            || super::text::leader(&line.text)
            || next.role != Role::Paragraph
            || next.page != line.page
            || !(0.0..=3.0).contains(&((next.bbox.y - line.bbox.bottom()) / size))
            || !(-0.5..=4.0).contains(&((next.bbox.x - line.bbox.x) / size))
            || next.text.chars().count() <= line.text.chars().count()
        {
            continue;
        }
        last = Some((i, n));
        let Some((j, m)) = previous else { continue };
        let first = &elements[j];
        if n == m + 1
            && first.page == line.page
            && first.origin == line.origin
            && (first.bbox.x - line.bbox.x).abs() <= 0.5 * size
            && (first.font_size - size).abs() <= 0.1 * size
            && first.bbox.bottom() < line.bbox.y
            && (covered(first, |s| s.underline) == covered(line, |s| s.underline))
            && elements[j + 1].bbox.bottom() + 0.5 * size <= line.bbox.y
            && (first.role == Role::Heading || line.role == Role::Heading)
            && (elements[j + 1].bbox.x - first.bbox.x - (next.bbox.x - line.bbox.x)).abs() <= size
        {
            elements[i].role = Role::Heading;
            elements[j].role = Role::Heading;
        }
    }
}

// An isolated capital on an index page can be smaller than a normal
// title. Require two entries starting with it, and another such group
// in alphabetical order. A column break may separate the groups.
fn index_letters(elements: &mut [Element]) {
    let mut last: Option<(usize, u8)> = None;
    for i in 0..elements.len().saturating_sub(2) {
        let line = &elements[i];
        let [letter] = line.text.trim().as_bytes() else {
            continue;
        };
        let letter = *letter;
        let size = line.font_size;
        if !letter.is_ascii_uppercase()
            || !matches!(line.role, Role::Paragraph | Role::Heading)
            || line.origin != Origin::Native
            || line.evidence != Evidence::Layout
            || line.continues
            || size <= 0.
            || line.bbox.h > 1.5 * size
            || !(0.0..=2.0).contains(&((elements[i + 1].bbox.y - line.bbox.bottom()) / size))
            || elements[i + 1..=i + 2].iter().any(|entry| {
                entry.page != line.page
                    || entry.origin != line.origin
                    || entry.role != Role::Paragraph
                    || entry.font_size <= 0.
                    || size < entry.font_size * 1.2
                    || (entry.bbox.x - line.bbox.x).abs() > 0.5 * size
                    || entry.text.trim().len() < 4
                    || !entry.text.trim().as_bytes()[0].eq_ignore_ascii_case(&letter)
            })
        {
            continue;
        }
        let previous = last.replace((i, letter));
        if let Some((j, prev)) = previous
            && prev < letter
            && elements[j].page == line.page
            && (elements[j].font_size - size).abs() <= 0.1 * size
        {
            elements[i].role = Role::Heading;
            elements[j].role = Role::Heading;
        }
    }
}

// A bold Roman section can run to several lines and end with a period.
// Look for a fresh alphabetic list at the section's hanging indent,
// optionally after one introductory paragraph. A numeral alone is ambiguous.
fn roman_parent(
    before: &Element,
    section: &Element,
    following: &[Element],
    above: f32,
    below: f32,
) -> bool {
    let size = section.font_size;
    if section.role != Role::ListItem
        || section.origin != Origin::Native
        || (before.role == Role::ListItem && (before.bbox.x - section.bbox.x).abs() < 0.5 * size)
        || above < 0.75
        || !(0.5..=3.0).contains(&below)
        || section.bbox.h > 4.5 * size
        || !section
            .text
            .split_whitespace()
            .next()
            .and_then(|s| s.strip_suffix('.'))
            .is_some_and(roman)
        || !covered(section, |span| span.bold)
    {
        return false;
    }
    let nested = |e: &Element| {
        e.page == section.page && (1.0..=4.0).contains(&((e.bbox.x - section.bbox.x) / size))
    };
    let (items, start) = match following {
        [intro, rest @ ..] if intro.role == Role::Paragraph && nested(intro) => {
            (rest, intro.bbox.bottom())
        }
        _ => (following, section.bbox.bottom()),
    };
    let [first, second, ..] = items else {
        return false;
    };
    first.role == Role::ListItem
        && second.role == Role::ListItem
        && nested(first)
        && nested(second)
        && (first.bbox.x - second.bbox.x).abs() < 0.5 * size
        && (0.0..=3.0).contains(&((first.bbox.y - start) / size))
        && (-0.25..=3.0).contains(&((second.bbox.y - first.bbox.bottom()) / size))
        && first.text.starts_with("A. ")
        && second.text.starts_with("B. ")
}

fn display_lines(elements: &mut [Element]) {
    for i in 1..elements.len().saturating_sub(1) {
        let (before, line, after) = (&elements[i - 1], &elements[i], &elements[i + 1]);
        let size = line.font_size;
        if !matches!(line.role, Role::Paragraph | Role::Code | Role::ListItem)
            || line.evidence != Evidence::Layout
            || line.page != before.page
            || line.page != after.page
            || size <= 0.0
            || after.font_size <= 0.0
            || before.continues
            || line.continues
            || !matches!(after.role, Role::Paragraph | Role::Heading | Role::ListItem)
        {
            continue;
        }
        let above = (line.bbox.y - before.bbox.bottom()) / size;
        let below = (after.bbox.y - line.bbox.bottom()) / size;
        let text = line.text.trim();
        // A display line framed by two dashes is not an open bullet.
        // Retain both printed marks and the emphasis in the paragraph.
        if line.role == Role::ListItem
            && before.role != Role::ListItem
            && after.role == Role::Paragraph
            && line.origin == Origin::Native
            && (5..=100).contains(&text.chars().take(101).count())
            && text.starts_with("- ")
            && text.ends_with(" -")
            && text.chars().filter(|c| c.is_alphabetic()).take(3).count() == 3
            && above >= 0.4
            && below >= 0.4
            && size > after.font_size
            && covered(line, |s| s.italic)
        {
            elements[i].role = Role::Paragraph;
            continue;
        }
        if paragraph_intro(before, line, &elements[i + 1..], above, below)
            || roman_parent(before, line, &elements[i + 1..], above, below)
        {
            elements[i].role = Role::Heading;
            elements[i].level = None;
            continue;
        }
        let chars = text.chars().count();
        if !(0.0..=3.0).contains(&below)
            || !(3..=100).contains(&chars)
            || text.chars().filter(|c| c.is_alphabetic()).take(3).count() < 3
            || text.contains([
                '\n', '(', ')', '{', '}', '[', ']', '=', '<', '>', ';', '*', '+',
            ])
            || super::text::sentence_end(text)
            || text.ends_with(',')
            || super::text::leader(text)
        {
            continue;
        }
        let aligned = (line.bbox.x - after.bbox.x).abs() <= size;
        let prose = after.role == Role::Paragraph
            && after.text.chars().take(chars * 2 + 1).count() > chars * 2
            && aligned;
        // A headline over a smaller deck or story, including mid-page articles.
        let headline = aligned
            && line.role == Role::Paragraph
            && size > 2.0 * after.font_size
            && line.bbox.x < after.bbox.right()
            && after.bbox.x < line.bbox.right()
            && chars >= 20
            && after.role != Role::ListItem;
        // A display face (sometimes monospaced) flanked by smaller paragraphs.
        let display = prose
            && before.role == Role::Paragraph
            && before.text.chars().take(chars * 2 + 1).count() > chars * 2
            && above >= 0.5
            && size > 1.1 * after.font_size.max(before.font_size);
        // A numbered heading introduces aligned prose or separates two lists.
        let section = prose
            && below >= 0.5
            && numbered_line(text).is_some()
            && super::text::section_number(text)
            && before.role == Role::ListItem
            && before.bbox.x > line.bbox.x + size;
        let restart = line.role == Role::Paragraph
            && before.role == Role::ListItem
            && after.role == Role::ListItem
            && above >= 1.0
            && below >= 0.5
            && numbered_line(&before.text).is_some_and(|n| n > 1)
            && numbered_line(&after.text) == Some(1)
            && after.text.chars().count() > chars * 2;
        // Scan overlays can retain italics even when the type sizes are
        // estimates. Require the same column on both sides of the line.
        let italic_break = line.origin == Origin::Ocr
            && line.role == Role::Paragraph
            && before.role == Role::Paragraph
            && after.role == Role::Paragraph
            && (1.0..=3.0).contains(&above)
            && below >= 0.5
            && line.bbox.h <= 1.5 * size
            && text.starts_with(char::is_uppercase)
            && covered(line, |s| s.italic)
            && [before, after].iter().all(|body| {
                (body.bbox.cx() - line.bbox.cx()).abs() <= 0.5 * size
                    && body.bbox.w > line.bbox.w
                    && body.font_size <= 1.05 * size
                    && body.text.chars().nth(3 * chars).is_some()
                    && !covered(body, |s| s.italic)
            });
        if headline || display || section || restart || italic_break {
            elements[i].role = Role::Heading;
            elements[i].level = None;
        }
    }
}

#[test]
fn display_face_between_paragraphs_requires_a_shared_column() {
    let line = |role: &str, text: &str, size: u32, y: u32| {
        serde_json::from_value::<Element>(serde_json::json!({
            "id":text,"page":1,"role":role,"text":text,"bbox":{"x":40,"y":y,"w":200,"h":size},
            "order":0,"font_size":size,"origin":"native","confidence":1.0
        }))
        .unwrap()
    };
    let mut page = [
        line(
            "paragraph",
            "A summary of the previous quarter appears in the appendix.",
            10,
            30,
        ),
        line("code", "Warehouse Receipts", 12, 52),
        line(
            "paragraph",
            "A complete list of receipts is available from the warehouse team.",
            10,
            70,
        ),
    ];
    let mut columns = page.clone();
    columns[2].bbox.x = 300.0;
    grade(&mut columns, 1, false);
    assert_eq!(columns[1].role, Role::Code);
    grade(&mut page, 1, false);
    assert_eq!(page[1].role, Role::Heading);
}

fn covered(element: &Element, set: impl Fn(&super::Span) -> bool) -> bool {
    let marked: u32 = element
        .spans
        .iter()
        .filter(|span| set(span))
        .map(|span| span.end - span.start)
        .sum();
    marked as usize * 10 >= element.text.trim().len() * 8
}

// A plain section number can take most of a short label's width.
// Rank the type of the title itself, leaving the number's actual face intact.
fn styled_title(element: &Element, set: impl Fn(&super::Span) -> bool) -> bool {
    let text = element.text.trim_end();
    if !super::text::section_number(text) {
        return false;
    }
    let Some((_, rest)) = text.split_once(char::is_whitespace) else {
        return false;
    };
    let title = rest.trim_start();
    let start = text.len() - title.len();
    title.contains(char::is_alphabetic)
        && element
            .spans
            .iter()
            .any(|s| set(s) && (s.start as usize) <= start && (s.end as usize) >= text.len())
}

fn sizes(elements: &[Element], headings: &[usize]) -> Vec<f32> {
    let mut sizes: Vec<(f32, bool)> = headings
        .iter()
        .map(|&i| (elements[i].font_size, elements[i].origin == Origin::Ocr))
        .collect();
    sizes.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut tops: Vec<f32> = Vec::new();
    for (size, scanned) in sizes {
        let kept = if scanned { 0.86 } else { 0.96 };
        if tops.last().is_none_or(|top| size < kept * top) {
            tops.push(size);
        }
    }
    tops
}

// On a separate sheet "4 Introduction" can look like a running head
// with folio 4. A smaller heading "4.1 ..." below it confirms the section.
fn section_at_margin(elements: &mut [Element]) {
    for i in 0..elements.len() {
        let head = &elements[i];
        if head.role != Role::Header
            || head.origin != Origin::Native
            || head.evidence != Evidence::Layout
        {
            continue;
        }
        let Some((number, _)) = head.text.split_once(char::is_whitespace) else {
            continue;
        };
        if !short_number(number) || number.starts_with('0') {
            continue;
        }
        let Some(child) = elements[i + 1..]
            .iter()
            .take(3)
            .find(|e| e.role == Role::Heading)
        else {
            continue;
        };
        let first = child
            .text
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches('.');
        if child.page == head.page
            && child.font_size < head.font_size
            && child.bbox.y > head.bbox.y
            && first.split_once('.') == Some((number, "1"))
        {
            elements[i].role = Role::Heading;
        }
    }
}

#[test]
fn numbered_top_margin_requires_a_matching_subsection() {
    let line = |role: &str, text: &str, size: u32, y: u32| {
        serde_json::from_value(serde_json::json!({
            "id":text,"page":1,"role":role,"text":text,"bbox":{"x":0,"y":y,"w":50,"h":size},
            "order":0,"font_size":size,"origin":"native","confidence":1.0
        }))
        .unwrap()
    };
    let sheet = || {
        [
            line("header", "8 Delivery", 15, 36),
            line("heading", "8.1 Timing", 12, 82),
        ]
    };
    let mut one = sheet();
    grade(&mut one, 1, false);
    assert_eq!(one[0].role, Role::Heading);
    assert!(one[0].level < one[1].level);
    let mut other = sheet();
    other[0].text = "9 Delivery".into();
    grade(&mut other, 1, false);
    assert_eq!(other[0].role, Role::Header);
    let mut repeated = sheet();
    grade(&mut repeated, 3, false);
    assert_eq!(repeated[0].role, Role::Header);
}

// A centered title can outrank section labels of the same size. Require
// underlined peers or a single date in the title above bold left-aligned peers.
fn opening_group(elements: &[Element], headings: &[usize], labels: &[Label]) -> usize {
    let Some(&start) = headings.first() else {
        return 0;
    };
    let first = &elements[start];
    let size = first.font_size;
    if headings.len() < 4 || size <= 0.0 || elements[..start].iter().any(|e| !e.role.furniture()) {
        return 0;
    }
    let same_size = |e: &Element| {
        e.page == first.page
            && e.evidence == Evidence::Layout
            && e.origin == Origin::Native
            && (e.font_size - size).abs() <= size * 0.05
            && e.bbox.h <= 1.3 * size
    };
    let mut run = 0;
    for (&i, label) in headings.iter().zip(labels) {
        let e = &elements[i];
        if i != start + run
            || !same_size(e)
            || e.bold != first.bold
            || label.word.is_some()
            || label.counter.is_some()
            || (e.bbox.cx() - first.bbox.cx()).abs() > 0.5 * size
            || covered(e, |span| span.underline)
            || (run > 0 && !(0.6..=1.9).contains(&((e.bbox.y - elements[i - 1].bbox.y) / size)))
        {
            break;
        }
        run += 1;
    }
    if run < 2
        || !elements[start..start + run]
            .iter()
            .any(|e| (e.bbox.w - first.bbox.w).abs() > 2.0 * size)
    {
        return 0;
    }
    let [a, b, ..] = &headings[run..] else {
        return 0;
    };
    let (one, two) = (&elements[*a], &elements[*b]);
    let opening = &elements[start..start + run];
    let dated = (2..=6).contains(&run)
        && opening.iter().filter(|e| calendar_heading(&e.text)).count() == 1
        && elements[start + run].bbox.y - opening[run - 1].bbox.bottom() > 0.6 * size;
    let underlined =
        first.bold && run >= 3 && [one, two].iter().all(|e| covered(e, |span| span.underline));
    if (dated || underlined)
        && [one, two].iter().all(|e| same_size(e) && e.bold)
        && (one.bbox.x - two.bbox.x).abs() < size
        && one.bbox.x < first.bbox.x - 2.0 * size
        && one.bbox.y - elements[start + run - 1].bbox.bottom() > 0.6 * size
        && two.bbox.y > one.bbox.bottom()
    {
        run
    } else {
        0
    }
}

// Recognize short display groups from the page itself. Two independently
// recognized examples must agree on the type sizes of the lead-in, the
// heading and the following prose. Newly recovered headings never vote.
pub(super) fn repeated_headings(elements: &mut [Element], faces: &[u32]) {
    let mut offset = 0;
    for page in elements.chunk_by_mut(|a, b| a.page == b.page) {
        let fonts = &faces[offset..offset + page.len()];
        offset += page.len();
        let mut seen = BTreeMap::<_, usize>::new();
        let mut pending = Vec::new();
        for i in 1..page.len().saturating_sub(1) {
            let first = &page[i];
            let size = first.font_size;
            if !first.bold || size <= 0.0 {
                continue;
            }
            let lead = &page[i - 1];
            // A short label over a numbered title, or a large display
            // heading introducing paired titles such as two translations.
            let paired = lead.role == Role::Heading && lead.bold && lead.font_size >= 1.5 * size;
            let next = i + 1 + usize::from(paired);
            let Some(body) = page.get(next) else {
                continue;
            };
            let group = &page[i..next];
            if body.role != Role::Paragraph
                || body.bold
                || body.font_size <= 0.0
                || body.font_size > 1.05 * size
                || page[i - 1..=next].iter().any(|e| {
                    e.evidence != Evidence::Layout
                        || e.origin != Origin::Native
                        || (e.bbox.x - first.bbox.x).abs() > 0.65 * size
                })
                || group.iter().any(|e| {
                    !e.bold
                        || e.text.trim_start().starts_with("________")
                        || (e.font_size - size).abs() > 0.05 * size
                        || e.bbox.h > 2.5 * size
                        || e.text.chars().take(121).count() > 120
                })
            {
                continue;
            }
            let above = (first.bbox.y - lead.bbox.bottom()) / size;
            let below = (body.bbox.y - page[next - 1].bbox.bottom()) / size;
            if paired {
                if group
                    .iter()
                    .any(|e| !matches!(e.role, Role::Heading | Role::Paragraph))
                    || body.font_size > 0.95 * size
                    || !(0.5..=2.5).contains(&above)
                    || !(-0.25..=0.8).contains(&((group[1].bbox.y - first.bbox.bottom()) / size))
                    || !(0.5..=2.5).contains(&below)
                {
                    continue;
                }
            } else if !matches!(first.role, Role::Heading | Role::ListItem)
                || lead.role != Role::Paragraph
                || lead.bold
                // Only reinterpret a list marker when a separate label already
                // identifies the record. Ordinary numbered steps stay a list.
                || !lead.text.contains(char::is_alphabetic)
                || !lead.text.trim_end_matches(|c:char| c.is_whitespace() || c.is_ascii_punctuation())
                    .ends_with(|c:char| c.is_ascii_digit())
                || lead.bbox.h > 2.25 * size
                || first.bbox.h > 1.25 * size
                || first.bbox.w > 11.0 * size
                || lead.bbox.w > 14.0 * size
                || body.bbox.h < 1.75 * size
                || !(0.0..=1.0).contains(&above)
                || !(0.0..=1.0).contains(&below)
            {
                continue;
            }
            let sizes = [lead, first, body].map(|e| (e.font_size * 4.0).round() as u32);
            if fonts[i] == u32::MAX || fonts[next - 1] == u32::MAX {
                continue;
            }
            let style = (paired, sizes, fonts[i], fonts[next - 1]);
            if group.iter().all(|e| e.role == Role::Heading) {
                *seen.entry(style).or_insert(0) += 1;
            } else {
                pending.push((i..next, style));
            }
        }
        for (range, style) in pending {
            if seen.get(&style).is_some_and(|&count| count >= 2) {
                for e in &mut page[range] {
                    e.role = Role::Heading;
                }
            }
        }
    }
}

// A value after a capitalized field label, or a connective within a
// lettered item, should not demote it below its printed peers.
fn peer_capitals(elements: &[Element], headings: &[usize], labels: &[Label]) -> Vec<bool> {
    let letter = |e: &Element| match e.text.as_bytes() {
        [initial @ b'A'..=b'Z', b'.', b' ', ..] => Some(*initial),
        _ => None,
    };
    let mut upper: Vec<_> = headings
        .iter()
        .map(|&i| capitals(&elements[i].text))
        .collect();
    for (slot, pair) in headings.windows(2).enumerate() {
        let (a, b) = (&elements[pair[0]], &elements[pair[1]]);
        let size = a.font_size;
        if a.page != b.page
            || size <= 0.0
            || ![a, b].iter().all(|e| {
                e.bold
                    && e.origin == Origin::Native
                    && e.evidence == Evidence::Layout
                    && e.bbox.h <= 1.25 * size
            })
            || (b.font_size - size).abs() > 0.05 * size
            || (b.bbox.x - a.bbox.x).abs() > 0.5 * size
            || b.bbox.y <= a.bbox.bottom()
        {
            continue;
        }
        if let (Some((left, _)), Some((right, _))) =
            (a.text.split_once(':'), b.text.split_once(':'))
            && [left, right]
                .iter()
                .all(|s| capitals(s) && s.split_whitespace().count() >= 2)
        {
            upper[slot..slot + 2].fill(true);
        }
        if labels[slot].counter == Some(Counter::Letter)
            && labels[slot + 1].counter == Some(Counter::Letter)
            && let (Some(x), Some(y)) = (letter(a), letter(b))
            && y == x + 1
            && (capitals(&a.text) || capitals(&b.text))
        {
            upper[slot..slot + 2].fill(true);
        }
    }
    upper
}

pub(super) fn grade(elements: &mut [Element], pages: usize, titled: bool) {
    if pages == 1 {
        section_at_margin(elements);
    }
    title_groups(elements);
    index_letters(elements);
    display_lines(elements);
    numbered_series(elements);
    // A signature or fill-in line can be bold like the nearby headings.
    // Keep both the field and its printed caption in the reading.
    for e in elements.iter_mut() {
        if e.role == Role::Heading
            && e.evidence == Evidence::Layout
            && e.origin == Origin::Native
            && e.text.trim_start().starts_with("________")
        {
            e.role = Role::Paragraph;
            e.level = None;
        }
    }
    let headings: Vec<usize> = (0..elements.len())
        .filter(|&i| elements[i].role == Role::Heading)
        .collect();
    let tops = sizes(elements, &headings);
    let romans = headings.iter().any(|&i| {
        let first = elements[i].text.split_whitespace().next().unwrap_or("");
        let head = first.trim_end_matches(['.', ')', ':']);
        head.len() > 1 && first.len() > head.len() && roman(head)
    });
    let labels: Vec<Label> = headings
        .iter()
        .map(|&i| label(&elements[i].text, romans))
        .collect();
    let mut names: Vec<&str> = Vec::new();
    let mut counters: Vec<Counter> = Vec::new();
    for label in &labels {
        if let Some(word) = label.word.as_deref()
            && !names.contains(&word)
        {
            names.push(word);
        }
        if let Some(counter) = label.counter
            && !counters.contains(&counter)
        {
            counters.push(counter);
        }
    }
    let opening = if titled {
        0
    } else {
        opening_group(elements, &headings, &labels)
    };
    let upper = peer_capitals(elements, &headings, &labels);
    let ranks: Vec<Rank> = headings
        .iter()
        .zip(&labels)
        .enumerate()
        .map(|(slot, (&i, label))| {
            if slot < opening {
                return Rank::Opening;
            }
            let element = &elements[i];
            let size = tops
                .iter()
                .rposition(|top| element.font_size <= *top)
                .unwrap_or(0);
            let name = label
                .word
                .as_deref()
                .and_then(|word| names.iter().position(|name| *name == word));
            let counter = label
                .counter
                .and_then(|counter| counters.iter().position(|known| *known == counter));
            let letters = element.text.chars().filter(|c| c.is_alphabetic()).count();
            // A short caption introducing a numbered group can look like an
            // acronym. Keep its capital-letter rank when the next two headings
            // on this page use the same counter.
            let introduces = label.counter.is_none()
                && element.text.trim_end().ends_with(':')
                && labels
                    .get(slot + 1)
                    .and_then(|l| l.counter)
                    .is_some_and(|c| {
                        labels.get(slot + 2).is_some_and(|l| l.counter == Some(c))
                            && elements[headings[slot + 2]].page == element.page
                    });
            let acronym = letters <= 6 && label.word.is_none() && !introduces;
            Rank::Section(
                size,
                name.unwrap_or(names.len()),
                counter.unwrap_or(0),
                label.depth,
                acronym || !upper[slot],
                !(element.bold || styled_title(element, |s| s.bold)),
                covered(element, |s| s.italic) || styled_title(element, |s| s.italic),
                !(covered(element, |s| s.underline) || styled_title(element, |s| s.underline)),
            )
        })
        .collect();
    let mut styles: BTreeMap<Rank, (usize, BTreeMap<u8, usize>)> = BTreeMap::new();
    for (&i, rank) in headings.iter().zip(&ranks) {
        let (uses, declared) = styles.entry(*rank).or_default();
        *uses += 1;
        if elements[i].evidence == Evidence::Declared {
            *declared.entry(elements[i].level.unwrap_or(1)).or_default() += 1;
        }
    }
    let mut above = u8::from(titled);
    let levels: BTreeMap<Rank, u8> = styles
        .iter()
        .map(|(rank, (uses, declared))| {
            let author = declared.iter().max_by_key(|(_, count)| **count);
            let level = author.map_or(above + 1, |(level, _)| *level).min(6);
            if author.is_some() || *uses > 1 || pages < LONG {
                above = level.min(5);
            }
            (*rank, level)
        })
        .collect();
    for (&i, rank) in headings.iter().zip(ranks) {
        if elements[i].evidence != Evidence::Declared {
            elements[i].level = levels.get(&rank).copied();
        }
    }
    respect_sections(elements, &headings);
}

// A subordinate heading can be set larger than the section it belongs to.
// Use corroborating numbers in the same uninterrupted series. An isolated
// decimal, a year or the start of a sentence is poor evidence of hierarchy.
fn section(text: &str) -> Option<Vec<u16>> {
    let mut words = text.split_whitespace();
    let number = words
        .next()?
        .trim_start_matches('§')
        .trim_end_matches(['.', ')', ':']);
    if !words.any(|word| word.chars().any(char::is_alphabetic)) {
        return None;
    }
    let mut path = Vec::new();
    for part in number.split('.') {
        if !short_number(part) || part.starts_with('0') || path.len() == 6 {
            return None;
        }
        path.push(part.parse().ok()?);
    }
    Some(path)
}

fn following(a: &[u16], b: &[u16]) -> bool {
    matches!((a.split_last(), b.split_last()),
        (Some((x, p)), Some((y, q))) if p == q && *x + 1 == *y)
}

fn respect_sections(elements: &mut [Element], headings: &[usize]) {
    let paths: Vec<_> = headings
        .iter()
        .map(|&i| section(&elements[i].text).unwrap_or_default())
        .collect();
    for (at, prefix) in paths.iter().enumerate() {
        if prefix.is_empty() {
            continue;
        }
        let end = at
            + 1
            + paths[at + 1..]
                .iter()
                .take_while(|p| p.len() > prefix.len() && p.starts_with(prefix))
                .count();
        let children = &paths[at + 1..end];
        if children.is_empty() {
            continue;
        }
        let confirmed = paths.get(end).is_some_and(|next| following(prefix, next))
            || (at > 0 && following(&paths[at - 1], prefix))
            || children
                .windows(2)
                .any(|pair| following(&pair[0], &pair[1]));
        if !confirmed {
            continue;
        }
        let level = elements[headings[at]].level.unwrap_or(1);
        if level >= 6 {
            continue;
        }
        for &i in &headings[at + 1..end] {
            let child = &mut elements[i];
            if child.evidence != Evidence::Declared && child.level.is_some_and(|n| n <= level) {
                child.level = Some(level + 1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heading(text: &str, size: f32) -> Element {
        serde_json::from_value(serde_json::json!({
            "id":text,"page":1,"role":"heading","text":text,"bbox":{"x":0,"y":0,"w":50,"h":size},
            "order":0,"font_size":size,"origin":"native","confidence":1.0
        }))
        .unwrap()
    }

    fn paragraph(text: &str, size: f32, x: f32, y: f32) -> Element {
        let mut line = heading(text, size);
        line.role = Role::Paragraph;
        line.bbox.x = x;
        line.bbox.y = y;
        line
    }

    #[test]
    fn chart_titles_require_values_across_both_plots() {
        let mut page = Vec::new();
        for (name, x) in [("Orders", 40.), ("Returns", 280.)] {
            let mut title = paragraph(name, 14., x, 50.);
            title.bbox.w = 160.;
            page.push(title);
            for (amount, y) in [("90", 80.), ("60", 100.), ("30", 120.), ("18", 140.)] {
                let mut entry = paragraph(amount, 8., x + 20., y);
                entry.bbox.w = 8.;
                page.push(entry);
            }
        }
        let roles = |mut items: Vec<Element>| {
            reconcile(&mut items, &[1; 10], &[]);
            [items[0].role, items[5].role]
        };
        // Aligned amounts in a pair of unruled ledger columns.
        assert_eq!(roles(page.clone()), [Role::Paragraph; 2]);
        // One plot and a detached value outside the second panel.
        page[4].bbox.x += 80.;
        page[9].bbox.x += 180.;
        assert_eq!(roles(page.clone()), [Role::Paragraph; 2]);
        // Both plots now have a value offset from their y-axis ticks.
        page[9].bbox.x -= 100.;
        assert_eq!(roles(page), [Role::Heading; 2]);
    }

    #[test]
    fn parallel_panels_require_matching_faces_and_distinct_bodies() {
        let mut page = [
            heading("Stock", 14.0),
            paragraph("Current inventory", 10.0, 0.0, 20.0),
            paragraph("Orders", 14.0, 220.0, 0.0),
            paragraph("Incoming shipments", 10.0, 220.0, 20.0),
        ];
        reconcile(&mut page, &[1, 2, 3, 2], &[]);
        assert_eq!(page[2].role, Role::Paragraph);
        let mut short = page[..3].to_vec();
        reconcile(&mut short, &[1, 2, 1], &[]);
        assert_eq!(short[2].role, Role::Paragraph);
        reconcile(&mut page, &[1, 2, 1, 2], &[]);
        assert_eq!(page[2].role, Role::Heading);
    }

    #[test]
    fn ruled_column_with_caption_keeps_label_out_of_outline() {
        let mut page = [
            heading("Archive Names", 10.0),
            paragraph(
                "The first record is held in the main branch.",
                10.0,
                0.0,
                30.0,
            ),
            paragraph("Records", 10.0, 0.0, 50.0),
        ];
        page[0].bbox.y = 2.0;
        page[1].bbox.w = 180.0;
        page[2].role = Role::Caption;
        let lines = [0.0, 20.0, 45.0].map(|y| super::super::Rect::new(0.0, y, 190.0, 0.0));
        reconcile(&mut page, &[0; 3], &lines[..2]);
        assert_eq!(page[0].role, Role::Heading);
        reconcile(&mut page, &[0; 3], &lines);
        grade(&mut page, 1, false);
        assert_eq!(page[0].role, Role::Paragraph);
    }

    #[test]
    fn numbered_steps_follow_their_series_in_reading_order() {
        let mut page = [
            paragraph("7 - Dispatch", 12.0, 0.0, 0.0),
            heading("8 - Delivery", 12.0),
            heading("9 - Returns", 12.0),
        ];
        for line in &mut page {
            line.bold = true;
        }
        page.swap(1, 2);
        reconcile(&mut page, &[0; 3], &[]);
        assert_eq!(page[0].role, Role::Paragraph);
        page.swap(1, 2);
        reconcile(&mut page, &[0; 3], &[]);
        assert_eq!(page[0].role, Role::Heading);
    }

    #[test]
    fn observed_list_run_leaves_bookmarks_intact() {
        let mut page = [
            heading("• Shipping", 11.0),
            heading("• Tracking", 11.0),
            heading("• Returns", 11.0),
        ];
        page[1].role = Role::ListItem;
        page[2].evidence = Evidence::Declared;
        reconcile(&mut page, &[0; 3], &[]);
        assert_eq!(page[0].role, Role::ListItem);
        assert_eq!(page[2].role, Role::Heading);
    }

    #[test]
    fn repeated_section_numbers_constrain_type_size_but_preserve_bookmarks() {
        let mut headings = [
            heading("1. Eligibility", 12.0),
            heading("1.1 Coverage", 13.0),
            heading("2. Appeals", 12.0),
            heading("2.1 Procedure", 13.0),
            heading("3. Limits", 12.0),
        ];
        headings[3].evidence = Evidence::Declared;
        headings[3].level = Some(1);
        grade(&mut headings, 1, false);
        assert!(headings[1].level > headings[0].level);
        assert_eq!(headings[0].level, headings[2].level);
        assert_eq!(headings[3].level, Some(1));
        let mut isolated = [heading("2 barrels", 12.0), heading("2.5 gallons", 13.0)];
        grade(&mut isolated, 1, false);
        assert!(isolated[1].level < isolated[0].level);
    }
}
