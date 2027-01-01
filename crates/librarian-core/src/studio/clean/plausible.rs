//! Hold a choice between two plausible words for a person. A model scores how
//! usual a reading sounds, which is not evidence of what the page prints.
//! Nothing here enters a Question, so bookmarks and saved audits still match.
use super::{Question, SourceKind};
use crate::layout::{Exclusion, Origin};
use crate::studio::{
    SourceMap,
    spelling::{bare, familiar, glue_word, merged_glyph},
};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
struct Count {
    seen: u32,
    /// Occurrences without an initial capital, which are unlikely to be names.
    small: u32,
    /// Exact lowercase bodies, excluding capitalized and mixed-case names.
    exact: u32,
    /// A weak occurrence can protect a term but cannot outvote one.
    confident: u32,
}

/// Words printed in the immutable source, for judging a pair of readings.
pub struct Usage {
    counts: HashMap<String, Count>,
    /// Distinct positions with eligible, directly anchored OCR disagreements.
    merges: HashMap<String, Merge>,
    /// Include rejected alignments. Losing a comparison must not free its source
    /// word for a weaker dictionary or frequency-based correction.
    conflicts: Vec<(u32, u32)>,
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

struct Merge {
    rival: String,
    slots: HashSet<(u32, u32)>,
}

fn merge_witness<'a>(map: &SourceMap, q: &'a Question) -> Option<(&'a str, &'a str, u32)> {
    let ([slot], [other]) = (q.words.as_slice(), q.other_words.as_slice()) else {
        return None;
    };
    if q.review || q.source != SourceKind::AlternativeOcr {
        return None;
    }
    let (l, a, r) = token(&q.current)?;
    let (ll, b, rr) = token(&q.alternative)?;
    if (l, r) != (ll, rr) || !merged_glyph(a, b) || !familiar(b) {
        return None;
    }
    let page = map.input.pages.get(q.page.checked_sub(1)? as usize)?;
    let word = page.words.get(*slot as usize)?;
    let rival = page.words.get(*other as usize)?;
    if word.text != q.current
        || word.excluded.is_some()
        || word.corroborated
        || !(word.origin == Origin::OcrLayer || (word.hidden && word.origin == Origin::Native))
        || word.rotated
        || word.hyphen
        || word.text.len() > 80
        || rival.origin != Origin::Ocr
        || rival.text != q.alternative
        || rival.rotated
        || rival.hyphen
        || rival.excluded != Some(Exclusion::OcrConflict(*slot))
    {
        return None;
    }
    Some((a, b, *slot))
}

impl Usage {
    pub fn new(map: &SourceMap) -> Self {
        Self::with_questions(map, &[])
    }

    /// Use the complete plan even for a one-page cleanup. Questions provide
    /// evidence of a second reading, never extra occurrences in the document.
    pub fn with_questions(map: &SourceMap, questions: &[Question]) -> Self {
        let mut merges = HashMap::new();
        let mut counts = HashMap::<String, Count>::new();
        let mut conflicts = Vec::new();
        let words = map
            .input
            .pages
            .iter()
            .flat_map(|p| p.words.iter().map(move |w| (p.number, w)));
        for (i, (page, w)) in words.enumerate() {
            // Stop here on an exceptionally large source. Partial counts could favor
            // either reading, so let the reviewer decide all close cases.
            if i == 500_000 {
                return Self {
                    counts: HashMap::new(),
                    merges,
                    conflicts: Vec::new(),
                    english: false,
                    limited: true,
                };
            }
            if let Some(Exclusion::OcrConflict(slot)) = &w.excluded {
                conflicts.push((page, *slot));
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
            if token(&w.text).is_some() {
                count.exact += 1;
                count.confident += u32::from(w.confidence >= 0.8);
            }
            count.small = count.small.saturating_add(u32::from(!capital(&w.text)));
        }
        let english = reads_english(counts.iter().map(|(s, n)| (s, n.small))).unwrap_or(false);
        for q in questions {
            let Some((a, b, slot)) = merge_witness(map, q) else {
                continue;
            };
            if counts.get(a).is_none_or(|n| n.exact < 2) {
                continue;
            }
            let evidence = merges.entry(a.to_owned()).or_insert_with(|| Merge {
                rival: b.to_owned(),
                slots: HashSet::new(),
            });
            if evidence.rival == b {
                evidence.slots.insert((q.page, slot));
            }
        }
        conflicts.sort_unstable();
        conflicts.dedup();
        Self {
            counts,
            merges,
            conflicts,
            english,
            limited: false,
        }
    }

    fn count(&self, s: &str) -> u32 {
        self.counts.get(s).map_or(0, |n| n.exact)
    }

    fn repeated_term(&self, q: &Question, a: &str, b: &str) -> bool {
        let Some(n) = self.counts.get(a) else {
            return false;
        };
        if n.seen < 2 || familiar(a) {
            return false;
        }
        // A more common spelling is not proof against a recurring term.
        // The narrow exception only removes this veto. Normal frequency,
        // familiarity, context and model checks still have to pass.
        let [slot] = q.words.as_slice() else {
            return true;
        };
        q.source != SourceKind::AlternativeOcr
            || n.exact != n.seen
            || !self.merges.get(a).is_some_and(|Merge { rival, slots }| {
                rival == b && slots.len() == n.exact as usize && slots.contains(&(q.page, *slot))
            })
    }

    fn plausible(&self, word: &str, rival: &str, terms: bool) -> bool {
        let n = self.count(word);
        familiar(word)
            || (terms
                && n >= 2
                && self.counts.get(rival).map_or(0, |c| c.confident) < n.saturating_mul(3))
    }

    /// Use the same document-wide decision gate during cleanup and when a
    /// reviewer clears a previous mark. Neither direction can clear this check.
    pub fn both_require_review(&self, q: &Question) -> bool {
        self.contested(q, true) && self.contested(q, false)
    }

    /// A model preference can stand only if it selects the sole plausible word
    /// in English prose. Preserve every score for the reviewer.
    pub fn contested(&self, q: &Question, prefers_alternative: bool) -> bool {
        // A familiar spelling without a confident witness is a useful question,
        // never independent evidence for either model choice.
        if self.limited
            || (q.source == SourceKind::English && q.support == 0)
            || (q.source != SourceKind::AlternativeOcr
                && q.words
                    .iter()
                    .any(|&slot| self.conflicts.binary_search(&(q.page, slot)).is_ok()))
            || near_identifier(q)
        {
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
        if one_extra_letter(a, b)
            || self.repeated_term(q, a, b)
            || (!prefers_alternative
                && !familiar(b)
                && self.counts.get(b).is_some_and(|n| n.seen >= 2))
        {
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
        // Preserve all complete words in short passages. Only a full
        // window ending inside a token can have a partial outer word.
        let mut left = q.left.split_whitespace();
        let mut right = q.right.split_whitespace();
        if q.left.chars().count() >= super::CONTEXT_CHARS
            && !q.left.starts_with(char::is_whitespace)
        {
            left.next();
        }
        if q.right.chars().count() >= super::CONTEXT_CHARS
            && !q.right.ends_with(char::is_whitespace)
        {
            right.next_back();
        }
        let near = left
            .chain(right)
            .filter(|w| !capital(w))
            .map(|w| (letters(w), 1));
        !reads_english(near).unwrap_or(self.english)
    }
}
