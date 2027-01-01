//! An undecodable source byte can *check* a digit already seen by OCR.
//! Never replace a digit, extrapolate an alphabet, or infer a sign. Require
//! at least three other strings on separate lines for each byte. One
//! conflicting observation invalidates the byte for the entire page.
use super::{AmountReason, Word};
use crate::records::amounts::amount;
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialOrd, Ord, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Witness {
    pub source_word: u32,
    pub word: u32,
}

/// At least three independent lines on the page agree for each displayed
/// character. The raw OCR and native words stay at their original addresses.
#[derive(Clone, Serialize, JsonSchema)]
pub struct OpticalCheck {
    pub reading: Witness,
    pub reason: AmountReason,
    pub witnesses: Vec<Witness>,
    /// Original OCR spelling, before separating a possible raised prefix.
    pub observed: String,
    /// Printed rows checked for the same grouping convention.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub grouped_rows: Vec<u32>,
    /// OCR spelling, its exact suffix or a verified grouping separator.
    pub numeric_text: String,
    // Only the word addresses survive in a proposal. No proposed number
    // may leak into figure lists, totals or a text-free inspection plan.
    #[serde(skip)]
    pub(in crate::records) anonymous: bool,
}

impl OpticalCheck {
    pub(in crate::records) fn grouped(&self) -> bool {
        matches!(self.reason, AmountReason::GroupSeparator)
            || (matches!(self.reason, AmountReason::DigitMapping) && self.observed.contains(','))
    }
}

type Key = (u32, Option<u32>, u32, u8);
fn key(s: &Word, b: u8) -> Key {
    (s.font, s.ink_font, s.size.to_bits(), b)
}

fn eligible(s: &Word, w: &Word, mapping: bool) -> bool {
    ((if mapping { 1 } else { 2 })..=32).contains(&s.text.len())
        && s.text.bytes().all(|b| b.is_ascii_graphic())
        && s.size.is_finite()
        && s.size > 0.
        && s.marks.is_empty()
        && (1..=32).contains(&w.text.len())
        && w.text
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b',' | b'.' | b'-'))
        && w.scripts.is_empty()
        && w.marks.is_empty()
        && !w.hyphen
        && !s.hyphen
        && (0.0..=1.0).contains(&w.confidence)
}

// An internal contradiction is a reason to stop, even when a crowded
// page or contradictory neighbours make corroboration impossible.
pub(super) fn repeated(s: &str, w: &str) -> bool {
    if s.len() != w.len()
        || !s.bytes().all(|b| b.is_ascii_graphic())
        || !w
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'-' | b'.' | b','))
    {
        return false;
    }
    let mut used = [0; 128];
    for (from, to) in s.bytes().zip(w.bytes()) {
        let slot = &mut used[from as usize];
        if *slot != 0 && *slot != to {
            return true;
        }
        *slot = to;
    }
    false
}

fn independent(w: &Word, other: &Word) -> bool {
    w.text != other.text
        && w.line != other.line
        && (w.bbox.cy() - other.bbox.cy()).abs() >= w.bbox.h.min(other.bbox.h)
}

#[derive(Default)]
struct Vote {
    display: Option<u8>,
    examples: Vec<Witness>,
    conflict: bool,
}
impl Vote {
    fn add(&mut self, words: &[Word], seen: Witness, ch: u8) {
        if self.display.replace(ch).is_some_and(|old| old != ch) {
            self.conflict = true;
        }
        // Keep alternatives when the first three include the target line.
        // Even when full, every observation above still has a veto.
        if self.conflict || self.examples.len() >= 8 {
            return;
        }
        let w = &words[seen.source_word as usize];
        if self
            .examples
            .iter()
            .all(|old| independent(w, &words[old.source_word as usize]))
        {
            self.examples.push(seen)
        }
    }
}

// A period with three following digits is not a supported decimal and
// may be entirely legitimate. Require the same native mark on other lines
// and the descender of a printed comma. Column context is checked later.
struct Shape {
    depth: f32,
    rise: f32,
    width: f32,
    anonymous: bool,
}

fn dropped(w: &Word) -> Option<Shape> {
    let data = w.native_measurements.as_ref()?;
    let mark = data.mark.or(data.anonymous_mark)?;
    let depth = (mark.bottom() - w.baseline) / w.size;
    let rise = (w.baseline - mark.y) / w.size;
    if !(0.04..=0.23).contains(&(mark.w / w.size))
        || !(0.02..=0.24).contains(&rise)
        || mark.h <= mark.w
    {
        return None;
    }
    (0.08..=0.28).contains(&depth).then_some(Shape {
        depth,
        rise,
        width: mark.w / w.size,
        anonymous: data.anonymous_mark.is_some(),
    })
}

