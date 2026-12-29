//! Characters of East Asia on a page in an alphabet. The recognizer knows thousands of
//! them, so that a logo, a star or a worn sign often looks like one of them.
use super::{
    OcrWord,
    paddle::{Reading, Run},
};

/// With this score a character was read for certain.
const SURE: f32 = 0.95;
/// Below this share, another reading of a place is none.
const LEAST: f32 = 0.05;
/// So many letters show that a page is written in an alphabet.
const ENOUGH: usize = 40;

/// What the lines of a page have shown so far.
#[derive(Default)]
pub struct Page {
    letters: usize,
    single: usize,
    words: bool,
}

fn eastern(c: char) -> bool {
    matches!(c as u32, 0x2e80..=0xa4cf | 0xac00..=0xd7af | 0xf900..=0xfaff | 0xfe30..=0xfe4f | 0xff00..=0xffef)
}

impl Page {
    fn add(&mut self, line: impl Iterator<Item = char>) {
        let mut last = false;
        for c in line {
            let own = eastern(c) && c.is_alphabetic();
            self.single += usize::from(own);
            self.letters += usize::from(!own && c.is_alphabetic());
            self.words |= own && last;
            last = own;
        }
    }

    /// Whether the page is written in an alphabet. A word of two characters of East
    /// Asia, or more than a few single ones, show another page.
    fn plain(&self) -> bool {
        !self.words && self.single <= 1 + self.letters / 50 && self.letters >= ENOUGH
    }

    /// Read doubtful characters of East Asia as another sign, if the recognizer saw one
    /// there. A letter must stand in a word, and a digit is never written.
    pub fn clear(&mut self, readings: &mut [Reading], letters: &[String]) {
        let sign = |letter: usize| letters[letter].chars().next().unwrap_or(' ');
        for reading in readings.iter().filter(|reading| reading.script.is_none()) {
            self.add(reading.runs.iter().map(|run| sign(run.letter)));
        }
        if !self.plain() {
            return;
        }
        for reading in readings.iter_mut().filter(|r| r.script.is_none()) {
            let doubtful = |run: &Run| run.score < SURE && eastern(sign(run.letter));
            let spelled = |run: &Run| {
                let c = sign(run.letter);
                c.is_alphabetic() && !eastern(c)
            };
            let mut other: Vec<(Run, Vec<(usize, f32)>)> = Vec::new();
            for (at, run) in reading.runs.iter().enumerate() {
                if !doubtful(run) {
                    continue;
                }
                let beside = [at.checked_sub(1), Some(at + 1)].into_iter().flatten();
                let inside = beside.filter_map(|at| reading.runs.get(at)).any(spelled);
                let fits =
                    |c: char| !eastern(c) && (!c.is_alphanumeric() || inside && c.is_alphabetic());
                let seen = reading.steps[run.start..run.end].iter().flatten();
                let seen = seen.filter(|(class, share)| {
                    *class != 0 && *share >= LEAST && fits(sign(class - 1))
                });
                if let Some(best) = seen.max_by(|a, b| a.1.total_cmp(&b.1)) {
                    other.push((*run, vec![*best, (0, LEAST)]));
                }
            }
            if other.is_empty() {
                continue;
            }
            // The letters that were read tell how clear the line is.
            let kept = reading.runs.iter().filter(|run| !doubtful(run));
            let (sum, count) = kept.fold((0.0, 0), |(sum, n), run| (sum + run.score, n + 1));
            let mut steps = std::mem::take(&mut reading.steps);
            for (run, choices) in other {
                steps[run.start..run.end].fill(choices);
            }
            let careful = reading.careful;
            *reading = Reading::of(steps, reading.stride);
            reading.careful = careful;
            if count > 0 {
                reading.score = sum / count as f32;
            }
        }
    }
}

/// The words of a page in an alphabet that are a single doubtful character of East Asia.
pub fn doubtful(words: &[OcrWord]) -> Vec<bool> {
    let mut page = Page::default();
    for line in words.chunk_by(|a, b| a.line == b.line) {
        page.add(line.iter().flat_map(|word| word.text.chars().chain([' '])));
    }
    let plain = page.plain();
    let single = |word: &OcrWord| {
        let mut letters = word.text.chars().filter(|c| c.is_alphanumeric());
        word.score < SURE && letters.next().is_some_and(eastern) && letters.next().is_none()
    };
    words.iter().map(|word| plain && single(word)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text of lines in which each place has some letters with their shares.
    fn read(lines: &[&[&[(char, f32)]]]) -> Vec<String> {
        let letters = ('!'..='z').chain("†火十東京".chars());
        let letters: Vec<String> = letters.map(String::from).collect();
        let class = |c: char| letters.iter().position(|l| l.starts_with(c)).unwrap() + 1;
        let of = |line: &&[&[(char, f32)]]| {
            let place = |seen: &&[(char, f32)]| {
                let seen = seen.iter().map(|(c, share)| (class(*c), *share)).collect();
                [seen, vec![(0, 1.0)]]
            };
            Reading::of(line.iter().flat_map(place).collect(), 1.0)
        };
        let mut readings: Vec<Reading> = lines.iter().map(of).collect();
        Page::default().clear(&mut readings, &letters);
        let text = |r: &Reading| {
            r.runs
                .iter()
                .map(|run| letters[run.letter].as_str())
                .collect()
        };
        readings.iter().map(text).collect()
    }

    #[test]
    fn a_page_in_an_alphabet_has_no_doubtful_character_of_east_asia() {
        let plain: Vec<&[(char, f32)]> = vec![&[('a', 1.0)]; 45];
        let worn: &[&[(char, f32)]] = &[&[('6', 1.0)], &[('十', 0.8), ('†', 0.1)]];
        let word: &[&[(char, f32)]] = &[&[('十', 0.8), ('t', 0.1)], &[('o', 1.0)]];
        // No digit is written, and a clear character stays.
        let star: &[&[(char, f32)]] = &[&[('火', 0.7), ('東', 0.2), ('4', 0.1)]];
        assert_eq!(read(&[&plain, worn])[1], "6†");
        assert_eq!(read(&[&plain, word])[1], "to");
        assert_eq!(read(&[&plain, star])[1], "火");
        // A page with a word of East Asia keeps what was read.
        let other: &[&[(char, f32)]] = &[&[('東', 0.8)], &[('京', 0.8)]];
        assert_eq!(read(&[&plain, worn, other])[1..], ["6十", "東京"]);
        assert_eq!(read(&[worn]), ["6十"]);
    }

    #[test]
    fn a_doubtful_character_that_stands_alone_is_marked() {
        let word = |line, text: &str, score| OcrWord {
            line,
            text: text.into(),
            rect: [0.0; 4],
            score,
            ink: None,
            turn: 0,
            reread: false,
            doubts: Vec::new(),
        };
        let text = "a page that has more than enough letters to be one in an alphabet";
        let words = [word(0, text, 1.0), word(1, "火", 0.93), word(2, "火", 0.99)];
        assert_eq!(doubtful(&words), [false, true, false]);
        let words = [word(0, text, 1.0), word(1, "東京", 0.8), word(2, "火", 0.5)];
        assert_eq!(doubtful(&words), [false; 3]);
    }
}
