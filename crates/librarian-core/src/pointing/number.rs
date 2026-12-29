//! The numbers a form gives its fields: Box 9b, Item 17, Section III. A key or its
//! description often names them, and the form prints them before the captions.
use super::sheet::{Sheet, Word};
use std::collections::BTreeMap;

/// A number as it is compared: 9B, (9b) and 9b. are one, and so are III and 3.
fn plain(text: &str) -> Option<String> {
    let t = text
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    let rest = &t[digits..];
    ((1..=2).contains(&digits) && rest.len() <= 1 && rest.bytes().all(|b| b.is_ascii_lowercase()))
        .then_some(t)
}

fn roman(text: &str) -> Option<String> {
    let t = text.trim_matches(|c: char| !c.is_alphanumeric());
    if t.is_empty() || t.len() > 5 || !t.bytes().all(|b| matches!(b | 32, b'i' | b'v' | b'x')) {
        return None;
    }
    let value = |b: u8| match b | 32 {
        b'x' => 10,
        b'v' => 5,
        _ => 1,
    };
    let all: Vec<i32> = t.bytes().map(value).collect();
    let mut sum = 0;
    for (i, &v) in all.iter().enumerate() {
        sum += if all.get(i + 1).is_some_and(|n| *n > v) {
            -v
        } else {
            v
        };
    }
    Some(sum.to_string())
}

fn part(text: &str) -> Option<String> {
    let whole = |t: String| t.bytes().all(|b| b.is_ascii_digit()).then_some(t);
    roman(text).or_else(|| plain(text).and_then(whole))
}

const ITEMS: &[&str] = &["line", "box", "item", "question", "block", "l", "q"];
const PARTS: &[&str] = &["section", "sec", "part", "schedule"];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Number {
    pub item: Option<String>,
    pub part: Option<String>,
    /// Said by the key itself and not by its description.
    pub firm: bool,
}

/// The numbers in a key, and the key without them: sec3_l7_tolerance.
pub fn named(name: &str) -> (Number, String) {
    let words: Vec<&str> = name
        .split(['_', ' ', '-', '.'])
        .filter(|w| !w.is_empty())
        .collect();
    let (mut number, mut rest) = (Number::default(), Vec::new());
    let mut i = 0;
    while let Some(word) = words.get(i) {
        let lower = word.to_lowercase();
        let split = lower
            .find(|c: char| c.is_ascii_digit())
            .unwrap_or(lower.len());
        let (noun, tail) = lower.split_at(split);
        let next = words.get(i + 1).copied().unwrap_or("");
        let (tail, taken) = if tail.is_empty() {
            (next, 2)
        } else {
            (tail, 1)
        };
        // Address line 1 is a line of an address and no item of a form.
        let alone = rest.is_empty() || i + taken < words.len();
        if ITEMS.contains(&noun) && number.item.is_none() && alone && plain(tail).is_some() {
            number.item = plain(tail);
            i += taken;
        } else if PARTS.contains(&noun) && number.part.is_none() && alone && part(tail).is_some() {
            number.part = part(tail);
            i += taken;
        } else {
            rest.push(*word);
            i += 1;
        }
    }
    number.firm = number.item.is_some();
    let rest = if rest.is_empty() {
        name.to_owned()
    } else {
        rest.join("_")
    };
    (number, rest)
}

/// The numbers that a description names first: Item 17 (API No.) in Section II.
pub fn told(about: &str) -> Number {
    let mut number = Number::default();
    let words: Vec<&str> = about.split_whitespace().collect();
    let clean = |w: &str| {
        w.trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
    };
    let mut against = false;
    for (i, pair) in words.windows(2).enumerate() {
        let noun = clean(pair[0]);
        against |= matches!(
            noun.as_str(),
            "not" | "unlike" | "confuse" | "confused" | "never"
        );
        if !against {
            let post = i > 0 && matches!(clean(words[i - 1]).as_str(), "po" | "p.o" | "post");
            let item =
                ITEMS[..5].contains(&noun.as_str()) || matches!(noun.as_str(), "column" | "field");
            if item && !post && number.item.is_none() {
                number.item = plain(pair[1]);
            } else if PARTS.contains(&noun.as_str()) && number.part.is_none() {
                number.part = part(pair[1]);
            }
        }
        if pair[0].ends_with(['.', ';']) && pair[0].len() > 3 {
            against = false;
        }
    }
    number
}

/// The item number printed before the caption of a run, by run.
pub fn labels(sheet: &Sheet, items: &[usize]) -> BTreeMap<usize, String> {
    let mut out = BTreeMap::new();
    for &w in items {
        let segment = sheet.words[w].segment;
        let own = &sheet.segments[segment];
        let at = if own.words.len() > 1 {
            Some(segment)
        } else {
            Some(segment + 1).filter(|s| *s < sheet.lines[own.line].end)
        };
        if let (Some(at), Some(number)) = (at, plain(&sheet.words[w].text)) {
            out.insert(at, number);
        }
    }
    // 17.API and 17.Date in one word.
    for (s, segment) in sheet.segments.iter().enumerate() {
        let first = &sheet.words[segment.words.start].text;
        if let Some((number, rest)) = first.split_once(['.', ')'])
            && rest.chars().filter(|c| c.is_alphabetic()).count() >= 2
            && number.starts_with(|c: char| c.is_ascii_digit())
            && let Some(number) = plain(number)
        {
            out.entry(s).or_insert(number);
        }
    }
    out
}

/// Whether a run opens with the title of a part of the form: SECTION IV.
pub fn title(words: &[Word]) -> bool {
    let [noun, number, ..] = words else {
        return false;
    };
    let said = noun.text.to_lowercase();
    said != "sec"
        && PARTS.contains(&said.as_str())
        && noun.text.starts_with(char::is_uppercase)
        && part(&number.text).is_some()
}

/// The part of the form that every run stands in: what the last title above it says.
pub fn parts(sheets: &[Sheet]) -> Vec<Vec<Option<String>>> {
    let mut now: Option<String> = None;
    let mut out = Vec::new();
    for sheet in sheets {
        let mut own = vec![None; sheet.segments.len()];
        for line in &sheet.lines {
            for s in line.clone() {
                let words = &sheet.words[sheet.segments[s].words.clone()];
                if title(words) {
                    now = part(&words[1].text);
                }
                own[s] = now.clone();
            }
        }
        out.push(own);
    }
    out
}
