//! Letters that neither the file nor its font names, but the words around them do.
//! Most are ligatures that a program added to a font without a name.
use std::collections::{BTreeMap, HashSet};

/// Stands for the lost letter in a word.
pub const GAP: char = '\0';
/// What one drawing can be, by the strokes that stand side by side in it.
const LETTERS: [&[&str]; 3] = [
    &["f", "t", "l", "i", "j", "r"],
    &["ff", "fi", "fl", "ti", "tt", "ft", "fj", "h"],
    &["ffi", "ffl", "tti"],
];

/// The letters that make words of the most places, if they are far ahead of others.
pub fn told(
    words: &HashSet<String>,
    strokes: usize,
    known: impl Fn(&str) -> bool,
) -> Option<&'static str> {
    const LONG: usize = 7;
    let choices = LETTERS.get(strokes.checked_sub(1)?)?;
    let score = |letters: &str| {
        let whole = words.iter().map(|word| word.replace(GAP, letters));
        let whole = whole.filter(|word| word.chars().nth(3).is_some() && known(word));
        whole.fold((0, 0), |(count, longest), word| {
            (count + 1, longest.max(word.chars().count()))
        })
    };
    let mut scores: Vec<((usize, usize), &str)> = choices
        .iter()
        .map(|letters| (score(letters), *letters))
        .collect();
    scores.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    let ((count, longest), letters) = scores[0];
    let enough = count > 1 || (count == 1 && longest >= LONG);
    (enough && count * 2 >= words.len() && count >= 4 * scores[1].0.0).then_some(letters)
}

/// The words of a page: whole ones, and by glyph those in which one letter is lost.
#[derive(Default)]
pub struct Words {
    pub whole: HashSet<String>,
    pub open: BTreeMap<(usize, u32), HashSet<String>>,
    word: String,
    lost: Vec<(usize, u32)>,
    spoilt: bool,
}

impl Words {
    pub fn add(&mut self, text: &str) {
        for c in text.chars() {
            match c.is_alphabetic() {
                true => self.word.extend(c.to_lowercase()),
                false => self.end(),
            }
        }
    }

    pub fn lose(&mut self, glyph: Option<(usize, u32)>) {
        self.word.push(GAP);
        self.lost.extend(glyph);
        self.spoilt |= glyph.is_none();
    }

    pub fn end(&mut self) {
        let word = std::mem::take(&mut self.word);
        let mut lost = std::mem::take(&mut self.lost);
        lost.dedup();
        if std::mem::take(&mut self.spoilt) || word.chars().nth(2).is_none() {
            return;
        }
        match lost[..] {
            [] => drop(self.whole.insert(word)),
            [glyph] => drop(self.open.entry(glyph).or_default().insert(word)),
            _ => {}
        }
    }
}

#[test]
fn words_tell_a_ligature_without_a_name() {
    let read = |lost: &[&str], strokes, whole: &[&str]| {
        let lost = lost.iter().map(|word| word.replace('?', "\0")).collect();
        told(&lost, strokes, |word| whole.contains(&word))
    };
    let whole = ["cardiff", "office", "fice", "tall", "fall", "time", "table"];
    assert_eq!(read(&["cardi?"], 2, &whole), Some("ff"));
    assert_eq!(read(&["cardi?"], 3, &whole), None);
    assert_eq!(read(&["?all"], 1, &whole), None);
    assert_eq!(read(&["?able", "?ime", "?he"], 1, &whole), Some("t"));
    assert_eq!(read(&["?uvw", "?xyz", "cardi?"], 2, &whole), None);
}
