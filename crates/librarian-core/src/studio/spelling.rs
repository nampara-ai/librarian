//! Conservative English OCR alternatives. Never rewrite the evidence.
use super::variants::Variant;
use crate::layout::{DocumentInput, Origin, Word};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

type List = HashSet<&'static str>;
static COMMON: LazyLock<List> =
    LazyLock::new(|| include_str!("../../data/6of12.txt").lines().collect());
static WIDE: LazyLock<List> =
    LazyLock::new(|| include_str!("../../data/2of12.txt").lines().collect());

fn listed(s: &str) -> bool {
    COMMON.contains(s) || WIDE.contains(s)
}

// Recognition only. Never propose a spelling invented by stemming.
pub(super) fn recognized(s: &str) -> bool {
    if listed(s) {
        return true;
    }
    for suffix in ["s", "es", "ed", "ing", "er", "est", "ly", "ness"] {
        let Some(base) = s.strip_suffix(suffix).filter(|b| b.len() >= 3) else {
            continue;
        };
        if listed(base) {
            return true;
        }
        if let Some(stem) = base.strip_suffix('i')
            && listed(&format!("{stem}y"))
        {
            return true;
        }
        if matches!(suffix, "ed" | "ing" | "er" | "est") {
            let short = &base[..base.len() - 1];
            if (short.ends_with(&base[base.len() - 1..]) && listed(short))
                || listed(&format!("{base}e"))
            {
                return true;
            }
        }
    }
    false
}

/// A single dictionary word printed across a line boundary. Intact
/// compounds, ambiguous fragments, names and mixed case remain literal.
pub(super) fn split_word(head: &str, tail: &str) -> bool {
    if !(3..=32).contains(&head.len())
        || !(3..=32).contains(&tail.len())
        || !(head
            .bytes()
            .chain(tail.bytes())
            .all(|c| c.is_ascii_lowercase())
            || head
                .bytes()
                .chain(tail.bytes())
                .all(|c| c.is_ascii_uppercase()))
    {
        return false;
    }
    let (a, b) = (head.to_ascii_lowercase(), tail.to_ascii_lowercase());
    !recognized(&a) && !recognized(&b) && recognized(&format!("{a}{b}"))
}

fn scan(w: &Word) -> bool {
    w.hidden || matches!(w.origin, Origin::Ocr | Origin::OcrLayer)
}

fn core<'a>(input: &DocumentInput, w: &'a Word) -> Option<&'a str> {
    if w.text.len() > 80
        || w.excluded.is_some()
        || w.rotated
        || w.hyphen
        || w.origin == Origin::Model
        || (!scan(w) && input.fonts.get(w.font as usize).is_some_and(|f| f.mono))
    {
        return None;
    }
    let s = w
        .text
        .trim_matches(|c: char| "\"'“”‘’«»()[]*,.:;!?…—–".contains(c));
    (!s.is_empty() && s.len() <= 32 && s.bytes().all(|b| b.is_ascii_lowercase())).then_some(s)
}

#[derive(Default)]
struct Count {
    seen: u32,
    confident: u32,
}

type Counts<'a> = HashMap<&'a str, Count>;
type Pairs<'a> = HashMap<(&'a str, &'a str), u32>;

type Triples<'a> = HashMap<(&'a str, &'a str, &'a str), u32>;

pub(super) fn glue_word(s: &str) -> bool {
    matches!(
        s,
        "a" | "an"
            | "the"
            | "of"
            | "and"
            | "to"
            | "in"
            | "that"
            | "is"
            | "was"
            | "with"
            | "for"
            | "as"
            | "by"
            | "this"
            | "from"
            | "it"
            | "on"
            | "are"
            | "be"
            | "not"
            | "which"
            | "they"
            | "have"
            | "or"
            | "but"
            | "at"
            | "if"
            | "only"
            | "so"
            | "can"
            | "will"
            | "may"
            | "we"
            | "you"
            | "he"
            | "she"
            | "its"
            | "their"
            | "our"
            | "when"
            | "then"
            | "than"
            | "do"
            | "has"
            | "had"
            | "were"
            | "would"
            | "could"
    )
}

