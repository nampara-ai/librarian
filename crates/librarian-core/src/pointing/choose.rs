//! Which candidate a field takes, or none. The features of a candidate go in, a
//! probability comes out; anything that can do that may choose.
use super::find::{Candidate, FEATURES, Lens, Place};

pub trait Chooser {
    fn score(&self, lens: &Lens<'_>, candidate: &Candidate) -> f32;
}

/// A weighted sum of the features through a logistic curve.
pub struct Weights(pub [f32; FEATURES]);

/// Fitted on made-up documents (`tools/train/pointing`), never on evaluation
/// data. The two signals of form boxes do not occur in them and are set by hand.
impl Default for Weights {
    fn default() -> Self {
        Self([
            -10.99, 2.81, 5.16, -2.44, 0., 2.06, 0.52, 1.23, 0.38, 0.07, -0.32, -0.14, -0.36, 4.04,
            -0.3, 0., 0., 0., -1.04, -2.6, 0., -5.18, -0.25, 2., -4., 1.67,
        ])
    }
}

impl Chooser for Weights {
    fn score(&self, _: &Lens<'_>, candidate: &Candidate) -> f32 {
        let z: f32 = self
            .0
            .iter()
            .zip(&candidate.features)
            .map(|(w, x)| w * x)
            .sum();
        1. / (1. + (-z).exp())
    }
}

pub enum Choice {
    /// Index of the candidate and its probability.
    Taken(usize, f32),
    /// The caption is printed and no value stands with it.
    Blank(usize, f32),
    /// A value was found but the evidence is too weak to give it.
    Unsure(usize, f32),
    Absent,
}

pub const CERTAIN: f32 = 0.5;

/// Give every field at most one value and every printed word to at most one
/// field, taking the strongest claims first.
pub fn choose(
    lens: &Lens<'_>,
    candidates: &[Candidate],
    scores: &[f32],
    certain: f32,
) -> Vec<Choice> {
    let mut order: Vec<usize> = (0..candidates.len()).collect();
    order.sort_by(|&a, &b| {
        scores[b]
            .total_cmp(&scores[a])
            .then(candidates[a].site.sheet.cmp(&candidates[b].site.sheet))
            .then(a.cmp(&b))
    });
    let mut out: Vec<Choice> = lens.wanted.iter().map(|_| Choice::Absent).collect();
    let mut used = std::collections::BTreeSet::new();
    // The best caption of a field decides whether it is blank.
    let mut best_site: Vec<(f32, usize)> = vec![(0., 0); lens.wanted.len()];
    for (i, c) in candidates.iter().enumerate() {
        let strong = c.site.likeness + 0.02 * c.features[6] + 0.02 * c.features[5];
        if strong > best_site[c.field].0 + 1e-4 {
            best_site[c.field] = (strong, i);
        }
    }
    let mut vacant: Vec<Option<(f32, usize)>> = vec![None; lens.wanted.len()];
    for (i, c) in candidates
        .iter()
        .enumerate()
        .filter(|(_, c)| c.place == Place::Box && c.value.is_empty())
    {
        if vacant[c.field].is_none_or(|v| c.site.likeness > v.0) {
            vacant[c.field] = Some((c.site.likeness, i));
        }
    }
    for i in order {
        let c = &candidates[i];
        if !matches!(out[c.field], Choice::Absent) || c.value.is_empty() {
            continue;
        }
        let key = |w: &usize| (c.site.sheet, *w);
        // One caption may ask for two things, a name and an address, but then it
        // must name both of them well.
        if c.value.iter().any(|w| used.contains(&key(w)))
            || (c.site.likeness < 0.8 && c.site.words.iter().any(|w| used.contains(&key(w))))
        {
            continue;
        }
        let (top, at) = best_site[c.field];
        let elsewhere =
            candidates[at].site.words != c.site.words || candidates[at].site.sheet != c.site.sheet;
        // The form has a place for this field and it is empty. Only words that say
        // the name of the field better may fill it.
        let vacant =
            vacant[c.field].filter(|v| v.0 >= c.site.likeness - 0.02 && c.place != Place::Box);
        if let Some((_, empty)) = vacant {
            out[c.field] = Choice::Blank(empty, scores[empty]);
            continue;
        }
        if elsewhere && top > c.site.likeness + 0.15 {
            // A much better caption has no value. A weaker one does not speak for it.
            out[c.field] = Choice::Blank(at, scores[at]);
            continue;
        }
        if scores[i] < certain {
            out[c.field] = Choice::Unsure(i, scores[i]);
            continue;
        }
        used.extend(c.value.iter().chain(&c.site.words).map(key));
        out[c.field] = Choice::Taken(i, scores[i]);
    }
    for (f, choice) in out.iter_mut().enumerate() {
        let (top, at) = best_site[f];
        if matches!(choice, Choice::Absent) && top >= 0.75 {
            *choice = Choice::Blank(at, top.min(1.));
        }
    }
    out
}
