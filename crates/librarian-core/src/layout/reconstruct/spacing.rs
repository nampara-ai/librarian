//! Recover repeated spaces in visible text over a scanned page. Classification
//! is already complete. Only eligible paragraphs may lend or use evidence.
use super::super::{
    Element, Evidence, Exclusion, Font, Origin, OverlayKind, PageInput, Role, Word,
};
use std::collections::{HashMap, HashSet};

fn plain(w: &Word) -> bool {
    w.origin == Origin::Native
        && w.excluded.is_none()
        && !w.hidden
        && !w.rotated
        && !w.leftward
        && w.quarter_turns == 0
        && !w.hyphen
        && w.marks.is_empty()
        && w.scripts.is_empty()
        && w.superscript_start.is_none()
        && w.contrasting_ink != Some(true)
}

// Keep the vocabulary closed. Dictionary membership alone would turn e.g.
// "a part" into "apart" and "a long" into "along".
fn function_word(s: &str) -> bool {
    const FORMS: &[&str] = &[
        "all", "an", "and", "any", "are", "as", "at", "be", "but", "by", "could", "for", "from",
        "had", "has", "have", "he", "her", "his", "if", "in", "into", "is", "it", "its", "me",
        "my", "no", "not", "of", "on", "or", "our", "she", "so", "that", "the", "their", "there",
        "they", "this", "to", "up", "us", "was", "we", "were", "when", "which", "will", "with",
        "would", "you", "your",
    ];
    FORMS.binary_search(&s).is_ok()
}

struct Token<'a> {
    slot: u32,
    word: &'a Word,
    start: usize,
    end: usize,
    separate: bool,
}

// Establish one exact source walk for the entire paragraph. Composed
// punctuation and line-break hyphens can touch their neighbours. Neither
// side of an existing join gets to lend or borrow further support.
fn align<'a>(
    p: &'a PageInput,
    e: &Element,
    break_words: &HashSet<(u32, u32)>,
) -> Option<Vec<Token<'a>>> {
    let mut words = Vec::new();
    let mut rest = e.text.as_str();
    for (i, &slot) in e.words.iter().enumerate() {
        let w = p.words.get(slot as usize)?;
        if w.text.is_empty() {
            return None;
        }
        let starts = i == 0 || rest.starts_with(char::is_whitespace);
        rest = rest.trim_start();
        let start = e.text.len() - rest.len();
        let mut separate = starts && !break_words.contains(&(p.number, slot));
        if let Some(suffix) = rest.strip_prefix(w.text.as_str()) {
            rest = suffix;
        } else {
            let next = p.words.get(*e.words.get(i + 1)? as usize)?;
            let stem = w.text.strip_suffix(['-', '‐', '\u{ad}'])?;
            if w.line == next.line || stem.is_empty() {
                return None;
            }
            rest = rest.strip_prefix(stem)?;
            if !rest.starts_with(next.text.as_str()) {
                return None;
            }
            separate = false;
        }
        let end = e.text.len() - rest.len();
        separate &= rest.is_empty() || rest.starts_with(char::is_whitespace);
        words.push(Token {
            slot,
            word: w,
            start,
            end,
            separate,
        });
    }
    if !rest.trim().is_empty() {
        return None;
    }
    // In letter-spaced type, a two-letter fragment between single
    // letters can masquerade as both a word and a prose neighbour.
    // Exclude the entire run from voting as well as from repair.
    for start in 0..words.len().saturating_sub(3) {
        let run = &mut words[start..start + 4];
        if run
            .iter()
            .all(|t| t.word.text.len() <= 2 && t.word.text.bytes().all(|c| c.is_ascii_alphabetic()))
            && run.iter().filter(|t| t.word.text.len() == 1).count() >= 2
            && run
                .windows(2)
                .all(|p| p[1].slot == p[0].slot + 1 && near(p[0].word, p[1].word))
        {
            for t in run {
                t.separate = false;
            }
        }
    }
    Some(words)
}

fn plain_text(t: &Token<'_>, fonts: &[Font]) -> bool {
    t.separate
        && plain(t.word)
        && fonts
            .get(t.word.font as usize)
            .is_some_and(|font| !font.mono)
}

fn near(a: &Word, b: &Word) -> bool {
    let em = a.size.max(b.size);
    a.line == b.line && (-0.1 * em..=0.65 * em).contains(&(b.bbox.x - a.bbox.right()))
}

fn in_prose(tokens: &[Token<'_>], i: usize, fonts: &[Font]) -> bool {
    let a = tokens[i].word;
    let b = tokens[i + 1].word;
    let before = i
        .checked_sub(1)
        .map(|n| &tokens[n])
        .filter(|t| near(t.word, a));
    let after = tokens.get(i + 2).filter(|t| near(b, t.word));
    let mut ordinary = false;
    for t in [before, after].into_iter().flatten() {
        let s = &t.word.text;
        if s.chars().nth(1).is_none() || !plain_text(t, fonts) {
            return false;
        }
        let s = s.trim_end_matches([',', '.', ':', ';']);
        ordinary |= (2..=40).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphabetic());
    }
    ordinary
}

