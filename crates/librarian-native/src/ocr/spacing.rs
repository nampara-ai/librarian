use super::paddle::{Reading, Run};

const LEAST_GAP: f32 = 6.0;
const USUAL_GAP: f32 = 11.0;
const WIDE_SET: f32 = 5.5;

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
