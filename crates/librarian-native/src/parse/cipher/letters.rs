//! What follows what in the languages of the world: the cost in bits of a
//! character after another, from tables of letter pairs for each language.
use std::{collections::HashMap, io::Read, sync::LazyLock};

pub struct Language {
    letters: HashMap<char, usize>,
    costs: Vec<u8>,
}

pub static LANGUAGES: LazyLock<Vec<Language>> = LazyLock::new(|| {
    let mut raw = Vec::new();
    flate2::read::ZlibDecoder::new(&include_bytes!("letters.bin")[..])
        .read_to_end(&mut raw)
        .unwrap();
    let short = |at: usize| usize::from(u16::from_le_bytes([raw[at], raw[at + 1]]));
    let mut at = 2;
    let mut languages = Vec::new();
    for _ in 0..short(0) {
        let (count, length) = (short(at + 2), short(at + 4));
        at += 6;
        let alphabet = std::str::from_utf8(&raw[at..at + length]).unwrap();
        // The first letter of a table stands for the edge of a word.
        let letters = [' '].into_iter().chain(alphabet.chars());
        let letters = letters.enumerate().map(|(i, c)| (c, i)).collect();
        at += length;
        let costs = raw[at..at + count * count].to_vec();
        at += count * count;
        languages.push(Language { letters, costs });
    }
    languages
});

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Edge,
    Digit,
    Upper,
    Lower,
    Sign,
}

fn kind(c: char) -> Kind {
    match c {
        ' ' => Kind::Edge,
        _ if c.is_numeric() => Kind::Digit,
        _ if c.is_uppercase() => Kind::Upper,
        _ if c.is_alphabetic() => Kind::Lower,
        _ => Kind::Sign,
    }
}

const STRANGE: f32 = 13.0;
const OPENING: &str = "([{“‘«$€£¥#+-–−";
const CLOSING: &str = ")]}”’»%.,;:!?";

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

impl Language {
    fn letter(&self, a: char, b: char) -> f32 {
        let place = |c: char| self.letters.get(&lower(c));
        match (place(a), place(b)) {
            (Some(a), Some(b)) => f32::from(self.costs[a * self.letters.len() + b]) / 12.0,
            _ => STRANGE,
        }
    }

    /// The cost of `b` after `a`. A blank is the edge of a word.
    pub fn cost(&self, a: char, b: char) -> f32 {
        use Kind::*;
        match (kind(a), kind(b)) {
            (Edge, Edge) => 0.0,
            (Edge, Upper) => self.letter(a, b) + 1.0,
            (Lower, Upper) => self.letter(a, b) + 7.0,
            (Upper, Upper | Lower) => self.letter(a, b) + 1.0,
            (Edge | Lower, Lower) | (Upper | Lower, Edge) => self.letter(a, b),
            (Edge, Digit) | (Digit, Edge) => 4.0,
            (Edge, _) if OPENING.contains(b) => 5.0,
            (Edge, _) if CLOSING.contains(b) => 9.0,
            (Edge, _) => 7.0,
            (_, Edge) if CLOSING.contains(a) => 3.0,
            (_, Edge) => 6.0,
            (Digit, Digit) => 4.3,
            (Upper, Digit) => 9.3,
            (Lower, Digit) => 10.3,
            (Sign, Digit) => 4.3,
            (before, Sign) => {
                let change = match before {
                    Digit => 2.0,
                    Upper => 4.0,
                    _ => 3.0,
                };
                change
                    + match b {
                        '.' | ',' if before == Digit => 1.0,
                        '.' | ',' => 3.0,
                        _ if CLOSING.contains(b) || "-/'’".contains(b) => 3.0,
                        _ => 7.0,
                    }
            }
            (before, _) => {
                let change = match (before, kind(b)) {
                    (Digit, _) => 6.0,
                    (_, Lower) => 4.0,
                    _ => 3.0,
                };
                change + self.letter(' ', b)
            }
        }
    }
}