// Count adjacent phrases, not just the frequencies of their constituents.
// Fail closed on oversized inputs rather than use incomplete evidence.
fn evidence(input: &DocumentInput) -> Option<(Counts<'_>, Pairs<'_>, Triples<'_>)> {
    let mut counts = Counts::new();
    let mut pairs = Pairs::new();
    let mut triples = Triples::new();
    let mut function_words = HashSet::new();
    let (mut total, mut scanned, mut common, mut glue) = (0usize, 0, 0, 0);
    for page in &input.pages {
        let mut previous = None;
        for w in &page.words {
            total += 1;
            if total > 2_000_000 {
                return None;
            }
            let left = previous.take();
            let text = core(input, w);
            if scan(w) && w.excluded.is_none() && w.origin != Origin::Model {
                scanned += 1;
                if let Some(s) = text {
                    common += usize::from(COMMON.contains(s));
                    if matches!(
                        s,
                        "the"
                            | "of"
                            | "and"
                            | "to"
                            | "in"
                            | "that"
                            | "is"
                            | "was"
                            | "with"
                            | "for"
                            | "as"
                            | "by"
                            | "this"
                            | "from"
                            | "it"
                            | "on"
                            | "are"
                            | "be"
                            | "not"
                            | "which"
                            | "they"
                            | "have"
                            | "or"
                            | "but"
                            | "at"
                    ) {
                        function_words.insert(s);
                        glue += 1;
                    }
                }
            }
            let Some(s) = text else { continue };
            let count = counts.entry(s).or_default();
            count.seen += 1;
            if w.confidence >= 0.8 {
                count.confident += 1;
                let mut preceding = None;
                if let Some((line, first, prior)) = left
                    && line == w.line
                    && w.text.starts_with(s)
                {
                    *pairs.entry((first, s)).or_default() += 1;
                    if glue_word(first) && glue_word(s) {
                        if let Some(a) = prior {
                            *triples.entry((a, first, s)).or_default() += 1;
                        }
                        preceding = Some(first);
                    }
                }
                if w.text.ends_with(s) {
                    previous = Some((w.line, s, preceding));
                }
            }
            if counts.len() > 200_000 || pairs.len() > 400_000 {
                return None;
            }
        }
    }
    (scanned >= 40
        && common * 100 >= scanned * 55
        && glue * 10 >= scanned
        && function_words.len() >= 5)
        .then_some((counts, pairs, triples))
}

struct Reading {
    text: String,
    support: u32,
    reason: &'static str,
}

#[derive(Default)]
struct Choice {
    best: Option<Reading>,
    rank: u8,
    tied: bool,
}

impl Choice {
    fn offer(&mut self, text: &str, support: u32, common: bool, reason: &'static str) {
        // Prefer independent confirmation. Small frequency differences do not
        // resolve two otherwise equally plausible readings.
        let rank = 1 + u8::from(common) + 2 * u8::from(support > 0) + 2 * u8::from(support >= 3);
        if rank > self.rank {
            self.rank = rank;
            self.tied = false;
            self.best = Some(Reading {
                text: text.to_owned(),
                support,
                reason,
            });
        } else if rank == self.rank && self.best.as_ref().is_some_and(|b| b.text != text) {
            self.tied = true;
        }
    }
}

const GLYPHS: &[(&str, &str)] = &[
    ("d", "tl"),
    ("u", "ti"),
    ("rn", "m"),
    ("m", "rn"),
    ("cl", "d"),
    ("d", "cl"),
    ("ci", "d"),
    ("d", "ci"),
    ("vv", "w"),
    ("w", "vv"),
    ("li", "h"),
    ("h", "li"),
    ("ri", "n"),
    ("n", "ri"),
    ("l", "i"),
    ("i", "l"),
    ("l", "t"),
    ("t", "l"),
    ("i", "t"),
    ("t", "i"),
    ("c", "e"),
    ("e", "c"),
    ("o", "a"),
    ("a", "o"),
    ("u", "n"),
    ("n", "u"),
    ("f", "t"),
    ("t", "f"),
    ("s", "f"),
    ("f", "s"),
    ("b", "h"),
    ("h", "b"),
];

// Validate the result of a single OCR repair, never generate from a stem.
// Use narrower rules than recognition, especially for plural endings.
fn common_form(s: &str) -> bool {
    if let Some(stem) = s.strip_suffix("ies").or_else(|| s.strip_suffix("ied"))
        && stem.len() >= 3
        && !stem.ends_with(['a', 'e', 'i', 'o', 'u'])
        && COMMON.contains(format!("{stem}y").as_str())
    {
        return true;
    }
    for suffix in ["s", "es", "ed", "ing", "ly"] {
        let Some(base) = s.strip_suffix(suffix).filter(|b| b.len() >= 4) else {
            continue;
        };
        if suffix == "es"
            && !(base.ends_with(['s', 'x', 'z']) || base.ends_with("ch") || base.ends_with("sh"))
        {
            continue;
        }
        if suffix == "s"
            && (base.ends_with(['s', 'x', 'z', 'y'])
                || base.ends_with("ch")
                || base.ends_with("sh"))
        {
            continue;
        }
        if COMMON.contains(base)
            || (matches!(suffix, "ed" | "ing") && COMMON.contains(format!("{base}e").as_str()))
        {
            return true;
        }
    }
    false
}