struct Candidate<'a> {
    block: usize,
    slot: u32,
    space: usize,
    parts: (&'a str, &'a str),
    line: u32,
    whole: String,
}

// Keep the common case cheap. The full scan has a bounded number of
// words and no hidden text. Only upright words may take part.
pub(super) fn restore(
    page: &PageInput,
    elements: &mut [Element],
    fonts: &[Font],
    break_words: &HashSet<(u32, u32)>,
) {
    if !(512..=50_000).contains(&page.words.len())
        || !page
            .images
            .iter()
            .any(|r| r.w * r.h >= page.width * page.height * 0.8)
        || !page.covered_text.is_empty()
        || !page.links.is_empty()
        || page.overlays.as_ref().is_some_and(|s| {
            !s.complete
                || s.items
                    .iter()
                    .any(|a| a.kind == OverlayKind::Redaction || a.kind.is_field())
        })
        || page.words.iter().any(|w| {
            w.hidden
                || w.origin == Origin::OcrLayer
                || matches!(
                    w.excluded,
                    Some(
                        Exclusion::Invisible
                            | Exclusion::Covered
                            | Exclusion::Filled
                            | Exclusion::OcrConflict(_)
                    )
                )
        })
        || page.rules.iter().any(|r| r.h > r.w)
    {
        return;
    }
    let mut witnesses = Vec::new();
    let mut pairs = Vec::new();
    for (block, e) in elements.iter().enumerate() {
        if e.role != Role::Paragraph
            || e.evidence != Evidence::Layout
            || e.origin != Origin::Native
            || !e.cells.is_empty()
            || !e.spans.is_empty()
            || e.words.len() < 3
        {
            continue;
        }
        let Some(tokens) = align(page, e, break_words) else {
            continue;
        };
        for (i, t) in tokens.iter().enumerate() {
            let a = t.word;
            if !(1..=5).contains(&a.text.len())
                || !plain_text(t, fonts)
                || !a.text.bytes().all(|c| c.is_ascii_alphabetic())
            {
                continue;
            }
            if a.text.len() >= 2 {
                let s = a.text.to_ascii_lowercase();
                if function_word(&s) {
                    witnesses.push((s, a.line, t.slot));
                }
            }
            let Some(u) = tokens.get(i + 1) else {
                continue;
            };
            let b = u.word;
            if t.slot + 1 != u.slot
                || u.start != t.end + 1
                || e.text.as_bytes().get(t.end) != Some(&b' ')
                || a.text.len().min(b.text.len()) != 1
                || a.text.len() + b.text.len() > 5
                || a.line != b.line
                || a.font != b.font
                || !plain_text(u, fonts)
                || !b.text.bytes().all(|c| c.is_ascii_lowercase())
                || !a.text.bytes().skip(1).all(|c| c.is_ascii_lowercase())
            {
                continue;
            }
            let em = a.size.min(b.size);
            let gap = b.bbox.x - a.bbox.right();
            if em <= 0.
                || !(-0.10 * em..=0.38 * em).contains(&gap)
                || (a.baseline - b.baseline).abs() > 0.20 * em
                || (a.size - b.size).abs() > 0.20 * em
                || !in_prose(&tokens, i, fonts)
            {
                continue;
            }
            let s = format!("{}{}", a.text, b.text).to_ascii_lowercase();
            if function_word(&s) {
                pairs.push(Candidate {
                    block,
                    slot: t.slot,
                    space: t.end,
                    parts: (&a.text, &b.text),
                    line: a.line,
                    whole: s,
                });
            }
        }
    }
    if pairs.len() < 8 {
        return;
    }
    // A middle token in two possible readings supports neither.
    let starts: HashSet<_> = pairs.iter().map(|p| p.slot).collect();
    // A possible fragment cannot also prove an intact word. For example,
    // "the" in "the y" is not independent support for joining "th e".
    // Keep both slots out even if the pair is later rejected.
    let mut whole: HashMap<String, HashSet<u32>> = HashMap::new();
    for (word, line, slot) in witnesses {
        if !starts.contains(&slot) && !starts.contains(&slot.wrapping_sub(1)) {
            whole.entry(word).or_default().insert(line);
        }
    }
    pairs.retain(|p| !starts.contains(&p.slot.wrapping_sub(1)) && !starts.contains(&(p.slot + 1)));
    let mut lines: HashMap<_, HashSet<u32>> = HashMap::new();
    for p in &pairs {
        lines.entry(p.parts).or_default().insert(p.line);
    }
    pairs.retain(|p| {
        lines[&p.parts].len() >= 4 && whole.get(&p.whole).is_some_and(|s| s.len() >= 3)
    });
    if pairs.len() < 8 {
        return;
    }
    // The offsets are ascending original UTF-8 byte addresses. Each
    // removal consumes exactly one existing ASCII blank. No span moves.
    for group in pairs.chunk_by(|a, b| a.block == b.block) {
        let mut skip = group.iter().map(|p| p.space).peekable();
        let mut offset = 0;
        elements[group[0].block].text.retain(|ch| {
            let drop = ch == ' ' && skip.next_if_eq(&offset).is_some();
            offset += ch.len_utf8();
            !drop
        });
    }
}
