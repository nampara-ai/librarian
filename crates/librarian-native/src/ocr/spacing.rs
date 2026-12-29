use super::{
    paddle::{Reading, Run},
    spelling::HABITS,
    strip::HEIGHT,
};

const LEAST_GAP: f32 = 6.0;
const USUAL_GAP: f32 = 11.0;
const WIDE_SET: f32 = 5.5;
/// A blank of which the recognizer saw less than this is only a wide letter gap.
const TRACE: f32 = 1e-3;
/// A blank that costs so many bits more than none stands inside a word.
const UNUSUAL: f32 = 10.0;
/// How many letters around a gap are weighed.
const AROUND: usize = 6;

/// Recognize a single, already contiguous money token, including a decimal
/// comma. A narrow digit next to a comma can leave a word-sized strip of
/// white. Preserve the usual digit-to-digit and wide-gap checks.
fn printed_amount(text: &str) -> bool {
    let currency = |c: char| matches!(c, '$' | '€' | '£' | '¥' | '₹' | '₩' | '₽');
    let unsigned = text.strip_prefix(['-', '+', '−']).unwrap_or(text);
    let Some(number) = unsigned
        .strip_prefix(currency)
        .or_else(|| unsigned.strip_suffix(currency))
    else {
        return false;
    };
    let Some((whole, fraction)) = number.rsplit_once(['.', ',']) else {
        return false;
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if fraction.len() != 2 || !digits(fraction) {
        return false;
    }
    let group = if number.as_bytes()[whole.len()] == b'.' {
        ','
    } else {
        '.'
    };
    let mut parts = whole.split(group);
    let first = parts.next().unwrap_or_default();
    digits(first)
        && (digits(whole) || (first.len() <= 3 && parts.all(|p| p.len() == 3 && digits(p))))
}

fn joined(letter: &str) -> bool {
    letter.chars().next().is_none_or(|c| {
        c.is_whitespace()
            || matches!(c as u32, 0x2e80..=0xa4cf | 0xf900..=0xfaff | 0xfe30..=0xfe4f | 0xff00..=0xffef)
    })
}

fn rank(values: &mut [f32], share: f32) -> Option<f32> {
    let at = (values.len() as f32 * share) as usize;
    (!values.is_empty()).then(|| *values.select_nth_unstable_by(at, f32::total_cmp).1)
}

pub fn restore(reading: &mut Reading, blanks: &[(u32, u32)], letters: &[String]) {
    let Some(space) = letters.iter().rposition(|l| l == " ") else {
        return;
    };
    let centre = |run: &Run| (run.start + run.end) as f32 / 2.0 * reading.stride;
    let widest = |from: f32, to: f32| {
        blanks
            .iter()
            .map(|&(a, b)| (b as f32).min(to) - (a as f32).max(from))
            .fold(0.0, f32::max)
    };
    let inked: Vec<usize> = (0..reading.runs.len())
        .filter(|&i| !letters[reading.runs[i].letter].trim().is_empty())
        .collect();
    let (mut spaced, mut tight, mut open) = (Vec::new(), Vec::new(), Vec::new());
    for pair in inked.windows(2) {
        let (left, right) = (reading.runs[pair[0]], reading.runs[pair[1]]);
        let gap = widest(centre(&left), centre(&right));
        if pair[1] > pair[0] + 1 {
            spaced.push(gap);
        } else {
            tight.push(gap);
            open.push((
                pair[1],
                gap,
                letters[left.letter].as_str(),
                letters[right.letter].as_str(),
            ));
        }
    }
    let inner = rank(&mut tight, 0.75).unwrap_or(0.0);
    let money = spaced.is_empty() && tight.iter().all(|gap| *gap < 0.45 * HEIGHT as f32) && {
        let text: String = reading
            .runs
            .iter()
            .map(|r| letters[r.letter].as_str())
            .collect();
        printed_amount(&text)
    };
    let outer = if spaced.len() >= 2 {
        rank(&mut spaced, 0.5).unwrap_or(USUAL_GAP)
    } else {
        USUAL_GAP
    }
    .max(inner + 5.0);
    let least = (inner + 0.5 * (outer - inner)).max(LEAST_GAP);
    let word = |l: &str| l.chars().all(char::is_alphabetic);
    let breaks: Vec<usize> = open
        .into_iter()
        .filter(|(_, gap, left, right)| {
            // A gap between digits could separate two fields even if
            // their concatenation happens to look like money.
            if money && (matches!(*left, "." | ",") || matches!(*right, "." | ",")) {
                return false;
            }
            let digits = [left, right]
                .iter()
                .all(|l| l.chars().all(|c| c.is_ascii_digit()));
            let least = if word(left) && word(right) {
                least
            } else if digits || inner >= WIDE_SET {
                1.1 * outer
            } else {
                least + 2.0
            };
            *gap >= least && !joined(left) && !joined(right)
        })
        .filter(|(at, gap, left, right)| {
            let (before, after) = (reading.runs[at - 1], reading.runs[*at]);
            let seen = || reading.share(space, before.end - 1..after.start + 1) >= TRACE;
            let text = |from: usize, to: usize| {
                let runs = reading.runs[from..to.min(reading.runs.len())].iter();
                runs.map(|run| letters[run.letter].as_str())
                    .collect::<String>()
            };
            let inside = || {
                let (from, to) = (at.saturating_sub(AROUND), at + AROUND);
                word(left)
                    && word(right)
                    && *gap < 1.5 * outer.max(USUAL_GAP)
                    && HABITS.parted(&text(from, *at), &text(*at, to)) > UNUSUAL
            };
            *gap >= HEIGHT as f32 || seen() && !inside()
        })
        .map(|(at, ..)| at)
        .collect();
    for at in breaks.into_iter().rev() {
        let (end, start) = (reading.runs[at - 1].end, reading.runs[at].start);
        reading.runs.insert(
            at,
            Run {
                letter: space,
                start: end,
                end: start.max(end),
                score: 1.0,
                reread: false,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn currency_keeps_its_printed_digits_without_joining_columns_or_explicit_spaces() {
        fn read(text: &str, gap: u32) -> String {
            let mut letters: Vec<_> = text.chars().map(|c| c.to_string()).collect();
            letters.push(" ".into());
            let mut reading = Reading {
                stride: 1.,
                runs: (0..text.chars().count())
                    .map(|i| Run {
                        letter: i,
                        start: i * 32,
                        end: i * 32 + 1,
                        score: 1.,
                        reread: false,
                    })
                    .collect(),
                steps: vec![vec![(0, 0.9), (letters.len(), 0.1)]; letters.len() * 32],
                ..Reading::default()
            };
            restore(&mut reading, &[(34, 34 + gap)], &letters);
            reading
                .runs
                .iter()
                .map(|r| letters[r.letter].as_str())
                .collect()
        }
        assert_eq!(read("$1,417.63", 14), "$1,417.63");
        assert_eq!(read("€2.537,90", 14), "€2.537,90");
        assert_eq!(read("$112.27", 14), "$1 12.27");
        assert_eq!(read("$112.27", 26), "$1 12.27");
        assert_eq!(read("$1 12.27", 14), "$1 12.27");
        assert_eq!(read("112.27", 14), "11 2.27");
        assert!(!printed_amount("$18,27.42"));
    }
}
