//! Points, commas and dollar signs in the numbers of a scan.
//!
//! In a worn or faint print the tail of a comma is lost and the recognizer reads a
//! point, although it also saw the comma. One mark alone does not tell, and nor does
//! the page: a column of prices with three decimals can stand beside one of amounts.
//! The numbers of one column and of one line are written alike, so the marks there
//! decide. A point that is really printed leaves the recognizer in no doubt. Nor does
//! an S or a 5, so where it also saw a dollar before a number, it was one.
use super::OcrWord;
use librarian_core::layout::Doubt;

/// The share of the comma below which it was not seen at all, as a logarithm
/// against the point.
const UNSEEN: f32 = -7.0;
const SEEN: f32 = -6.5;
/// The mean of the other marks of a column or line above which they are commas.
const COMMAS: f32 = -4.0;
/// The share of the comma from which it was seen clearly.
const CLEAR: f32 = 2.0;
/// How much likelier than the dollar a first digit can be at most, as a logarithm.
const DOLLAR: f32 = 4.6;

struct Mark {
    word: usize,
    at: usize,
    point: bool,
    /// Whether exactly three digits follow.
    group: bool,
    /// Whether it stands after a lone zero, where nothing is grouped.
    zero: bool,
    /// How much likelier a comma is than a point, as a logarithm.
    comma: f32,
    turn: u32,
    /// Its place along the line and across it, and the height of the letters.
    along: f32,
    across: f32,
    height: f32,
}

impl Mark {
    /// Whether another mark stands in the same column.
    fn above(&self, other: &Mark) -> bool {
        (self.along - other.along).abs() < 1.2 * self.height
    }

    /// Whether another mark stands in the same line.
    fn beside(&self, other: &Mark) -> bool {
        (self.across - other.across).abs() < 0.5 * self.height
    }

    /// Whether the marks around it say that this one is a comma.
    fn faint(&self, marks: &[Mark]) -> bool {
        let same = |other: &&Mark| {
            !std::ptr::eq(self, *other)
                && !other.zero
                && self.group == other.group
                && self.turn == other.turn
        };
        let near = |place: fn(&Mark, &Mark) -> bool| -> Vec<f32> {
            let near = marks.iter().filter(same).filter(|other| place(self, other));
            near.map(|other| other.comma).collect()
        };
        let (column, line) = (near(Mark::above), near(Mark::beside));
        let commas =
            |near: &[f32]| near.is_empty() || near.iter().sum::<f32>() / near.len() as f32 > COMMAS;
        self.point
            && !self.zero
            && self.comma > SEEN
            && column.iter().chain(&line).any(|comma| *comma >= CLEAR)
            && commas(&column)
            && commas(&line)
    }
}

fn marks_of(index: usize, word: &OcrWord) -> Vec<Mark> {
    let letters: Vec<char> = word.text.chars().collect();
    let [x, y, w, h] = word.rect;
    // Quarter turns: the line runs across the page, down, back or up it.
    let (from, length, across, height) = match word.turn % 4 {
        0 => (x, w, y + h / 2.0, h),
        1 => (y, h, x + w / 2.0, w),
        2 => (x + w, -w, y + h / 2.0, h),
        _ => (y + h, -h, x + w / 2.0, w),
    };
    let digit = |at: usize| letters.get(at).is_some_and(char::is_ascii_digit);
    let found = (1..letters.len())
        .filter(|&at| matches!(letters[at], '.' | ',') && digit(at - 1) && digit(at + 1));
    let found = found.filter_map(|at| {
        let after = (at + 1..).take_while(|&i| digit(i)).count();
        let first = (0..at).rev().take_while(|&i| digit(i)).last()?;
        let zero = letters[first] == '0' && !(first > 0 && matches!(letters[first - 1], '.' | ','));
        let doubt = word
            .doubts
            .iter()
            .find(|doubt| doubt.at as usize == at && doubt.read == letters[at]);
        let lead = doubt.map_or(-UNSEEN, |doubt| doubt.lead.clamp(0.0, -UNSEEN));
        let point = letters[at] == '.';
        Some(Mark {
            word: index,
            at,
            point,
            group: after == 3,
            zero,
            comma: if point { -lead } else { lead },
            turn: word.turn,
            along: from + length * (at as f32 + 0.5) / letters.len() as f32,
            across,
            height,
        })
    });
    found.collect()
}

