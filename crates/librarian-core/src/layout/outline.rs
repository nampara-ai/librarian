use super::{Element, Evidence, Origin, Role};
use std::collections::BTreeMap;

const LONG: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Counter {
    Roman,
    Letter,
    Digits,
}

type Rank = (usize, usize, usize, usize, bool, bool, bool, bool);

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
        && number.is_some_and(|n| short_number(n) || roman(n));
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
        if paragraph_intro(before, line, &elements[i + 1..], above, below) {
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
        if headline || display || section || restart {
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

pub(super) fn grade(elements: &mut [Element], pages: usize, titled: bool) {
    if pages == 1 {
        section_at_margin(elements);
    }
    title_groups(elements);
    display_lines(elements);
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
    let ranks: Vec<Rank> = headings
        .iter()
        .zip(&labels)
        .map(|(&i, label)| {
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
            let acronym = letters <= 6 && label.word.is_none();
            (
                size,
                name.unwrap_or(names.len()),
                counter.unwrap_or(0),
                label.depth,
                acronym || !capitals(&element.text),
                !element.bold,
                covered(element, |span| span.italic),
                !covered(element, |span| span.underline),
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
