//! How written languages continue: the cost in bits of a letter after the five
//! before it, learned from text in many languages. A recognizer that hesitates
//! between two readings of a line is settled by them.
use std::{collections::HashMap, io::Read, sync::LazyLock};

/// How many letters a cost depends on, with the letter itself.
const ORDER: u32 = 6;
const STEPS: f32 = 8.0;
/// Bits for a letter that never followed.
const STRANGE: f32 = 13.0;
/// Bits for a letter that no language of the model has. With this cost it counts
/// neither for a reading nor against it.
const UNKNOWN: f32 = LENGTH / (HABIT * std::f32::consts::LN_2);
const EDGE: u8 = 1;
const WIDTH: usize = 8;
/// The share of a habit in the judgement, against what the recognizer saw.
const HABIT: f32 = 0.3;
/// Every letter costs something, so that without this short readings would win.
const LENGTH: f32 = 0.7;
/// Readings of a step below this are left out, and all after the first few.
const FAINT: f32 = 1e-3;
const MOST: usize = 8;
/// A step with this share for one letter has no other choice.
const CLEAR: f32 = 0.999;

pub struct Habits {
    letters: HashMap<char, u8>,
    /// Six letters, the cost of the last and the cost of leaving them out.
    slots: Vec<u64>,
}

pub static HABITS: LazyLock<Habits> =
    LazyLock::new(|| Habits::unpack(include_bytes!("spelling.bin")));

fn slot(key: u64, slots: usize) -> usize {
    (key.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 20) as usize & (slots - 1)
}

/// The letters as the model knows them: small, and with one digit for all.
fn folded(c: char) -> char {
    match c {
        '\u{2018}' | '\u{2019}' => '\'',
        '\u{201c}' | '\u{201d}' => '"',
        '\u{2013}' | '\u{2014}' => '-',
        '\u{a0}' => ' ',
        '0'..='9' => '0',
        _ => c.to_lowercase().next().unwrap_or(c),
    }
}

impl Habits {
    /// Without habits the recognizers decide alone.
    pub fn unpack(packed: &[u8]) -> Self {
        if packed.is_empty() {
            return Self {
                letters: HashMap::new(),
                slots: vec![0],
            };
        }
        let mut raw = Vec::new();
        flate2::read::ZlibDecoder::new(packed)
            .read_to_end(&mut raw)
            .expect("the habits are part of the program");
        let long = |at: usize| u32::from_le_bytes([0, 1, 2, 3].map(|i| raw[at + i])) as usize;
        let mut at = 4 + long(0);
        let alphabet = std::str::from_utf8(&raw[4..at]).expect("the letters are text");
        let letters = alphabet.chars().zip(EDGE..).collect();
        let entries: usize = long(at);
        at += 4;
        let mut slots = vec![0u64; (entries * 4 / 3).next_power_of_two()];
        for _ in 0..ORDER {
            let count = long(at);
            at += 4;
            let mut key = 0u64;
            let mut keys = Vec::with_capacity(count);
            for _ in 0..count {
                let mut shift = 0;
                loop {
                    let byte = raw[at];
                    at += 1;
                    key += u64::from(byte & 127) << shift;
                    shift += 7;
                    if byte < 128 {
                        break;
                    }
                }
                keys.push(key);
            }
            for (i, key) in keys.into_iter().enumerate() {
                let costs = u64::from(raw[at + i]) << 8 | u64::from(raw[at + count + i]);
                let mut place = slot(key, slots.len());
                while slots[place] != 0 {
                    place = (place + 1) & (slots.len() - 1);
                }
                slots[place] = key << 16 | costs;
            }
            at += 2 * count;
        }
        Self { letters, slots }
    }

    fn find(&self, key: u64) -> Option<(f32, f32)> {
        let mut place = slot(key, self.slots.len());
        loop {
            let held = self.slots[place];
            if held >> 16 == key {
                let cost = |bits: u64| (bits & 255) as f32 / STEPS;
                return (held != 0).then(|| (cost(held >> 8), cost(held)));
            }
            if held == 0 {
                return None;
            }
            place = (place + 1) & (self.slots.len() - 1);
        }
    }

    fn known(&self, c: char) -> u8 {
        self.letters.get(&folded(c)).copied().unwrap_or(0)
    }

    /// The bits for a letter after the letters of `past`, of which the last is lowest.
    fn cost(&self, past: u64, letter: u8) -> f32 {
        if letter == 0 {
            return UNKNOWN;
        }
        let mut past = past & ((1 << (8 * (ORDER - 1))) - 1);
        let mut spent = 0.0;
        let mut order = 8 - past.leading_zeros() / 8;
        loop {
            if let Some((cost, _)) = self.find(past << 8 | u64::from(letter)) {
                return spent + cost;
            }
            if order == 0 {
                return spent + STRANGE;
            }
            spent += self.find(past).map_or(0.0, |(_, left)| left);
            order -= 1;
            past &= (1 << (8 * order)) - 1;
        }
    }
}

/// A letter that a step could show. Class 0 stands for no letter.
pub type Choice = (usize, f32);