fn amount(letters: &[char]) -> bool {
    let first = letters.iter().find(|c| !matches!(c, '(' | '-' | '−'));
    first.is_some_and(char::is_ascii_digit)
        && letters
            .iter()
            .all(|c| c.is_ascii_digit() || ".,()-−%".contains(*c))
}

/// Whether the sign before the number that starts here was a dollar, and its place.
fn dollar(words: &[OcrWord], index: usize, priced: bool) -> Option<usize> {
    let letters: Vec<char> = words[index].text.chars().collect();
    let at = usize::from(letters.first() == Some(&'('));
    let read = *letters.get(at)?;
    let same = |doubt: &&Doubt| (doubt.at as usize, doubt.read, doubt.other) == (at, read, '$');
    let lead = words[index].doubts.iter().find(same)?.lead;
    let rest = &letters[at + 1..];
    let found = if rest.is_empty() {
        let next = words.get(index + 1)?;
        next.line == words[index].line && amount(&next.text.chars().collect::<Vec<_>>())
    } else {
        // A digit that belongs to the number changes the amount.
        amount(rest) && (!read.is_ascii_digit() || priced && lead <= DOLLAR)
    };
    found.then_some(at)
}

/// Writes a dollar for the sign before a number where the recognizer also saw one.
/// In the place of a digit it needs another dollar on the page.
fn dollars(words: &mut [OcrWord]) {
    for _ in 0..2 {
        let priced = words.iter().any(|word| word.text.contains('$'));
        for index in 0..words.len() {
            if let Some(at) = dollar(words, index, priced) {
                let letters = words[index].text.chars().enumerate();
                words[index].text = letters
                    .map(|(i, c)| if i == at { '$' } else { c })
                    .collect();
            }
        }
    }
}

/// Puts the dollars and the commas of the numbers of a page right.
pub fn settle(words: &mut [OcrWord]) {
    dollars(words);
    commas(words);
    thousands(words);
}

/// Words of an English text that few other languages share.
const ENGLISH: [&str; 8] = ["the", "of", "and", "for", "with", "from", "other", "total"];

/// A number such as 1.418.922 cannot be a decimal, and an English text groups its
/// digits with commas. Where every comma of a page was read as a point, no mark
/// near by tells, but such a number does.
fn thousands(words: &mut [OcrWord]) {
    let english = |word: &&OcrWord| ENGLISH.contains(&word.text.to_lowercase().as_str());
    let marks = words.iter().enumerate();
    let marks: Vec<Mark> = marks.flat_map(|(i, word)| marks_of(i, word)).collect();
    let grouped = marks.iter().filter(|mark| mark.group && !mark.zero);
    let grouped: Vec<&Mark> = grouped.collect();
    let twice = grouped.windows(2).any(|pair| pair[0].word == pair[1].word);
    if !twice || marks.iter().any(|mark| !mark.point) || words.iter().filter(english).count() < 3 {
        return;
    }
    let decimal = |mark: &Mark| {
        let mut column = marks.iter().filter(|other| mark.above(other));
        column.any(|other| other.turn == mark.turn && (other.zero || !other.group))
    };
    let wrong: Vec<(usize, usize)> = (grouped.iter().filter(|mark| !decimal(mark)))
        .map(|mark| (mark.word, mark.at))
        .collect();
    for (word, at) in wrong {
        write_comma(&mut words[word], at);
    }
}

fn write_comma(word: &mut OcrWord, place: usize) {
    let letters = word.text.chars().enumerate();
    word.text = letters
        .map(|(at, c)| if at == place { ',' } else { c })
        .collect();
}

