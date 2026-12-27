const UNKNOWN: f32 = 0.05;
const FAINTEST: f32 = 1e-9;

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
}