#[derive(Clone, Copy)]
struct Trail {
    /// The place of its last letter among all letters written so far.
    end: usize,
    /// The likelihoods of its readings that end in a gap and in the letter.
    apart: f32,
    held: f32,
    habit: f32,
    past: u64,
}

fn either(a: f32, b: f32) -> f32 {
    let (more, less) = if a > b { (a, b) } else { (b, a) };
    if less == f32::NEG_INFINITY {
        return more;
    }
    more + (less - more).exp().ln_1p()
}

/// Capitals open words and follow each other.
fn case(before: char, c: char) -> f32 {
    match c.is_uppercase() {
        true if before.is_lowercase() => 7.0,
        true if !before.is_alphabetic() => 1.0,
        _ => 0.0,
    }
}

impl Habits {
    /// The classes of the line that fits best to what was seen and to the languages,
    /// and how far the second best is behind it. `steps` has the choices of every
    /// step, the likeliest first.
    pub fn settle(&self, steps: &[Vec<Choice>], letters: &[String]) -> (Vec<usize>, f32) {
        let sign = |class: usize| letters[class - 1].chars().next().unwrap_or(' ');
        // Every written letter with the one before it.
        let mut written: Vec<(usize, usize)> = vec![(0, 0)];
        let mut places: HashMap<(usize, usize), usize> = HashMap::new();
        let start = Trail {
            end: 0,
            apart: 0.0,
            held: f32::NEG_INFINITY,
            habit: 0.0,
            past: u64::from(EDGE),
        };
        let mut trails = vec![start];
        let worth = |trail: &Trail| either(trail.apart, trail.held) + trail.habit;
        let mut next: Vec<Trail> = Vec::new();
        for choices in steps {
            next.clear();
            let mut index: HashMap<usize, usize> = HashMap::new();
            let mut add = |trail: Trail| match index.get(&trail.end) {
                Some(&at) => {
                    let known: &mut Trail = &mut next[at];
                    known.apart = either(known.apart, trail.apart);
                    known.held = either(known.held, trail.held);
                }
                None => {
                    index.insert(trail.end, next.len());
                    next.push(trail);
                }
            };
            for trail in &trails {
                let whole = either(trail.apart, trail.held);
                let last = written[trail.end].1;
                for &(class, share) in choices {
                    let share = share.ln();
                    if class == 0 {
                        add(Trail {
                            apart: whole + share,
                            held: f32::NEG_INFINITY,
                            ..*trail
                        });
                        continue;
                    }
                    let again = class == last;
                    if again {
                        add(Trail {
                            apart: f32::NEG_INFINITY,
                            held: trail.held + share,
                            ..*trail
                        });
                    }
                    let from = if again { trail.apart } else { whole };
                    if from == f32::NEG_INFINITY {
                        continue;
                    }
                    let c = sign(class);
                    let end = *places.entry((trail.end, class)).or_insert_with(|| {
                        written.push((trail.end, class));
                        written.len() - 1
                    });
                    let before = if last == 0 { ' ' } else { sign(last) };
                    add(Trail {
                        end,
                        apart: f32::NEG_INFINITY,
                        held: from + share,
                        habit: trail.habit + self.judged(trail.past, before, c),
                        past: trail.past << 8 | u64::from(self.known(c)),
                    });
                }
            }
            next.sort_by(|a, b| worth(b).total_cmp(&worth(a)));
            next.truncate(WIDTH);
            std::mem::swap(&mut trails, &mut next);
        }
        let whole = |trail: &Trail| worth(trail) + self.judged(trail.past, 'a', ' ');
        let mut found: Vec<(f32, usize)> = trails.iter().map(|t| (whole(t), t.end)).collect();
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        let lead = found
            .get(1)
            .map_or(f32::INFINITY, |next| found[0].0 - next.0);
        let mut text = Vec::new();
        let mut at = found.first().map_or(0, |best| best.1);
        while at != 0 {
            text.push(written[at].1);
            at = written[at].0;
        }
        text.reverse();
        (text, lead)
    }

    fn judged(&self, past: u64, before: char, c: char) -> f32 {
        if self.letters.is_empty() {
            return 0.0;
        }
        let letter = self.known(c);
        let twice = u64::from(letter) << 8 | u64::from(letter);
        // How long a row of dots or digits is, no language can tell.
        let bits = if past & 0xffff == twice {
            UNKNOWN
        } else {
            self.cost(past, letter)
        };
        LENGTH - HABIT * std::f32::consts::LN_2 * (bits + case(before, c))
    }
}

impl Habits {
    /// How many bits more the letters of `after` cost behind a blank than right behind
    /// those of `before`.
    pub fn parted(&self, before: &str, after: &str) -> f32 {
        let grown = |past: u64, c: char| past << 8 | u64::from(self.known(c));
        let past = before.chars().fold(u64::from(EDGE), grown);
        let spent = |blank: &str| {
            let (mut past, mut bits) = (past, 0.0);
            for c in blank.chars().chain(after.chars()) {
                bits += self.cost(past, self.known(c));
                past = grown(past, c);
            }
            bits
        };
        spent(" ") - spent("")
    }
}

