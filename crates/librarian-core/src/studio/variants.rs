//! Read-only, document-local spelling evidence for the cleaning adjudicator.
use crate::layout::{DocumentInput, Origin, Word};
use std::collections::HashMap;

#[derive(Debug)]
pub struct Variant {
    pub page: u32,
    pub word: u32,
    pub candidate: String,
    pub support: u32,
    pub reason: &'static str,
}

#[derive(Default)]
struct Count {
    seen: u32,
    reliable: u32,
}

type Lexicon<'a> = HashMap<&'a str, Count>;

fn core<'a>(input: &DocumentInput, w: &'a Word) -> Option<&'a str> {
    if w.text.len() > 80 || w.excluded.is_some() || w.rotated || w.hyphen
        || w.origin == Origin::Model
        // Hidden text can use a placeholder font unrelated to the scanned type.
        || (w.origin == Origin::Native && !w.hidden
            && input.fonts.get(w.font as usize).is_some_and(|f| f.mono))
    {
        return None;
    }
    let s = w
        .text
        .trim_matches(|c: char| "\"'“”‘’«»(),.:;!?…".contains(c));
    (s.len() >= 2
        && s.len() <= 40
        && s.starts_with(char::is_alphabetic)
        && s.ends_with(char::is_alphabetic))
    .then_some(s)
}

fn lower(s: &str) -> bool {
    s.chars().all(|c| c.is_alphabetic() && c.is_lowercase())
}

// Require a lowercase run on the same line, not merely a preceding token.
fn medial(words: &[Word], i: usize) -> bool {
    let (Some(left), Some(right)) = (i.checked_sub(1).map(|j| &words[j]), words.get(i + 1)) else {
        return false;
    };
    let w = &words[i];
    left.line == w.line
        && right.line == w.line
        && !w.text.starts_with(['“', '‘', '"', '('])
        && left.text.len() <= 40
        && !left.text.is_empty()
        && lower(&left.text)
        && right.text.starts_with(char::is_lowercase)
        && !left.rotated
        && !right.rotated
        && left.excluded.is_none()
        && right.excluded.is_none()
}

// Reverse only internal deletions that actually occur. Never build a bucket
// of near neighbors to scan per word. None records an ambiguous reading.
fn omissions<'a>(lex: &Lexicon<'a>) -> HashMap<&'a str, Option<&'a str>> {
    let mut index = HashMap::new();
    let mut short = String::new();
    for (&s, count) in lex {
        let len = s.chars().count();
        if count.reliable < 4 || len < 6 {
            continue;
        }
        for (pos, (i, c)) in s.char_indices().enumerate().skip(1).take(len - 2) {
            let left = &s[..i];
            let right = &s[i + c.len_utf8()..];
            // Relax length and margin only when a matching copy survives.
            if (len < 7 || pos == 1 || pos == len - 2)
                && !left.ends_with(c)
                && !right.starts_with(c)
            {
                continue;
            }
            short.clear();
            short.push_str(left);
            short.push_str(right);
            if let Some((&key, n)) = lex.get_key_value(short.as_str())
                && n.seen == 1
            {
                let hit = index.entry(key).or_insert(Some(s));
                if *hit != Some(s) {
                    *hit = None;
                }
            }
        }
    }
    index
}

