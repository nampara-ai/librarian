pub(super) use librarian_core::layout::decoding::{address, broken_fonts, lost};
use librarian_core::layout::{Exclusion, PageInput, Word};

fn plain(word: &Word) -> bool {
    word.excluded.is_none() && !word.hidden
}

fn within(words: &[Word], at: usize) -> bool {
    let word = &words[at];
    let beside = |other: Option<&Word>| {
        other.is_some_and(|other| {
            let gap = (word.bbox.x - other.bbox.right()).max(other.bbox.x - word.bbox.right());
            other.line == word.line
                && plain(other)
                && gap <= word.size
                && other.text.chars().any(char::is_alphanumeric)
        })
    };
    beside(at.checked_sub(1).and_then(|at| words.get(at))) && beside(words.get(at + 1))
}

pub fn unreadable(page: &PageInput, broken: &[bool]) -> Vec<usize> {
    let mut chars = 0;
    let mut bad = 0;
    let mut certain = 0;
    let mut signs = 0;
    let mut found = Vec::new();
    for (index, word) in page.words.iter().enumerate().filter(|(_, w)| plain(w)) {
        let size = word.text.chars().count();
        chars += size;
        let font = broken.get(word.font as usize).copied().unwrap_or(false);
        let partly = word.text.chars().any(lost) && word.text.chars().any(char::is_alphanumeric);
        if font || partly {
            bad += size;
            if font {
                certain += word.text.chars().filter(|c| c.is_alphanumeric()).count();
                let gone = word.text.chars().all(|c| c == char::REPLACEMENT_CHARACTER);
                signs += usize::from(gone && within(&page.words, index));
            }
            found.push(index);
        }
    }
    if certain >= 12 || signs >= 3 || (bad >= 12 && bad * 50 > chars) {
        found
    } else {
        Vec::new()
    }
}

/// Keep legible amounts, signs and already reconstructed glyph evidence
/// in the original layer. The raster reader suppresses their overlaps.
pub(crate) fn protected(word: &Word) -> bool {
    if word.has_glyph_readings() || word.reread || word.corroborated {
        return true;
    }
    let text = word.text.trim();
    if text.is_empty() {
        return false;
    }
    const SIGNS: &str = "+-−–—()$¢€£¥₹%‰";
    if text.chars().all(|c| SIGNS.contains(c)) {
        return true;
    }
    // An attached unit, currency code, reference or asterisk cannot
    // authorize replacing digits. A broken alphabet can itself decode as
    // digits and operators. Keep mixed strings with an explicit loss only
    // when the remaining characters look like a printed number.
    let numeric = |c: char| {
        c.is_numeric() || c.is_whitespace() || SIGNS.contains(c) || ",.:/'’*†‡[]".contains(c)
    };
    let mut has_digit = false;
    let mut has_lost = false;
    let mut has_letters = false;
    for c in text.chars() {
        if lost(c) {
            has_lost = true;
        } else if c.is_alphabetic() {
            has_letters = true;
        } else if !numeric(c) {
            return false;
        }
        has_digit |= c.is_numeric();
    }
    if has_lost {
        return has_digit
            && !has_letters
            && text.chars().all(|c| {
                lost(c)
                    || c.is_numeric()
                    || c.is_whitespace()
                    || SIGNS.contains(c)
                    || ",.'’*†‡".contains(c)
            });
    }
    has_digit && (!has_letters || text.bytes().any(|b| b.is_ascii_digit()))
}

/// An optional Studio read must not displace a normal page for an isolated
/// symbol or a suspicious phrase. Require a failed native font covering
/// most of this page and no hidden or previously read layer in competition.
pub(crate) fn studio_candidates(page: &PageInput, broken: &[bool]) -> Vec<usize> {
    if !(8..=20_000).contains(&page.words.len()) || crate::studio::sensitive(page) {
        return Vec::new();
    }
    let mut visible = 0;
    let mut failed = 0;
    let local = librarian_core::layout::decoding::local_failures(page);
    let damaged = |w: &Word| {
        broken.get(w.font as usize) == Some(&true) && local.contains(&w.font) && !protected(w)
    };
    for word in page.words.iter().filter(|w| w.excluded.is_none()) {
        if word.hidden || word.origin != librarian_core::layout::Origin::Native {
            return Vec::new();
        }
        visible += 1;
        failed += usize::from(damaged(word));
    }
    if failed < 8 || failed * 3 < visible * 2 {
        return Vec::new();
    }
    unreadable(page, broken)
        .into_iter()
        .filter(|&i| damaged(&page.words[i]))
        .collect()
}

pub fn exclude(page: &mut PageInput, words: &[usize]) {
    for index in words {
        page.words[*index].excluded = Some(Exclusion::Undecodable);
    }
}
