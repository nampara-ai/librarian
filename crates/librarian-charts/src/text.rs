//! Words joined to phrases: runs of words on one baseline, at any angle.
use crate::scene::{Frame, Ink, Scene, Word};

#[derive(Debug, Clone)]
pub struct Phrase {
    /// Positions in `Scene::words`, in reading order.
    pub words: Vec<usize>,
    pub text: String,
    pub frame: Frame,
    pub angle: f32,
    pub size: f32,
    pub bold: bool,
    pub ink: Option<Ink>,
    /// Native tint supplied after phrase segmentation, for line ends only.
    pub endpoint_ink: Option<Ink>,
    /// Middle of the first and of the last glyph edge along the baseline.
    pub start: (f32, f32),
    pub end: (f32, f32),
    /// Height of the middle of a digit, from the baseline where it is known.
    pub mid: f32,
}

impl Phrase {
    pub fn upright(&self) -> bool {
        self.angle == 0.0
    }

    pub fn flip(&self) -> Self {
        let turn = |p: (f32, f32)| (p.1, p.0);
        Self {
            frame: self.frame.flip(),
            start: turn(self.start),
            end: turn(self.end),
            ..self.clone()
        }
    }
}

/// Unit vector along the text and the extent of the word along it.
fn axis(word: &Word) -> ((f32, f32), f32) {
    let (sin, cos) = word.angle.to_radians().sin_cos();
    let f = &word.frame;
    let thick = 0.72 * word.size;
    let along = if cos.abs() >= sin.abs() {
        (f.w() - thick * sin.abs()) / cos.abs()
    } else {
        (f.h() - thick * cos.abs()) / sin.abs()
    };
    ((cos, sin), along.max(0.3 * word.size))
}

fn describe(scene: &Scene, words: Vec<usize>) -> Phrase {
    let first = &scene.words[words[0]];
    let last = &scene.words[*words.last().unwrap_or(&words[0])];
    let mut frame = first.frame;
    for &w in &words[1..] {
        frame = frame.union(&scene.words[w].frame);
    }
    let ((ux, uy), long) = axis(first);
    let (_, tail) = axis(last);
    let mut text = first.text.clone();
    for pair in words.windows(2) {
        let (a, b) = (&scene.words[pair[0]], &scene.words[pair[1]]);
        // Digits that touch are one number that was cut in two; the same digit
        // painted twice in one place is not.
        let digit = |c: char| c.is_ascii_digit();
        let cut = a.angle == 0.0
            && a.text.ends_with(digit)
            && b.text.starts_with(digit)
            && (b.frame.x0 - a.frame.x1).abs() < 0.06 * a.size;
        if !cut {
            text.push(' ');
        }
        text.push_str(&b.text);
    }
    let size = words
        .iter()
        .map(|&w| scene.words[w].size)
        .fold(0.0, f32::max);
    Phrase {
        text,
        angle: first.angle,
        size,
        bold: words.iter().all(|&w| scene.words[w].bold),
        endpoint_ink: None,
        ink: first
            .ink
            .filter(|c| words.iter().all(|&i| scene.words[i].ink == Some(*c))),
        start: (
            first.frame.cx() - ux * long / 2.0,
            first.frame.cy() - uy * long / 2.0,
        ),
        end: (
            last.frame.cx() + ux * tail / 2.0,
            last.frame.cy() + uy * tail / 2.0,
        ),
        mid: first.base.map_or(frame.cy(), |b| b - 0.35 * first.size),
        frame,
        words,
    }
}

/// Phrases of the whole page. Two words belong together when they share the
/// direction, the size and the baseline and only a word space parts them.
pub fn phrases(scene: &Scene) -> Vec<Phrase> {
    let mut order: Vec<usize> = (0..scene.words.len())
        .filter(|&i| {
            let w = &scene.words[i];
            !w.text.trim().is_empty() && w.frame.finite() && w.size > 0.0
        })
        .collect();
    // Along the direction of the text, line by line.
    let key = |i: usize| {
        let w = &scene.words[i];
        let ((ux, uy), _) = axis(w);
        let (x, y) = (w.frame.cx(), w.frame.cy());
        let across = match w.base {
            Some(base) if w.angle == 0.0 => base - 0.35 * w.size,
            _ => y * ux - x * uy,
        };
        ((w.angle * 2.0).round() as i32, across, x * ux + y * uy)
    };
    let keys: Vec<_> = (0..scene.words.len()).map(key).collect();
    order.sort_by(|&a, &b| {
        keys[a]
            .0
            .cmp(&keys[b].0)
            .then(keys[a].1.total_cmp(&keys[b].1))
            .then(keys[a].2.total_cmp(&keys[b].2))
    });
    let mut used = vec![false; scene.words.len()];
    let mut out = Vec::new();
    for at in 0..order.len() {
        if used[order[at]] {
            continue;
        }
        // Collect the line this word starts, then cut it at wide gaps.
        let head = order[at];
        let size = scene.words[head].size;
        let mut line: Vec<usize> = Vec::new();
        for &other in &order[at..] {
            if keys[other].0 != keys[head].0 || keys[other].1 > keys[head].1 + 0.3 * size {
                break;
            }
            let ratio = scene.words[other].size / size;
            if !used[other] && (0.75..=1.34).contains(&ratio) {
                line.push(other);
            }
        }
        line.sort_by(|&a, &b| keys[a].2.total_cmp(&keys[b].2));
        let mut run: Vec<usize> = Vec::new();
        let mut edge = f32::MIN;
        for &w in &line {
            used[w] = true;
            let (_, long) = axis(&scene.words[w]);
            let start = keys[w].2 - long / 2.0;
            let gap = start - edge;
            // Numbers in a row stand closer than the words of justified text.
            let wordy = |i: usize| {
                let text = &scene.words[i].text;
                text.chars().filter(|c| c.is_alphabetic()).count() > 1
                    && !text.chars().any(|c| c.is_ascii_digit())
            };
            let prose = wordy(w) && run.last().is_some_and(|&l| wordy(l));
            let space = if prose { 0.6 } else { 0.48 } * scene.words[w].size;
            let style = run
                .last()
                .is_none_or(|&l| scene.words[l].ink == scene.words[w].ink || gap < 0.33 * size);
            if !run.is_empty() && (gap > space || gap < -0.5 * size || !style) {
                out.push(describe(scene, std::mem::take(&mut run)));
            }
            run.push(w);
            edge = keys[w].2 + long / 2.0;
        }
        if !run.is_empty() {
            out.push(describe(scene, run));
        }
    }
    out
}

/// Joins texts of successive lines; a hyphen at a line end that breaks a word
/// is kept, since only the reader of the whole document can judge it.
pub fn join(lines: impl Iterator<Item = String>) -> String {
    let mut out = String::new();
    for line in lines {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(line);
    }
    out
}
