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

pub(crate) fn code_fonts(pages: &[&PageInput], fonts: &[Font]) -> Vec<Font> {
    let mut uses = vec![(0usize, 0usize); fonts.len()];
    for word in pages.iter().flat_map(|page| &page.words) {
        if let Some((all, accented)) = uses.get_mut(word.font as usize) {
            let foreign = |c: char| c.is_alphabetic() && !c.is_ascii();
            *all += 1;
            *accented += usize::from(word.text.contains(foreign));
        }
    }
    fonts
        .iter()
        .zip(uses)
        .map(|(font, (all, accented))| Font {
            mono: font.mono && accented * 2 < all,
            ..font.clone()
        })
        .collect()
}