/// What a recognizer saw in every step of a line, the likeliest letter first. A
/// step that is clear has one choice.
pub fn heard(values: &[f32], classes: usize) -> Vec<Vec<Choice>> {
    let step = |row: &[f32]| {
        let mut best = (0, f32::MIN);
        for (class, share) in row.iter().enumerate() {
            if *share > best.1 {
                best = (class, *share);
            }
        }
        if best.1 >= CLEAR {
            return vec![best];
        }
        let found = row.iter().copied().enumerate();
        let mut found: Vec<Choice> = found
            .filter(|(class, share)| *share > FAINT || *class == best.0)
            .collect();
        found.sort_by(|a, b| b.1.total_cmp(&a.1));
        found.truncate(MOST);
        found
    };
    values.chunks_exact(classes).map(step).collect()
}

/// The choices that are left to the habits. A number stays as it was seen, with its
/// signs, also inside a longer word. A single digit gives way only to a letter inside a
/// word, and no other sign gives way to a digit.
pub fn open(steps: &[Vec<Choice>], letters: &[String]) -> Vec<Vec<Choice>> {
    let sign = |class: usize| match class {
        0 => None,
        _ => letters[class - 1].chars().next(),
    };
    let numeric = |class: usize| sign(class).is_some_and(char::is_numeric);
    let peak = |at: usize| steps[at][0].0;
    let mut number = vec![false; steps.len()];
    let mut from = 0;
    while from < steps.len() {
        let until = (from..steps.len()).find(|at| sign(peak(*at)) == Some(' '));
        let until = until.unwrap_or(steps.len());
        let word = || (from..until).filter(|at| *at == 0 || peak(*at) != peak(*at - 1));
        let digits = word().filter(|at| numeric(peak(*at))).count();
        let spelled = word().filter(|at| sign(peak(*at)).is_some_and(char::is_alphabetic));
        if digits > 0 && spelled.count() <= 2 * digits {
            number[from..until].fill(true);
        }
        from = until + 1;
    }
    let lettered = |at: &usize| sign(peak(*at)).is_some_and(char::is_alphabetic);
    let mut from = 0;
    while from < steps.len() {
        let until = (from..steps.len()).find(lettered).unwrap_or(steps.len());
        let written = (from..until).filter(|at| *at == from || peak(*at) != peak(*at - 1));
        if written.filter(|at| numeric(peak(*at))).count() > 1 {
            number[from..until].fill(true);
        }
        from = until + 1;
    }
    let left = steps.iter().zip(number).map(|(step, number)| {
        let best = step[0];
        if number {
            return vec![best];
        }
        let mut step = step.clone();
        step.retain(|(class, _)| {
            *class == best.0
                || match numeric(best.0) {
                    true => sign(*class).is_some_and(char::is_alphabetic),
                    false => !numeric(*class),
                }
        });
        step
    });
    left.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reading of a line in which every place shows some letters with their shares.
    fn read(line: &[&[(char, f32)]]) -> String {
        let letters: Vec<String> = (' '..='z').map(String::from).collect();
        let class = |c: char| c as usize - ' ' as usize + 1;
        let place = |seen: &&[(char, f32)]| {
            let seen = seen.iter().map(|(c, share)| (class(*c), *share)).collect();
            [seen, vec![(0, 1.0)]]
        };
        let steps: Vec<Vec<Choice>> = line.iter().flat_map(place).collect();
        let (text, _) = HABITS.settle(&open(&steps, &letters), &letters);
        text.iter()
            .map(|class| letters[class - 1].as_str())
            .collect()
    }

    fn line(text: &str, doubts: &[(usize, char, f32, f32)]) -> String {
        let places = text.chars().enumerate().map(|(at, c)| {
            let doubt = doubts.iter().find(|doubt| doubt.0 == at);
            doubt.map_or(vec![(c, 1.0)], |(_, other, own, share)| {
                vec![(c, *own), (*other, *share)]
            })
        });
        let places: Vec<_> = places.collect();
        read(&places.iter().map(Vec::as_slice).collect::<Vec<_>>())
    }

    #[test]
    fn a_language_settles_a_doubtful_letter_but_no_number() {
        assert_eq!(line("in thc house", &[(5, 'e', 0.55, 0.4)]), "in the house");
        assert_eq!(line("in the house", &[(5, 'c', 0.55, 0.4)]), "in the house");
        assert_eq!(line("the w0rd", &[(5, 'o', 0.55, 0.4)]), "the word");
        // A clear letter stays, and so does every sign of a number.
        assert_eq!(
            line("in thc house", &[(5, 'e', 0.99, 0.01)]),
            "in thc house"
        );
        let doubts = [
            (3, '9', 0.51, 0.49),
            (4, 'l', 0.51, 0.49),
            (6, ',', 0.51, 0.49),
        ];
        assert_eq!(line("on 415.70", &doubts), "on 415.70");
        let doubts = doubts.map(|(at, other, own, share)| (at + 15, other, own, share));
        let glued = "on Beitragsnummer:415.70";
        assert_eq!(line(glued, &doubts), glued);
    }
}
