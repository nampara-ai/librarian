//! Some scripts join a grammatical suffix to a quantity. A script switch
//! can replace the suffix only if the original literal is still printed
//! in the same place. Do not accept conversions between number formats.
use super::{OcrWord, letters, mean, supports};
use unicode_normalization::char::is_combining_mark;

fn indic(c: char) -> bool {
    (0x900..=0xdff).contains(&(c as u32))
        && !c.is_numeric()
        && (c.is_alphabetic() || is_combining_mark(c))
}

pub(super) fn supported(primary: &[OcrWord], words: &[OcrWord], pack: &str) -> bool {
    if mean(primary) >= 0.6 || mean(words) < 0.8 || words.len() < 24 {
        return false;
    }
    let count = letters(words).count();
    count >= 80
        && letters(words)
            .filter(|&c| indic(c) && supports(pack, c))
            .count()
            * 10
            >= count * 9
        && letters(primary).filter(|&c| supports(pack, c)).count() * 10 < letters(primary).count()
}

fn quantity(text: &str) -> Option<(&str, &str)> {
    let at = text
        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '%')
        .unwrap_or(text.len());
    let (literal, suffix) = text.split_at(at);
    let number = literal.strip_suffix('%').unwrap_or(literal);
    if number.bytes().filter(u8::is_ascii_digit).count() < 2 {
        return None;
    }
    let mut parts = number.split('.');
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    (digits(parts.next()?) && parts.next().is_none_or(digits) && parts.next().is_none())
        .then_some((literal, suffix))
}

fn lexical(s: &str, pack: &str) -> bool {
    s.chars().any(|c| indic(c) && !is_combining_mark(c))
        && s.chars()
            .all(|c| (indic(c) && supports(pack, c)) || matches!(c, '\u{200c}' | '\u{200d}'))
}

pub(super) fn same_value(old: &OcrWord, next: &OcrWord, pack: &str) -> bool {
    if !(0.0..0.95).contains(&old.score) || !(0.8..=1.).contains(&next.score) {
        return false;
    }
    let (Some((a, left)), Some((b, right))) = (quantity(&old.text), quantity(&next.text)) else {
        return false;
    };
    let p = old.ink.unwrap_or(old.rect);
    let q = next.ink.unwrap_or(next.rect);
    a == b
        && (p[0] - q[0]).abs() <= 0.35 * q[3]
        && left.chars().all(|c| indic(c) && !supports(pack, c))
        && lexical(right, pack)
}

// The original detector sometimes enclosed two words in a single strip.
// Only allow a split when its left token is the same bare quantity and
// the two specialist words together register to both ends of that strip.
pub(super) fn spans_pair(
    old: &OcrWord,
    next: &OcrWord,
    after: Option<&OcrWord>,
    pack: &str,
) -> bool {
    let Some(after) = after else { return false };
    let [x, y, w, h] = old.ink.unwrap_or(old.rect);
    let [a, b, c, d] = next.ink.unwrap_or(next.rect);
    let [e, f, g, k] = after.ink.unwrap_or(after.rect);
    let overlap = |top: f32, height: f32| {
        let shared = (top + height).min(y + h) - top.max(y);
        shared >= 0.6 * height.max(h) && shared >= 0.8 * height.min(h)
    };
    after.line == next.line
        && after.turn == 0
        && after.score >= 0.8
        && (e + g - x - w).abs() <= 0.35 * d
        && (x - a).abs() <= 0.35 * d
        && (0.0..=d).contains(&(e - a - c))
        && overlap(b, d)
        && overlap(f, k)
        && old.text.is_ascii()
        && same_value(old, next, pack)
        && lexical(&after.text, pack)
}