fn same_comma(a: &Word, b: &Word) -> bool {
    let (Some(a), Some(b)) = (dropped(a), dropped(b)) else {
        return false;
    };
    a.anonymous == b.anonymous
        && (a.depth - b.depth).abs() <= 0.03
        && (a.rise - b.rise).abs() <= 0.03
        && (a.width - b.width).abs() <= 0.03
}

fn separator(w: &Word) -> Option<usize> {
    let (a, b) = w.text.split_once('.')?;
    ((1..=3).contains(&a.len())
        && !a.starts_with('0')
        && b.len() == 3
        && a.bytes().chain(b.bytes()).all(|v| v.is_ascii_digit()))
    .then_some(a.len())
}

fn printed_group(
    words: &[Word],
    letters: &BTreeMap<Key, Vote>,
    s: &Word,
    w: &Word,
    display: &str,
) -> Option<bool> {
    if !s.measured_runs().is_empty()
        || !(0.60..0.85).contains(&w.confidence)
        || w.text.replacen('.', ",", 1) != display
    {
        return None;
    }
    let at = separator(w)?;
    if at.checked_add(4)? != s.text.len() {
        return None;
    }
    let glyph = *s.text.as_bytes().get(at)?;
    let shape = dropped(s)?;
    let vote = letters.get(&key(s, glyph))?;
    for sample in vote.examples.iter().take(3) {
        let src = &words[sample.source_word as usize];
        let observation = &words[sample.word as usize];
        let other = dropped(src)?;
        if observation.text.contains('.')
            || observation
                .text
                .as_bytes()
                .get(observation.text.len().checked_sub(4)?)
                != Some(&b',')
            || *src.text.as_bytes().get(src.text.len().checked_sub(4)?)? != glyph
            || (other.depth - shape.depth).abs() > 0.03
            || other.anonymous != shape.anonymous
            || (shape.anonymous
                && ((other.width - shape.width).abs() > 0.03
                    || (other.rise - shape.rise).abs() > 0.03))
        {
            return None;
        }
    }
    Some(shape.anonymous)
}

// A loose OCR box or nearby native/OCR fragment could conceal a sign,
// decimal or reference. Do not displace a short or mixed token there.
fn isolated(words: &[Word], pair: Witness, s: &Word, w: &Word) -> bool {
    let b = w.scan_bounds();
    let a = s.bbox;
    if a.intersection_area(&b) < 0.70 * a.area() || b.w > 1.5 * a.w || b.h > 1.5 * a.h {
        return false;
    }
    let ink = a.union(&b);
    !words.iter().enumerate().any(|(i, other)| {
        if i == pair.source_word as usize || i == pair.word as usize {
            return false;
        }
        let r = other.bbox;
        r.bottom() > ink.y
            && r.y < ink.bottom()
            && r.right() >= ink.x - s.size
            && r.x <= ink.right() + s.size
    })
}

