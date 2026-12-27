//! Ask the scanner to revisit a rare spelling inside a repeated phrase.
//! Only coordinates leave this module. No word from the other occurrences
//! becomes a replacement, a vote, or an additional question.
use super::{Corpus, DocumentInput, MAX_ASSESSED, Run, Shape, Token, guarded, roman};
use crate::layout::Origin;
use std::collections::{HashMap, HashSet};

type Slot = (u32, u32);
// Position of a possible misread and the two unchanged words in order.
type Anchor<'a> = (u8, &'a str);
type Frame<'a> = (usize, Anchor<'a>, Anchor<'a>);

// Lower and Capital are nonempty ASCII words. Fold only the initial
// letter so sentence starts agree, without allocating copies per window.
fn anchor(word: &str) -> Anchor<'_> {
    (word.as_bytes()[0].to_ascii_lowercase(), &word[1..])
}

struct Outlier<'a> {
    slot: Slot,
    run: usize,
    text: &'a str,
    first: Option<(usize, &'a str)>,
    repeated: bool,
}

fn ocr_slip(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let p = a
        .iter()
        .zip(b)
        .take_while(|(x, y)| x.eq_ignore_ascii_case(y))
        .count();
    let max_s = a.len().min(b.len()) - p;
    let s = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take(max_s)
        .take_while(|(x, y)| x.eq_ignore_ascii_case(y))
        .count();
    matches!(
        (a.len() - p - s, b.len() - p - s),
        (1, 0) | (0, 1) | (1, 1) | (2, 1) | (1, 2)
    )
}

/// One fresh OCR observation can disagree with a rare word. Give it no
/// latitude to introduce punctuation, abbreviations, numbers or a second
/// unfamiliar spelling. No text from the repeated phrase enters this check.
pub(in crate::studio) fn plausible_reading(source: &str, reading: &str) -> bool {
    let a = super::bare(source);
    let b = super::bare(reading);
    if !matches!(super::shape(a), Shape::Lower | Shape::Capital)
        || !matches!(super::shape(b), Shape::Lower | Shape::Capital)
        || !ocr_slip(a, b)
    {
        return false;
    }
    let (Some((left, right)), Some((start, end))) = (source.split_once(a), reading.split_once(b))
    else {
        return false;
    };
    if left != start
        || (right != end && !(end.is_empty() && matches!(right, "." | "," | ":" | ";")))
    {
        return false;
    }
    let lower = b.to_ascii_lowercase();
    !roman(&lower) && !guarded(&lower) && super::familiar(&lower)
}

// Require clean word boundaries within one block. In particular, filtering
// out a marker or an excluded slot must not create a new adjacency.
fn visit<'a>(
    input: &DocumentInput,
    runs: &[Run],
    text: &[Vec<Token<'a>>],
    corpus: &Corpus<'_>,
    witnesses: bool,
    mut see: impl FnMut(Frame<'a>, usize, Slot, &'a str),
) {
    for (i, (run, row)) in runs.iter().zip(text).enumerate() {
        let Some(page) = input.pages.get(run.page) else {
            continue;
        };
        for window in row.windows(3) {
            let [a, b, c] = window else {
                continue;
            };
            if !a.open
                || !b.fresh
                || !c.fresh
                || a.slot.checked_add(1) != Some(b.slot)
                || b.slot.checked_add(1) != Some(c.slot)
                || !window.iter().all(|t| {
                    matches!(t.shape, Shape::Lower | Shape::Capital)
                        && !t.wrap
                        && !t.elided
                        && page.words.get(t.slot as usize).is_some_and(|w| {
                            w.excluded.is_none()
                                && w.origin != Origin::Model
                                && !w.rotated
                                && w.quarter_turns == 0
                        })
                })
            {
                continue;
            }
            for (position, (t, left, right)) in
                [(a, b, c), (b, a, c), (c, a, b)].into_iter().enumerate()
            {
                if t.text.len() < 3
                    || (t.known || (t.shape == Shape::Capital && corpus.count(t.text) >= 3))
                        != witnesses
                {
                    continue;
                }
                // OCR may end an unfamiliar word with a stray mark. Permit
                // a single mark inside the suspect line only. Never join two
                // sentences or use the mark as evidence from a witness.
                if !b.open {
                    let mid = &page.words[b.slot as usize];
                    let next = &page.words[c.slot as usize];
                    if witnesses
                        || position != 1
                        || c.shape != Shape::Lower
                        || !matches!(mid.text.strip_prefix(b.text), Some("," | ";" | ":"))
                        || !super::level(mid.bbox, next.bbox)
                    {
                        continue;
                    }
                }
                if !witnesses {
                    let w = &page.words[t.slot as usize];
                    if !(w.origin == Origin::OcrLayer || w.origin == Origin::Native && w.hidden) {
                        continue;
                    }
                }
                see(
                    (position, anchor(left.text), anchor(right.text)),
                    i,
                    (page.number, t.slot),
                    t.text,
                );
            }
        }
    }
}

pub(super) fn suspects(
    input: &DocumentInput,
    runs: &[Run],
    text: &[Vec<Token<'_>>],
    corpus: &Corpus<'_>,
) -> HashSet<Slot> {
    // Store just the rare frames. A common pair can have thousands of
    // different neighbors. Drop frames that have competing outliers.
    // At capacity, still check every occurrence of admitted frames.
    let mut frames: HashMap<Frame<'_>, Option<Outlier<'_>>> = HashMap::new();
    visit(input, runs, text, corpus, false, |frame, run, slot, s| {
        if corpus.count(s) != 1 {
            return;
        }
        if frames.len() >= MAX_ASSESSED && !frames.contains_key(&frame) {
            return;
        }
        let lower = s.to_ascii_lowercase();
        if roman(&lower) || guarded(&lower) {
            return;
        }
        frames
            .entry(frame)
            .and_modify(|v| *v = None)
            .or_insert(Some(Outlier {
                slot,
                run,
                text: s,
                first: None,
                repeated: false,
            }));
    });
    if frames.is_empty() {
        return HashSet::new();
    }
    visit(input, runs, text, corpus, true, |frame, run, _, word| {
        let Some(item) = frames.get_mut(&frame) else {
            return;
        };
        let Some(q) = item.as_mut() else {
            return;
        };
        if run == q.run || !ocr_slip(q.text, word) || guarded(&word.to_ascii_lowercase()) {
            return;
        }
        match q.first {
            None => q.first = Some((run, word)),
            Some((_, prior)) if !prior.eq_ignore_ascii_case(word) => *item = None,
            Some((first, _)) => q.repeated |= run != first,
        }
    });
    frames
        .into_values()
        .flatten()
        .filter(|q| q.repeated)
        .map(|q| q.slot)
        .collect()
}
