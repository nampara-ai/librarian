use super::Look;

const LEAST: usize = 20;
const LETTERS: usize = 3;
// An embedded text layer reports advance boxes in a substitute face.
// A wider margin for evidence avoids classifying normal strokes as bold
// when the boxes do not follow the actual outlines.
#[derive(Clone, Copy)]
pub(super) enum Boxes {
    Recognized,
    Transcript,
}

impl Boxes {
    fn halo(self) -> f32 {
        match self {
            Self::Recognized => 1.1,
            Self::Transcript => 0.5,
        }
    }
    fn contrast(self) -> f32 {
        match self {
            Self::Recognized => 0.18,
            Self::Transcript => 0.34,
        }
    }
}

const THINNEST: f32 = 0.012;
const STEP: f32 = 0.02;
const WIDTH: f32 = 0.04;
const SHARE: f32 = 0.22;
const APART: f32 = 0.2;
const DIP: f32 = 0.75;
const PARAGRAPHS: usize = 40;
const DENSE: f32 = 0.15;
const SWITCH: f32 = 1.5;

#[derive(Clone, Copy)]
struct Regular {
    middle: f32,
    spread: f32,
}

impl Regular {
    fn threshold(self, boxes: Boxes) -> f32 {
        self.middle + (2.1 * self.spread).clamp(boxes.contrast(), 0.5)
    }
}

fn median(values: &mut [f32]) -> Option<f32> {
    let half = values.len() / 2;
    (!values.is_empty()).then(|| *values.select_nth_unstable_by(half, f32::total_cmp).1)
}

fn regular(values: &[f32]) -> Option<Regular> {
    let centre = median(&mut values.to_vec())?;
    let grid: Vec<f32> = (-60..60).map(|k| centre + k as f32 * STEP).collect();
    let height: Vec<f32> = grid
        .iter()
        .map(|at| {
            values
                .iter()
                .map(|v| (-(at - v).powi(2) / (2.0 * WIDTH * WIDTH)).exp())
                .sum()
        })
        .collect();
    let tallest = (0..grid.len()).max_by(|&a, &b| height[a].total_cmp(&height[b]))?;
    let lighter = (1..tallest)
        .filter(|&k| height[k] >= height[k - 1] && height[k] > height[k + 1])
        .find(|&k| {
            let valley = (k..=tallest).min_by(|&a, &b| height[a].total_cmp(&height[b]));
            valley.is_some_and(|valley| {
                let below = values.iter().filter(|v| **v < grid[valley]).count();
                height[valley] < DIP * height[k]
                    && below as f32 >= SHARE * values.len() as f32
                    && grid[tallest] - grid[k] > APART
            })
        });
    let middle = grid[lighter.unwrap_or(tallest)];
    let mut under: Vec<f32> = values
        .iter()
        .filter(|v| **v <= middle)
        .map(|v| middle - v)
        .collect();
    let spread = median(&mut under).map_or(0.08, |half| 1.48 * half);
    Some(Regular {
        middle,
        spread: spread.clamp(0.05, 0.2),
    })
}

fn weight(look: &Look, boxes: Boxes) -> f32 {
    ((look.stroke - boxes.halo()) / look.size)
        .max(THINNEST)
        .ln()
}

fn trace(looks: &[Look], boxes: Boxes, regular: impl Fn(&Look) -> Regular) -> Vec<bool> {
    let mut totals = [0.0f32; 2];
    let mut came: Vec<[usize; 2]> = Vec::with_capacity(looks.len());
    for look in looks {
        let usual = regular(look);
        let extra = if look.dense { DENSE } else { 0.0 };
        let lead = ((weight(look, boxes) - usual.threshold(boxes) - extra) / usual.spread)
            .clamp(-2.5, 2.5)
            * (look.letters as f32 / 4.0).min(1.0)
            / 2.0;
        let from: [usize; 2] = std::array::from_fn(|state| {
            if totals[1 - state] - SWITCH > totals[state] {
                1 - state
            } else {
                state
            }
        });
        totals = std::array::from_fn(|state| {
            let kept = totals[from[state]] - if from[state] == state { 0.0 } else { SWITCH };
            kept + if state == 1 { lead } else { -lead }
        });
        came.push(from);
    }
    let mut state = usize::from(totals[1] > totals[0]);
    let mut bold = vec![false; looks.len()];
    for (at, from) in came.iter().enumerate().rev() {
        bold[at] = state == 1;
        state = from[state];
    }
    bold
}

pub(super) fn bold(lines: &[Vec<Look>], boxes: Boxes) -> Option<Vec<Vec<bool>>> {
    let words: Vec<(f32, f32)> = lines
        .iter()
        .flatten()
        .filter(|look| look.letters >= LETTERS)
        .map(|look| (look.size.ln(), weight(look, boxes)))
        .collect();
    if words.len() < LEAST {
        return None;
    }
    let main = regular(&words.iter().map(|w| w.1).collect::<Vec<_>>())?;
    let body = median(
        &mut words
            .iter()
            .filter(|w| (w.1 - main.middle).abs() < 2.0 * main.spread)
            .map(|w| w.0)
            .collect::<Vec<_>>(),
    )?;
    let mut others: Vec<(f32, Regular)> = Vec::new();
    let mut left: Vec<(f32, f32)> = words
        .into_iter()
        .filter(|w| (w.0 - body).abs() > 0.1)
        .collect();
    while left.len() >= PARAGRAPHS {
        let near = |size: f32| left.iter().filter(move |w| (w.0 - size).abs() < 0.07);
        // Compare against a sorted copy. Keep original order for ties.
        let mut sizes: Vec<_> = left.iter().map(|w| w.0).collect();
        sizes.sort_unstable_by(f32::total_cmp);
        let count = |size: f32| {
            let lo = sizes.partition_point(|&x| x - size <= -0.07);
            let hi = sizes.partition_point(|&x| x - size < 0.07);
            hi.saturating_sub(lo)
        };
        let Some(size) = left.iter().map(|w| w.0).max_by_key(|&size| count(size)) else {
            break;
        };
        let group: Vec<f32> = near(size).map(|w| w.1).collect();
        if group.len() < PARAGRAPHS {
            break;
        }
        others.extend(regular(&group).map(|usual| (size, usual)));
        left.retain(|w| (w.0 - size).abs() >= 0.07);
    }
    let usual = |look: &Look| {
        let size = look.size.ln();
        others
            .iter()
            .find(|(at, _)| (size - at).abs() < 0.07 && (size - body).abs() > 0.1)
            .map_or(main, |found| found.1)
    };
    Some(
        lines
            .iter()
            .map(|looks| trace(looks, boxes, usual))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(stroke: f32) -> Vec<Look> {
        (0..8)
            .map(|i| Look {
                word: i,
                size: 24.,
                stroke,
                slant: 1.,
                letters: 5,
                dense: false,
            })
            .collect()
    }

    #[test]
    fn transcript_needs_visible_weight_change() {
        let rows = [
            line(1.8),
            line(1.8),
            line(1.8),
            line(1.8),
            line(2.05),
            line(2.8),
        ];
        let got = bold(&rows, Boxes::Transcript).unwrap();
        assert!(got[..5].iter().flatten().all(|&v| !v));
        assert!(got[5].iter().all(|&v| v));
    }
}