fn check(
    words: &[Word],
    letters: &BTreeMap<Key, Vote>,
    s: &Word,
    seen: Witness,
    w: &Word,
    reason: AmountReason,
    dots: &BTreeSet<Key>,
) -> Option<OpticalCheck> {
    let mapping = matches!(reason, AmountReason::DigitMapping);
    let needed = if mapping {
        crate::layout::decoding::digit_support(&s.text, &w.text)?
    } else {
        3
    };
    if !eligible(s, w, mapping)
        || (w.confidence < 0.70 && !matches!(reason, AmountReason::GroupSeparator))
    {
        return None;
    }
    let mut witnesses = BTreeSet::new();
    let mut display = String::new();
    for raw in s.text.bytes() {
        let vote = letters.get(&key(s, raw))?;
        if vote.conflict {
            return None;
        }
        let mut eligible = vote
            .examples
            .iter()
            .copied()
            .filter(|p| !mapping || independent(s, &words[p.source_word as usize]));
        for _ in 0..needed {
            let other = eligible.next()?;
            if mapping && vote.display == Some(b',') {
                let src = &words[other.source_word as usize];
                if dots.contains(&key(s, raw))
                    || src.text.as_bytes().get(src.text.len().checked_sub(4)?) != Some(&raw)
                    || !same_comma(s, src)
                {
                    return None;
                }
            }
            witnesses.insert(other);
        }
        display.push(vote.display? as char);
    }
    let mut anonymous = false;
    let numeric_text = match reason {
        AmountReason::GroupSeparator => {
            anonymous = printed_group(words, letters, s, w, &display)?;
            display
        }
        AmountReason::RaisedPrefix => {
            let [script] = s.measured_runs() else {
                return None;
            };
            if script.start != 0 || script.lowered || !(1..=2).contains(&script.end) {
                return None;
            }
            let (prefix, body) = display.split_at_checked(script.end as usize)?;
            if !prefix.bytes().all(|b| b.is_ascii_digit()) || !(w.text == display || w.text == body)
            {
                return None;
            }
            body.to_owned()
        }
        AmountReason::DigitMapping
            if w.text == display
                && w.confidence >= 0.90
                && s.measured_runs().is_empty()
                && w.digit_source.is_none_or(|n| n == seen.source_word)
                && (needed == 3
                    || ((s.text.len() > 1 || w.confidence >= 0.98)
                        && isolated(words, seen, s, w))) =>
        {
            display
        }
        AmountReason::SignConflict { .. } if w.text == display && s.measured_runs().is_empty() => {
            display
        }
        _ => return None,
    };
    amount(&numeric_text)?;
    Some(OpticalCheck {
        reading: seen,
        reason,
        witnesses: witnesses.into_iter().collect(),
        grouped_rows: Vec::new(),
        observed: w.text.clone(),
        numeric_text,
        anonymous,
    })
}

pub(super) fn verify(words: &[Word], pairs: &[Witness], index: &mut super::Index) {
    let mut letters = BTreeMap::<Key, Vote>::new();
    let mut groups = Vec::new();
    let mut dots = BTreeSet::new();
    // Bounds on both the observation table and the retained proof.
    // Beyond them leave the original disputes untouched.
    if words.len() > 8192 || pairs.len() > 4096 {
        return;
    }
    for &seen in pairs {
        let s = &words[seen.source_word as usize];
        let w = &words[seen.word as usize];
        // A clear dot anywhere in a numeric token contradicts a
        // grouping inference. The veto does not require a valid price.
        if w.confidence >= 0.85 && w.text.contains('.') && s.text.len() <= 64 {
            let aligned = s.text.chars().count() == w.text.chars().count();
            let mut reading = w.text.chars();
            for ch in s.text.chars() {
                let dot = reading.next() == Some('.');
                if ch.is_ascii() && (!aligned || dot) {
                    dots.insert(key(s, ch as u8));
                }
            }
        }
        if !eligible(s, w, false)
            || !s.measured_runs().is_empty()
            || index.disputes.contains_key(&seen.word)
            || w.digit_source.is_some()
            || s.text.len() != w.text.len()
        {
            continue;
        }
        if let Some(i) = separator(w) {
            if (0.60..0.85).contains(&w.confidence) {
                groups.push((seen, key(s, s.text.as_bytes()[i])));
            }
            continue;
        }
        if amount(&w.text).is_none() || w.confidence < 0.90 {
            continue;
        }
        for (a, b) in s.text.bytes().zip(w.text.bytes()) {
            letters.entry(key(s, a)).or_default().add(words, seen, b);
        }
    }
    for (&word, &(source_word, reason)) in &index.disputes {
        if index.checks.len() >= 256 {
            break;
        }
        let s = &words[source_word as usize];
        let w = &words[word as usize];
        if let Some(proof) = check(
            words,
            &letters,
            s,
            Witness { word, source_word },
            w,
            reason,
            &dots,
        ) {
            index.checks.insert(word, proof);
        }
    }
    for (seen, mark) in groups {
        if index.checks.len() >= 256 {
            break;
        }
        let source = &words[seen.source_word as usize];
        let w = &words[seen.word as usize];
        let reason = AmountReason::GroupSeparator;
        if dots.contains(&mark)
            || !letters
                .get(&mark)
                .is_some_and(|v| !v.conflict && v.display == Some(b',') && v.examples.len() >= 3)
        {
            continue;
        }
        // Older receipts lack glyph geometry. Retain the concern without
        // turning the word's overall depth into evidence for a comma.
        index.disputes.insert(seen.word, (seen.source_word, reason));
        if let Some(proof) = check(words, &letters, source, seen, w, reason, &dots) {
            index.checks.insert(seen.word, proof);
        }
    }
}