fn reading(
    s: &str,
    counts: &Counts<'_>,
    pairs: &Pairs<'_>,
    triples: &Triples<'_>,
) -> Option<Reading> {
    if recognized(s) {
        return None;
    }
    let seen = counts.get(s)?.seen;
    let mut choice = Choice::default();
    let mut buffer = String::with_capacity(s.len() + 1);
    let mut replace = |at: usize, width: usize, with: &str, distinctive: bool, reason| {
        buffer.clear();
        buffer.push_str(&s[..at]);
        buffer.push_str(with);
        buffer.push_str(&s[at + width..]);
        let rival = buffer.as_str();
        let internal = at > 0 && at + width < s.len();
        let expansion = width == 1 && with.len() == 2 && internal && rival.len() >= 7;
        let common = COMMON.contains(rival)
            || (distinctive && internal && rival.len() >= 7 && common_form(rival));
        if !common && !WIDE.contains(rival) {
            return;
        }
        let support = counts.get(rival).map_or(0, |n| n.confident);
        // A merged glyph can recur systematically. Keep the terminology
        // guard for weaker substitutions and rare rivals.
        if seen > 1 && support < 3 * seen && !(expansion && common) {
            return;
        }
        if support == 0
            && (!common
                || rival.len() < 5
                || (!distinctive && (s.len() < 7 || at == 0 || at + width == s.len())))
        {
            return;
        }
        choice.offer(rival, support, common, reason);
    };
    for &(from, to) in GLYPHS {
        for (at, _) in s.match_indices(from) {
            let stem_confusion = matches!(from, "l" | "i" | "t")
                && matches!(to, "l" | "i" | "t")
                && at > 0
                && at + 1 < s.len();
            replace(
                at,
                from.len(),
                to,
                from.len() != to.len() || stem_confusion,
                "OCR glyph confusion",
            );
        }
    }
    for at in 1..s.len() {
        let letter = &s[at..at + 1];
        if !s[..at].ends_with(letter) && !s[at + 1..].starts_with(letter) {
            replace(at, 0, letter, true, "missing doubled letter");
        }
    }
    // Independent occurrences only justify a split made entirely of
    // frequent function words. They never increase exact phrase support.
    let frequent = |part: &str| counts.get(part).is_some_and(|n| n.confident >= 2);
    let eligible = |part: &str| glue_word(part) || (part.len() >= 2 && COMMON.contains(part));
    for at in 1..s.len() {
        let (a, rest) = s.split_at(at);
        if !eligible(a) {
            continue;
        }
        if eligible(rest) {
            let support = pairs.get(&(a, rest)).copied().unwrap_or(0);
            if support >= seen
                || (support == 0
                    && seen == 1
                    && glue_word(a)
                    && glue_word(rest)
                    && frequent(a)
                    && frequent(rest))
            {
                choice.offer(&format!("{a} {rest}"), support, true, "missing word space");
            }
        }
        if !glue_word(a) {
            continue;
        }
        for mid in 1..rest.len() {
            let (b, c) = rest.split_at(mid);
            if !glue_word(b) || !glue_word(c) {
                continue;
            }
            let support = triples.get(&(a, b, c)).copied().unwrap_or(0);
            if support >= seen
                || (support == 0 && seen == 1 && frequent(a) && frequent(b) && frequent(c))
            {
                choice.offer(
                    &format!("{a} {b} {c}"),
                    support,
                    true,
                    "missing word spaces",
                );
            }
        }
    }
    if choice.tied { None } else { choice.best }
}

/// Original page and word slots, in input order. Only lowercase OCR tokens
/// inside prose are eligible; retain the exact surrounding punctuation.
pub(super) fn suggest(input: &DocumentInput) -> Vec<Variant> {
    let Some((counts, pairs, triples)) = evidence(input) else {
        return Vec::new();
    };
    let mut cache = HashMap::new();
    let mut out = Vec::new();
    for page in &input.pages {
        for (i, w) in page.words.iter().enumerate() {
            if !scan(w) {
                continue;
            }
            let Some(s) = core(input, w) else { continue };
            if s.len() < 4 || listed(s) {
                continue;
            }
            let neighbor = |other: &Word| {
                other.line == w.line && core(input, other).is_some_and(|t| COMMON.contains(t))
            };
            if !(i > 0 && neighbor(&page.words[i - 1])
                || page.words.get(i + 1).is_some_and(neighbor))
            {
                continue;
            }
            if cache.len() >= 40_000 && !cache.contains_key(s) {
                continue;
            }
            let Some(hit) = cache
                .entry(s)
                .or_insert_with(|| reading(s, &counts, &pairs, &triples))
            else {
                continue;
            };
            out.push(Variant {
                page: page.number,
                word: i as u32,
                candidate: w.text.replacen(s, &hit.text, 1),
                support: hit.support,
                reason: hit.reason,
            });
            if out.len() == 20_000 {
                return out;
            }
        }
    }
    out
}

mod screen;
pub(super) use screen::{
    PLAIN, Recovery, Run, bare, doubts, familiar, index_recovery, plausible_reading, recovery,
};
