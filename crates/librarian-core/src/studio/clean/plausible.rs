//! Hold a choice between two plausible words for a person. A model scores how
//! usual a reading sounds, which is not evidence of what the page prints.
//! Nothing here enters a Question, so bookmarks and saved audits still match.
use super::{Question, SourceKind};
use crate::layout::Origin;
use crate::studio::{
    SourceMap,
    spelling::{bare, familiar, glue_word},
};
use std::collections::HashMap;

#[derive(Default)]
struct Count {
    seen: u32,
    /// Occurrences without an initial capital, which are unlikely to be names.
    small: u32,
}

/// Words printed in the immutable source, for judging a pair of readings.
pub struct Usage {
    counts: HashMap<String, Count>,
    english: bool,
    limited: bool,
}

// Lowercase, without outer marks. A ligature is the same letters set together.
// Combining accents stay, so a decomposed name cannot pass for a plain word.
fn letters(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in bare(s).chars() {
        match c {
            'ﬁ' => out.push_str("fi"),
            'ﬂ' => out.push_str("fl"),
            'ﬀ' => out.push_str("ff"),
            'ﬃ' => out.push_str("ffi"),
            'ﬄ' => out.push_str("ffl"),
            'ﬅ' | 'ﬆ' => out.push_str("st"),
            _ => out.extend(c.to_lowercase()),
        }
    }
    out
}

fn capital(s: &str) -> bool {
    bare(s).starts_with(char::is_uppercase)
}

// The English rules slice bytes. Never pass them anything else.
fn plain(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase())
}

// None when there are too few words to tell.
fn reads_english(words: impl Iterator<Item = (impl AsRef<str>, u32)>) -> Option<bool> {
    let (mut total, mut known, mut glue) = (0u64, 0u64, 0u64);
    for (word, n) in words {
        let (s, n) = (word.as_ref(), u64::from(n));
        if !s.contains(char::is_alphabetic)
            || !s.chars().all(|c| c.is_alphabetic() || !c.is_ascii())
        {
            continue;
        }
        total += n;
        if plain(s) && familiar(s) {
            known += n;
            glue += if glue_word(s) { n } else { 0 };
        }
    }
    (total >= 5).then_some(known * 100 >= total * 65 && glue > 0)
}

// Only permit a single spelling substitution with unchanged punctuation.
// Even identical punctuation in a different position can change a citation.
fn token(s: &str) -> Option<(&str, &str, &str)> {
    let marks = |c: char| "“”‘’«»()[]*,.:;!?…\"'".contains(c);
    let body = s.trim_matches(marks);
    if !plain(body) {
        return None;
    }
    let (start, rest) = s.split_once(body)?;
    Some((start, body, rest))
}

// A merged glyph can also change the length by one. Skip one letter at
// the first difference and require the rest of both readings to match.
fn one_extra_letter(a: &str, b: &str) -> bool {
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    let mut rest = long.chars();
    for (at, c) in short.char_indices() {
        if rest.next() != Some(c) {
            return rest.as_str() == &short[at..];
        }
    }
    rest.count() == 1
}

fn near_identifier(q: &Question) -> bool {
    let left = q.left.split_whitespace().next_back().unwrap_or_default();
    let right = q.right.split_whitespace().next().unwrap_or_default();
    let edge = |c: char| "-‐‑−/#§@_".contains(c);
    left.ends_with(edge)
        || right.starts_with(edge)
        || (left.contains(char::is_numeric) && right.contains(char::is_numeric))
        || q.left.ends_with(char::is_alphanumeric)
        || q.right.starts_with(char::is_alphanumeric)
}

impl Usage {
    pub fn new(map: &SourceMap) -> Self {
        let mut counts = HashMap::<String, Count>::new();
        for (i, w) in map.input.pages.iter().flat_map(|p| &p.words).enumerate() {
            // Stop here on an exceptionally large source. Partial counts could favor
            // either reading, so let the reviewer decide all close cases.
            if i == 500_000 {
                return Self {
                    counts: HashMap::new(),
                    english: false,
                    limited: true,
                };
            }
            if w.excluded.is_some()
                || w.rotated
                || w.hyphen
                || w.origin == Origin::Model
                || w.text.len() > 80
            {
                continue;
            }
            let count = counts.entry(letters(&w.text)).or_default();
            count.seen = count.seen.saturating_add(1);
            count.small = count.small.saturating_add(u32::from(!capital(&w.text)));
        }
        let english = reads_english(counts.iter().map(|(s, n)| (s, n.small))).unwrap_or(false);
        Self {
            counts,
            english,
            limited: false,
        }
    }

    fn count(&self, s: &str) -> u32 {
        self.counts.get(s).map_or(0, |n| n.seen)
    }

    fn plausible(&self, word: &str, rival: &str, terms: bool) -> bool {
        let n = self.count(word);
        familiar(word) || (terms && n >= 2 && self.count(rival) < n.saturating_mul(3))
    }

    /// A model preference can stand only if it selects the sole plausible word
    /// in English prose. Preserve every score for the reviewer.
    pub fn contested(&self, q: &Question, prefers_alternative: bool) -> bool {
        if self.limited || near_identifier(q) {
            return true;
        }
        let (Some((l, a, r)), Some((ll, b, rr))) = (token(&q.current), token(&q.alternative))
        else {
            return true;
        };
        if l != ll || r != rr {
            return true;
        }
        // Neither a second reading nor a dictionary or another occurrence
        // proves the extra letter was printed at this position.
        if one_extra_letter(a, b) {
            return true;
        }
        // Document and English suggestions already account for repeated
        // use of the original spelling. Independent OCR readings do not.
        let optical = q.source == SourceKind::AlternativeOcr;
        let x = self.plausible(a, b, optical);
        let y = self.plausible(b, a, true);
        if x == y || y != prefers_alternative {
            return true;
        }
        // The context window can cut the outermost words.
        let mut right: Vec<_> = q.right.split_whitespace().collect();
        right.pop();
        let near = q
            .left
            .split_whitespace()
            .skip(1)
            .chain(right)
            .filter(|w| !capital(w))
            .map(|w| (letters(w), 1));
        !reads_english(near).unwrap_or(self.english)
    }
}
