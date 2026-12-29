//! Accents that a file draws as glyphs of their own, over or under a letter.
use librarian_core::layout::Rect;
use std::collections::HashMap;
use unicode_normalization::{
    UnicodeNormalization,
    char::{compose, is_combining_mark},
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    /// The letter with its accent, a mark that no single character has with it, and
    /// where the accent stands.
    Letter(char, &'static str, Rect),
    /// The accent, which its letter has taken over.
    Accent,
}

fn combining(c: char) -> Option<char> {
    Some(match c {
        '`' => '\u{300}',
        '´' => '\u{301}',
        'ˆ' => '\u{302}',
        '˜' => '\u{303}',
        '¯' | 'ˉ' => '\u{304}',
        '˘' => '\u{306}',
        '˙' => '\u{307}',
        '¨' => '\u{308}',
        '˚' => '\u{30a}',
        '˝' => '\u{30b}',
        'ˇ' => '\u{30c}',
        '¸' => '\u{327}',
        '˛' => '\u{328}',
        // A mark that a program drew out of turn follows another letter in the file.
        '\u{300}'..='\u{304}' | '\u{306}'..='\u{308}' => c,
        '\u{30a}'..='\u{30c}' | '\u{327}' | '\u{328}' | '\u{20d7}' => c,
        _ => return None,
    })
}

/// The mark over a letter that has no character together with it. Formulas set one
/// over any letter.
fn loose(accent: char) -> Option<&'static str> {
    const MARKS: [&str; 10] = [
        "\u{300}", "\u{301}", "\u{302}", "\u{303}", "\u{304}", "\u{306}", "\u{307}", "\u{308}",
        "\u{30c}", "\u{20d7}",
    ];
    MARKS.into_iter().find(|mark| mark.starts_with(accent))
}

/// Whether a character is an accent, drawn as a glyph of its own.
pub fn mark(c: char) -> bool {
    combining(c).is_some()
}

fn accented(letter: char, accent: char) -> Option<char> {
    let letter = match letter {
        'ı' => 'i',
        'ȷ' => 'j',
        other => other,
    };
    let mut whole = [letter, accent].into_iter().nfc();
    whole.next().filter(|_| whole.next().is_none())
}

/// Whether an accent stands where one of this letter would.
fn over(letter: Rect, accent: Rect, below: bool) -> bool {
    let near = 0.6 * letter.h;
    let inside = accent.cx() > letter.x && accent.cx() < letter.right();
    // Some fonts keep a currency sign at the code of an accent.
    let flat = accent.h < 0.6 * letter.h;
    inside
        && flat
        && accent.w < 1.5 * letter.w
        && if below {
            accent.y > letter.cy() && accent.y < letter.bottom() + near
        } else {
            accent.bottom() < letter.cy() && accent.bottom() > letter.y - near
        }
}

/// The letters and accents of a page that belong together, by the index of the
/// glyph. A page on which most accents fit no letter uses them for something
/// else, as old fonts for Indic scripts do, and joins none. `formula` tells whether the
/// glyph with an index is in a font for formulas.
pub fn joined(
    glyphs: impl Iterator<Item = (usize, char, Option<Rect>)>,
    formula: impl Fn(usize) -> bool,
) -> HashMap<usize, Part> {
    let mut accents = Vec::new();
    let mut letters = Vec::new();
    for (index, c, bounds) in glyphs {
        let Some(bounds) = bounds else {
            continue;
        };
        if let Some(accent) = combining(c) {
            accents.push((index, accent, bounds, accent == c));
        } else if c.is_alphabetic() {
            letters.push((index, c, bounds));
        }
    }
    let mut parts = HashMap::new();
    let all = accents.len();
    for (at, accent, bounds, mark) in accents {
        let below = matches!(accent, '\u{327}' | '\u{328}');
        let apart = |letter: &Rect| (letter.cy() - bounds.cy()).abs();
        let fits = |(_, _, letter): &&(usize, char, Rect)| over(*letter, bounds, below);
        // A combining mark stays with the letter before it where it stands over that.
        let before = letters[..letters.partition_point(|letter| letter.0 < at)].last();
        let nearest = before.filter(|_| mark).filter(fits).or_else(|| {
            let fitting = letters.iter().filter(fits);
            fitting.min_by(|a, b| apart(&a.2).total_cmp(&apart(&b.2)))
        });
        if let Some((index, letter, _)) = nearest
            && !parts.contains_key(index)
            && let Some((whole, mark)) = accented(*letter, accent)
                .map(|whole| (whole, ""))
                .or_else(|| Some((*letter, loose(accent).filter(|_| formula(*index))?)))
        {
            parts.insert(*index, Part::Letter(whole, mark, bounds));
            parts.insert(at, Part::Accent);
        }
    }
    if parts.len() <= all {
        parts.clear();
    }
    parts
}

