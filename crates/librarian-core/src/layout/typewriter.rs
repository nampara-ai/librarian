use super::{Font, PageInput};

#[derive(Default, Clone, Copy)]
struct Count {
    words: usize,
    chars: usize,
    mono_words: usize,
    mono_chars: usize,
    coded: usize,
}

impl Count {
    fn of(page: &PageInput, fonts: &[Font]) -> Self {
        let mut count = Self::default();
        for word in &page.words {
            if word.excluded.is_some() || word.ocr_typography() {
                continue;
            }
            let chars = word.text.chars().count();
            count.words += 1;
            count.chars += chars;
            if fonts.get(word.font as usize).is_some_and(|f| f.mono) {
                count.mono_words += 1;
                count.mono_chars += chars;
                count.coded += usize::from(coded(&word.text));
            }
        }
        count
    }

    fn plus(self, other: Self) -> Self {
        Self {
            words: self.words + other.words,
            chars: self.chars + other.chars,
            mono_words: self.mono_words + other.mono_words,
            mono_chars: self.mono_chars + other.mono_chars,
            coded: self.coded + other.coded,
        }
    }

    fn prose(self) -> bool {
        self.words >= 30
            && self.mono_chars * 10 >= self.chars * 6
            && self.coded * 25 <= self.mono_words
    }
}

fn coded(text: &str) -> bool {
    text.contains(['{', '}', '=', '<', '>', '\\', '|', '~', '^', '`'])
        || ["()", "::", "->", "//", "--"]
            .iter()
            .any(|s| text.starts_with(s) || text.ends_with(s))
        || text.trim_matches('_').contains('_')
        || (text.starts_with('#') && text[1..].starts_with(char::is_alphabetic))
        || (text.ends_with(';') && text.contains(['(', ')', '"', '\'']))
}

pub(crate) fn pages(pages: &[&PageInput], fonts: &[Font]) -> Vec<bool> {
    let counts: Vec<Count> = pages.iter().map(|page| Count::of(page, fonts)).collect();
    let whole = counts
        .iter()
        .copied()
        .fold(Count::default(), Count::plus)
        .prose();
    counts.iter().map(|count| whole || count.prose()).collect()
}

/// The fonts, with a fixed-width one called so only where it may set code. One
/// with accents in half of its words, or with accents and nowhere a sign of
/// code, sets a language.
pub(crate) fn code_fonts(pages: &[&PageInput], fonts: &[Font]) -> Vec<Font> {
    let mut uses = vec![(0usize, 0usize, 0usize); fonts.len()];
    for word in pages.iter().flat_map(|page| &page.words) {
        if let Some((all, accented, signs)) = uses.get_mut(word.font as usize) {
            let foreign = |c: char| c.is_alphabetic() && !c.is_ascii();
            *all += 1;
            *accented += usize::from(word.text.contains(foreign));
            *signs += usize::from(coded(&word.text));
        }
    }
    fonts
        .iter()
        .zip(uses)
        .map(|(font, (all, accented, signs))| Font {
            mono: font.mono && accented * 2 < all && (accented == 0 || signs > 0),
            ..font.clone()
        })
        .collect()
}

#[test]
fn a_fixed_width_title_with_accents_is_no_code() {
    let mono = |text: &str| {
        let words = text.split(' ').map(|word| super::Word {
            text: word.into(),
            ..Default::default()
        });
        let page = PageInput {
            words: words.collect(),
            ..Default::default()
        };
        let font = Font {
            mono: true,
            ..Default::default()
        };
        code_fonts(&[&page], &[font])[0].mono
    };
    assert!(!mono("Depuis 2015 nous aidons la transition énergétique"));
    assert!(mono("let name = \"énergie\"; // printed on the first line"));
    assert!(mono("copy running-config startup-config"));
}