/// Writes a comma for a point where the recognizer also saw one and the other marks
/// of its column and its line are commas.
fn commas(words: &mut [OcrWord]) {
    let marks = words.iter().enumerate();
    let marks: Vec<Mark> = marks.flat_map(|(i, word)| marks_of(i, word)).collect();
    let wrong = marks.iter().filter(|mark| mark.faint(&marks));
    for mark in wrong {
        write_comma(&mut words[mark.word], mark.at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dollar_is_told_from_an_s_and_from_a_digit_of_the_number() {
        let doubt = |read, lead| Doubt {
            at: 0,
            read,
            other: '$',
            lead,
        };
        let word = |text: &str, line, doubts: Vec<Doubt>| OcrWord {
            text: text.to_owned(),
            rect: [0.0; 4],
            line,
            score: 0.9,
            ink: None,
            turn: 0,
            reread: false,
            doubts,
        };
        let mut words = vec![
            word("S428", 0, vec![doubt('S', 2.0)]),
            word("S", 1, vec![doubt('S', 6.0)]),
            word("1,250", 1, vec![]),
            word("5", 2, vec![doubt('5', 0.4)]),
            word("(807)", 2, vec![]),
            word("5539", 3, vec![doubt('5', 3.0)]),
            word("5539", 4, vec![doubt('5', 6.0)]),
            word("5539", 5, vec![]),
            word("S&P", 6, vec![doubt('S', 5.0)]),
            word("S", 7, vec![doubt('S', 5.0)]),
            word("S-1", 8, vec![]),
        ];
        settle(&mut words);
        let texts: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
        let settled = [
            "$428", "$", "1,250", "$", "(807)", "$539", "5539", "5539", "S&P", "S", "S-1",
        ];
        assert_eq!(texts, settled);
    }

    #[test]
    fn a_faint_comma_follows_the_commas_around_it_and_a_printed_point_stays() {
        // A word, how doubtful its mark is, and its column and line.
        let word = |text: &str, lead: Option<f32>, column: usize, line: usize| {
            let at = text.find(['.', ',']).unwrap();
            let read = text[at..].chars().next().unwrap();
            let other = if read == '.' { ',' } else { '.' };
            let doubt = lead.map(|lead| Doubt {
                at: at as u32,
                read,
                other,
                lead,
            });
            let (right, top) = (100.0 * column as f32, 14.0 * line as f32);
            let width = 5.0 * text.len() as f32;
            OcrWord {
                text: text.to_owned(),
                rect: [right - width, top, width, 10.0],
                line: line as u32,
                score: 0.9,
                ink: None,
                turn: 0,
                reread: false,
                doubts: doubt.into_iter().collect(),
            }
        };
        let mut words = vec![
            // A column of amounts, and one of prices with three decimals.
            word("69.782", Some(1.2), 1, 0),
            word("4,747", Some(3.0), 1, 1),
            word("41.333", Some(5.1), 2, 1),
            word("2.019", Some(0.4), 1, 2),
            word("1,250", None, 1, 3),
            word("37.758", None, 2, 3),
            // A line of ratios below them.
            word("1.137", Some(6.3), 1, 5),
            word("1.060", Some(4.7), 3, 5),
            word("1.010", None, 4, 5),
            word("0.125", Some(1.0), 1, 6),
            // Nothing near it is a comma.
            word("7.625", Some(2.0), 7, 9),
        ];
        settle(&mut words);
        let texts: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
        let settled = [
            "69,782", "4,747", "41.333", "2,019", "1,250", "37.758", "1.137", "1.060", "1.010",
            "0.125", "7.625",
        ];
        assert_eq!(texts, settled);
    }

    #[test]
    fn a_number_with_two_points_tells_that_the_points_of_an_english_page_are_commas() {
        let page = |labels: [&str; 3]| -> Vec<String> {
            let texts = [
                (labels[0], 0, 0),
                (labels[1], 0, 1),
                (labels[2], 0, 2),
                ("$1.418.922", 2, 0),
                ("114.492", 2, 1),
                ("1.137", 4, 1),
                ("0.46", 4, 2),
            ];
            let words = texts.map(|(text, column, line)| {
                let width = 5.0 * text.len() as f32;
                OcrWord {
                    text: text.to_owned(),
                    rect: [
                        100.0 * column as f32 - width,
                        14.0 * line as f32,
                        width,
                        10.0,
                    ],
                    line,
                    score: 0.9,
                    ink: None,
                    turn: 0,
                    reread: false,
                    doubts: Vec::new(),
                }
            });
            let mut words = words.to_vec();
            settle(&mut words);
            words[3..].iter().map(|word| word.text.clone()).collect()
        };
        let read = ["$1,418,922", "114,492", "1.137", "0.46"];
        assert_eq!(page(["Total", "of", "the"]), read);
        let german = ["$1.418.922", "114.492", "1.137", "0.46"];
        assert_eq!(page(["Summe", "der", "Erlöse"]), german);
    }
}
