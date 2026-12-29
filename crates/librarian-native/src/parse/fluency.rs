//! Whether the words of a font spell any language. A table holds how often one
//! letter follows another, and what the languages of each script stay below.
use librarian_core::layout::{DocumentInput, Origin, Word};
use std::collections::HashSet;
use std::ops::Range;
use std::sync::LazyLock;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

const UNIT: f32 = 22.0;
/// What a pair costs that no language has.
const UNSEEN: f32 = 11.5;
/// So many pairs are needed for a verdict, and more than `PLENTY` tell nothing new.
const ENOUGH: usize = 40;
const PLENTY: usize = 4000;
/// Below this the words are not those of a language. Lists of names come near to it.
const FOREIGN: f32 = -0.4;
const START: u16 = b'^' as u16;
const END: u16 = b'$' as u16;

struct Script {
    first: u16,
    last: u16,
    kind: u16,
}

struct Follow {
    letter: u16,
    cost: u8,
}

struct Tongue {
    scripts: Vec<Script>,
    limits: Vec<f32>,
    firsts: Vec<(u16, Range<usize>)>,
    follows: Vec<Follow>,
}

/// The table can be empty. No words are judged then.
static TONGUE: LazyLock<Option<Tongue>> = LazyLock::new(|| {
    let data: &[u8] = include_bytes!("fluency.bin");
    (!data.is_empty()).then(|| Tongue::read(data).expect("the table is whole"))
});

impl Tongue {
    fn read(mut data: &[u8]) -> Option<Self> {
        let mut number = || {
            let (head, rest) = data.split_first_chunk::<2>()?;
            data = rest;
            Some(u16::from_le_bytes(*head))
        };
        let (scripts, kinds, firsts) = (number()?, number()?, number()?);
        let scripts = (0..scripts)
            .map(|_| {
                Some(Script {
                    first: number()?,
                    last: number()?,
                    kind: number()?,
                })
            })
            .collect::<Option<_>>()?;
        let limits = (0..kinds)
            .map(|_| Some(f32::from(number()?) / (16.0 * UNIT)))
            .collect::<Option<_>>()?;
        let mut from = 0;
        let firsts = (0..firsts)
            .map(|_| {
                let (letter, count) = (number()?, usize::from(number()?));
                from += count;
                Some((letter, from - count..from))
            })
            .collect::<Option<_>>()?;
        let follows: Vec<Follow> = data
            .chunks_exact(3)
            .map(|c| Follow {
                letter: u16::from_le_bytes([c[0], c[1]]),
                cost: c[2],
            })
            .collect();
        (follows.len() == from).then_some(Self {
            scripts,
            limits,
            firsts,
            follows,
        })
    }

    fn script(&self, letter: char) -> Option<u16> {
        let code = u16::try_from(u32::from(letter)).ok()?;
        self.scripts
            .iter()
            .find(|s| (s.first..=s.last).contains(&code))
            .map(|s| s.kind)
    }

    fn cost(&self, before: u16, after: u16) -> f32 {
        let known = || {
            let at = self
                .firsts
                .binary_search_by_key(&before, |(letter, _)| *letter)
                .ok()?;
            let follows = &self.follows[self.firsts[at].1.clone()];
            let at = follows.binary_search_by_key(&after, |f| f.letter).ok()?;
            Some(f32::from(follows[at].cost) / UNIT)
        };
        known().unwrap_or(UNSEEN)
    }
}

fn letter(c: char) -> bool {
    c.is_alphabetic() || is_combining_mark(c)
}

/// The vowel signs of Hebrew and Arabic, which most texts leave out.
fn pointing(c: char) -> bool {
    matches!(u32::from(c), 0x0591..=0x05c7 | 0x0640 | 0x064b..=0x065f | 0x0670)
}

/// Chinese, Japanese and Korean have too many letters for such a table.
fn dense(c: char) -> bool {
    matches!(u32::from(c), 0x3040..=0x30ff | 0x3400..=0x9fff | 0xac00..=0xd7af | 0xf900..=0xfaff | 0x20000..=0x3ffff)
}

/// Latin and Cyrillic letters of the same look. Many texts use one for the other, above
/// all where a keyboard lacks a letter of Chuvash, Ossetian or Ukrainian.
const TWINS: [&str; 2] = ["ăĕçÿæəëïaeopcxyijs", "ӑӗҫӳӕәёїаеорсхуіјѕ"];