fn reading<'a>(
    s: &str,
    words: &[Word],
    i: usize,
    lex: &Lexicon<'a>,
    missing: &HashMap<&str, Option<&'a str>>,
) -> Option<(&'a str, u32, &'static str)> {
    let w = &words[i];
    let scan = w.hidden || matches!(w.origin, Origin::Ocr | Origin::OcrLayer);
    if !scan && !s.contains(['�', 'ﬁ', 'ﬂ', 'ﬀ', 'ﬃ', 'ﬄ', 'ﬅ', 'ﬆ']) {
        return None;
    }
    let seen = lex.get(s)?.seen;
    let mut best = None;
    let mut ambiguous = false;
    let mut offer = |text: &str, reason: &'static str| {
        if let Some((&key, count)) = lex.get_key_value(text)
            && count.reliable >= seen.saturating_mul(3)
            && lower(key)
        {
            if let Some((prior, _, _)) = best {
                ambiguous |= prior != key;
            } else {
                best = Some((key, count.reliable, reason));
            }
        }
    };
    let len = s.chars().count();
    if let Some((at, c)) = s.char_indices().find(|(_, c)| !c.is_lowercase()) {
        let end = at + c.len_utf8();
        if !lower(&s[..at]) || !lower(&s[end..]) {
            return None;
        }
        let mut replace = |with: &str, reason| {
            let mut text = s.to_owned();
            text.replace_range(at..end, with);
            offer(&text, reason);
        };
        match c {
            'I' if at == 0 && len == 2 && medial(words, i) => replace("i", "medial case"),
            _ if c.is_uppercase() && at > 0 && (len >= 4 || medial(words, i)) => {
                replace(&c.to_lowercase().to_string(), "internal case");
                if c == 'I' && len >= 4 {
                    replace("l", "confusable glyph");
                }
            }
            '.' | ',' | '·' | '•' | ':' | ';' if len >= 6 => replace("", "internal punctuation"),
            '0' | '1' | '|' | '�' if len >= 6 => {
                let options = match c {
                    '0' => "o",
                    '�' => "abcdefghijklmnopqrstuvwxyz",
                    _ => "li",
                };
                for letter in options.chars() {
                    replace(&letter.to_string(), "confusable glyph");
                }
            }
            _ => return None,
        }
    } else {
        if len < 4 || !lower(s) || (seen > 1 && s.is_ascii()) {
            return None;
        }
        if scan && let Some(&full) = missing.get(s) {
            offer(full?, "missing letter");
        }
        let mut scratch = String::new();
        for (from, to) in [
            ("ﬁ", "fi"),
            ("ﬂ", "fl"),
            ("ﬀ", "ff"),
            ("ﬃ", "ffi"),
            ("ﬄ", "ffl"),
            ("ﬅ", "st"),
            ("ﬆ", "st"),
            ("rn", "m"),
            ("m", "rn"),
            ("cl", "d"),
            ("d", "cl"),
            ("ci", "d"),
            ("d", "ci"),
            ("vv", "w"),
            ("w", "vv"),
            ("l", "i"),
            ("i", "l"),
            ("c", "e"),
            ("e", "c"),
        ] {
            if from.is_ascii() && (!scan || len < 5 || seen > 1) {
                continue;
            }
            for (at, _) in s.match_indices(from) {
                let end = at + from.len();
                if from.len() == 1 && to.len() == 1 && (len < 6 || at == 0 || end == s.len()) {
                    continue;
                }
                scratch.clear();
                scratch.push_str(&s[..at]);
                scratch.push_str(to);
                scratch.push_str(&s[end..]);
                offer(&scratch, "confusable glyph");
            }
        }
    }
    if ambiguous { None } else { best }
}

/// Addresses refer to the original one-based page and zero-based word slot.
/// Support counts exact, confident lowercase cores, not generated spellings.
pub fn suggest(input: &DocumentInput) -> Vec<Variant> {
    let mut lex = Lexicon::new();
    for w in input.pages.iter().flat_map(|p| &p.words) {
        let Some(s) = core(input, w) else { continue };
        let count = lex.entry(s).or_default();
        count.seen = count.seen.saturating_add(1);
        if w.confidence >= 0.8 && lower(s) && s.chars().any(|c| !"ilvxcdm".contains(c)) {
            count.reliable = count.reliable.saturating_add(1);
        }
        // Never use a partial dictionary: later evidence could invalidate a match.
        if lex.len() > 250_000 {
            return Vec::new();
        }
    }
    let missing = omissions(&lex);
    let mut out = Vec::new();
    for page in &input.pages {
        for (i, w) in page.words.iter().enumerate() {
            let Some(s) = core(input, w) else { continue };
            let Some((text, support, reason)) = reading(s, &page.words, i, &lex, &missing) else {
                continue;
            };
            out.push(Variant {
                page: page.number,
                word: i as u32,
                candidate: w.text.replacen(s, text, 1),
                support,
                reason,
            });
        }
    }
    out
}
