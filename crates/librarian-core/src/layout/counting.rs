//! Numbers at the start of printed lines: those that count clauses and items,
//! and those that a sentence puts there because a line was full.
use super::text::list_marker;
use super::{Element, Evidence, Role};
use std::collections::HashSet;

/// The number of a clause, such as 4.2 or 4.2.1.
fn clause(text: &str) -> Option<Vec<u32>> {
    let (head, rest) = text.split_once(char::is_whitespace)?;
    let head = head.trim_end_matches(['.', ')', ':']);
    let part = |part: &str| {
        let digits =
            !part.is_empty() && part.len() <= 3 && part.bytes().all(|b| b.is_ascii_digit());
        digits.then(|| part.parse().ok()).flatten()
    };
    let parts: Option<Vec<u32>> = head.split('.').map(part).collect();
    let worded = rest.chars().find(|c| !c.is_whitespace());
    let worded = worded.is_some_and(|c| c.is_alphabetic() || "\"“„«'‘(".contains(c));
    parts.filter(|parts| (2..=6).contains(&parts.len()) && worded)
}

/// Whether one number is counted directly after the other.
fn follows(one: &[u32], next: &[u32]) -> bool {
    let Some((last, parents)) = next.split_last() else {
        return false;
    };
    if one == parents {
        return *last == 1;
    }
    one.starts_with(parents) && one.get(parents.len()).is_some_and(|n| n + 1 == *last)
}

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Digits,
    Letters(bool),
    Romans(bool),
}

/// The plain form of a digit or a sign of full width; circled digits stay.
fn narrow(c: char) -> char {
    match c {
        '\u{FF01}'..='\u{FF5E}' => char::from_u32(u32::from(c) - 0xFEE0).unwrap_or(c),
        _ => c,
    }
}

/// What a marker of a list can count: a letter may also be a Roman number.
fn item(text: &str) -> Option<(String, Vec<(Style, u32)>)> {
    let marker: String = text[..list_marker(text)?]
        .trim_end()
        .chars()
        .map(narrow)
        .collect();
    let label = marker.trim_matches(['(', ')', '.']);
    let frame = marker.replacen(label, "", 1);
    if let Some(circled) = label.chars().next().filter(|c| ('①'..='⑳').contains(c)) {
        let number = u32::from(circled) - u32::from('①') + 1;
        return Some((String::new(), vec![(Style::Digits, number)]));
    }
    if let Ok(number) = label.parse() {
        return Some((frame, vec![(Style::Digits, number)]));
    }
    if label.is_empty() || !label.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let large = label.starts_with(|c: char| c.is_ascii_uppercase());
    let mut found = Vec::new();
    if let [letter] = label.to_ascii_lowercase().as_bytes() {
        found.push((Style::Letters(large), u32::from(letter - b'a') + 1));
    }
    if let Some((true, value)) = super::reconstruct::numeral(&label.to_ascii_lowercase()) {
        found.extend(u32::try_from(value).map(|value| (Style::Romans(large), value)));
    }
    Some((frame, found))
}

pub(super) struct Counting {
    clauses: Vec<Vec<u32>>,
    items: Vec<(String, Vec<(Style, u32)>)>,
}

impl Counting {
    pub fn of<'a>(lines: impl Iterator<Item = &'a str>) -> Self {
        let (mut clauses, mut items) = (Vec::new(), Vec::new());
        for line in lines {
            clauses.extend(clause(line));
            items.extend(item(line));
        }
        Self { clauses, items }
    }

    /// Whether a line opens a clause: another line has the number before or
    /// after its own.
    pub fn opens_clause(&self, text: &str) -> bool {
        clause(text).is_some_and(|own| {
            let mut others = self.clauses.iter();
            others.any(|other| follows(other, &own) || follows(&own, other))
        })
    }

    /// Whether another line begins with the marker before or after this one.
    pub fn lists(&self, text: &str) -> bool {
        let Some((frame, own)) = item(text) else {
            return true;
        };
        self.items.iter().any(|(other, values)| {
            *other == frame
                && own.iter().any(|(style, value)| {
                    let mut values = values.iter();
                    values.any(|(kind, other)| kind == style && other.abs_diff(*value) == 1)
                })
        })
    }
}

/// The word and the number of a part of a document: "Article 4.", "§ 12",
/// "Capítulo VII".
fn part(first: &str, second: &str) -> Option<(String, u32)> {
    let sign = first.starts_with('§');
    let word = first.trim_end_matches('.');
    let named = word.chars().count() >= 2
        && word.chars().all(char::is_alphabetic)
        && word.starts_with(char::is_uppercase);
    let number = second.trim_end_matches(['.', ':', ')', '-', '–', '—']);
    let value = match number.parse() {
        Ok(value) if number.len() <= 3 => Some(value),
        Ok(_) => None,
        Err(_) if number.chars().all(|c| c.is_ascii_uppercase()) => {
            let roman = super::reconstruct::numeral(&number.to_ascii_lowercase());
            roman.and_then(|(roman, value)| u32::try_from(value).ok().filter(|_| roman))
        }
        Err(_) => None,
    };
    let word = word.trim_matches('§').to_lowercase();
    value.filter(|_| sign || named).map(|value| (word, value))
}

fn opening(text: &str) -> Option<(String, u32)> {
    let mut words = text.split_whitespace();
    let first = words.next()?;
    match first.strip_prefix('§').filter(|number| !number.is_empty()) {
        Some(number) => part("§", number),
        None => part(first, words.next()?),
    }
}

