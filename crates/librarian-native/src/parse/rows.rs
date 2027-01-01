use super::ink::fresh;
use librarian_core::layout::{PageInput, Word};
use std::collections::BTreeMap;

const STEEPEST: f32 = 0.2;
const TERMS: usize = 4;

struct Row {
    words: Vec<usize>,
    x: f32,
    y: f32,
    size: f32,
    length: f32,
    slope: Option<f32>,
}

fn median(mut values: Vec<f32>) -> f32 {
    values.sort_by(f32::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(0.0)
}

impl Row {
    fn new(all: &[Word], words: Vec<usize>) -> Self {
        let centre = |i: &usize| all[*i].bbox.cx();
        let left = words.iter().map(centre).fold(f32::MAX, f32::min);
        let right = words.iter().map(centre).fold(f32::MIN, f32::max);
        let size = median(words.iter().map(|&i| all[i].size).collect());
        let known: Vec<f32> = words
            .iter()
            .map(|&i| all[i].baseline)
            .filter(|baseline| *baseline > 0.0)
            .collect();
        let mut row = Self {
            x: (left + right) / 2.0,
            y: if known.is_empty() {
                median(words.iter().map(|&i| all[i].bbox.bottom()).collect())
            } else {
                median(known)
            },
            length: right - left,
            slope: None,
            size,
            words,
        };
        if row.words.len() >= 3 && row.length >= 6.0 * size {
            row.incline(all);
        }
        row
    }

    fn incline(&mut self, all: &[Word]) {
        let points: Vec<(f32, f32)> = self
            .words
            .iter()
            .filter(|&&i| all[i].baseline > 0.0)
            .map(|&i| (all[i].bbox.cx(), all[i].baseline))
            .collect();
        let mut slopes = Vec::new();
        for (at, a) in points.iter().enumerate() {
            for b in &points[at + 1..] {
                let run = b.0 - a.0;
                if run.abs() >= self.length / 4.0 {
                    slopes.push((b.1 - a.1) / run);
                }
            }
        }
        let slope = median(slopes);
        if points.len() >= 3 && slope.abs() <= STEEPEST {
            self.y = median(
                points
                    .iter()
                    .map(|(x, y)| y - slope * (x - self.x))
                    .collect(),
            );
            self.slope = Some(slope);
        }
    }
}

pub struct Bend {
    terms: [f32; TERMS],
    centre: (f32, f32),
    reach: f32,
}

impl Bend {
    fn basis(&self, x: f32, y: f32) -> [f32; TERMS] {
        let (across, down) = (
            (x - self.centre.0) / self.reach,
            (y - self.centre.1) / self.reach,
        );
        [1.0, across, down, across * down]
    }

    fn slope(&self, x: f32, y: f32) -> f32 {
        self.basis(x, y)
            .iter()
            .zip(self.terms)
            .map(|(value, term)| value * term)
            .sum()
    }

    pub fn drop(&self, x: f32, y: f32) -> f32 {
        let [_, across, down, _] = self.basis(x, y);
        let [level, curl, fan, twist] = self.terms;
        self.reach * ((level + fan * down) * across + (curl + twist * down) * across * across / 2.0)
    }

    fn of(rows: &[Row], width: f32, height: f32) -> Self {
        let mut bend = Self {
            terms: [0.0; TERMS],
            centre: (width / 2.0, height / 2.0),
            reach: width.max(height) / 2.0,
        };
        let known: Vec<(&Row, f32)> = rows
            .iter()
            .filter_map(|row| Some((row, row.slope?)))
            .collect();
        if known.len() < 3 {
            return bend;
        }
        let mut trust = vec![1.0; known.len()];
        for _ in 0..6 {
            let mut normal = [[0.0f32; TERMS + 1]; TERMS];
            for ((row, slope), trust) in known.iter().zip(&trust) {
                let basis = bend.basis(row.x, row.y);
                let weight = trust * (row.length / row.size).min(60.0).powi(2);
                for (i, line) in normal.iter_mut().enumerate() {
                    for (j, value) in basis.iter().enumerate() {
                        line[j] += weight * basis[i] * value;
                    }
                    line[TERMS] += weight * basis[i] * slope;
                }
            }
            let ridge = normal[0][0] * 0.02 + 1.0;
            for (at, line) in normal.iter_mut().enumerate().skip(1) {
                line[at] += ridge;
            }
            bend.terms = solve(normal);
            for ((row, slope), trust) in known.iter().zip(&mut trust) {
                let off = (slope - bend.slope(row.x, row.y)).abs() * row.length / row.size;
                *trust = 1.0 / (1.0 + (off / 0.25).powi(2));
            }
        }
        bend
    }
}

fn solve(mut lines: [[f32; TERMS + 1]; TERMS]) -> [f32; TERMS] {
    for at in 0..TERMS {
        let pivot = lines[at][at];
        if pivot.abs() < 1e-6 {
            return [0.0; TERMS];
        }
        let from = lines[at];
        for (other, line) in lines.iter_mut().enumerate() {
            if other != at {
                let share = line[at] / pivot;
                for (value, source) in line.iter_mut().zip(from) {
                    *value -= share * source;
                }
            }
        }
    }
    std::array::from_fn(|at| lines[at][TERMS] / lines[at][at])
}

pub fn level(page: &mut PageInput, first: u32, drawn: usize) -> Bend {
    let (width, height) = (page.width, page.height);
    let (words, rules) = (&mut page.words, &mut page.rules[drawn..]);
    let mut lines: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (index, word) in words.iter().enumerate() {
        if fresh(word, first) && !word.rotated && word.size > 0.0 {
            lines.entry(word.line).or_default().push(index);
        }
    }
    let rows: Vec<Row> = lines
        .into_values()
        .map(|line| Row::new(words, line))
        .collect();
    let bend = Bend::of(&rows, width, height);
    for row in &rows {
        let slope = row.slope.unwrap_or_else(|| bend.slope(row.x, row.y));
        let target = row.y - bend.drop(row.x, row.y);
        for &index in &row.words {
            let word = &mut words[index];
            let line = row.y + slope * (word.bbox.cx() - row.x);
            let mut shift = target - line;
            if word.baseline > 0.0 {
                let letters = word.text.chars().filter(|c| c.is_alphabetic()).count();
                let stray = if letters >= 2 { 0.6 } else { 0.2 };
                if (word.baseline - line).abs() <= stray * word.size {
                    shift = target - word.baseline;
                }
                word.baseline += shift;
            }
            let top = word.bbox.y;
            word.bbox.y += shift;
            if word.bbox.y != top && word.scan_top.is_none() {
                word.scan_top = Some(top);
            }
        }
    }
    for rule in rules {
        rule.y -= bend.drop(rule.cx(), rule.cy());
    }
    bend
}
