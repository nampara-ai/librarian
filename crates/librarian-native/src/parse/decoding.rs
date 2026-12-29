use librarian_core::layout::{DocumentInput, Exclusion, PageInput, Word};
use std::collections::{HashMap, HashSet};

/// A block of 128 characters is known from so many letters on.
const TAUGHT: usize = 20;

#[derive(Default, Clone, Copy)]
struct Tally {
    chars: usize,
    lost: usize,
    words: usize,
    vowelless: usize,
    riddled: usize,
}

pub fn lost(c: char) -> bool {
    c == char::REPLACEMENT_CHARACTER || matches!(c as u32, 0xe000..=0xf8ff | 0xf0000..=0x10fffd)
}

pub fn plain(word: &Word) -> bool {
    word.excluded.is_none() && !word.hidden
}

pub fn address(text: &str) -> bool {
    text.contains("://") || text.contains("www.") || (text.contains('@') && text.contains('.'))
}

fn riddled(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    chars.windows(3).any(|w| {
        w[0].is_ascii_alphabetic()
            && w[2].is_ascii_alphabetic()
            && "@><§?!#$%=+*;|\\^~{}[]\"".contains(w[1])
    })
}

/// The blocks of characters that the installed recognizers can read.
pub struct Alphabets(HashSet<u32>);

fn far(c: char) -> bool {
    matches!(u32::from(c), 0x370..=0x1dff)
}

/// Whether there are letters beyond Latin that need a model of their own.
pub fn distant(input: &DocumentInput) -> bool {
    let words = input.pages.iter().flat_map(|page| &page.words);
    words.flat_map(|word| word.text.chars()).any(far)
}

impl Alphabets {
    pub fn of<'a>(letters: impl Iterator<Item = &'a str>) -> Self {
        let mut taught: HashMap<u32, usize> = HashMap::new();
        for c in letters.flat_map(str::chars).filter(|c| far(*c)) {
            *taught.entry(u32::from(c) >> 7).or_default() += 1;
        }
        taught.retain(|_, count| *count >= TAUGHT);
        Self(taught.into_keys().collect())
    }

    /// Whether more than a quarter of the letters belong to another script.
    pub fn beyond<'a>(&self, words: impl Iterator<Item = &'a Word>) -> bool {
        let (mut all, mut strange) = (0usize, 0usize);
        for c in words.flat_map(|word| word.text.chars()) {
            all += usize::from(c.is_alphabetic());
            strange +=
                usize::from(c.is_alphabetic() && far(c) && !self.0.contains(&(u32::from(c) >> 7)));
        }
        strange * 4 > all
    }
}

impl Tally {
    fn add(&mut self, text: &str) {
        self.chars += text.chars().count();
        self.lost += text.chars().filter(|c| lost(*c)).count();
        let letters = text.chars().filter(char::is_ascii_alphabetic).count();
        let foreign = text.chars().any(|c| c.is_alphabetic() && !c.is_ascii());
        if letters >= 4 && !foreign && !address(text) {
            self.words += 1;
            self.vowelless += usize::from(
                !text.contains(['a', 'e', 'i', 'o', 'u', 'y', 'A', 'E', 'I', 'O', 'U', 'Y']),
            );
            self.riddled += usize::from(riddled(text));
        }
    }

    fn broken(self) -> bool {
        (self.chars >= 8 && self.lost * 7 > self.chars)
            || (self.words >= 15
                && self.riddled * 12 >= self.words
                && self.vowelless * 7 >= self.words)
    }
}

pub fn broken_fonts(input: &DocumentInput) -> Vec<bool> {
    let mut tallies = vec![Tally::default(); input.fonts.len()];
    for word in input.pages.iter().flat_map(|page| &page.words) {
        if let Some(tally) = tallies.get_mut(word.font as usize)
            && plain(word)
        {
            tally.add(&word.text);
        }
    }
    tallies.into_iter().map(Tally::broken).collect()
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

pub fn exclude(page: &mut PageInput, words: &[usize]) {
    for index in words {
        page.words[*index].excluded = Some(Exclusion::Undecodable);
    }
}

pub fn restore(page: &mut PageInput, words: &[usize]) {
    for index in words {
        page.words[*index].excluded = None;
    }
}