/// A word of Latin and Cyrillic letters that can be written in one of the two is.
fn respelled(run: &[char]) -> Vec<char> {
    let own = |c: char, side: usize| match side {
        0 => c < '\u{2b0}',
        _ => ('\u{400}'..='\u{52f}').contains(&c),
    };
    let without = |side: usize| -> Option<Vec<char>> {
        let twin = |c: &char| {
            if !own(*c, side) {
                return Some(*c);
            }
            let at = TWINS[side].chars().position(|t| t == *c)?;
            TWINS[1 - side].chars().nth(at)
        };
        run.iter().map(twin).collect()
    };
    let mixed = [0, 1].iter().all(|side| run.iter().any(|c| own(*c, *side)));
    let one = mixed.then(|| without(0).or_else(|| without(1))).flatten();
    one.unwrap_or_else(|| run.to_vec())
}

#[derive(Default)]
pub struct Fluency {
    seen: HashSet<String>,
    runs: HashSet<Vec<char>>,
    pairs: usize,
    margin: f32,
}

impl Fluency {
    /// Counts the runs of letters of a word that were not seen before.
    pub fn add(&mut self, text: &str) {
        if self.pairs >= PLENTY
            || super::decoding::address(text)
            || !self.seen.insert(text.to_owned())
        {
            return;
        }
        let text: String = text.nfkc().filter(|c| !pointing(*c)).collect();
        // The sigma at the end of a Greek word has a small form of its own.
        let text: Vec<char> = text.to_lowercase().chars().collect();
        for run in text.split(|c| !letter(*c)) {
            let counts = run.len() >= 3 && !run.iter().any(|c| dense(*c));
            if counts {
                let run = respelled(run);
                if self.runs.insert(run.clone()) {
                    self.weigh(&run);
                }
            }
        }
    }

    fn weigh(&mut self, run: &[char]) {
        let Some(tongue) = &*TONGUE else {
            return;
        };
        let code = |c: char| u16::try_from(u32::from(c)).unwrap_or(0);
        let mut before = (START, None);
        for c in run {
            let here = (code(*c), tongue.script(*c));
            let cost = match (before.1, here.1) {
                (Some(a), Some(b)) if a != b => UNSEEN,
                _ => tongue.cost(before.0, here.0),
            };
            if let Some(kind) = here.1 {
                self.pairs += 1;
                self.margin += tongue.limits[usize::from(kind)] - cost;
            }
            before = here;
        }
        if let Some(kind) = before.1 {
            self.pairs += 1;
            self.margin += tongue.limits[usize::from(kind)] - tongue.cost(before.0, END);
        }
    }

    pub fn pairs(&self) -> usize {
        self.pairs
    }

    /// How far the pairs stay below the limit of their script on average.
    pub fn margin(&self) -> Option<f32> {
        (self.pairs >= ENOUGH).then(|| self.margin / self.pairs as f32)
    }
}

/// The margin of a few words. A single short word can lie on either side by chance.
pub fn likely<'a>(words: impl Iterator<Item = &'a str>) -> Option<f32> {
    let mut all = Fluency::default();
    words.for_each(|word| all.add(word));
    (all.pairs > 0).then(|| all.margin / all.pairs as f32)
}

fn typed(word: &Word) -> bool {
    word.excluded.is_none() && !word.hidden && word.origin == Origin::Native
}

pub fn margins(input: &DocumentInput) -> Vec<Option<f32>> {
    let mut fonts: Vec<Fluency> = input.fonts.iter().map(|_| Fluency::default()).collect();
    for word in input.pages.iter().flat_map(|page| &page.words) {
        if typed(word)
            && let Some(font) = fonts.get_mut(word.font as usize)
        {
            font.add(&word.text);
        }
    }
    fonts.iter().map(Fluency::margin).collect()
}

pub fn foreign(margin: Option<f32>) -> bool {
    margin.is_some_and(|margin| margin < FOREIGN)
}

/// Count the words of each page that stand in such a font.
pub fn doubt(input: &mut DocumentInput, foreign: &[bool]) {
    for page in &mut input.pages {
        let doubtful = page.words.iter().filter(|word| {
            typed(word)
                && foreign.get(word.font as usize).copied().unwrap_or(false)
                && word.text.chars().any(char::is_alphabetic)
        });
        page.doubtful = u32::try_from(doubtful.count()).unwrap_or(u32::MAX);
    }
}
