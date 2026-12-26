const UNKNOWN: f32 = 0.05;
const FAINTEST: f32 = 1e-9;
const HOPELESS: f32 = -6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub start: usize,
    pub end: usize,
    pub score: f32,
}

pub struct Support {
    pub evidence: f32,
    pub steps: usize,
    pub places: Vec<Place>,
}

pub fn align(
    steps: usize,
    score: impl Fn(usize, usize) -> f32,
    classes: &[Option<usize>],
) -> Option<Support> {
    let repeats = classes.windows(2).filter(|pair| pair[0] == pair[1]).count();
    if classes.is_empty() || classes.len() + repeats > steps {
        return None;
    }
    let states = 2 * classes.len() + 1;
    let seen = |step: usize, state: usize| -> f32 {
        if state.is_multiple_of(2) {
            return score(step, 0);
        }
        classes[state / 2].map_or(UNKNOWN, |class| score(step, class))
    };
    let weigh = |step: usize, state: usize| seen(step, state).max(FAINTEST).ln();
    let mut best = vec![f32::NEG_INFINITY; states];
    best[0] = weigh(0, 0);
    best[1] = weigh(0, 1);
    let mut moves = vec![0u8; states * steps];
    for step in 1..steps {
        let mut next = vec![f32::NEG_INFINITY; states];
        for state in 0..states {
            let mut lead = (best[state], 0);
            if state >= 1 && best[state - 1] > lead.0 {
                lead = (best[state - 1], 1);
            }
            let leaps = state >= 3
                && !state.is_multiple_of(2)
                && classes[state / 2] != classes[state / 2 - 1];
            if leaps && best[state - 2] > lead.0 {
                lead = (best[state - 2], 2);
            }
            next[state] = lead.0 + weigh(step, state);
            moves[step * states + state] = lead.1;
        }
        best = next;
    }
    let mut state = if best[states - 1] >= best[states - 2] {
        states - 1
    } else {
        states - 2
    };
    let evidence = best[state] / classes.len() as f32;
    if !evidence.is_finite() {
        return None;
    }
    let mut places = vec![
        Place {
            start: steps,
            end: 0,
            score: 0.0
        };
        classes.len()
    ];
    for step in (0..steps).rev() {
        if !state.is_multiple_of(2) {
            let place = &mut places[state / 2];
            place.start = step;
            place.end = place.end.max(step + 1);
            place.score = place.score.max(seen(step, state));
        }
        state -= usize::from(moves[step * states + state]);
    }
    Some(Support {
        evidence,
        steps,
        places,
    })
}

pub fn evidence(places: &[Place]) -> f32 {
    let total: f32 = places.iter().map(|p| p.score.max(FAINTEST).ln()).sum();
    total / places.len().max(1) as f32
}

pub fn paired(found: &[Vec<Option<Support>>], texts: &[Vec<String>]) -> Vec<(usize, usize)> {
    let worth = |row: usize, column: usize| {
        let evidence = found[row][column].as_ref().map_or(HOPELESS, |s| s.evidence);
        (evidence - HOPELESS).max(0.0) * texts[column].len() as f32
    };
    let (rows, columns) = (found.len(), texts.len());
    let mut best = vec![vec![0.0f32; columns + 1]; rows + 1];
    for row in 0..rows {
        for column in 0..columns {
            best[row + 1][column + 1] = best[row][column + 1]
                .max(best[row + 1][column])
                .max(best[row][column] + worth(row, column));
        }
    }
    let (mut row, mut column) = (rows, columns);
    let mut pairs = Vec::new();
    while row > 0 && column > 0 {
        if best[row][column] == best[row - 1][column] {
            row -= 1;
        } else if best[row][column] == best[row][column - 1] {
            column -= 1;
        } else {
            (row, column) = (row - 1, column - 1);
            pairs.push((row, column));
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLASSES: usize = 12;

    fn heard(text: &[usize]) -> Vec<[f32; CLASSES]> {
        let row = |class: usize| {
            let mut row = [0.01; CLASSES];
            row[class] = 0.89;
            row
        };
        let steps = text
            .iter()
            .flat_map(|&class| [row(0), row(class), row(class)]);
        steps.chain([row(0)]).collect()
    }

    fn ask(heard: &[[f32; CLASSES]], text: &[usize]) -> Option<Support> {
        let classes: Vec<_> = text.iter().map(|&class| Some(class)).collect();
        align(heard.len(), |step, class| heard[step][class], &classes)
    }

    #[test]
    fn text_is_placed_where_it_was_heard_and_invented_text_has_no_support() {
        let line = [3, 5, 5, 7, 9, 2];
        let heard = heard(&line);
        let support = ask(&heard, &line).unwrap();
        for (at, place) in support.places.iter().enumerate() {
            assert_eq!((place.start, place.end), (3 * at + 1, 3 * at + 3));
            assert!(place.score > 0.8);
        }
        assert!(support.evidence > -0.5);
        let changed = ask(&heard, &[3, 5, 5, 8, 9, 2]).unwrap();
        assert!(changed.places[3].score < 0.05 && changed.evidence < support.evidence - 1.0);
        let invented = ask(&heard, &[1, 4, 6, 8, 10, 11, 4, 6, 1]).unwrap();
        assert!(invented.evidence < -4.0);
        assert!(ask(&heard, &[1; 20]).is_none() && ask(&heard, &[]).is_none());
    }

    #[test]
    fn a_missing_or_added_line_does_not_shift_the_others() {
        let printed: [&[usize]; 4] = [&[1, 2, 3], &[4, 5, 6], &[7, 8, 9], &[10, 11, 1]];
        let returned: [&[usize]; 4] = [printed[0], &[6, 6, 2, 6], printed[2], printed[3]];
        let texts: Vec<Vec<String>> = returned
            .iter()
            .map(|text| text.iter().map(usize::to_string).collect())
            .collect();
        let found: Vec<Vec<Option<Support>>> = printed
            .iter()
            .map(|line| {
                returned
                    .iter()
                    .map(|text| ask(&heard(line), text))
                    .collect()
            })
            .collect();
        let sure = |rows: &[Vec<Option<Support>>], (row, column): (usize, usize)| {
            rows[row][column]
                .as_ref()
                .is_some_and(|s| s.evidence > -1.0)
        };
        let mut pairs = paired(&found, &texts);
        pairs.retain(|&pair| sure(&found, pair));
        assert_eq!(pairs, [(3, 3), (2, 2), (0, 0)]);
        let mut pairs = paired(&found[1..], &texts);
        pairs.retain(|&pair| sure(&found[1..], pair));
        assert_eq!(pairs, [(2, 3), (1, 2)]);
    }
}
