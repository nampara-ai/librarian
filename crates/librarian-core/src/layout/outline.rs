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

pub(super) fn covered(element: &Element, set: impl Fn(&super::Span) -> bool) -> bool {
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

pub(super) fn grade(elements: &mut [Element], pages: usize, titled: bool) {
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
    for (i, rank) in headings.into_iter().zip(ranks) {
        if elements[i].evidence != Evidence::Declared {
            elements[i].level = levels.get(&rank).copied();
        }
    }
}