/// A line that only counts a part, and the lines of the same type close below
/// it, are one title: "ARTICLE 14." above "HOURS OF EMPLOYMENT".
pub(super) fn entitle(
    elements: &mut Vec<Element>,
    flows: &mut Vec<(u32, u32)>,
    title_index: &mut Option<usize>,
) {
    let counted: HashSet<(String, u32)> =
        elements.iter().filter_map(|e| opening(&e.text)).collect();
    let bare = |text: &str| {
        let own = opening(text).filter(|_| text.split_whitespace().count() <= 2)?;
        let (word, number) = &own;
        let mut beside = [number.checked_sub(1), number.checked_add(1)].into_iter();
        let beside = beside.any(|n| n.is_some_and(|n| counted.contains(&(word.clone(), n))));
        beside.then_some(own)
    };
    let titled = |e: &Element| matches!(e.role, Role::Heading | Role::Title);
    let plain =
        |e: &Element| (titled(e) || e.role == Role::Paragraph) && e.cells.is_empty() && !e.contents;
    let mut at = 0;
    while at + 1 < elements.len() {
        let head = &elements[at];
        if !plain(head) || bare(&head.text).is_none() {
            at += 1;
            continue;
        }
        let size = head.font_size.max(1.0);
        let words = |e: &Element| e.text.split_whitespace().count();
        let below = |above: &Element, e: &Element| {
            let gap = e.bbox.y - above.bbox.bottom();
            let centred = (e.bbox.cx() - head.bbox.cx()).abs() <= 0.6 * size;
            let flush = (e.bbox.x - head.bbox.x).abs() <= 0.3 * size;
            e.page == head.page
                && plain(e)
                && words(e) <= 25
                && e.bold == head.bold
                && (e.font_size - head.font_size).abs() <= 0.05 * size
                && (-0.5 * size..=0.9 * size).contains(&gap)
                && (centred || flush)
        };
        let end = (at + 1..elements.len())
            .find(|&i| !below(&elements[i - 1], &elements[i]))
            .unwrap_or(elements.len());
        let lines = &elements[at + 1..end];
        let sentence = |e: &Element| e.text.ends_with('.') && words(e) > 8 && !titled(e);
        let one_title = !lines.is_empty()
            && lines.iter().map(words).sum::<usize>() <= 25
            && lines.iter().all(|e| {
                !sentence(e)
                    && opening(&e.text).is_none()
                    && list_marker(&e.text).is_none()
                    && clause(&e.text).is_none()
            })
            && elements[at..end].iter().any(titled)
            && elements[at..end]
                .iter()
                .filter(|e| e.evidence == Evidence::Declared)
                .count()
                <= 1;
        if one_title {
            let level = elements[at..end].iter().find(|e| titled(e));
            let (role, level) = level.map_or((Role::Heading, None), |e| (e.role, e.level));
            for _ in at + 1..end {
                super::hierarchy::absorb(elements, flows, title_index, at);
            }
            elements[at].role = role;
            elements[at].level = level;
        }
        at += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::super::Rect;
    use super::*;

    #[test]
    fn numbers_count_only_beside_their_neighbours() {
        let counting = Counting::of(
            [
                "2.1 The Supplier",
                "2.2 Where a sum of",
                "1.5 million",
                "(8) hours",
                "(a) one",
                "(b) two",
            ]
            .into_iter(),
        );
        assert!(counting.opens_clause("2.2 Where a sum of"));
        assert!(!counting.opens_clause("1.5 million"));
        assert!(counting.lists("(b) two"));
        assert!(!counting.lists("(8) hours"));
        let wide = Counting::of(["１．売上高", "２．従業員数", "①当社"].into_iter());
        assert!(wide.lists("２．従業員数") && !wide.lists("①当社") && item("２．５％").is_none());
        assert!(follows(&[2, 9, 4], &[2, 10]) && follows(&[3], &[3, 1]) && !follows(&[3], &[4, 1]));
    }

    #[test]
    fn a_counted_part_and_the_lines_close_below_it_are_one_title() {
        let line = |y: f32, role: Role, text: &str| {
            let width = 6.0 * text.len() as f32;
            let place = Rect::new(300.0 - width / 2.0, y, width, 9.0);
            let mut e = super::super::reconstruct::element(1, role, place);
            (e.text, e.font_size, e.bold) = (text.into(), 11.0, true);
            e
        };
        let mut elements = vec![
            line(100.0, Role::Heading, "ARTICLE 4."),
            line(113.0, Role::Paragraph, "WAGE SCALES, HOURS OF EMPLOYMENT"),
            line(126.0, Role::Heading, "AND WORKING CONDITIONS"),
            line(160.0, Role::Heading, "ARTICLE 5."),
            line(200.0, Role::Heading, "JUNE 14"),
            line(213.0, Role::Heading, "GENERAL MEETING"),
        ];
        let mut flows = vec![(1, 0); elements.len()];
        entitle(&mut elements, &mut flows, &mut None);
        let texts: Vec<&str> = elements.iter().map(|e| e.text.as_str()).collect();
        let title = "ARTICLE 4. WAGE SCALES, HOURS OF EMPLOYMENT AND WORKING CONDITIONS";
        assert_eq!(texts, [title, "ARTICLE 5.", "JUNE 14", "GENERAL MEETING"]);
        assert_eq!(flows.len(), 4);
    }
}
