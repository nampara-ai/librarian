//! Sentences with blanks: located ____ miles in a ____ direction from ____. A
//! description quotes the sentence, the page prints it with the blanks filled in.
use super::{shape::Field, sheet::Sheet, text};

/// The fixed words between the blanks of a quoted sentence. The first part stands
/// before the first blank and may be empty.
pub fn parts(quoted: &str) -> Option<Vec<Vec<String>>> {
    let mut out = vec![Vec::new()];
    let mut open = false;
    for word in quoted.split_whitespace() {
        if word.contains("__") {
            if !open {
                out.push(Vec::new());
            }
            open = true;
            continue;
        }
        open = false;
        let own = text::tokens(word);
        out.last_mut().expect("one part").extend(own);
    }
    let words: usize = out.iter().map(Vec::len).sum();
    (out.len() >= 2 && words >= 3).then_some(out)
}

/// The blank that a field asks for: the one with a word of its name beside it. Of
/// several, the number in the name counts.
pub fn blank(field: &Field, parts: &[Vec<String>]) -> Option<usize> {
    let name = text::tokens(&field.name);
    let number = name
        .iter()
        .find_map(|t| t.parse::<usize>().ok())
        .unwrap_or(1);
    let blanks = parts.len() - 1;
    let beside = |b: usize| {
        let mut words = parts[b + 1].iter().take(8);
        words.any(|w| name.iter().any(|n| n == w && !text::light(w)))
    };
    let mut own: Vec<usize> = (0..blanks).filter(|&b| beside(b)).collect();
    if own.is_empty() {
        let before = |b: usize| {
            let mut words = parts[b].iter().rev().take(4);
            words.any(|w| name.iter().any(|n| n == w && !text::light(w)))
        };
        own = (0..blanks).filter(|&b| before(b)).collect();
    }
    match own.len() {
        0 => (blanks == 1).then_some(0),
        n => own.get(number.clamp(1, n) - 1).copied(),
    }
}

/// One printed copy of the sentence: the words in each of its blanks.
pub struct Copy {
    pub start: usize,
    pub blanks: Vec<Vec<usize>>,
}

/// Where a page prints the sentence.
pub fn copies(sheet: &Sheet, parts: &[Vec<String>]) -> Vec<Copy> {
    // The words of the page in reading order, each with its tokens.
    let all: Vec<(usize, Vec<String>)> = sheet
        .lines
        .iter()
        .flat_map(|l| l.clone())
        .flat_map(|s| sheet.segments[s].words.clone())
        .map(|w| (w, text::tokens(&sheet.words[w].text)))
        .collect();
    // Where a run of fixed words ends, when it stands at a word. One of them may
    // be missing or read wrong.
    let fixed = |mut at: usize, part: &[String]| -> Option<usize> {
        let mut missed = 0;
        let mut i = 0;
        while i < part.len() {
            let Some((_, own)) = all.get(at) else {
                missed += part.len() - i;
                break;
            };
            if own.is_empty() {
                at += 1;
                continue;
            }
            let fits = own.iter().zip(&part[i..]).all(|(p, w)| text::nearly(p, w));
            if fits && own.len() <= part.len() - i {
                i += own.len();
                at += 1;
            } else if i == 0 {
                return None;
            } else {
                missed += 1;
                i += 1;
            }
        }
        (missed * 4 <= part.len()).then_some(at)
    };
    let mut out: Vec<Copy> = Vec::new();
    let mut from = 0;
    while from < all.len() {
        // A sentence that begins with a blank begins at the words after it.
        let lead = parts[0].is_empty();
        let head = if lead { &parts[1] } else { &parts[0] };
        let Some(mut at) = fixed(from, head) else {
            from += 1;
            continue;
        };
        let mut blanks = Vec::new();
        let mut rest = &parts[1..];
        if lead {
            // What stands in front of it on the same line, up to a wide gap.
            let own = sheet.words[all[from].0].segment;
            let mut before: Vec<usize> = all[..from]
                .iter()
                .rev()
                .take(4)
                .map(|x| x.0)
                .take_while(|&w| {
                    sheet.words[w].segment == own
                        || sheet.words[w].segment + 1 == own
                            && sheet.segments[sheet.words[w].segment].line
                                == sheet.segments[own].line
                })
                .collect();
            before.reverse();
            if before.len() > 1 {
                before.drain(..before.len() - 1);
            }
            blanks.push(before);
            rest = &parts[2..];
        }
        let mut whole = true;
        for (i, part) in rest.iter().enumerate() {
            let last = i + 1 == rest.len();
            let end = if part.is_empty() && last {
                Some(
                    (at..all.len().min(at + 6))
                        .find(|&e| {
                            sheet.words[all[e].0].segment
                                != sheet.words[all[at.min(all.len() - 1)].0].segment
                        })
                        .unwrap_or(all.len().min(at + 6)),
                )
            } else {
                (at..all.len().min(at + 9)).find(|&e| fixed(e, part).is_some())
            };
            let Some(end) = end else {
                whole = false;
                break;
            };
            let words = all[at..end].iter().map(|x| x.0);
            blanks.push(
                words
                    .filter(|&w| sheet.words[w].text.contains(char::is_alphanumeric))
                    .collect(),
            );
            at = fixed(end, part).unwrap_or(end);
        }
        if whole {
            out.push(Copy {
                start: all[from].0,
                blanks,
            });
            from = at.max(from + 1);
        } else {
            from += 1;
        }
    }
    out
}