/// A word in which a letter and its marks are one character where Unicode has one.
/// Thai and Lao fonts draw the vowel am as a ring and a stroke, with a tone mark
/// before, between or after them.
pub fn composed(text: &str) -> Option<String> {
    if !text.chars().any(is_combining_mark) {
        return None;
    }
    let mut whole: Vec<char> = Vec::new();
    for c in text.chars() {
        let vowel = match c {
            'า' | 'ำ' => Some(('\u{e4d}', 'ำ')),
            'າ' | 'ຳ' => Some(('\u{ecd}', 'ຳ')),
            _ => None,
        };
        let tone = |c: &char| matches!(c, '\u{e48}'..='\u{e4b}' | '\u{ec8}'..='\u{ecb}');
        let marks = whole.iter().rev().take(2);
        let ring = vowel.and_then(|(ring, am)| {
            let back = marks.clone().position(|mark| *mark == ring)?;
            (back == 0 || marks.clone().next().is_some_and(tone)).then_some((back, am))
        });
        if let Some((back, am)) = ring {
            whole.remove(whole.len() - 1 - back);
            whole.push(am);
        } else if let Some(one) = whole.last().and_then(|last| compose(*last, c)) {
            whole.pop();
            whole.push(one);
        } else {
            whole.push(c);
        }
    }
    Some(whole.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::{Part, Rect, composed, joined};

    #[test]
    fn marks_become_part_of_their_letter() {
        for (stored, whole) in [
            ("działalnos\u{301}c\u{301}", "działalność"),
            ("จ\u{e4d}านวน", "จำนวน"),
            ("คล\u{e49}\u{e4d}า", "คล\u{e49}ำ"),
            ("น\u{e4d}\u{e49}า", "น\u{e49}ำ"),
            ("ต\u{e4d}ำแหน\u{e48}ง", "ตำแหน\u{e48}ง"),
        ] {
            assert_eq!(composed(stored).as_deref(), Some(whole));
        }
        assert_eq!(composed("plain é"), None);
    }

    #[test]
    fn an_accent_joins_only_the_letter_under_it() {
        let rect = |x, y, w, h| Some(Rect { x, y, w, h });
        let glyphs = [
            (0, 'a', rect(10.0, 20.0, 4.0, 5.0)),
            (1, 'o', rect(14.5, 20.0, 4.0, 5.0)),
            (2, '¯', rect(11.0, 18.0, 2.0, 0.5)),
            // Beside a letter, as in 20 ˚C, and over one that takes no such accent.
            (3, '˚', rect(30.0, 17.0, 2.0, 2.0)),
            (4, 'C', rect(32.5, 17.0, 5.0, 8.0)),
            (5, 'i', rect(50.0, 20.0, 4.0, 5.0)),
            (6, '¯', rect(51.0, 18.0, 2.0, 0.5)),
            (7, 'q', rect(60.0, 20.0, 4.0, 5.0)),
            (8, '¯', rect(61.0, 18.0, 2.0, 0.5)),
        ];
        let parts = joined(glyphs[..7].iter().copied(), |_| false);
        assert_eq!(parts.len(), 4);
        assert!(matches!(parts[&0], Part::Letter('ā', "", _)));
        assert_eq!(parts[&2], Part::Accent);
        assert!(joined(glyphs.into_iter(), |_| false).is_empty());
        let parts = joined(glyphs.into_iter(), |index| index == 7);
        assert!(matches!(parts[&7], Part::Letter('q', "\u{304}", _)));
        let turned = [
            (0, 'ı', rect(10.0, 20.0, 2.0, 5.0)),
            (1, 'c', rect(13.0, 20.0, 4.0, 5.0)),
            (2, '\u{301}', rect(10.5, 18.0, 1.5, 1.5)),
        ];
        assert!(matches!(
            joined(turned.into_iter(), |_| false)[&0],
            Part::Letter('í', "", _)
        ));
    }
}
